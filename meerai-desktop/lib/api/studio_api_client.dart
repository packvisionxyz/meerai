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
