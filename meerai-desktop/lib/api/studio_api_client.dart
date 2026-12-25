import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'protocol_models.dart';
import 'server_target.dart';

class StudioTemplateInfo {
  const StudioTemplateInfo({
    required this.id,
    required this.name,
    required this.tagline,
    required this.description,
    required this.studioKind,
    required this.modules,
    this.targetRuntime,
    required this.category,
    required this.assetRoots,
  });

  final String id;
  final String name;
  final String tagline;
  final String description;
  final String studioKind;
  final List<String> modules;
  final String? targetRuntime;
  final String category;
  final List<String> assetRoots;

  factory StudioTemplateInfo.fromJson(Map<String, dynamic> json) {
    return StudioTemplateInfo(
      id: json['id']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      tagline: json['tagline']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      studioKind: json['studioKind']?.toString() ?? 'custom',
      modules: (json['modules'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      targetRuntime: json['targetRuntime']?.toString(),
      category: json['category']?.toString() ?? 'flagship',
      assetRoots: (json['assetRoots'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
    );
  }
}

class StudioProjectInfo {
  const StudioProjectInfo({
    required this.id,
    required this.rootPath,
    required this.name,
    required this.studioKind,
    required this.modules,
    this.targetRuntime,
    this.manifestSha256,
    this.lastIndexedAtMs,
    required this.createdAtMs,
    required this.updatedAtMs,
  });

  final String id;
  final String rootPath;
  final String name;
  final String studioKind;
  final List<String> modules;
  final String? targetRuntime;
  final String? manifestSha256;
  final int? lastIndexedAtMs;
  final int createdAtMs;
  final int updatedAtMs;

  factory StudioProjectInfo.fromJson(Map<String, dynamic> json) {
    return StudioProjectInfo(
      id: json['id']?.toString() ?? '',
      rootPath: json['rootPath']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      studioKind: json['studioKind']?.toString() ?? 'custom',
      modules: (json['modules'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      targetRuntime: json['targetRuntime']?.toString(),
      manifestSha256: json['manifestSha256']?.toString(),
      lastIndexedAtMs: (json['lastIndexedAtMs'] as num?)?.toInt(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioManifestDoc {
  const StudioManifestDoc({
    required this.projectId,
    required this.relPath,
    required this.content,
    required this.sha256,
    required this.studioKind,
    required this.modules,
    this.targetRuntime,
  });

  final String projectId;
  final String relPath;
  final String content;
  final String sha256;
  final String studioKind;
  final List<String> modules;
  final String? targetRuntime;

  factory StudioManifestDoc.fromJson(Map<String, dynamic> json) {
    return StudioManifestDoc(
      projectId: json['projectId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '.meerai/studio.jsonc',
      content: json['content']?.toString() ?? '',
      sha256: json['sha256']?.toString() ?? '',
      studioKind: json['studioKind']?.toString() ?? 'custom',
      modules: (json['modules'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      targetRuntime: json['targetRuntime']?.toString(),
    );
  }
}

class StudioApiClient {
  StudioApiClient({
    required this._target,
    HttpClient? httpClient,
    this.requestTimeout = const Duration(seconds: 30),
  }) : _http =
           httpClient ??
           (HttpClient()
             ..connectionTimeout = const Duration(seconds: 5)
             ..idleTimeout = const Duration(seconds: 5));

  ServerTarget _target;
  final HttpClient _http;
  final Duration requestTimeout;

  ServerTarget get target => _target;

  void updateTarget(ServerTarget next) {
    _target = next;
  }

  Future<dynamic> _request(
    String method,
    String path, {
    Object? body,
    Duration? timeout,
  }) async {
    assert(path.startsWith('/api/studio'));
    final uri = _target.resolve(path);
    final limit = timeout ?? requestTimeout;
    final req = await _http.openUrl(method, uri).timeout(limit);
    if (_target.isLocal) {
      req.persistentConnection = false;
    }
    final encodedBody = body != null ? utf8.encode(jsonEncode(body)) : null;
    final expectsJsonContentType =
        encodedBody != null ||
        method == 'POST' ||
        method == 'PUT' ||
        method == 'PATCH';
    _target.applyHeaders(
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
    final resp = await req.close().timeout(limit);
    final text = await utf8.decodeStream(resp).timeout(limit);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw HttpException(
        'Studio API $method ${uri.path} failed (${resp.statusCode}): $text',
        uri: uri,
      );
    }
    if (text.trim().isEmpty) return null;
    return jsonDecode(text);
  }

  Map<String, dynamic> _expectMap(Object? json, String context) {
    if (json is Map) {
      return Map<String, dynamic>.from(json);
    }
    throw FormatException('Studio API $context expected a JSON object');
  }

  Future<List<StudioTemplateInfo>> fetchTemplates() async {
    final json = _expectMap(
      await _request('GET', '/api/studio/templates'),
      'templates',
    );
    final list = json['templates'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((item) => StudioTemplateInfo.fromJson(Map<String, dynamic>.from(item)))
        .toList(growable: false);
  }

  Future<List<StudioProjectInfo>> listProjects() async {
    final json = _expectMap(
      await _request('GET', '/api/studio/projects'),
      'projects',
    );
    final list = json['projects'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((item) => StudioProjectInfo.fromJson(Map<String, dynamic>.from(item)))
        .toList(growable: false);
  }

  Future<StudioProjectInfo> createProject({
    required String name,
    required String rootPath,
    required String templateId,
    String? studioKind,
    List<String>? modules,
    String? targetRuntime,
    bool scaffold = true,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects',
        body: {
          'name': name,
          'rootPath': rootPath,
          'templateId': templateId,
          if (studioKind != null) 'studioKind': studioKind,
          if (modules != null) 'modules': modules,
          if (targetRuntime != null) 'targetRuntime': targetRuntime,
          'scaffold': scaffold,
        },
      ),
      'createProject',
    );
    return StudioProjectInfo.fromJson(json);
  }

  Future<void> deleteProject(String id) async {
    await _request('DELETE', '/api/studio/projects/${Uri.encodeComponent(id)}');
  }

  Future<StudioManifestDoc> getManifest(String id) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(id)}/manifest',
      ),
      'getManifest',
    );
    return StudioManifestDoc.fromJson(json);
  }

  Future<StudioManifestDoc> updateManifest(
    String id, {
    required String content,
    String? baseSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(id)}/manifest',
        body: {
          'content': content,
          if (baseSha256 != null) 'baseSha256': baseSha256,
        },
      ),
      'updateManifest',
    );
    return StudioManifestDoc.fromJson(json);
  }

  Future<StudioProjectInfo> updateModules(
    String id, {
    required List<String> modules,
    String? baseSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(id)}/modules',
        body: {
          'modules': modules,
          if (baseSha256 != null) 'baseSha256': baseSha256,
        },
      ),
      'updateModules',
    );
    return StudioProjectInfo.fromJson(json);
  }

  Future<ProvidersCatalog> fetchProvidersCatalog() async {
    final json = _expectMap(
      await _request('GET', '/api/studio/providers'),
      'providers',
    );
    return ProvidersCatalog.fromJson(json);
  }

  Future<void> setProviderApiKey(String providerId, String apiKey) async {
    await _request(
      'PUT',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/key',
      body: {'apiKey': apiKey},
    );
  }

  Future<void> setProviderBaseUrl(String providerId, String? baseUrl) async {
    await _request(
      'PUT',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/base-url',
      body: {'baseUrl': baseUrl},
    );
  }

  Future<void> deleteProviderCredential(String providerId) async {
    await _request(
      'DELETE',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/key',
    );
  }

  Future<void> saveCustomProvider(Map<String, dynamic> body) async {
    await _request('POST', '/api/studio/providers/custom', body: body);
  }

  Future<void> deleteCustomProvider(String providerId) async {
    await _request(
      'DELETE',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}',
    );
  }

  Future<ChatGptLoginAttempt> startChatGptLogin(String providerId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/providers/${Uri.encodeComponent(providerId)}/oauth/chatgpt/start',
        body: const <String, dynamic>{},
      ),
      'startChatGptLogin',
    );
    return ChatGptLoginAttempt.fromJson(json);
  }

  Future<void> pasteChatGptLogin(
    String providerId,
    String attemptId,
    String input,
  ) async {
    await _request(
      'POST',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/oauth/chatgpt/${Uri.encodeComponent(attemptId)}/paste',
      body: {'input': input},
    );
  }

  Future<void> cancelChatGptLogin(String providerId, String attemptId) async {
    await _request(
      'POST',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/oauth/chatgpt/${Uri.encodeComponent(attemptId)}/cancel',
      body: const <String, dynamic>{},
    );
  }

  Future<CopyProvidersResult> copyProvidersFromAgent() async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/providers/copy-from-agent',
        body: const <String, dynamic>{},
      ),
      'copyProvidersFromAgent',
    );
    return CopyProvidersResult.fromJson(json);
  }

  Future<ProviderProbeResult> probeProviderModels(String providerId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/providers/${Uri.encodeComponent(providerId)}/probe',
        body: const <String, dynamic>{},
      ),
      'probeProviderModels',
    );
    return ProviderProbeResult.fromJson(json);
  }

  void dispose() {
    _http.close(force: true);
  }

  Future<StudioConstitutionDoc> getConstitution(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/constitution',
      ),
      'getConstitution',
    );
    return StudioConstitutionDoc.fromJson(json);
  }

  Future<StudioConstitutionDoc> updateConstitution(
    String projectId, {
    required String content,
    String? baseSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/constitution',
        body: {
          'content': content,
          if (baseSha256 != null) 'baseSha256': baseSha256,
        },
      ),
      'updateConstitution',
    );
    return StudioConstitutionDoc.fromJson(json);
  }

  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/workers',
      ),
      'listWorkers',
    );
    final list = json['workers'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((item) => StudioWorkerInfo.fromJson(Map<String, dynamic>.from(item)))
        .toList(growable: false);
  }

  Future<StudioWorkerInfo> updateWorker(
    String projectId,
    String roleId, {
    String? provider,
    String? model,
    String? effort,
    required List<String> mcpServers,
    required String toolProfile,
    required String approvalMode,
    double? maxCostUsd,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/workers/${Uri.encodeComponent(roleId)}',
        body: {
          if (provider != null) 'provider': provider,
          if (model != null) 'model': model,
          if (effort != null) 'effort': effort,
          'mcpServers': mcpServers,
          'toolProfile': toolProfile,
          'approvalMode': approvalMode,
          if (maxCostUsd != null) 'maxCostUsd': maxCostUsd,
        },
      ),
      'updateWorker',
    );
    return StudioWorkerInfo.fromJson(json);
  }

  Future<StudioJobInfo> dispatchWorker(
    String projectId,
    String roleId, {
    required String jobKind,
    required String promptText,
    String? mcpServer,
    String? mcpTool,
    String? seed,
    String? sourceRelPath,
    String? outputRelPath,
    double? estimatedCostUsd,
    bool approvedByOperator = false,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/workers/${Uri.encodeComponent(roleId)}/dispatch',
        body: {
          'jobKind': jobKind,
          'promptText': promptText,
          if (mcpServer != null) 'mcpServer': mcpServer,
          if (mcpTool != null) 'mcpTool': mcpTool,
          if (seed != null) 'seed': seed,
          if (sourceRelPath != null) 'sourceRelPath': sourceRelPath,
          if (outputRelPath != null) 'outputRelPath': outputRelPath,
          if (estimatedCostUsd != null) 'estimatedCostUsd': estimatedCostUsd,
          'approvedByOperator': approvedByOperator,
        },
      ),
      'dispatchWorker',
    );
    return StudioJobInfo.fromJson(json);
  }

  Future<List<StudioJobInfo>> listJobs(String projectId, {int limit = 100}) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/jobs?limit=$limit',
      ),
      'listJobs',
    );
    final list = json['jobs'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((item) => StudioJobInfo.fromJson(Map<String, dynamic>.from(item)))
        .toList(growable: false);
  }

  Future<StudioJobInfo> cancelJob(String projectId, String jobId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/jobs/${Uri.encodeComponent(jobId)}/cancel',
        body: const <String, dynamic>{},
      ),
      'cancelJob',
    );
    return StudioJobInfo.fromJson(json);
  }

  Future<List<StudioMcpPresetInfo>> fetchMcpCatalog({String? projectId}) async {
    final suffix = projectId == null || projectId.isEmpty
        ? ''
        : '?projectId=${Uri.encodeComponent(projectId)}';
    final json = _expectMap(
      await _request('GET', '/api/studio/mcp/catalog$suffix'),
      'fetchMcpCatalog',
    );
    final list = json['presets'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) => StudioMcpPresetInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<void> updateMcpConfig(
    String server, {
    required String projectId,
    required bool enabled,
    required String transport,
    String? command,
    List<String> args = const [],
    String? url,
    Map<String, String> env = const {},
  }) async {
    await _request(
      'PUT',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/config',
      body: {
        'projectId': projectId,
        'enabled': enabled,
        'transport': transport,
        if (command != null) 'command': command,
        'args': args,
        if (url != null) 'url': url,
        'env': env,
      },
    );
  }

  Future<void> storeMcpCredentials(
    String server, {
    required String projectId,
    String? bearerToken,
    Map<String, String> env = const {},
  }) async {
    await _request(
      'POST',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/credentials',
      body: {
        'projectId': projectId,
        if (bearerToken != null) 'bearerToken': bearerToken,
        'env': env,
      },
    );
  }

  Future<void> clearMcpCredentials(String server, {required String projectId}) async {
    await _request(
      'DELETE',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/credentials?projectId=${Uri.encodeComponent(projectId)}',
    );
  }

  Future<void> testMcpServer(String server, {required String projectId}) async {
    await _request(
      'POST',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/test',
      body: {'projectId': projectId},
    );
  }

  Future<void> trustProjectMcp(String projectId) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/mcp/trust',
      body: const <String, dynamic>{},
    );
  }

  Future<void> revokeProjectMcp(String projectId) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/mcp/revoke',
      body: const <String, dynamic>{},
    );
  }

  Future<StudioIndexSummaryInfo> reindexProject(String projectId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reindex',
        body: const <String, dynamic>{},
      ),
      'reindexProject',
    );
    return StudioIndexSummaryInfo.fromJson(json);
  }

  Future<List<StudioAssetInfo>> listAssets(
    String projectId, {
    String? kind,
  }) async {
    final suffix = kind == null || kind.isEmpty
        ? ''
        : '?kind=${Uri.encodeComponent(kind)}';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/assets$suffix',
      ),
      'listAssets',
    );
    final list = json['assets'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((item) => StudioAssetInfo.fromJson(Map<String, dynamic>.from(item)))
        .toList(growable: false);
  }

  Future<StudioGraphData> getGraph(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/graph',
      ),
      'getGraph',
    );
    return StudioGraphData.fromJson(json);
  }

  Future<StudioDocumentData> getDocument(
    String projectId,
    String assetId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/assets/${Uri.encodeComponent(assetId)}/document',
      ),
      'getDocument',
    );
    return StudioDocumentData.fromJson(json);
  }

  Future<StudioDocumentData> updateDocument(
    String projectId,
    String assetId, {
    required String content,
    String? baseSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/assets/${Uri.encodeComponent(assetId)}/document',
        body: {
          'content': content,
          if (baseSha256 != null) 'baseSha256': baseSha256,
        },
      ),
      'updateDocument',
    );
    return StudioDocumentData.fromJson(json);
  }

  Future<PackAtlasResult> packAtlas(
    String projectId, {
    required String atlasName,
    required List<Map<String, dynamic>> sprites,
    int maxSize = 2048,
    bool powerOfTwo = true,
    int padding = 2,
    int extrude = 1,
    int maxAtlasPages = 4,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/atlas/pack',
        body: {
          'atlasName': atlasName,
          'sprites': sprites,
          'maxSize': maxSize,
          'powerOfTwo': powerOfTwo,
          'padding': padding,
          'extrude': extrude,
          'maxAtlasPages': maxAtlasPages,
        },
      ),
      'packAtlas',
    );
    return PackAtlasResult.fromJson(json);
  }

  Future<List<SpriteSliceRectInfo>> sliceSpritesheet(
    String projectId, {
    required int sheetWidth,
    required int sheetHeight,
    required int cellWidth,
    required int cellHeight,
    int margin = 0,
    int spacing = 0,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/sprites/slice',
        body: {
          'sheetWidth': sheetWidth,
          'sheetHeight': sheetHeight,
          'cellWidth': cellWidth,
          'cellHeight': cellHeight,
          'margin': margin,
          'spacing': spacing,
        },
      ),
      'sliceSpritesheet',
    );
    final list = json['rects'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) => SpriteSliceRectInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<ArenaRunResult> runPromptArena(
    String projectId, {
    String? assetId,
    String? rawPromptYaml,
    Map<String, String> variables = const {},
    required List<Map<String, dynamic>> models,
    double? maxEvalCostUsd,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/ai-dev/arena/run',
        body: {
          if (assetId != null) 'assetId': assetId,
          if (rawPromptYaml != null) 'rawPromptYaml': rawPromptYaml,
          'variables': variables,
          'models': models,
          if (maxEvalCostUsd != null) 'maxEvalCostUsd': maxEvalCostUsd,
        },
      ),
      'runPromptArena',
    );
    return ArenaRunResult.fromJson(json);
  }

  Future<StudioEvalRunInfo> runEvalSuite(
    String projectId, {
    String? suiteAssetId,
    String? rawSuite,
    String? gitRef,
    required List<Map<String, dynamic>> models,
    double? maxEvalCostUsd,
    Map<String, String> mockOutputs = const {},
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/ai-dev/evals/run',
        body: {
          if (suiteAssetId != null) 'suiteAssetId': suiteAssetId,
          if (rawSuite != null) 'rawSuite': rawSuite,
          if (gitRef != null) 'gitRef': gitRef,
          'models': models,
          if (maxEvalCostUsd != null) 'maxEvalCostUsd': maxEvalCostUsd,
          'mockOutputs': mockOutputs,
        },
      ),
      'runEvalSuite',
    );
    return StudioEvalRunInfo.fromJson(json);
  }

  Future<List<StudioEvalRunInfo>> listEvalRuns(
    String projectId, {
    int limit = 50,
  }) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/ai-dev/evals?limit=$limit',
      ),
      'listEvalRuns',
    );
    final list = json['runs'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) => StudioEvalRunInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<OtelTraceInfo> inspectOtelTrace(
    String projectId,
    String assetId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/ai-dev/traces/${Uri.encodeComponent(assetId)}',
      ),
      'inspectOtelTrace',
    );
    return OtelTraceInfo.fromJson(json);
  }

  Future<A2aValidationInfo> validateA2aCard(
    String projectId, {
    String? assetId,
    String? rawCard,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/ai-dev/a2a/validate',
        body: {
          if (assetId != null) 'assetId': assetId,
          if (rawCard != null) 'rawCard': rawCard,
        },
      ),
      'validateA2aCard',
    );
    return A2aValidationInfo.fromJson(json);
  }

  Future<McpLabProbeInfo> probeMcpLab(
    String projectId, {
    String? assetId,
    String? server,
    int? tokenBudget,
    List<Map<String, dynamic>> tools = const [],
    String? appPayload,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/ai-dev/mcp-lab/probe',
        body: {
          if (assetId != null) 'assetId': assetId,
          if (server != null) 'server': server,
          if (tokenBudget != null) 'tokenBudget': tokenBudget,
          'tools': tools,
          if (appPayload != null) 'appPayload': appPayload,
        },
      ),
      'probeMcpLab',
    );
    return McpLabProbeInfo.fromJson(json);
  }

  Future<AiSdkCodegenInfo> previewAiSdkCodegen(
    String projectId, {
    required String target,
    String? assetId,
    String? rawPromptYaml,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/ai-dev/codegen/preview',
        body: {
          'target': target,
          if (assetId != null) 'assetId': assetId,
          if (rawPromptYaml != null) 'rawPromptYaml': rawPromptYaml,
        },
      ),
      'previewAiSdkCodegen',
    );
    return AiSdkCodegenInfo.fromJson(json);
  }

  Future<String> exportDesignTokens(
    String projectId, {
    required String target,
    String? assetId,
    String? rawTokens,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/design/tokens/export',
        body: {
          'target': target,
          if (assetId != null) 'assetId': assetId,
          if (rawTokens != null) 'rawTokens': rawTokens,
        },
      ),
      'exportDesignTokens',
    );
    return json['code']?.toString() ?? '';
  }

  Future<DesignAuditInfo> auditDesign(
    String projectId, {
    String wcagTarget = 'aa',
    String? designAssetId,
    String? rawDesign,
    String? tokensAssetId,
    String? rawTokens,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/design/audit',
        body: {
          'wcagTarget': wcagTarget,
          if (designAssetId != null) 'designAssetId': designAssetId,
          if (rawDesign != null) 'rawDesign': rawDesign,
          if (tokensAssetId != null) 'tokensAssetId': tokensAssetId,
          if (rawTokens != null) 'rawTokens': rawTokens,
        },
      ),
      'auditDesign',
    );
    return DesignAuditInfo.fromJson(json);
  }

  Future<String> exportDesignCode(
    String projectId, {
    required String target,
    String? designAssetId,
    String? rawDesign,
    String? tokensAssetId,
    String? rawTokens,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/design/export',
        body: {
          'target': target,
          if (designAssetId != null) 'designAssetId': designAssetId,
          if (rawDesign != null) 'rawDesign': rawDesign,
          if (tokensAssetId != null) 'tokensAssetId': tokensAssetId,
          if (rawTokens != null) 'rawTokens': rawTokens,
        },
      ),
      'exportDesignCode',
    );
    return json['code']?.toString() ?? '';
  }

  Future<ScreenLayoutInfo> layoutScreen(
    String projectId, {
    String? assetId,
    String? rawScreen,
    required double viewportWidth,
    required double viewportHeight,
    Map<String, String> mockVars = const {},
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/screen/layout',
        body: {
          if (assetId != null) 'assetId': assetId,
          if (rawScreen != null) 'rawScreen': rawScreen,
          'viewportWidth': viewportWidth,
          'viewportHeight': viewportHeight,
          'mockVars': mockVars,
        },
      ),
      'layoutScreen',
    );
    return ScreenLayoutInfo.fromJson(json);
  }

  Future<AudioWaveformInfo> getAudioWaveform(
    String projectId,
    String assetId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/audio/${Uri.encodeComponent(assetId)}/waveform',
      ),
      'getAudioWaveform',
    );
    return AudioWaveformInfo.fromJson(json);
  }

  Future<AudioBounceInfo> bounceAudioDaw(
    String projectId, {
    String? assetId,
    String? rawDaw,
    String? outputRelPath,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/audio/bounce',
        body: {
          if (assetId != null) 'assetId': assetId,
          if (rawDaw != null) 'rawDaw': rawDaw,
          if (outputRelPath != null) 'outputRelPath': outputRelPath,
        },
      ),
      'bounceAudioDaw',
    );
    return AudioBounceInfo.fromJson(json);
  }

  Future<String> applyTranscriptCut(
    String projectId, {
    String? assetId,
    String? rawDaw,
    required String trackId,
    required String clipId,
    required int cutStartMs,
    required int cutEndMs,
    int crossfadeMs = 15,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/audio/transcript-cut',
        body: {
          if (assetId != null) 'assetId': assetId,
          if (rawDaw != null) 'rawDaw': rawDaw,
          'trackId': trackId,
          'clipId': clipId,
          'cutStartMs': cutStartMs,
          'cutEndMs': cutEndMs,
          'crossfadeMs': crossfadeMs,
        },
      ),
      'applyTranscriptCut',
    );
    return json['updatedDawJson']?.toString() ?? '';
  }

  Future<String> exportTimelineOtio(
    String projectId, {
    String? assetId,
    String? rawTimeline,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/timeline/otio',
        body: {
          if (assetId != null) 'assetId': assetId,
          if (rawTimeline != null) 'rawTimeline': rawTimeline,
        },
      ),
      'exportTimelineOtio',
    );
    return json['otioJson']?.toString() ?? '';
  }

  Future<TimelineRenderPlanInfo> planTimelineRender(
    String projectId, {
    required String rawTimeline,
    String outputFormat = 'mp4',
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/timeline/render',
        body: {'rawTimeline': rawTimeline, 'outputFormat': outputFormat},
      ),
      'planTimelineRender',
    );
    return TimelineRenderPlanInfo.fromJson(json);
  }

  Future<String> convertSubtitles(
    String projectId, {
    required String rawSrt,
    required String format,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/subtitles/convert',
        body: {'rawSrt': rawSrt, 'format': format},
      ),
      'convertSubtitles',
    );
    return json['content']?.toString() ?? '';
  }

  Future<MotionReframeInfo> reframeMotion(
    String projectId, {
    String? assetId,
    String? rawMotion,
    required String aspect,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/motion/reframe',
        body: {
          if (assetId != null) 'assetId': assetId,
          if (rawMotion != null) 'rawMotion': rawMotion,
          'aspect': aspect,
        },
      ),
      'reframeMotion',
    );
    return MotionReframeInfo.fromJson(json);
  }

  Future<String> stepDotLottie(
    String projectId, {
    required String rawSm,
    required String currentState,
    required String event,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/motion/dotlottie-step',
        body: {'rawSm': rawSm, 'currentState': currentState, 'event': event},
      ),
      'stepDotLottie',
    );
    return json['nextState']?.toString() ?? currentState;
  }

  Future<int> captureTurntable(
    String projectId, {
    required String sceneId,
    String colorway = 'cobalt',
    int width = 64,
    int height = 64,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/snapshots/turntable',
        body: {
          'sceneId': sceneId,
          'colorway': colorway,
          'width': width,
          'height': height,
        },
      ),
      'captureTurntable',
    );
    final list = json['snapshots'] as List<dynamic>? ?? const [];
    return list.length;
  }

  Future<String> simulatePhysics(
    String projectId, {
    required String rawPhysics,
    int ticks = 120,
    double dt = 1.0 / 60.0,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/physics/simulate-step',
        body: {'rawPhysics': rawPhysics, 'ticks': ticks, 'dt': dt},
      ),
      'simulatePhysics',
    );
    return jsonEncode(json);
  }

  Future<String> evaluateSpine(
    String projectId, {
    required String rawSpine,
    String? animation,
    double timeS = 0.0,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/spine/evaluate',
        body: {
          'rawSpine': rawSpine,
          if (animation != null) 'animation': animation,
          'timeS': timeS,
        },
      ),
      'evaluateSpine',
    );
    return '${json['licenseNotice']} (bones: ${json['boneCount']}, path: ${json['pathConstraintsEvaluated']}, physics: ${json['physicsConstraintsEvaluated']})';
  }

  Future<int> applyGameCodegen(
    String projectId, {
    String? targetRuntime,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/codegen/apply',
        body: {
          if (targetRuntime != null) 'targetRuntime': targetRuntime,
        },
      ),
      'applyGameCodegen',
    );
    final list = json['files'] as List<dynamic>? ?? const [];
    return list.length;
  }

  Future<String> startPlaytest(
    String projectId, {
    required String commandDisplay,
    required bool operatorConfirmed,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/playtest/start',
        body: {
          'commandDisplay': commandDisplay,
          'operatorConfirmed': operatorConfirmed,
        },
      ),
      'startPlaytest',
    );
    return json['id']?.toString() ?? '';
  }

  Future<List<StudioProjectLinkInfo>> listProjectLinks(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/links',
      ),
      'listProjectLinks',
    );
    final raw = json['links'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map<String, dynamic>>()
        .map(StudioProjectLinkInfo.fromJson)
        .toList(growable: false);
  }

  Future<StudioProjectLinkInfo> createProjectLink(
    String projectId, {
    required String linkedProjectId,
    required String alias,
    required List<String> allowedRoots,
    String? pinnedSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/links',
        body: {
          'linkedProjectId': linkedProjectId,
          'alias': alias,
          'allowedRoots': allowedRoots,
          if (pinnedSha256 != null && pinnedSha256.isNotEmpty)
            'pinnedSha256': pinnedSha256,
        },
      ),
      'createProjectLink',
    );
    return StudioProjectLinkInfo.fromJson(json);
  }

  Future<bool> deleteProjectLink(String projectId, String alias) async {
    final json = _expectMap(
      await _request(
        'DELETE',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/links/${Uri.encodeComponent(alias)}',
      ),
      'deleteProjectLink',
    );
    return json['deleted'] == true;
  }

  Future<List<StudioReviewInfo>> listReviews(
    String projectId, {
    String? status,
  }) async {
    final suffix = (status != null && status.isNotEmpty)
        ? '?status=${Uri.encodeQueryComponent(status)}'
        : '';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews$suffix',
      ),
      'listReviews',
    );
    final raw = json['reviews'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map<String, dynamic>>()
        .map(StudioReviewInfo.fromJson)
        .toList(growable: false);
  }

  Future<StudioReviewInfo> createReview(
    String projectId, {
    required String assetId,
    String? snapshotId,
    required String title,
    required String severity,
    required String anchorKind,
    String anchorJson = '{}',
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews',
        body: {
          'assetId': assetId,
          if (snapshotId != null) 'snapshotId': snapshotId,
          'title': title,
          'severity': severity,
          'anchorKind': anchorKind,
          'anchorJson': anchorJson,
        },
      ),
      'createReview',
    );
    return StudioReviewInfo.fromJson(json);
  }

  Future<StudioReviewInfo> updateReviewStatus(
    String projectId,
    String reviewId, {
    required String status,
  }) async {
    final json = _expectMap(
      await _request(
        'PATCH',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews/${Uri.encodeComponent(reviewId)}',
        body: {'status': status},
      ),
      'updateReviewStatus',
    );
    return StudioReviewInfo.fromJson(json);
  }

  Future<List<StudioReviewCommentInfo>> listReviewComments(
    String projectId,
    String reviewId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews/${Uri.encodeComponent(reviewId)}/comments',
      ),
      'listReviewComments',
    );
    final raw = json['comments'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map<String, dynamic>>()
        .map(StudioReviewCommentInfo.fromJson)
        .toList(growable: false);
  }

  Future<StudioReviewCommentInfo> addReviewComment(
    String projectId,
    String reviewId, {
    required String authorKind,
    required String body,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews/${Uri.encodeComponent(reviewId)}/comments',
        body: {'authorKind': authorKind, 'body': body},
      ),
      'addReviewComment',
    );
    return StudioReviewCommentInfo.fromJson(json);
  }

  Future<SnapshotDiffInfo> diffSnapshots(
    String projectId, {
    required int width,
    required int height,
    required String baselineRgbaHex,
    required String candidateRgbaHex,
    int threshold = 8,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/snapshots/diff',
        body: {
          'width': width,
          'height': height,
          'baselineRgbaHex': baselineRgbaHex,
          'candidateRgbaHex': candidateRgbaHex,
          'threshold': threshold,
        },
      ),
      'diffSnapshots',
    );
    return SnapshotDiffInfo.fromJson(json);
  }
}

class StudioProjectLinkInfo {
  const StudioProjectLinkInfo({
    required this.projectId,
    required this.linkedProjectId,
    required this.alias,
    required this.allowedRoots,
    this.pinnedSha256,
    required this.readOnly,
    required this.createdAtMs,
  });

  final String projectId;
  final String linkedProjectId;
  final String alias;
  final List<String> allowedRoots;
  final String? pinnedSha256;
  final bool readOnly;
  final int createdAtMs;

  factory StudioProjectLinkInfo.fromJson(Map<String, dynamic> json) {
    return StudioProjectLinkInfo(
      projectId: json['projectId']?.toString() ?? '',
      linkedProjectId: json['linkedProjectId']?.toString() ?? '',
      alias: json['alias']?.toString() ?? '',
      allowedRoots: (json['allowedRoots'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      pinnedSha256: json['pinnedSha256']?.toString(),
      readOnly: json['readOnly'] != false,
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioReviewInfo {
  const StudioReviewInfo({
    required this.id,
    required this.projectId,
    required this.assetId,
    this.snapshotId,
    required this.title,
    required this.status,
    required this.severity,
    required this.anchorKind,
    required this.anchorJson,
    this.sessionId,
    required this.createdAtMs,
    required this.updatedAtMs,
  });

  final String id;
  final String projectId;
  final String assetId;
  final String? snapshotId;
  final String title;
  final String status;
  final String severity;
  final String anchorKind;
  final String anchorJson;
  final String? sessionId;
  final int createdAtMs;
  final int updatedAtMs;

  factory StudioReviewInfo.fromJson(Map<String, dynamic> json) {
    return StudioReviewInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      assetId: json['assetId']?.toString() ?? '',
      snapshotId: json['snapshotId']?.toString(),
      title: json['title']?.toString() ?? '',
      status: json['status']?.toString() ?? 'open',
      severity: json['severity']?.toString() ?? 'note',
      anchorKind: json['anchorKind']?.toString() ?? 'image_2d',
      anchorJson: json['anchorJson']?.toString() ?? '{}',
      sessionId: json['sessionId']?.toString(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioReviewCommentInfo {
  const StudioReviewCommentInfo({
    required this.id,
    required this.reviewId,
    required this.authorKind,
    required this.body,
    required this.createdAtMs,
  });

  final String id;
  final String reviewId;
  final String authorKind;
  final String body;
  final int createdAtMs;

  factory StudioReviewCommentInfo.fromJson(Map<String, dynamic> json) {
    return StudioReviewCommentInfo(
      id: json['id']?.toString() ?? '',
      reviewId: json['reviewId']?.toString() ?? '',
      authorKind: json['authorKind']?.toString() ?? 'operator',
      body: json['body']?.toString() ?? '',
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class SnapshotDiffInfo {
  const SnapshotDiffInfo({
    required this.width,
    required this.height,
    required this.totalPixels,
    required this.changedPixels,
    required this.changedPixelPct,
    this.minX,
    this.minY,
    this.maxX,
    this.maxY,
  });

  final int width;
  final int height;
  final int totalPixels;
  final int changedPixels;
  final double changedPixelPct;
  final int? minX;
  final int? minY;
  final int? maxX;
  final int? maxY;

  factory SnapshotDiffInfo.fromJson(Map<String, dynamic> json) {
    final bbox = json['boundingBox'] as Map<String, dynamic>?;
    return SnapshotDiffInfo(
      width: (json['width'] as num?)?.toInt() ?? 0,
      height: (json['height'] as num?)?.toInt() ?? 0,
      totalPixels: (json['totalPixels'] as num?)?.toInt() ?? 0,
      changedPixels: (json['changedPixels'] as num?)?.toInt() ?? 0,
      changedPixelPct: (json['changedPixelPct'] as num?)?.toDouble() ?? 0.0,
      minX: (bbox?['minX'] as num?)?.toInt(),
      minY: (bbox?['minY'] as num?)?.toInt(),
      maxX: (bbox?['maxX'] as num?)?.toInt(),
      maxY: (bbox?['maxY'] as num?)?.toInt(),
    );
  }
}

class TimelineRenderPlanInfo {
  const TimelineRenderPlanInfo({
    required this.ffmpegAvailable,
    required this.outputFormat,
    required this.notice,
    required this.commandArgs,
  });

  final bool ffmpegAvailable;
  final String outputFormat;
  final String notice;
  final List<String> commandArgs;

  factory TimelineRenderPlanInfo.fromJson(Map<String, dynamic> json) {
    return TimelineRenderPlanInfo(
      ffmpegAvailable: json['ffmpegAvailable'] as bool? ?? false,
      outputFormat: json['outputFormat']?.toString() ?? 'mp4',
      notice: json['notice']?.toString() ?? '',
      commandArgs: (json['commandArgs'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
    );
  }
}

class MotionReframeInfo {
  const MotionReframeInfo({
    required this.compId,
    required this.targetWidth,
    required this.targetHeight,
    required this.clippedIds,
  });

  final String compId;
  final double targetWidth;
  final double targetHeight;
  final List<String> clippedIds;

  factory MotionReframeInfo.fromJson(Map<String, dynamic> json) {
    return MotionReframeInfo(
      compId: json['compId']?.toString() ?? '',
      targetWidth: (json['targetWidth'] as num?)?.toDouble() ?? 1920.0,
      targetHeight: (json['targetHeight'] as num?)?.toDouble() ?? 1080.0,
      clippedIds: (json['clippedIds'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
    );
  }
}

class AudioWaveformInfo {
  const AudioWaveformInfo({
    required this.sampleRate,
    required this.channels,
    required this.durationMs,
    required this.integratedLufs,
    required this.truePeakDbtp,
    required this.waveformPeaks,
    required this.spectrogramBins,
  });

  final int sampleRate;
  final int channels;
  final int durationMs;
  final double integratedLufs;
  final double truePeakDbtp;
  final List<double> waveformPeaks;
  final List<double> spectrogramBins;

  factory AudioWaveformInfo.fromJson(Map<String, dynamic> json) {
    return AudioWaveformInfo(
      sampleRate: (json['sampleRate'] as num?)?.toInt() ?? 48000,
      channels: (json['channels'] as num?)?.toInt() ?? 2,
      durationMs: (json['durationMs'] as num?)?.toInt() ?? 0,
      integratedLufs: (json['integratedLufs'] as num?)?.toDouble() ?? -70.0,
      truePeakDbtp: (json['truePeakDbtp'] as num?)?.toDouble() ?? -96.0,
      waveformPeaks: (json['waveformPeaks'] as List<dynamic>? ?? const [])
          .map((e) => (e as num).toDouble())
          .toList(growable: false),
      spectrogramBins: (json['spectrogramBins'] as List<dynamic>? ?? const [])
          .map((e) => (e as num).toDouble())
          .toList(growable: false),
    );
  }
}

class AudioBounceInfo {
  const AudioBounceInfo({
    required this.wavSizeBytes,
    required this.sha256,
    this.writtenRelPath,
    required this.sampleRate,
    required this.channels,
    required this.durationMs,
    required this.integratedLufs,
    required this.truePeakDbtp,
    required this.waveformPeaks,
  });

  final int wavSizeBytes;
  final String sha256;
  final String? writtenRelPath;
  final int sampleRate;
  final int channels;
  final int durationMs;
  final double integratedLufs;
  final double truePeakDbtp;
  final List<double> waveformPeaks;

  factory AudioBounceInfo.fromJson(Map<String, dynamic> json) {
    return AudioBounceInfo(
      wavSizeBytes: (json['wavSizeBytes'] as num?)?.toInt() ?? 0,
      sha256: json['sha256']?.toString() ?? '',
      writtenRelPath: json['writtenRelPath']?.toString(),
      sampleRate: (json['sampleRate'] as num?)?.toInt() ?? 48000,
      channels: (json['channels'] as num?)?.toInt() ?? 2,
      durationMs: (json['durationMs'] as num?)?.toInt() ?? 0,
      integratedLufs: (json['integratedLufs'] as num?)?.toDouble() ?? -70.0,
      truePeakDbtp: (json['truePeakDbtp'] as num?)?.toDouble() ?? -96.0,
      waveformPeaks: (json['waveformPeaks'] as List<dynamic>? ?? const [])
          .map((e) => (e as num).toDouble())
          .toList(growable: false),
    );
  }
}

class DesignAuditIssueInfo {
  const DesignAuditIssueInfo({
    required this.artboardId,
    required this.nodeId,
    required this.rule,
    required this.severity,
    required this.message,
  });

  final String artboardId;
  final String nodeId;
  final String rule;
  final String severity;
  final String message;

  factory DesignAuditIssueInfo.fromJson(Map<String, dynamic> json) {
    return DesignAuditIssueInfo(
      artboardId: json['artboardId']?.toString() ?? '',
      nodeId: json['nodeId']?.toString() ?? '',
      rule: json['rule']?.toString() ?? '',
      severity: json['severity']?.toString() ?? 'warning',
      message: json['message']?.toString() ?? '',
    );
  }
}

class DesignAuditInfo {
  const DesignAuditInfo({
    required this.designId,
    required this.wcagTarget,
    required this.passed,
    required this.issues,
  });

  final String designId;
  final String wcagTarget;
  final bool passed;
  final List<DesignAuditIssueInfo> issues;

  factory DesignAuditInfo.fromJson(Map<String, dynamic> json) {
    return DesignAuditInfo(
      designId: json['designId']?.toString() ?? '',
      wcagTarget: json['wcagTarget']?.toString() ?? 'aa',
      passed: json['passed'] as bool? ?? false,
      issues: (json['issues'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => DesignAuditIssueInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class ComputedRectInfo {
  const ComputedRectInfo({
    required this.id,
    required this.kind,
    required this.label,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.overflows,
  });

  final String id;
  final String kind;
  final String label;
  final double x;
  final double y;
  final double width;
  final double height;
  final bool overflows;

  factory ComputedRectInfo.fromJson(Map<String, dynamic> json) {
    return ComputedRectInfo(
      id: json['id']?.toString() ?? '',
      kind: json['kind']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      x: (json['x'] as num?)?.toDouble() ?? 0.0,
      y: (json['y'] as num?)?.toDouble() ?? 0.0,
      width: (json['width'] as num?)?.toDouble() ?? 0.0,
      height: (json['height'] as num?)?.toDouble() ?? 0.0,
      overflows: json['overflows'] as bool? ?? false,
    );
  }
}

class ScreenLayoutInfo {
  const ScreenLayoutInfo({
    required this.screenId,
    required this.viewportWidth,
    required this.viewportHeight,
    required this.safeX,
    required this.safeY,
    required this.safeWidth,
    required this.safeHeight,
    required this.widgets,
    required this.warnings,
    required this.threejsCanvasUiCode,
  });

  final String screenId;
  final double viewportWidth;
  final double viewportHeight;
  final double safeX;
  final double safeY;
  final double safeWidth;
  final double safeHeight;
  final List<ComputedRectInfo> widgets;
  final List<String> warnings;
  final String threejsCanvasUiCode;

  factory ScreenLayoutInfo.fromJson(Map<String, dynamic> json) {
    return ScreenLayoutInfo(
      screenId: json['screenId']?.toString() ?? '',
      viewportWidth: (json['viewportWidth'] as num?)?.toDouble() ?? 1280.0,
      viewportHeight: (json['viewportHeight'] as num?)?.toDouble() ?? 800.0,
      safeX: (json['safeX'] as num?)?.toDouble() ?? 0.0,
      safeY: (json['safeY'] as num?)?.toDouble() ?? 0.0,
      safeWidth: (json['safeWidth'] as num?)?.toDouble() ?? 1280.0,
      safeHeight: (json['safeHeight'] as num?)?.toDouble() ?? 800.0,
      widgets: (json['widgets'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => ComputedRectInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      warnings: (json['warnings'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      threejsCanvasUiCode: json['threejsCanvasUiCode']?.toString() ?? '',
    );
  }
}

class ArenaModelOutputInfo {
  const ArenaModelOutputInfo({
    required this.provider,
    required this.model,
    required this.outputText,
    this.schemaValid,
    required this.ttftMs,
    required this.latencyMs,
    required this.inputTokens,
    required this.outputTokens,
    required this.cacheReadTokens,
    required this.costUsd,
  });

  final String provider;
  final String model;
  final String outputText;
  final bool? schemaValid;
  final int ttftMs;
  final int latencyMs;
  final int inputTokens;
  final int outputTokens;
  final int cacheReadTokens;
  final double costUsd;

  factory ArenaModelOutputInfo.fromJson(Map<String, dynamic> json) {
    return ArenaModelOutputInfo(
      provider: json['provider']?.toString() ?? '',
      model: json['model']?.toString() ?? '',
      outputText: json['outputText']?.toString() ?? '',
      schemaValid: json['schemaValid'] as bool?,
      ttftMs: (json['ttftMs'] as num?)?.toInt() ?? 0,
      latencyMs: (json['latencyMs'] as num?)?.toInt() ?? 0,
      inputTokens: (json['inputTokens'] as num?)?.toInt() ?? 0,
      outputTokens: (json['outputTokens'] as num?)?.toInt() ?? 0,
      cacheReadTokens: (json['cacheReadTokens'] as num?)?.toInt() ?? 0,
      costUsd: (json['costUsd'] as num?)?.toDouble() ?? 0.0,
    );
  }
}

class ArenaRunResult {
  const ArenaRunResult({
    required this.promptId,
    required this.renderedSystem,
    required this.renderedUser,
    required this.totalCostUsd,
    required this.budgetStopped,
    required this.outputs,
  });

  final String promptId;
  final String renderedSystem;
  final String renderedUser;
  final double totalCostUsd;
  final bool budgetStopped;
  final List<ArenaModelOutputInfo> outputs;

  factory ArenaRunResult.fromJson(Map<String, dynamic> json) {
    return ArenaRunResult(
      promptId: json['promptId']?.toString() ?? '',
      renderedSystem: json['renderedSystem']?.toString() ?? '',
      renderedUser: json['renderedUser']?.toString() ?? '',
      totalCostUsd: (json['totalCostUsd'] as num?)?.toDouble() ?? 0.0,
      budgetStopped: json['budgetStopped'] as bool? ?? false,
      outputs: (json['outputs'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                ArenaModelOutputInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class StudioEvalRunInfo {
  const StudioEvalRunInfo({
    required this.id,
    required this.projectId,
    this.suiteAssetId,
    this.gitRef,
    required this.models,
    required this.status,
    required this.summaryJson,
    this.totalCostUsd,
    required this.startedAtMs,
    this.completedAtMs,
  });

  final String id;
  final String projectId;
  final String? suiteAssetId;
  final String? gitRef;
  final List<String> models;
  final String status;
  final String summaryJson;
  final double? totalCostUsd;
  final int startedAtMs;
  final int? completedAtMs;

  factory StudioEvalRunInfo.fromJson(Map<String, dynamic> json) {
    return StudioEvalRunInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      suiteAssetId: json['suiteAssetId']?.toString(),
      gitRef: json['gitRef']?.toString(),
      models: (json['models'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      status: json['status']?.toString() ?? 'queued',
      summaryJson: json['summaryJson']?.toString() ?? '{}',
      totalCostUsd: (json['totalCostUsd'] as num?)?.toDouble(),
      startedAtMs: (json['startedAtMs'] as num?)?.toInt() ?? 0,
      completedAtMs: (json['completedAtMs'] as num?)?.toInt(),
    );
  }
}

class OtelSpanInfo {
  const OtelSpanInfo({
    required this.traceId,
    required this.spanId,
    this.parentSpanId,
    required this.name,
    required this.startTimeMs,
    required this.endTimeMs,
    required this.attributes,
  });

  final String traceId;
  final String spanId;
  final String? parentSpanId;
  final String name;
  final int startTimeMs;
  final int endTimeMs;
  final Map<String, String> attributes;

  factory OtelSpanInfo.fromJson(Map<String, dynamic> json) {
    return OtelSpanInfo(
      traceId: json['traceId']?.toString() ?? '',
      spanId: json['spanId']?.toString() ?? '',
      parentSpanId: json['parentSpanId']?.toString(),
      name: json['name']?.toString() ?? '',
      startTimeMs: (json['startTimeMs'] as num?)?.toInt() ?? 0,
      endTimeMs: (json['endTimeMs'] as num?)?.toInt() ?? 0,
      attributes: (json['attributes'] as Map<dynamic, dynamic>? ?? const {})
          .map((k, v) => MapEntry(k.toString(), v.toString())),
    );
  }
}

class OtelTraceInfo {
  const OtelTraceInfo({
    required this.traceId,
    required this.spanCount,
    required this.totalDurationMs,
    required this.inputTokens,
    required this.outputTokens,
    required this.cacheReadTokens,
    required this.cacheHitPct,
    required this.modelsUsed,
    required this.spans,
    required this.exportedJson,
  });

  final String traceId;
  final int spanCount;
  final int totalDurationMs;
  final int inputTokens;
  final int outputTokens;
  final int cacheReadTokens;
  final double cacheHitPct;
  final List<String> modelsUsed;
  final List<OtelSpanInfo> spans;
  final String exportedJson;

  factory OtelTraceInfo.fromJson(Map<String, dynamic> json) {
    return OtelTraceInfo(
      traceId: json['traceId']?.toString() ?? '',
      spanCount: (json['spanCount'] as num?)?.toInt() ?? 0,
      totalDurationMs: (json['totalDurationMs'] as num?)?.toInt() ?? 0,
      inputTokens: (json['inputTokens'] as num?)?.toInt() ?? 0,
      outputTokens: (json['outputTokens'] as num?)?.toInt() ?? 0,
      cacheReadTokens: (json['cacheReadTokens'] as num?)?.toInt() ?? 0,
      cacheHitPct: (json['cacheHitPct'] as num?)?.toDouble() ?? 0.0,
      modelsUsed: (json['modelsUsed'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      spans: (json['spans'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => OtelSpanInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      exportedJson: json['exportedJson']?.toString() ?? '{}',
    );
  }
}

class A2aValidationInfo {
  const A2aValidationInfo({
    required this.valid,
    required this.errors,
    required this.warnings,
  });

  final bool valid;
  final List<String> errors;
  final List<String> warnings;

  factory A2aValidationInfo.fromJson(Map<String, dynamic> json) {
    return A2aValidationInfo(
      valid: json['valid'] as bool? ?? false,
      errors: (json['errors'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      warnings: (json['warnings'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
    );
  }
}

class McpLabProbeInfo {
  const McpLabProbeInfo({
    required this.server,
    required this.totalEstimatedTokens,
    required this.tokenBudget,
    required this.withinBudget,
    required this.flaggedTools,
    this.sanitizedAppPayload,
    required this.strippedItems,
    required this.truncated,
  });

  final String server;
  final int totalEstimatedTokens;
  final int tokenBudget;
  final bool withinBudget;
  final List<String> flaggedTools;
  final String? sanitizedAppPayload;
  final int strippedItems;
  final bool truncated;

  factory McpLabProbeInfo.fromJson(Map<String, dynamic> json) {
    return McpLabProbeInfo(
      server: json['server']?.toString() ?? '',
      totalEstimatedTokens: (json['totalEstimatedTokens'] as num?)?.toInt() ?? 0,
      tokenBudget: (json['tokenBudget'] as num?)?.toInt() ?? 0,
      withinBudget: json['withinBudget'] as bool? ?? false,
      flaggedTools: (json['flaggedTools'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      sanitizedAppPayload: json['sanitizedAppPayload']?.toString(),
      strippedItems: (json['strippedItems'] as num?)?.toInt() ?? 0,
      truncated: json['truncated'] as bool? ?? false,
    );
  }
}

class AiSdkCodegenInfo {
  const AiSdkCodegenInfo({
    required this.target,
    required this.promptId,
    required this.code,
  });

  final String target;
  final String promptId;
  final String code;

  factory AiSdkCodegenInfo.fromJson(Map<String, dynamic> json) {
    return AiSdkCodegenInfo(
      target: json['target']?.toString() ?? '',
      promptId: json['promptId']?.toString() ?? '',
      code: json['code']?.toString() ?? '',
    );
  }
}

class StudioIndexSummaryInfo {
  const StudioIndexSummaryInfo({
    required this.projectId,
    required this.indexedCount,
    required this.removedCount,
    required this.warningCount,
    required this.errorCount,
  });

  final String projectId;
  final int indexedCount;
  final int removedCount;
  final int warningCount;
  final int errorCount;

  factory StudioIndexSummaryInfo.fromJson(Map<String, dynamic> json) {
    return StudioIndexSummaryInfo(
      projectId: json['projectId']?.toString() ?? '',
      indexedCount: (json['indexedCount'] as num?)?.toInt() ?? 0,
      removedCount: (json['removedCount'] as num?)?.toInt() ?? 0,
      warningCount: (json['warningCount'] as num?)?.toInt() ?? 0,
      errorCount: (json['errorCount'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioAssetInfo {
  const StudioAssetInfo({
    required this.id,
    required this.projectId,
    required this.relPath,
    required this.kind,
    required this.contentSha256,
    required this.sizeBytes,
    required this.metadataJson,
    required this.diagnosticsJson,
    this.thumbnailRelPath,
    required this.parseState,
    required this.updatedAtMs,
  });

  final String id;
  final String projectId;
  final String relPath;
  final String kind;
  final String contentSha256;
  final int sizeBytes;
  final String metadataJson;
  final String diagnosticsJson;
  final String? thumbnailRelPath;
  final String parseState;
  final int updatedAtMs;

  String get fileName {
    final idx = relPath.lastIndexOf('/');
    return idx >= 0 ? relPath.substring(idx + 1) : relPath;
  }

  factory StudioAssetInfo.fromJson(Map<String, dynamic> json) {
    return StudioAssetInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'texture',
      contentSha256: json['contentSha256']?.toString() ?? '',
      sizeBytes: (json['sizeBytes'] as num?)?.toInt() ?? 0,
      metadataJson: json['metadataJson']?.toString() ?? '{}',
      diagnosticsJson: json['diagnosticsJson']?.toString() ?? '[]',
      thumbnailRelPath: json['thumbnailRelPath']?.toString(),
      parseState: json['parseState']?.toString() ?? 'ok',
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioAssetEdgeInfo {
  const StudioAssetEdgeInfo({
    required this.projectId,
    required this.fromAssetId,
    required this.toRelPath,
    this.toAssetId,
    required this.relation,
  });

  final String projectId;
  final String fromAssetId;
  final String toRelPath;
  final String? toAssetId;
  final String relation;

  factory StudioAssetEdgeInfo.fromJson(Map<String, dynamic> json) {
    return StudioAssetEdgeInfo(
      projectId: json['projectId']?.toString() ?? '',
      fromAssetId: json['fromAssetId']?.toString() ?? '',
      toRelPath: json['toRelPath']?.toString() ?? '',
      toAssetId: json['toAssetId']?.toString(),
      relation: json['relation']?.toString() ?? '',
    );
  }
}

class StudioGraphData {
  const StudioGraphData({
    required this.projectId,
    required this.assets,
    required this.edges,
  });

  final String projectId;
  final List<StudioAssetInfo> assets;
  final List<StudioAssetEdgeInfo> edges;

  factory StudioGraphData.fromJson(Map<String, dynamic> json) {
    return StudioGraphData(
      projectId: json['projectId']?.toString() ?? '',
      assets: (json['assets'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => StudioAssetInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      edges: (json['edges'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioAssetEdgeInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class StudioDocumentData {
  const StudioDocumentData({
    required this.projectId,
    required this.assetId,
    required this.relPath,
    required this.content,
    required this.sha256,
  });

  final String projectId;
  final String assetId;
  final String relPath;
  final String content;
  final String sha256;

  factory StudioDocumentData.fromJson(Map<String, dynamic> json) {
    return StudioDocumentData(
      projectId: json['projectId']?.toString() ?? '',
      assetId: json['assetId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      content: json['content']?.toString() ?? '',
      sha256: json['sha256']?.toString() ?? '',
    );
  }
}

class AtlasPlacementInfo {
  const AtlasPlacementInfo({
    required this.id,
    required this.pageIndex,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.extrude,
  });

  final String id;
  final int pageIndex;
  final int x;
  final int y;
  final int width;
  final int height;
  final int extrude;

  factory AtlasPlacementInfo.fromJson(Map<String, dynamic> json) {
    return AtlasPlacementInfo(
      id: json['id']?.toString() ?? '',
      pageIndex: (json['pageIndex'] as num?)?.toInt() ?? 0,
      x: (json['x'] as num?)?.toInt() ?? 0,
      y: (json['y'] as num?)?.toInt() ?? 0,
      width: (json['width'] as num?)?.toInt() ?? 0,
      height: (json['height'] as num?)?.toInt() ?? 0,
      extrude: (json['extrude'] as num?)?.toInt() ?? 0,
    );
  }
}

class AtlasPageInfo {
  const AtlasPageInfo({
    required this.index,
    required this.imageName,
    required this.width,
    required this.height,
    required this.utilizationPct,
    required this.placements,
  });

  final int index;
  final String imageName;
  final int width;
  final int height;
  final double utilizationPct;
  final List<AtlasPlacementInfo> placements;

  factory AtlasPageInfo.fromJson(Map<String, dynamic> json) {
    return AtlasPageInfo(
      index: (json['index'] as num?)?.toInt() ?? 0,
      imageName: json['imageName']?.toString() ?? '',
      width: (json['width'] as num?)?.toInt() ?? 0,
      height: (json['height'] as num?)?.toInt() ?? 0,
      utilizationPct: (json['utilizationPct'] as num?)?.toDouble() ?? 0.0,
      placements: (json['placements'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => AtlasPlacementInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class PackAtlasResult {
  const PackAtlasResult({
    required this.atlasName,
    required this.pages,
    required this.texturePackerJson,
    required this.libgdxAtlas,
  });

  final String atlasName;
  final List<AtlasPageInfo> pages;
  final String texturePackerJson;
  final String libgdxAtlas;

  factory PackAtlasResult.fromJson(Map<String, dynamic> json) {
    return PackAtlasResult(
      atlasName: json['atlasName']?.toString() ?? '',
      pages: (json['pages'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => AtlasPageInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      texturePackerJson: json['texturePackerJson']?.toString() ?? '{}',
      libgdxAtlas: json['libgdxAtlas']?.toString() ?? '',
    );
  }
}

class SpriteSliceRectInfo {
  const SpriteSliceRectInfo({
    required this.id,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
  });

  final String id;
  final int x;
  final int y;
  final int width;
  final int height;

  factory SpriteSliceRectInfo.fromJson(Map<String, dynamic> json) {
    return SpriteSliceRectInfo(
      id: json['id']?.toString() ?? '',
      x: (json['x'] as num?)?.toInt() ?? 0,
      y: (json['y'] as num?)?.toInt() ?? 0,
      width: (json['width'] as num?)?.toInt() ?? 0,
      height: (json['height'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioConstitutionDoc {
  const StudioConstitutionDoc({
    required this.projectId,
    required this.relPath,
    required this.content,
    required this.sha256,
  });

  final String projectId;
  final String relPath;
  final String content;
  final String sha256;

  factory StudioConstitutionDoc.fromJson(Map<String, dynamic> json) {
    return StudioConstitutionDoc(
      projectId: json['projectId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '.meerai/studio/constitution.md',
      content: json['content']?.toString() ?? '',
      sha256: json['sha256']?.toString() ?? '',
    );
  }
}

class StudioWorkerInfo {
  const StudioWorkerInfo({
    required this.projectId,
    required this.roleId,
    required this.label,
    required this.disciplineGroup,
    this.provider,
    this.model,
    this.effort,
    required this.mcpServers,
    required this.toolProfile,
    required this.approvalMode,
    this.maxCostUsd,
    required this.spentUsd,
    this.updatedAtMs,
  });

  final String projectId;
  final String roleId;
  final String label;
  final String disciplineGroup;
  final String? provider;
  final String? model;
  final String? effort;
  final List<String> mcpServers;
  final String toolProfile;
  final String approvalMode;
  final double? maxCostUsd;
  final double spentUsd;
  final int? updatedAtMs;

  factory StudioWorkerInfo.fromJson(Map<String, dynamic> json) {
    return StudioWorkerInfo(
      projectId: json['projectId']?.toString() ?? '',
      roleId: json['roleId']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      disciplineGroup: json['disciplineGroup']?.toString() ?? 'shared',
      provider: json['provider']?.toString(),
      model: json['model']?.toString(),
      effort: json['effort']?.toString(),
      mcpServers: (json['mcpServers'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      toolProfile: json['toolProfile']?.toString() ?? 'creative',
      approvalMode: json['approvalMode']?.toString() ?? 'ask',
      maxCostUsd: (json['maxCostUsd'] as num?)?.toDouble(),
      spentUsd: (json['spentUsd'] as num?)?.toDouble() ?? 0.0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt(),
    );
  }
}

class StudioJobInfo {
  const StudioJobInfo({
    required this.id,
    required this.projectId,
    required this.jobKind,
    required this.workerRole,
    this.mcpServer,
    this.mcpTool,
    required this.status,
    required this.promptText,
    required this.paramsJson,
    this.seed,
    this.sourceAssetId,
    this.outputAssetId,
    this.costUsd,
    this.errorMessage,
    required this.createdAtMs,
    this.completedAtMs,
  });

  final String id;
  final String projectId;
  final String jobKind;
  final String workerRole;
  final String? mcpServer;
  final String? mcpTool;
  final String status;
  final String promptText;
  final String paramsJson;
  final String? seed;
  final String? sourceAssetId;
  final String? outputAssetId;
  final double? costUsd;
  final String? errorMessage;
  final int createdAtMs;
  final int? completedAtMs;

  factory StudioJobInfo.fromJson(Map<String, dynamic> json) {
    return StudioJobInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      jobKind: json['jobKind']?.toString() ?? 'generate',
      workerRole: json['workerRole']?.toString() ?? '',
      mcpServer: json['mcpServer']?.toString(),
      mcpTool: json['mcpTool']?.toString(),
      status: json['status']?.toString() ?? 'queued',
      promptText: json['promptText']?.toString() ?? '',
      paramsJson: json['paramsJson']?.toString() ?? '{}',
      seed: json['seed']?.toString(),
      sourceAssetId: json['sourceAssetId']?.toString(),
      outputAssetId: json['outputAssetId']?.toString(),
      costUsd: (json['costUsd'] as num?)?.toDouble(),
      errorMessage: json['errorMessage']?.toString(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      completedAtMs: (json['completedAtMs'] as num?)?.toInt(),
    );
  }
}

class StudioMcpPresetInfo {
  const StudioMcpPresetInfo({
    required this.id,
    required this.name,
    required this.category,
    required this.kind,
    required this.transports,
    required this.authModes,
    required this.defaultApprovalMode,
    required this.isOpenWeights,
    required this.estimatedUnitCostUsd,
    required this.requiresExplicitApproval,
    required this.enabled,
    required this.configured,
    required this.trusted,
    required this.status,
    required this.hasCredentials,
    this.detail,
  });

  final String id;
  final String name;
  final String category;
  final String kind;
  final List<String> transports;
  final List<String> authModes;
  final String defaultApprovalMode;
  final bool isOpenWeights;
  final double estimatedUnitCostUsd;
  final bool requiresExplicitApproval;
  final bool enabled;
  final bool configured;
  final bool trusted;
  final String status;
  final bool hasCredentials;
  final String? detail;

  factory StudioMcpPresetInfo.fromJson(Map<String, dynamic> json) {
    return StudioMcpPresetInfo(
      id: json['id']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      category: json['category']?.toString() ?? 'custom',
      kind: json['kind']?.toString() ?? 'generator',
      transports: (json['transports'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      authModes: (json['authModes'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      defaultApprovalMode: json['defaultApprovalMode']?.toString() ?? 'ask',
      isOpenWeights: json['isOpenWeights'] == true,
      estimatedUnitCostUsd:
          (json['estimatedUnitCostUsd'] as num?)?.toDouble() ?? 0.0,
      requiresExplicitApproval: json['requiresExplicitApproval'] == true,
      enabled: json['enabled'] == true,
      configured: json['configured'] == true,
      trusted: json['trusted'] == true,
      status: json['status']?.toString() ?? 'disabled',
      hasCredentials: json['hasCredentials'] == true,
      detail: json['detail']?.toString(),
    );
  }
}
