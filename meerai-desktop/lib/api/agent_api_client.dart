import 'dart:convert';
import 'dart:io';

import '../bridge/rust_bridge.dart';
import 'api_errors.dart';
import 'protocol_models.dart';
import 'server_target.dart';
import 'sse_client.dart';

class AgentApiClient {
  AgentApiClient({
    required this._target,
    HttpClient? httpClient,
    SseClient? sseClient,
    this._bridge,
  })  : _http = httpClient ??
            (HttpClient()
              ..connectionTimeout = const Duration(seconds: 5)
              ..idleTimeout = const Duration(seconds: 5)),
        _sse = sseClient ?? SseClient();

  ServerTarget _target;
  final HttpClient _http;
  final SseClient _sse;
  final MeeraiRustBridge? _bridge;
  void Function(int statusCode)? onSseUnauthorized;

  ServerTarget get target => _target;

  void updateTarget(ServerTarget next) {
    _target = next;
  }

  Future<dynamic> _sendOnce(String method, Uri uri, Object? body) async {
    final req = await _http.openUrl(method, uri);
    if (isLoopbackHost(uri.host)) {
      req.persistentConnection = false;
    }
    final encodedBody = body != null ? utf8.encode(jsonEncode(body)) : null;
    final expectsJsonContentType =
        encodedBody != null ||
        method == 'POST' ||
        method == 'PUT' ||
        method == 'PATCH';
    target.applyHeaders(
      req.headers,
      isStateChanging: method != 'GET',
      hasJsonBody: expectsJsonContentType,
    );
    if (encodedBody != null) {
      req.contentLength = encodedBody.length;
      req.add(encodedBody);
    } else if (expectsJsonContentType) {
      req.contentLength = 0;
    }
    final resp = await req.close();
    final text = await utf8.decodeStream(resp);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw HttpException(
        'Agent API $method ${uri.path} failed (${resp.statusCode}): $text',
        uri: uri,
      );
    }
    if (text.trim().isEmpty) return null;
    return jsonDecode(text);
  }

  Future<dynamic> _request(
    String method,
    String path, {
    Map<String, String>? query,
    Object? body,
  }) async {
    assert(
      !path.startsWith('/api/hub'),
      'AgentApiClient must never call Hub namespace: $path',
    );
    final uri = target.resolve(path, query);
    try {
      return await _sendOnce(method, uri, body);
    } catch (err) {
      if (!isRetryableTransportError(err)) rethrow;
      await Future<void>.delayed(const Duration(milliseconds: 150));
      return _sendOnce(method, uri, body);
    }
  }

  Future<AgentSnapshot> fetchSnapshot() async {
    final json = await _request('GET', '/api/snapshot') as Map<String, dynamic>;
    final validated = _bridge?.isNativeLoaded == true
        ? _bridge!.validateProtocolJson('snapshot', jsonEncode(json))
        : json;
    return AgentSnapshot.fromJson(validated);
  }

  Future<List<CommandItem>> fetchCommands() async {
    final json = await _request('GET', '/api/commands') as Map<String, dynamic>;
    final validated = _bridge?.isNativeLoaded == true
        ? _bridge!.validateProtocolJson('commands', jsonEncode(json))
        : json;
    final list = validated['commands'];
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => CommandItem.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<ProvidersCatalog> fetchProvidersCatalog() async {
    final json = await _request('GET', '/api/providers');
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    if (json is List) {
      return ProvidersCatalog(
        providers: json
            .whereType<Map>()
            .map((e) => ProviderSummary.fromJson(Map<String, dynamic>.from(e)))
            .toList(growable: false),
      );
    }
    return const ProvidersCatalog();
  }

  Future<List<ProviderSummary>> listProviders() async {
    return (await fetchProvidersCatalog()).providers;
  }

  Future<void> setProviderApiKey(String providerId, String apiKey) async {
    await _request(
      'POST',
      '/api/providers/$providerId/api-key',
      body: {'apiKey': apiKey},
    );
  }

  Future<void> setProviderBaseUrl(String providerId, String? baseUrl) async {
    await _request(
      'POST',
      '/api/providers/$providerId/base-url',
      body: {'baseUrl': baseUrl},
    );
  }

  Future<ProvidersCatalog> setModelContextWindow(
    String providerId,
    String model,
    int? contextWindowTokens,
  ) async {
    final json = await _request(
      'POST',
      '/api/providers/$providerId/context-window',
      body: {'model': model, 'contextWindowTokens': contextWindowTokens},
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<ProvidersCatalog> saveCustomProvider(Map<String, dynamic> body) async {
    final json = await _request('POST', '/api/providers/custom', body: body);
    if (json is Map && json['providers'] is Map) {
      return ProvidersCatalog.fromJson(
        Map<String, dynamic>.from(json['providers'] as Map),
      );
    }
    return fetchProvidersCatalog();
  }

  Future<ProvidersCatalog> deleteCustomProvider(String providerId) async {
    final json = await _request('DELETE', '/api/providers/$providerId');
    if (json is Map && json['providers'] is Map) {
      return ProvidersCatalog.fromJson(
        Map<String, dynamic>.from(json['providers'] as Map),
      );
    }
    return fetchProvidersCatalog();
  }

  Future<void> deleteProviderCredential(String providerId) async {
    await _request('DELETE', '/api/providers/$providerId/credential');
  }

  Future<ChatGptLoginAttempt> startChatGptLogin(String providerId) async {
    final json = await _request(
      'POST',
      '/api/providers/$providerId/chatgpt/start',
    ) as Map<String, dynamic>;
    return ChatGptLoginAttempt.fromJson(json);
  }

  Future<ProvidersCatalog> pasteChatGptLogin(
    String providerId,
    String attemptId,
    String input,
  ) async {
    final json = await _request(
      'POST',
      '/api/providers/$providerId/chatgpt/$attemptId/paste',
      body: {'input': input},
    );
    if (json is Map && json['providers'] is List) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<void> cancelChatGptLogin(String providerId, String attemptId) async {
    await _request(
      'POST',
      '/api/providers/$providerId/chatgpt/$attemptId/cancel',
    );
  }

  Future<ProviderProbeResult> probeProviderModels(String providerId) async {
    final json = await _request(
      'POST',
      '/api/providers/$providerId/probe',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return ProviderProbeResult.fromJson(Map<String, dynamic>.from(json));
    }
    return ProviderProbeResult(providerId: providerId, reachable: false);
  }

  Future<LlamaServerStatus> fetchLlamaServerStatus() async {
    final json = await _request('GET', '/api/providers/llama-cpp/server');
    if (json is Map) {
      return LlamaServerStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerStatus();
  }

  Future<LlamaServerConfig> fetchLlamaServerConfig() async {
    final json = await _request('GET', '/api/providers/llama-cpp/config');
    if (json is Map) {
      return LlamaServerConfig.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerConfig();
  }

  Future<LlamaServerConfig> saveLlamaServerConfig(String content) async {
    final json = await _request(
      'POST',
      '/api/providers/llama-cpp/config',
      body: {'content': content},
    );
    if (json is Map) {
      return LlamaServerConfig.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerConfig();
  }

  Future<LlamaServerConfig> upsertLlamaServerModel(
    Map<String, dynamic> body,
  ) async {
    final json = await _request(
      'POST',
      '/api/providers/llama-cpp/config/model',
      body: body,
    );
    if (json is Map) {
      return LlamaServerConfig.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerConfig();
  }

  Future<LlamaServerConfig> removeLlamaServerModel(String modelId) async {
    final json = await _request(
      'POST',
      '/api/providers/llama-cpp/config/model/remove',
      body: {'id': modelId},
    );
    if (json is Map) {
      return LlamaServerConfig.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerConfig();
  }

  Future<LlamaServerActionResult> startLlamaServer() async {
    final json = await _request(
      'POST',
      '/api/providers/llama-cpp/server/start',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return LlamaServerActionResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerActionResult(status: LlamaServerStatus());
  }

  Future<LlamaServerActionResult> stopLlamaServer() async {
    final json = await _request(
      'POST',
      '/api/providers/llama-cpp/server/stop',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return LlamaServerActionResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerActionResult(status: LlamaServerStatus());
  }

  Future<LlamaServerStatus> setLlamaServerCacheDir(String? cacheDir) async {
    final json = await _request(
      'POST',
      '/api/providers/llama-cpp/cache',
      body: {'cacheDir': cacheDir},
    );
    if (json is Map) {
      return LlamaServerStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerStatus();
  }

  Future<LlamaCacheCleanupResult> cleanLlamaServerCache() async {
    final json = await _request(
      'POST',
      '/api/providers/llama-cpp/cache/clean',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return LlamaCacheCleanupResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaCacheCleanupResult();
  }

  Future<HfDownloadStatus> fetchHfDownloadStatus() async {
    final json = await _request('GET', '/api/hf/download');
    if (json is Map) {
      return HfDownloadStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfDownloadStatus();
  }

  Future<HfDownloadStatus> startHfDownload(Map<String, dynamic> body) async {
    final json = await _request(
      'POST',
      '/api/hf/download',
      body: body,
    );
    if (json is Map) {
      return HfDownloadStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfDownloadStatus();
  }

  Future<HfDownloadStatus> cancelHfDownload() async {
    final json = await _request(
      'POST',
      '/api/hf/download/cancel',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return HfDownloadStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfDownloadStatus();
  }

  Future<HfLibrarySnapshot> fetchHfModels() async {
    final json = await _request('GET', '/api/hf/models');
    if (json is Map) {
      return HfLibrarySnapshot.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfLibrarySnapshot();
  }

  Future<HfDownloadStatus> setHfDownloadDir(String? downloadDir) async {
    final json = await _request(
      'POST',
      '/api/hf/config',
      body: {'downloadDir': downloadDir},
    );
    if (json is Map) {
      return HfDownloadStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfDownloadStatus();
  }

  Future<HfLibrarySnapshot> deleteHfModel(String repoId) async {
    final json = await _request(
      'POST',
      '/api/hf/models/delete',
      body: {'repoId': repoId},
    );
    if (json is Map) {
      return HfLibrarySnapshot.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfLibrarySnapshot();
  }

  Future<void> updateSettings(Map<String, dynamic> body) async {
    await _request('POST', '/api/settings', body: body);
  }

  Future<List<String>> reloadHost() async {
    final json = await _request('POST', '/api/reload');
    if (json is Map && json['warnings'] is List) {
      return (json['warnings'] as List)
          .map((e) => e.toString())
          .toList(growable: false);
    }
    return const [];
  }

  Future<AgentSessionSummary> createSession({String? cwd}) async {
    final json = await _request(
      'POST',
      '/api/sessions',
      body: cwd == null ? {} : {'cwd': cwd},
    ) as Map<String, dynamic>;
    final session = json['session'];
    if (session is Map) {
      return AgentSessionSummary.fromJson(Map<String, dynamic>.from(session));
    }
    return AgentSessionSummary.fromJson(json);
  }

  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async {
    final json = await _request(
      'GET',
      '/api/sessions/$sessionId',
    ) as Map<String, dynamic>;
    return AgentSessionDetail.fromJson(json);
  }

  Future<List<AgentStoredSession>> listSessionHistory() async {
    final json = await _request('GET', '/api/sessions/history');
    final list = json is Map ? json['sessions'] : json;
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => AgentStoredSession.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<AgentSessionSummary> openSession(String sessionId) async {
    final json = await _request(
      'POST',
      '/api/sessions/$sessionId/open',
    ) as Map<String, dynamic>;
    final session = json['session'];
    return AgentSessionSummary.fromJson(
      session is Map ? Map<String, dynamic>.from(session) : json,
    );
  }

  Future<AgentSessionSummary> activateSession(String sessionId) async {
    final json = await _request(
      'POST',
      '/api/sessions/$sessionId/activate',
    ) as Map<String, dynamic>;
    final session = json['session'];
    return AgentSessionSummary.fromJson(
      session is Map ? Map<String, dynamic>.from(session) : json,
    );
  }

  Future<void> closeSession(String sessionId) async {
    await _request('POST', '/api/sessions/$sessionId/close');
  }

  Future<void> deleteSession(String sessionId) async {
    await _request('DELETE', '/api/sessions/$sessionId');
  }

  Future<AgentSessionSummary> switchWorkspace(
    String sessionId,
    String path,
  ) async {
    final json = await _request(
      'POST',
      '/api/sessions/$sessionId/workspace',
      body: {'path': path},
    ) as Map<String, dynamic>;
    final session = json['session'];
    return AgentSessionSummary.fromJson(
      session is Map ? Map<String, dynamic>.from(session) : json,
    );
  }

  Future<void> submitPrompt(
    String sessionId,
    String text, {
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    await _request(
      'POST',
      '/api/sessions/$sessionId/prompt',
      body: {'prompt': text, 'attachments': attachments},
    );
  }

  Future<AgentSessionSummary> forkSession(
    String sessionId, {
    String? turnId,
  }) async {
    final json = await _request(
      'POST',
      '/api/sessions/$sessionId/fork',
      body: turnId == null ? {} : {'turnId': turnId},
    ) as Map<String, dynamic>;
    final session = json['session'];
    return AgentSessionSummary.fromJson(
      session is Map ? Map<String, dynamic>.from(session) : json,
    );
  }

  Future<void> compactSession(String sessionId, {String? focus}) async {
    await _request(
      'POST',
      '/api/sessions/$sessionId/compact',
      body: {'focus': focus},
    );
  }

  Future<void> resetSession(String sessionId) async {
    await _request('POST', '/api/sessions/$sessionId/reset');
  }

  Future<void> steerPrompt(
    String sessionId,
    String text, {
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    await _request(
      'POST',
      '/api/sessions/$sessionId/steer',
      body: {'prompt': text, 'attachments': attachments},
    );
  }

  Future<String> runShell(String sessionId, String command) async {
    final json = await _request(
      'POST',
      '/api/sessions/$sessionId/shell',
      body: {'command': command},
    );
    if (json is Map) return json['output']?.toString() ?? '';
    return '';
  }

  Future<void> cancelSession(String sessionId) async {
    await _request('POST', '/api/sessions/$sessionId/cancel');
  }

  Future<void> decideApproval(
    String sessionId,
    String requestId,
    String decisionType, {
    String? scope,
    String? reason,
  }) async {
    final hasReason = reason != null && reason.isNotEmpty;
    final resolvedType =
        (decisionType == 'decline' && hasReason) ? 'declineWithReason' : decisionType;
    final decision = <String, dynamic>{
      'type': resolvedType,
      if (resolvedType == 'declineWithReason' && hasReason)
        'data': {'reason': reason},
    };
    await _request(
      'POST',
      '/api/sessions/$sessionId/approvals/$requestId',
      body: {
        'decision': decision,
        'scope': ?scope,
      },
    );
  }

  Future<void> answerQuestion(
    String sessionId,
    String requestId,
    List<Map<String, dynamic>> answers, {
    bool cancel = false,
  }) async {
    await _request(
      'POST',
      '/api/sessions/$sessionId/questions/$requestId',
      body: {
        'answers': answers,
        'cancel': cancel,
      },
    );
  }

  Future<String?> rewindSession(
    String sessionId,
    String turnId, {
    String scope = 'both',
  }) async {
    final json = await _request(
      'POST',
      '/api/sessions/$sessionId/rewind',
      body: {
        'turnId': turnId,
        'scope': scope,
      },
    );
    if (json is Map) {
      return json['restoredPrompt']?.toString() ??
          json['restored_prompt']?.toString();
    }
    return null;
  }

  Future<AgentSessionSummary> setModel(
    String sessionId,
    String provider,
    String model,
  ) async {
    final json = await _request(
      'POST',
      '/api/sessions/$sessionId/model',
      body: {'provider': provider, 'model': model},
    ) as Map<String, dynamic>;
    final session = json['session'];
    return AgentSessionSummary.fromJson(
      session is Map ? Map<String, dynamic>.from(session) : json,
    );
  }

  Future<AgentSessionSummary> setSampling(
    String sessionId, {
    String? effort,
    double? temperature,
  }) async {
    final json = await _request(
      'POST',
      '/api/sessions/$sessionId/sampling',
      body: {
        'effort': ?effort,
        'temperature': ?temperature,
      },
    ) as Map<String, dynamic>;
    final session = json['session'];
    return AgentSessionSummary.fromJson(
      session is Map ? Map<String, dynamic>.from(session) : json,
    );
  }

  Future<void> setMode(String sessionId, String mode) async {
    await _request(
      'POST',
      '/api/sessions/$sessionId/mode',
      body: {'mode': mode},
    );
  }

  Future<List<String>> listWorkspaceFiles() async {
    final json = await _request('GET', '/api/workspace/files');
    final list = json is Map ? json['files'] : json;
    if (list is! List) return const [];
    return list.map((e) => e.toString()).toList(growable: false);
  }

  Future<List<AgentFileChange>> listFileChanges() async {
    final json = await _request('GET', '/api/workspace/changes');
    final list = json is Map ? json['changes'] : json;
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => AgentFileChange.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<AgentFileDiff> fetchFileDiff(
    String path, {
    String status = 'M',
  }) async {
    final json = await _request(
      'GET',
      '/api/workspace/diff',
      query: {'path': path, 'status': status},
    ) as Map<String, dynamic>;
    return AgentFileDiff.fromJson(json);
  }

  Future<List<WorkspaceSearchMatch>> searchWorkspace(
    String mode,
    String query,
  ) async {
    final json = await _request(
      'GET',
      '/api/workspace/search',
      query: {'mode': mode, 'q': query},
    );
    final raw = json is Map ? json['matches'] : null;
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map(
          (e) => WorkspaceSearchMatch.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<void> revealWorkspace() async {
    await _request('GET', '/api/workspace/reveal');
  }

  Future<List<AgentMcpServer>> fetchMcpAuthStatus({
    bool refresh = true,
  }) async {
    final json = await _request(
      'GET',
      '/api/mcp/auth/status',
      query: {'refresh': '$refresh'},
    );
    final raw = json is Map ? json['mcpServers'] : null;
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map((e) => AgentMcpServer.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<String> startMcpOAuth(String server) async {
    final json = await _request(
      'POST',
      '/api/mcp/auth/start',
      body: {'server': server},
    ) as Map<String, dynamic>;
    return json['authorizeUrl']?.toString() ??
        json['authorize_url']?.toString() ??
        '';
  }

  Future<List<AgentMcpServer>> completeMcpOAuth(
    String server,
    String callbackInput,
  ) async {
    final json = await _request(
      'POST',
      '/api/mcp/auth/complete',
      body: {'server': server, 'callbackInput': callbackInput},
    );
    final raw = json is Map ? json['mcpServers'] : null;
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map((e) => AgentMcpServer.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<List<AgentMcpServer>> clearMcpAuth(String server) async {
    final json = await _request(
      'POST',
      '/api/mcp/auth/clear',
      body: {'server': server},
    );
    final raw = json is Map ? json['mcpServers'] : null;
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map((e) => AgentMcpServer.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<void> stageFile(String path, {required bool stage}) async {
    await _request(
      'POST',
      '/api/workspace/stage',
      body: {'path': path, 'stage': stage},
    );
  }

  Future<Map<String, dynamic>> fetchContextBreakdown(String sessionId) async {
    try {
      final json = await _request('GET', '/api/sessions/$sessionId/context');
      if (json is Map) return Map<String, dynamic>.from(json);
      return const {};
    } on HttpException catch (err) {
      if (err.message.contains('(404)') || err.message.contains('notFound')) {
        return const {};
      }
      rethrow;
    }
  }

  Future<List<AgentMemory>> listMemories() async {
    final json = await _request('GET', '/api/memories');
    final list = json is Map ? json['memories'] : json;
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => AgentMemory.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<bool> deleteMemory(String id) async {
    final encodedId = Uri.encodeComponent(id);
    try {
      final json = await _request('DELETE', '/api/memories/$encodedId');
      if (json is Map) return json['deleted'] == true;
      return true;
    } on HttpException catch (err) {
      if (err.message.contains('(404)')) return false;
      rethrow;
    }
  }

  Future<AgentMemory?> setMemoryPinned(String id, bool pinned) async {
    final encodedId = Uri.encodeComponent(id);
    try {
      final json = await _request(
        'POST',
        '/api/memories/$encodedId/pin',
        body: {'pinned': pinned},
      );
      if (json is Map) {
        return AgentMemory.fromJson(Map<String, dynamic>.from(json));
      }
      return null;
    } on HttpException catch (err) {
      if (err.message.contains('(404)')) return null;
      rethrow;
    }
  }

  Future<String> runHostAction(String command) async {
    final json = await _request(
      'POST',
      '/api/actions',
      body: {'command': command},
    );
    if (json is Map) return json['text']?.toString() ?? '';
    return '';
  }

  Stream<SseEvent> subscribeEvents({String? lastEventId}) {
    final query = (lastEventId != null && lastEventId.isNotEmpty)
        ? <String, String>{'after': lastEventId}
        : null;
    return _sse.connect(
      target,
      '/api/events',
      initialLastEventId: lastEventId,
      afterEventId: lastEventId,
      query: query,
      onUnauthorized: (statusCode) => onSseUnauthorized?.call(statusCode),
    );
  }

  void close() {
    _sse.close();
    _http.close(force: true);
  }
}
