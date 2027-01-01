import 'dart:convert';
import 'dart:io';

import '../bridge/rust_bridge.dart';
import '../ui/shared/git_author_fields.dart';
import 'json_api_transport.dart';
import 'model_catalog_api.dart';
import 'model_catalog_mixin.dart';
import 'protocol_models.dart';
import 'server_target.dart';
import 'sse_client.dart';
import 'workspace_vcs_models.dart';

export '../ui/shared/git_author_fields.dart' show WorkspaceGitDefaults;

class HubApiClient
    with ModelCatalogApiMixin
    implements ModelCatalogApi, LlamaServerApi, MlxServerApi, HfModelsApi {
  HubApiClient({
    required ServerTarget target,
    HttpClient? httpClient,
    SseClient? sseClient,
    this._bridge,
    this.requestTimeout = const Duration(seconds: 30),
  }) : _transport = JsonApiTransport(
         target: target,
         apiName: 'Hub API',
         allowedPrefix: '/api/hub',
         httpClient: httpClient,
         sseClient: sseClient,
         requestTimeout: requestTimeout,
       );

  final JsonApiTransport _transport;
  final MeeraiRustBridge? _bridge;
  final Duration requestTimeout;
  final Map<String, String> _latestTurnIds = {};

  @override
  JsonApiTransport get transport => _transport;

  @override
  String get modelApiPrefix => '/api/hub';

  ServerTarget get target => _transport.target;

  String? latestRewindTurnId(String sessionId) => _latestTurnIds[sessionId];

  void updateTarget(ServerTarget next) {
    _transport.updateTarget(next);
  }

  Map<String, dynamic> _expectMap(Object? json, String context) =>
      _transport.expectMap(json, context);

  Future<dynamic> _request(
    String method,
    String path, {
    Map<String, String>? query,
    Object? body,
    Duration? timeout,
  }) => _transport.request(
    method,
    path,
    query: query,
    body: body,
    timeout: timeout,
  );

  Future<List<HubWorkspace>> listWorkspaces() async {
    final json = await _request('GET', '/api/hub/workspaces');
    final list = json is List
        ? json
        : (json is Map ? json['workspaces'] : const []);
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => HubWorkspace.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<HubWorkspace> registerWorkspace(String path) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces',
      body: {'path': path},
    ) as Map<String, dynamic>;
    return HubWorkspace.fromJson(json);
  }

  Future<WorkspaceGitDefaults> getGitDefaults() async {
    final json =
        await _request('GET', '/api/hub/git/defaults') as Map<String, dynamic>;
    return WorkspaceGitDefaults.fromJson(json);
  }

  Future<HubWorkspace> createWorkspace({
    required String name,
    required String path,
    String? provider,
    String? model,
    List<Map<String, String>> dirs = const [],
    String? orchestratorInstructions,
    String? gitUserName,
    String? gitUserEmail,
  }) async {
    final trimmedName = gitUserName?.trim() ?? '';
    final trimmedEmail = gitUserEmail?.trim() ?? '';
    final json = await _request(
      'POST',
      '/api/hub/workspaces/create',
      timeout: const Duration(seconds: 60),
      body: {
        'name': name,
        'path': path,
        'provider': ?provider,
        'model': ?model,
        if (dirs.isNotEmpty) 'dirs': dirs,
        'orchestrator_instructions': ?orchestratorInstructions,
        if (trimmedName.isNotEmpty) 'git_user_name': trimmedName,
        if (trimmedEmail.isNotEmpty) 'git_user_email': trimmedEmail,
      },
    ) as Map<String, dynamic>;
    return HubWorkspace.fromJson(json);
  }

  Future<void> deleteWorkspace(String workspace) async {
    await _request(
      'POST',
      '/api/hub/workspaces/delete',
      body: {'workspace': workspace},
    );
  }

  Future<void> resetWorkspace(String workspace) async {
    await _request(
      'POST',
      '/api/hub/workspaces/reset',
      body: {'workspace': workspace},
    );
  }

  Future<HubWorkspaceCatalog> fetchWorkspaceCatalog(String workspace) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/catalog',
      query: {'workspace': workspace},
    ) as Map<String, dynamic>;
    return HubWorkspaceCatalog.fromJson(json);
  }

  Future<void> startWorkspace(String workspace) async {
    await _request(
      'POST',
      '/api/hub/workspaces/start',
      body: {'workspace': workspace},
    );
  }

  Future<void> stopWorkspace(String workspace) async {
    await _request(
      'POST',
      '/api/hub/workspaces/stop',
      body: {'workspace': workspace},
    );
  }

  Future<void> cleanupWorkspace(
    String workspace, {
    required String scope,
    String? agentId,
  }) async {
    await _request(
      'POST',
      '/api/hub/workspaces/cleanup',
      body: {'workspace': workspace, 'scope': scope, 'agent_id': ?agentId},
    );
  }

  Future<HubWorkspaceCatalog> updateWorkspaceModels({
    required String workspace,
    String? defaultProvider,
    String? defaultModel,
    String? defaultEffort,
    double? defaultTemperature,
    bool applyToAgents = false,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/models',
      body: {
        'workspace': workspace,
        'default_provider': ?defaultProvider,
        'default_model': ?defaultModel,
        'default_effort': ?defaultEffort,
        'default_temperature': ?defaultTemperature,
        'apply_to_agents': applyToAgents,
      },
    ) as Map<String, dynamic>;
    return HubWorkspaceCatalog.fromJson(json);
  }

  Future<HubWorkspaceCatalog> updateWorkspaceNetwork({
    required String workspace,
    required String mode,
    List<String> allowlist = const [],
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/network',
      body: {
        'workspace': workspace,
        'network_policy': {
          'mode': mode,
          if (allowlist.isNotEmpty) 'allowlist': allowlist,
        },
      },
    ) as Map<String, dynamic>;
    return HubWorkspaceCatalog.fromJson(json);
  }

  Future<List<HubWorkspaceBinaryStatus>> listWorkspaceBinaries(
    String workspace,
  ) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/binaries',
      query: {'workspace': workspace},
    );
    if (json is! Map) return const [];
    final raw = json['binaries'];
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map(
          (e) =>
              HubWorkspaceBinaryStatus.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<HubWorkspaceBinaryStatus> installWorkspaceBinary({
    required String workspace,
    required String binaryId,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/binaries/install',
      body: {'workspace': workspace, 'binary_id': binaryId},
    ) as Map<String, dynamic>;
    return HubWorkspaceBinaryStatus.fromJson(json);
  }

  Future<HubWorkspaceBinaryStatus> removeWorkspaceBinary({
    required String workspace,
    required String binaryId,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/binaries/remove',
      body: {'workspace': workspace, 'binary_id': binaryId},
    ) as Map<String, dynamic>;
    return HubWorkspaceBinaryStatus.fromJson(json);
  }

  Future<List<WorkspaceEnvEntry>> listWorkspaceEnv(String workspace) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/env',
      query: {'workspace': workspace},
    );
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => WorkspaceEnvEntry.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<void> setWorkspaceEnv({
    required String workspace,
    required String key,
    required String value,
    String? description,
    bool isSecret = true,
  }) async {
    await _request(
      'POST',
      '/api/hub/workspaces/env/set',
      body: {
        'workspace': workspace,
        'key': key,
        'value': value,
        'description': ?description,
        'is_secret': isSecret,
      },
    );
  }

  Future<void> deleteWorkspaceEnv({
    required String workspace,
    required String key,
  }) async {
    await _request(
      'POST',
      '/api/hub/workspaces/env/delete',
      body: {'workspace': workspace, 'key': key},
    );
  }

  Future<HubWorkspaceCatalog> updateWorkspaceBudget({
    required String workspace,
    double? maxCostUsd,
    String? costWindow,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/budget',
      body: {
        'workspace': workspace,
        'max_cost_usd': maxCostUsd,
        'cost_window': ?costWindow,
      },
    ) as Map<String, dynamic>;
    return HubWorkspaceCatalog.fromJson(json);
  }

  Future<HubWorkspaceCatalog> updateWorkspaceHold(
    String workspace,
    bool held,
  ) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/hold',
      body: {'workspace': workspace, 'held': held},
    ) as Map<String, dynamic>;
    return HubWorkspaceCatalog.fromJson(json);
  }

  Future<HubWorkspaceCatalog> updateWorkspaceAutoCommit(
    String workspace,
    bool enabled,
  ) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/auto-commit',
      body: {'workspace': workspace, 'enabled': enabled},
    ) as Map<String, dynamic>;
    return HubWorkspaceCatalog.fromJson(json);
  }

  Future<HubWorkspace> trustWorkspace(String workspace, String kind) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/trust',
      body: {'workspace': workspace, 'kind': kind},
    ) as Map<String, dynamic>;
    return HubWorkspace.fromJson(json);
  }

  Future<HubWorkspace> untrustWorkspace(String workspace, String kind) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/untrust',
      body: {'workspace': workspace, 'kind': kind},
    ) as Map<String, dynamic>;
    return HubWorkspace.fromJson(json);
  }

  Future<List<HubAgent>> listAgents({
    String? workspace,
    bool includeTerminated = false,
  }) async {
    final query = <String, String>{
      if (workspace != null && workspace.isNotEmpty) 'workspace': workspace,
      if (includeTerminated) 'include_terminated': 'true',
    };
    final json = await _request('GET', '/api/hub/agents', query: query);
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubAgent.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<HubAgent> ensureWorkspaceOrchestrator(String workspace) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/orchestrator/ensure',
      body: {'workspace': workspace},
    ) as Map<String, dynamic>;
    return HubAgent.fromJson(json);
  }

  Future<HubAgent> updateAgent(
    String agentId,
    Map<String, dynamic> patch,
  ) async {
    final json = await _request(
      'POST',
      '/api/hub/agents/$agentId/update',
      body: patch,
    ) as Map<String, dynamic>;
    return HubAgent.fromJson(json);
  }

  Future<HubAgent> spawnWorker({
    required String workspace,
    required String workerType,
    String? instructionsExtra,
    String? provider,
    String? model,
    int? idleTtlSecs,
    String? workspaceIsolation,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workers/spawn',
      body: {
        'workspace': workspace,
        'worker_type': workerType,
        'instructions_extra': ?instructionsExtra,
        'provider': ?provider,
        'model': ?model,
        'idle_ttl_secs': ?idleTtlSecs,
        'workspace_isolation': ?workspaceIsolation,
      },
    ) as Map<String, dynamic>;
    return HubAgent.fromJson(json);
  }

  Future<List<WorkerTypeSummary>> saveWorkerTypePrompt({
    required String workspace,
    required String workerType,
    String? instructions,
    bool? updateInstructions,
    bool updateConfig = false,
    bool resetConfig = false,
    String? provider,
    String? model,
    String? effort,
    double? temperature,
    String? toolProfile,
    String? approvalMode,
    String? workspaceIsolation,
    String? notifyManager,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/worker-types/prompt',
      body: {
        'workspace': workspace,
        'worker_type': workerType,
        'instructions': instructions,
        'update_instructions': ?updateInstructions,
        if (updateConfig) 'update_config': true,
        if (resetConfig) 'reset_config': true,
        'provider': ?provider,
        'model': ?model,
        'effort': ?effort,
        'temperature': ?temperature,
        'tool_profile': ?toolProfile,
        'approval_mode': ?approvalMode,
        'workspace_isolation': ?workspaceIsolation,
        'notify_manager': ?notifyManager,
      },
    ) as Map<String, dynamic>;
    final list = json['worker_types'];
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => WorkerTypeSummary.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<HubAgent> terminateAgent(String agentId) async {
    final json = await _request(
      'POST',
      '/api/hub/agents/$agentId/terminate',
    ) as Map<String, dynamic>;
    return HubAgent.fromJson(json);
  }

  Future<void> pauseAgent(String agentId) async {
    await _request('POST', '/api/hub/agents/$agentId/pause');
  }

  Future<void> resumeAgent(String agentId) async {
    await _request('POST', '/api/hub/agents/$agentId/resume');
  }

  Future<void> stopRun(String runId) async {
    await _request('POST', '/api/hub/runs/$runId/stop');
  }

  Future<void> dismissRun(String runId) async {
    await _request('POST', '/api/hub/runs/$runId/dismiss');
  }

  Future<List<HubTask>> listTasks({String? workspace}) async {
    final json = await _request(
      'GET',
      '/api/hub/tasks',
      query: (workspace != null && workspace.isNotEmpty)
          ? {'workspace': workspace}
          : null,
    );
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubTask.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<HubTask> upsertTask({
    String? id,
    required String workspace,
    required String title,
    String goal = '',
    String? status,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/tasks',
      body: {
        'id': ?id,
        'workspace': workspace,
        'title': title,
        'goal': goal,
        'status': ?status,
      },
    ) as Map<String, dynamic>;
    return HubTask.fromJson(json);
  }

  Future<void> deleteTask(String taskId) async {
    await _request('DELETE', '/api/hub/tasks/$taskId');
  }

  Future<List<HubNotification>> listNotifications() async {
    final json = await _request('GET', '/api/hub/notifications');
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubNotification.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<void> ackNotification(String notificationId) async {
    await _request('POST', '/api/hub/notifications/$notificationId/ack');
  }

  Future<void> ackAllNotifications({String? workspace}) async {
    await _request(
      'POST',
      '/api/hub/notifications/ack-all',
      body: workspace == null ? {} : {'workspace': workspace},
    );
  }

  Future<void> clearNotifications({
    String? workspace,
    bool acknowledgedOnly = false,
  }) async {
    await _request(
      'POST',
      '/api/hub/notifications/clear',
      body: {'workspace': ?workspace, 'only_acknowledged': acknowledgedOnly},
    );
  }

  Future<void> deleteNotification(String notificationId) async {
    await _request('DELETE', '/api/hub/notifications/$notificationId');
  }

  Future<List<WorkerTypeSummary>> listWorkerTypes(String workspace) async {
    final json = await _request(
      'GET',
      '/api/hub/worker-types',
      query: {'workspace': workspace},
    ) as Map<String, dynamic>;
    final validated = _bridge?.isNativeLoaded == true
        ? _bridge!.validateProtocolJson('hub_worker_types', jsonEncode(json))
        : json;
    final list = validated['worker_types'];
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => WorkerTypeSummary.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<List<HubRun>> listRuns({
    String? workspace,
    String? agentId,
    bool includeDismissed = false,
    String? state,
    String? origin,
    int? limit,
    int? offset,
  }) async {
    final query = <String, String>{
      if (workspace != null && workspace.isNotEmpty) 'workspace': workspace,
      if (agentId != null && agentId.isNotEmpty) 'agent_id': agentId,
      if (!includeDismissed) 'include_dismissed': 'false',
      if (state != null && state.isNotEmpty) 'state': state,
      if (origin != null && origin.isNotEmpty) 'origin': origin,
      if (limit != null) 'limit': '$limit',
      if (offset != null) 'offset': '$offset',
    };
    final json = await _request('GET', '/api/hub/runs', query: query);
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubRun.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<List<HubThreadSummary>> listAgentThreads(String agentId) async {
    final json = await _request('GET', '/api/hub/agents/$agentId/threads');
    final list = json is List
        ? json
        : (json is Map ? json['threads'] : const []);
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => HubThreadSummary.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<HubThreadSummary> createAgentThread(
    String agentId, {
    String? title,
  }) async {
    final trimmed = title?.trim();
    final json = await _request(
      'POST',
      '/api/hub/agents/$agentId/threads',
      body: {if (trimmed != null && trimmed.isNotEmpty) 'title': trimmed},
    ) as Map<String, dynamic>;
    return HubThreadSummary.fromJson(json);
  }

  Future<Map<String, dynamic>> runAgent(
    String agentId,
    String prompt, {
    bool newThread = false,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/agents/$agentId/run',
      body: {
        'prompt': prompt,
        'new_thread': newThread,
        if (attachments.isNotEmpty) 'attachments': attachments,
      },
    );
    return _expectMap(json, 'runAgent');
  }

  Future<HubSessionEvents> fetchSessionEvents(
    String sessionId, {
    int? before,
    int? limit,
  }) async {
    final query = <String, String>{
      if (before != null) 'before': '$before',
      if (limit != null) 'limit': '$limit',
    };
    final json = await _request(
      'GET',
      '/api/hub/sessions/$sessionId/events',
      query: query,
    ) as Map<String, dynamic>;
    final rawEntries = json['entries'];
    if (rawEntries is List) {
      String? latestTurnId;
      for (final rawEntry in rawEntries) {
        if (rawEntry is! Map) continue;
        if (rawEntry['type']?.toString() != 'user') continue;
        final rawData = rawEntry['data'];
        final data = rawData is Map ? rawData : rawEntry;
        final tid = (data['turnId'] ?? data['turn_id'])?.toString().trim();
        if (tid != null && tid.isNotEmpty) {
          latestTurnId = tid;
        }
      }
      if (latestTurnId != null) {
        _latestTurnIds[sessionId] = latestTurnId;
      } else if (before == null) {
        _latestTurnIds.remove(sessionId);
      }
    }
    return HubSessionEvents.fromJson(json);
  }

  Future<Map<String, dynamic>> submitSessionPrompt(
    String sessionId,
    String prompt, {
    String? display,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/sessions/$sessionId/prompt',
      body: {
        'prompt': prompt,
        'display': ?display,
        if (attachments.isNotEmpty) 'attachments': attachments,
      },
    );
    return _expectMap(json, 'submitSessionPrompt');
  }

  Future<void> cancelSession(String sessionId) async {
    await _request('POST', '/api/hub/sessions/$sessionId/cancel');
  }

  Future<void> setSessionModel(
    String sessionId,
    String provider,
    String model, {
    String? effort,
    double? temperature,
  }) async {
    final normalizedEffort = normalizeEffortWire(effort);
    await _request(
      'POST',
      '/api/hub/sessions/$sessionId/model',
      body: {
        'provider': provider,
        'model': model,
        'effort': ?normalizedEffort,
        'temperature': ?temperature,
      },
    );
  }

  Future<void> setSessionSampling(
    String sessionId, {
    String? effort,
    double? temperature,
    bool clearTemperature = false,
  }) async {
    final normalizedEffort = normalizeEffortWire(effort);
    await _request(
      'POST',
      '/api/hub/sessions/$sessionId/sampling',
      body: {
        'effort': ?normalizedEffort,
        if (!clearTemperature && temperature != null)
          'temperature': temperature,
        if (clearTemperature) 'clear_temperature': true,
      },
    );
  }

  Future<void> setSessionMode(String sessionId, String mode) async {
    await _request(
      'POST',
      '/api/hub/sessions/$sessionId/mode',
      body: {'mode': mode},
    );
  }

  Future<void> compactSession(String sessionId, {String? focus}) async {
    await _request(
      'POST',
      '/api/hub/sessions/$sessionId/compact',
      timeout: const Duration(seconds: 90),
      body: {'focus': focus},
    );
  }

  Future<String?> rewindSession(
    String sessionId,
    String turnId, {
    String scope = 'both',
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/sessions/$sessionId/rewind',
      body: {'turn_id': turnId, 'scope': scope},
    );
    if (json is Map) {
      final restored = json['restored_prompt']?.toString();
      return (restored != null && restored.isNotEmpty) ? restored : null;
    }
    return null;
  }

  Future<void> deleteThread(String sessionId) async {
    await _request('DELETE', '/api/hub/sessions/$sessionId');
    _latestTurnIds.remove(sessionId);
  }

  Future<HubSummarizeDeleteResult> summarizeAndDeleteThread(
    String sessionId, {
    String? focus,
    String? scope,
  }) async {
    final trimmed = focus?.trim();
    final resolvedFocus = (trimmed != null && trimmed.isNotEmpty)
        ? trimmed
        : null;
    final trimmedScope = scope?.trim();
    final resolvedScope = (trimmedScope != null && trimmedScope.isNotEmpty)
        ? trimmedScope
        : null;
    final json = await _request(
      'POST',
      '/api/hub/sessions/$sessionId/summarize-delete',
      timeout: const Duration(seconds: 60),
      body: {'focus': ?resolvedFocus, 'scope': ?resolvedScope},
    );
    _latestTurnIds.remove(sessionId);
    if (json is Map) {
      return HubSummarizeDeleteResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const HubSummarizeDeleteResult(deleted: true, summary: '');
  }

  Future<List<HubInboxItem>> listInbox({String? workspace}) async {
    final json = await _request(
      'GET',
      '/api/hub/inbox',
      query: (workspace != null && workspace.isNotEmpty)
          ? {'workspace': workspace}
          : null,
    );
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubInboxItem.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<void> decideApproval(
    String sessionId,
    String requestId,
    String decisionType, {
    String? reason,
    String? scope,
    bool rerun = false,
    String? prompt,
  }) async {
    final trimmedReason = reason?.trim();
    final hasReason = trimmedReason != null && trimmedReason.isNotEmpty;
    final effectiveType = decisionType == 'decline' && hasReason
        ? 'decline_with_reason'
        : decisionType;
    final decision = <String, dynamic>{
      'type': effectiveType,
      if (effectiveType == 'decline_with_reason')
        'data': {'reason': trimmedReason ?? ''},
    };
    await _request(
      'POST',
      '/api/hub/inbox/$sessionId/approvals/$requestId',
      body: {
        'decision': decision,
        'scope': ?scope,
        'rerun': rerun,
        'prompt': ?prompt,
      },
    );
  }

  Future<void> answerQuestion(
    String sessionId,
    String requestId,
    List<Map<String, dynamic>>? answers, {
    bool rerun = false,
    String? prompt,
  }) async {
    await _request(
      'POST',
      '/api/hub/inbox/$sessionId/questions/$requestId',
      body: {'answers': ?answers, 'rerun': rerun, 'prompt': ?prompt},
    );
  }

  Future<List<HubPermissionRequest>> listPermissionRequests({
    String? workspace,
    String? status,
  }) async {
    final query = <String, String>{
      if (workspace != null && workspace.isNotEmpty) 'workspace': workspace,
      if (status != null && status.isNotEmpty) 'status': status,
    };
    final json = await _request(
      'GET',
      '/api/hub/permission-requests',
      query: query,
    );
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubPermissionRequest.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<void> decidePermissionRequest(
    String requestId, {
    required bool approve,
    String? target,
    String? note,
    bool resumeWorker = true,
  }) async {
    final trimmedTarget = target?.trim();
    await _request(
      'POST',
      '/api/hub/permission-requests/$requestId/decide',
      body: {
        'approve': approve,
        if (trimmedTarget != null && trimmedTarget.isNotEmpty)
          'target': trimmedTarget,
        'note': ?note,
        'resume_worker': resumeWorker,
      },
    );
  }

  Future<List<HubEnvRequest>> listEnvRequests({
    String? workspace,
    String? status,
  }) async {
    final query = <String, String>{
      if (workspace != null && workspace.isNotEmpty) 'workspace': workspace,
      if (status != null && status.isNotEmpty) 'status': status,
    };
    final json = await _request('GET', '/api/hub/env-requests', query: query);
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubEnvRequest.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<void> provideEnvRequest(
    String requestId,
    String value, {
    bool isSecret = true,
    bool grantToWorker = true,
    String? note,
  }) async {
    await _request(
      'POST',
      '/api/hub/env-requests/$requestId/provide',
      body: {
        'value': value,
        'is_secret': isSecret,
        'grant_to_worker': grantToWorker,
        'note': ?note,
      },
    );
  }

  Future<void> decideEnvRequest(
    String requestId, {
    required bool approve,
    String? note,
  }) async {
    await _request(
      'POST',
      '/api/hub/env-requests/$requestId/decide',
      body: {'approve': approve, 'note': ?note},
    );
  }

  Future<List<HubTrigger>> listTriggers({
    String? workspace,
    String? agentId,
  }) async {
    final query = <String, String>{
      if (workspace != null && workspace.isNotEmpty) 'workspace': workspace,
      if (agentId != null && agentId.isNotEmpty) 'agent_id': agentId,
    };
    final json = await _request('GET', '/api/hub/triggers', query: query);
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubTrigger.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<HubTrigger> createTrigger({
    required String workspace,
    required String targetWorkerType,
    required String spec,
    required String prompt,
    String kind = 'schedule',
    String? agentId,
    String? timezone,
    String? authMode,
    bool enabled = true,
  }) async {
    final result = await createTriggerWithResult(
      workspace: workspace,
      targetWorkerType: targetWorkerType,
      spec: spec,
      prompt: prompt,
      kind: kind,
      agentId: agentId,
      timezone: timezone,
      authMode: authMode,
      enabled: enabled,
    );
    return result.trigger;
  }

  Future<HubCreateTriggerResult> createTriggerWithResult({
    required String workspace,
    String? targetWorkerType,
    String? agentId,
    required String spec,
    required String prompt,
    String kind = 'schedule',
    String? timezone,
    String? authMode,
    bool enabled = true,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/triggers',
      body: {
        'agent_id': agentId ?? '',
        'workspace': workspace,
        if (targetWorkerType != null && targetWorkerType.isNotEmpty)
          'target_worker_type': targetWorkerType,
        'kind': kind,
        'spec': spec,
        'prompt': prompt,
        'timezone': ?timezone,
        'auth_mode': ?authMode,
        'enabled': enabled,
      },
    );
    return HubCreateTriggerResult.fromJson(_expectMap(json, 'createTrigger'));
  }

  Future<HubTrigger> updateTrigger(
    String triggerId, {
    String? agentId,
    String? targetWorkerType,
    bool clearTargetWorkerType = false,
    String? spec,
    String? timezone,
    String? prompt,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/triggers/$triggerId/update',
      body: {
        'agent_id': ?agentId,
        if (clearTargetWorkerType)
          'target_worker_type': null
        else
          'target_worker_type': ?targetWorkerType,
        'spec': ?spec,
        'timezone': ?timezone,
        'prompt': ?prompt,
      },
    );
    return HubTrigger.fromJson(_expectMap(json, 'updateTrigger'));
  }

  Future<HubCreateTriggerResult> rotateTriggerToken(String triggerId) async {
    final json = await _request(
      'POST',
      '/api/hub/triggers/$triggerId/rotate-token',
    );
    return HubCreateTriggerResult.fromJson(
      _expectMap(json, 'rotateTriggerToken'),
    );
  }

  Future<void> revokeTriggerToken(String triggerId) async {
    await _request('POST', '/api/hub/triggers/$triggerId/revoke-token');
  }

  Future<HubTrigger> toggleTrigger(String triggerId, bool enabled) async {
    final json = await _request(
      'POST',
      '/api/hub/triggers/$triggerId/toggle',
      body: {'enabled': enabled},
    ) as Map<String, dynamic>;
    return HubTrigger.fromJson(json);
  }

  Future<void> deleteTrigger(String triggerId) async {
    await _request('POST', '/api/hub/triggers/$triggerId/delete');
  }

  Future<List<HubMemory>> listMemories(
    String workspace, {
    String? scope,
    String? query,
  }) async {
    final params = <String, String>{
      'workspace': workspace,
      if (scope != null && scope.isNotEmpty) 'scope': scope,
      if (query != null && query.isNotEmpty) 'query': query,
    };
    final json = await _request(
      'GET',
      '/api/hub/workspaces/memories',
      query: params,
    ) as Map<String, dynamic>;
    final list = json['memories'];
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => HubMemory.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<HubMemory> saveMemory({
    required String workspace,
    String? scope,
    String? id,
    required String kind,
    required String title,
    required String body,
    bool pinned = false,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/memories',
      body: {
        'workspace': workspace,
        'scope': ?scope,
        'id': ?id,
        'kind': kind,
        'title': title,
        'body': body,
        'pinned': pinned,
      },
    ) as Map<String, dynamic>;
    return HubMemory.fromJson(json);
  }

  Future<HubMemory> pinMemory(
    String memoryId, {
    required String workspace,
    String? scope,
    required bool pinned,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/memories/$memoryId/pin',
      body: {'workspace': workspace, 'scope': ?scope, 'pinned': pinned},
    ) as Map<String, dynamic>;
    return HubMemory.fromJson(json);
  }

  Future<void> deleteMemory(
    String memoryId, {
    required String workspace,
    String? scope,
  }) async {
    await _request(
      'DELETE',
      '/api/hub/workspaces/memories/$memoryId',
      query: {
        'workspace': workspace,
        if (scope != null && scope.isNotEmpty) 'scope': scope,
      },
    );
  }

  Future<void> compactMemories({
    required String workspace,
    String? scope,
    bool includePinned = false,
    String? focus,
  }) async {
    await _request(
      'POST',
      '/api/hub/workspaces/memories/compact',
      timeout: const Duration(seconds: 90),
      body: {
        'workspace': workspace,
        'scope': ?scope,
        if (includePinned) 'include_pinned': true,
        'focus': ?focus,
      },
    );
  }

  Future<HubRun> amendRun(
    String runId, {
    String? steer,
    String? approvalMode,
    int? maxSessionTokens,
    double? maxCostUsd,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/runs/$runId/amend',
      body: {
        'steer': ?steer,
        'approval_mode': ?approvalMode,
        'max_session_tokens': ?maxSessionTokens,
        'max_cost_usd': ?maxCostUsd,
      },
    );
    return HubRun.fromJson(_expectMap(json, 'amendRun'));
  }

  Future<HubRun> continueRun(
    String runId, {
    String? prompt,
    bool inspected = false,
    String? inspectionNote,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/runs/$runId/continue',
      body: {
        'prompt': (prompt != null && prompt.trim().isNotEmpty)
            ? prompt.trim()
            : 'Continue from where you left off.',
        if (inspected) 'inspected': true,
        'inspection_note': ?inspectionNote,
      },
    );
    final map = _expectMap(json, 'continueRun');
    final runMap = map['run'] is Map
        ? Map<String, dynamic>.from(map['run'] as Map)
        : map;
    return HubRun.fromJson(runMap);
  }

  Future<HubRun> updateQueuedPrompt(String runId, String prompt) async {
    final json = await _request(
      'POST',
      '/api/hub/runs/$runId/queued-prompt',
      body: {'prompt': prompt},
    );
    return HubRun.fromJson(_expectMap(json, 'updateQueuedPrompt'));
  }

  Future<HubRun> steerQueuedRun(String runId) async {
    final json = await _request('POST', '/api/hub/runs/$runId/steer-queued');
    return HubRun.fromJson(_expectMap(json, 'steerQueuedRun'));
  }

  Future<void> deleteRun(String runId) async {
    await _request('DELETE', '/api/hub/runs/$runId');
  }

  Future<void> deleteAgent(String agentId) async {
    await _request('POST', '/api/hub/agents/$agentId/delete');
  }

  Future<Map<String, dynamic>> fetchRunsSummary({
    String? workspace,
    String? agentId,
  }) async {
    final json = await _request(
      'GET',
      '/api/hub/runs/summary',
      query: {
        if (workspace != null && workspace.isNotEmpty) 'workspace': workspace,
        if (agentId != null && agentId.isNotEmpty) 'agent_id': agentId,
      },
    );
    return _expectMap(json, 'fetchRunsSummary');
  }

  Future<List<HubAuditEntry>> fetchAuditLog({
    String? workspace,
    String? action,
    String? outcome,
    int limit = 100,
  }) async {
    final json = await _request(
      'GET',
      '/api/hub/audit',
      query: {
        if (workspace != null && workspace.isNotEmpty) 'workspace': workspace,
        if (action != null && action.isNotEmpty) 'action': action,
        if (outcome != null && outcome.isNotEmpty) 'outcome': outcome,
        'limit': '$limit',
      },
    );
    final list = json is List
        ? json
        : (json is Map ? json['entries'] : const []);
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map((e) => HubAuditEntry.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<List<HubAgentActivity>> fetchActivity({String? workspace}) async {
    final json = await _request(
      'GET',
      '/api/hub/activity',
      query: (workspace != null && workspace.isNotEmpty)
          ? {'workspace': workspace}
          : null,
    );
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubAgentActivity.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<List<HubWorkspaceLink>> listWorkspaceLinks() async {
    final json = await _request('GET', '/api/hub/workspace-links');
    if (json is! List) return const [];
    return json
        .whereType<Map>()
        .map((e) => HubWorkspaceLink.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<void> createWorkspaceLink({
    required String fromWorkspace,
    required String toWorkspace,
    bool enabled = true,
  }) async {
    await _request(
      'POST',
      '/api/hub/workspace-links',
      body: {
        'from_workspace': fromWorkspace,
        'to_workspace': toWorkspace,
        'enabled': enabled,
      },
    );
  }

  Future<void> deleteWorkspaceLink({
    required String fromWorkspace,
    required String toWorkspace,
  }) async {
    await _request(
      'POST',
      '/api/hub/workspace-links/delete',
      body: {'from_workspace': fromWorkspace, 'to_workspace': toWorkspace},
    );
  }

  Future<HubWorkspaceCatalog> updateWorkspaceDirs({
    required String workspace,
    required List<Map<String, String>> dirs,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/dirs',
      body: {'workspace': workspace, 'dirs': dirs},
    );
    return HubWorkspaceCatalog.fromJson(
      _expectMap(json, 'updateWorkspaceDirs'),
    );
  }

  Future<Map<String, dynamic>> generateWorkspaceInstructions({
    required String workspace,
    String? prompt,
    String? workerRole,
    String? existingInstructions,
    String? provider,
    String? model,
  }) async {
    final cleanRole = workerRole?.trim();
    final cleanExisting = existingInstructions?.trim();
    final cleanProvider = provider?.trim();
    final cleanModel = model?.trim();
    final json = await _request(
      'POST',
      '/api/hub/workspaces/instructions',
      timeout: const Duration(seconds: 90),
      body: {
        'workspace': workspace,
        'prompt': (prompt != null && prompt.trim().isNotEmpty)
            ? prompt.trim()
            : (cleanRole != null &&
                      cleanRole.isNotEmpty &&
                      cleanRole.toLowerCase() != 'orchestrator'
                  ? 'Generate concise instructions for the $cleanRole worker role.'
                  : 'Generate concise workspace instructions for this project.'),
        if (cleanRole != null && cleanRole.isNotEmpty) 'worker_role': cleanRole,
        if (cleanExisting != null && cleanExisting.isNotEmpty)
          'existing_instructions': cleanExisting,
        if (cleanProvider != null && cleanProvider.isNotEmpty)
          'provider': cleanProvider,
        if (cleanModel != null && cleanModel.isNotEmpty) 'model': cleanModel,
      },
    );
    return _expectMap(json, 'generateWorkspaceInstructions');
  }

  Future<HubBlueprintPreview> fetchBlueprint(String workspace) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/blueprint',
      query: {'workspace': workspace},
    );
    return HubBlueprintPreview.fromJson(_expectMap(json, 'fetchBlueprint'));
  }

  Future<Map<String, dynamic>> importBlueprint(String workspace) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/import-blueprint',
      body: {'workspace': workspace},
    );
    return _expectMap(json, 'importBlueprint');
  }

  Future<Map<String, dynamic>> exportBlueprint({
    required String workspace,
    String? baseSha256,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/blueprint/export',
      body: {'workspace': workspace, 'base_sha256': ?baseSha256},
    );
    return _expectMap(json, 'exportBlueprint');
  }

  Future<HubWorkspaceCatalog> upsertMcp({
    required String workspace,
    required Map<String, dynamic> server,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/mcp/upsert',
      body: {'workspace': workspace, ...server},
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'upsertMcp'));
  }

  Future<HubWorkspaceCatalog> toggleMcp({
    required String workspace,
    required String name,
    required bool enabled,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/mcp/toggle',
      body: {'workspace': workspace, 'name': name, 'enabled': enabled},
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'toggleMcp'));
  }

  Future<HubWorkspaceCatalog> deleteMcp({
    required String workspace,
    required String name,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/mcp/delete',
      body: {'workspace': workspace, 'name': name},
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'deleteMcp'));
  }

  Future<Map<String, dynamic>> startMcpOAuth({
    required String workspace,
    required String name,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/mcp/auth/start',
      body: {'workspace': workspace, 'name': name},
    );
    return _expectMap(json, 'startMcpOAuth');
  }

  Future<Map<String, dynamic>> completeMcpOAuth({
    required String workspace,
    required String name,
    required String input,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/mcp/auth/complete',
      body: {'workspace': workspace, 'name': name, 'callback_input': input},
    );
    return _expectMap(json, 'completeMcpOAuth');
  }

  Future<HubWorkspaceCatalog> saveMcpCredentials({
    required String workspace,
    required String name,
    String? bearerToken,
    Map<String, String> envValues = const {},
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/mcp/auth/credentials',
      body: {
        'workspace': workspace,
        'name': name,
        'bearer_token': ?bearerToken,
        if (envValues.isNotEmpty) 'env_values': envValues,
      },
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'saveMcpCredentials'));
  }

  Future<HubWorkspaceCatalog> clearMcpAuth({
    required String workspace,
    required String name,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/mcp/auth/clear',
      body: {'workspace': workspace, 'name': name},
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'clearMcpAuth'));
  }

  Future<HubWorkspaceCatalog> reconnectMcp({
    required String workspace,
    String? name,
  }) async {
    final trimmed = name?.trim();
    final json = await _request(
      'POST',
      '/api/hub/workspaces/mcp/reconnect',
      body: {
        'workspace': workspace,
        if (trimmed != null && trimmed.isNotEmpty) 'name': trimmed,
      },
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'reconnectMcp'));
  }

  Future<HubWorkspaceCatalog> upsertWorkspaceTool({
    required String workspace,
    required Map<String, dynamic> tool,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/tools/upsert',
      body: {'workspace': workspace, ...tool},
    );
    return HubWorkspaceCatalog.fromJson(
      _expectMap(json, 'upsertWorkspaceTool'),
    );
  }

  Future<HubWorkspaceCatalog> toggleWorkspaceTool({
    required String workspace,
    required String id,
    required bool enabled,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/tools/toggle',
      body: {'workspace': workspace, 'name': id, 'enabled': enabled},
    );
    return HubWorkspaceCatalog.fromJson(
      _expectMap(json, 'toggleWorkspaceTool'),
    );
  }

  Future<HubWorkspaceCatalog> deleteWorkspaceTool({
    required String workspace,
    required String id,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/tools/delete',
      body: {'workspace': workspace, 'id': id},
    );
    return HubWorkspaceCatalog.fromJson(
      _expectMap(json, 'deleteWorkspaceTool'),
    );
  }

  Future<HubWorkspaceCatalog> upsertWorkspaceSubagent({
    required String workspace,
    required Map<String, dynamic> subagent,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/subagents/upsert',
      body: {'workspace': workspace, ...subagent},
    );
    return HubWorkspaceCatalog.fromJson(
      _expectMap(json, 'upsertWorkspaceSubagent'),
    );
  }

  Future<HubWorkspaceCatalog> toggleWorkspaceSubagent({
    required String workspace,
    required String id,
    required bool enabled,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/subagents/toggle',
      body: {'workspace': workspace, 'id': id, 'enabled': enabled},
    );
    return HubWorkspaceCatalog.fromJson(
      _expectMap(json, 'toggleWorkspaceSubagent'),
    );
  }

  Future<HubWorkspaceCatalog> deleteWorkspaceSubagent({
    required String workspace,
    required String id,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/subagents/delete',
      body: {'workspace': workspace, 'id': id},
    );
    return HubWorkspaceCatalog.fromJson(
      _expectMap(json, 'deleteWorkspaceSubagent'),
    );
  }

  Future<HubWorkspaceCatalog> installConnectorPack({
    required String workspace,
    required String packId,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/connectors/install-pack',
      body: {'workspace': workspace, 'pack_id': packId},
    );
    return HubWorkspaceCatalog.fromJson(
      _expectMap(json, 'installConnectorPack'),
    );
  }

  Future<HubWorkspaceCatalog> saveConnector({
    required String workspace,
    required String id,
    bool? enabled,
    Map<String, dynamic> config = const {},
    Map<String, String> secrets = const {},
  }) async {
    final stringConfig = <String, String>{
      for (final e in config.entries) e.key: e.value.toString(),
    };
    final json = await _request(
      'POST',
      '/api/hub/workspaces/connectors/save',
      body: {
        'workspace': workspace,
        'id': id,
        'enabled': ?enabled,
        if (stringConfig.isNotEmpty) 'config': stringConfig,
        if (secrets.isNotEmpty) 'secrets': secrets,
      },
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'saveConnector'));
  }

  Future<Map<String, dynamic>> testConnector({
    required String workspace,
    required String id,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/connectors/test',
      timeout: const Duration(seconds: 45),
      body: {'workspace': workspace, 'id': id},
    );
    return _expectMap(json, 'testConnector');
  }

  Future<HubWorkspaceCatalog> deleteConnector({
    required String workspace,
    required String id,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/connectors/delete',
      body: {'workspace': workspace, 'id': id},
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'deleteConnector'));
  }

  Future<HubWorkspaceCatalog> trustConnector({
    required String workspace,
    required String id,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/connectors/trust',
      body: {'workspace': workspace, 'id': id},
    );
    return HubWorkspaceCatalog.fromJson(_expectMap(json, 'trustConnector'));
  }

  Future<Map<String, dynamic>> runConnectorAction({
    required String workspace,
    required String id,
    required String endpoint,
    String? actionId,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/connectors/action',
      timeout: const Duration(seconds: 45),
      body: {
        'workspace': workspace,
        'id': id,
        'endpoint': endpoint,
        'action_id': ?actionId,
      },
    );
    return _expectMap(json, 'runConnectorAction');
  }

  Future<List<String>> listWorkspaceFiles({
    required String workspace,
    String? query,
    int limit = 50,
  }) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/files',
      query: {
        'workspace': workspace,
        if (query != null && query.isNotEmpty) 'query': query,
        'limit': '$limit',
      },
    );
    final list = json is List ? json : (json is Map ? json['files'] : const []);
    if (list is! List) return const [];
    return list.map((e) => e.toString()).toList(growable: false);
  }

  Future<List<HubWorkspaceSkill>> listWorkspaceSkills(String workspace) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/skills',
      query: {'workspace': workspace},
    );
    final raw = json is Map ? json['skills'] : json;
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map((e) => HubWorkspaceSkill.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<void> applySessionSkill(String sessionId, String skillName) async {
    await _request(
      'POST',
      '/api/hub/sessions/${Uri.encodeComponent(sessionId)}/apply-skill',
      body: {'name': skillName},
    );
  }

  Future<ProvidersCatalog> setDefaultModel({
    required String provider,
    required String model,
    String? effort,
    bool clearEffort = false,
    double? temperature,
    bool clearTemperature = false,
  }) async {
    final json = await _request(
      'PUT',
      '/api/hub/defaults/model',
      body: {
        'provider': provider,
        'model': model,
        'effort': ?effort,
        if (clearEffort) 'clearEffort': true,
        'temperature': ?temperature,
        if (clearTemperature) 'clearTemperature': true,
      },
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<void> setProviderApiKey(String providerId, String apiKey) async {
    await _request(
      'POST',
      '/api/hub/providers/$providerId/api-key',
      body: {'apiKey': apiKey},
    );
  }

  @override
  Future<void> setProviderBaseUrl(String providerId, String? baseUrl) async {
    await _request(
      'POST',
      '/api/hub/providers/$providerId/base-url',
      body: {'baseUrl': baseUrl},
    );
  }

  Future<ProvidersCatalog> setProviderExtension(
    String providerId,
    ProviderExtension? extension,
  ) async {
    final json = await _request(
      'POST',
      '/api/hub/providers/$providerId/extension',
      body: {'extension': extension?.toJson()},
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  @override
  Future<ProvidersCatalog> setModelContextWindow(
    String providerId,
    String model,
    int? contextWindowTokens,
  ) async {
    final json = await _request(
      'POST',
      '/api/hub/providers/$providerId/context-window',
      body: {'model': model, 'contextWindowTokens': contextWindowTokens},
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<ProvidersCatalog> saveCustomProvider(Map<String, dynamic> body) async {
    final json = await _request(
      'POST',
      '/api/hub/providers/custom',
      body: body,
    );
    if (json is Map && json['providers'] is Map) {
      return ProvidersCatalog.fromJson(
        Map<String, dynamic>.from(json['providers'] as Map),
      );
    }
    return fetchProvidersCatalog();
  }

  Future<ProvidersCatalog> deleteCustomProvider(String providerId) async {
    final json = await _request('DELETE', '/api/hub/providers/$providerId');
    if (json is Map && json['providers'] is Map) {
      return ProvidersCatalog.fromJson(
        Map<String, dynamic>.from(json['providers'] as Map),
      );
    }
    return fetchProvidersCatalog();
  }

  Future<void> deleteProviderCredential(String providerId) async {
    await _request('DELETE', '/api/hub/providers/$providerId/credential');
  }

  Future<CopyProvidersResult> copyProvidersFromAgent() async {
    final json = await _request('POST', '/api/hub/providers/copy-from-agent');
    if (json is Map) {
      return CopyProvidersResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const CopyProvidersResult();
  }

  Future<void> resetVault() async {
    await _request('POST', '/api/hub/vault/reset');
  }

  Future<ChatGptLoginAttempt> startChatGptLogin(String providerId) async {
    final json = await _request(
      'POST',
      '/api/hub/providers/$providerId/chatgpt/start',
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
      '/api/hub/providers/$providerId/chatgpt/$attemptId/paste',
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
      '/api/hub/providers/$providerId/chatgpt/$attemptId/cancel',
    );
  }

  Future<List<WorkspaceCheckpointSummary>> fetchWorkspaceCheckpoints(
    String workspace, {
    int limit = 50,
  }) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/checkpoints',
      query: {'workspace': workspace, 'limit': '$limit'},
    );
    final map = _expectMap(json, 'fetchWorkspaceCheckpoints');
    final raw = map['checkpoints'];
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map(
          (e) =>
              WorkspaceCheckpointSummary.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<WorkspaceCheckpointSummary> createWorkspaceCheckpoint(
    String workspace, {
    required String label,
    String? reason,
    String? snapshotId,
    List<String> tags = const [],
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/checkpoints',
      body: {
        'workspace': workspace,
        'label': label,
        if (reason != null && reason.isNotEmpty) 'reason': reason,
        if (snapshotId != null && snapshotId.isNotEmpty)
          'snapshotId': snapshotId,
        if (tags.isNotEmpty) 'tags': tags,
      },
    );
    return WorkspaceCheckpointSummary.fromJson(
      _expectMap(json, 'createWorkspaceCheckpoint'),
    );
  }

  Future<WorkspaceCheckpointDiff> diffWorkspaceCheckpoint(
    String workspace,
    String fromRef, {
    String? toRef,
    bool includePatch = true,
  }) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/checkpoints/diff',
      query: {
        'workspace': workspace,
        'from': fromRef,
        if (toRef != null && toRef.isNotEmpty) 'to': toRef,
        'patch': includePatch ? 'true' : 'false',
      },
    );
    return WorkspaceCheckpointDiff.fromJson(
      _expectMap(json, 'diffWorkspaceCheckpoint'),
    );
  }

  Future<WorkspaceCheckpointRestoreReport> restoreWorkspaceCheckpoint(
    String workspace,
    String checkpointId, {
    List<String>? paths,
    String? reason,
    bool force = false,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/checkpoints/restore',
      body: {
        'workspace': workspace,
        'checkpointId': checkpointId,
        'paths': ?paths,
        if (reason != null && reason.isNotEmpty) 'reason': reason,
        'force': force,
      },
    );
    return WorkspaceCheckpointRestoreReport.fromJson(
      _expectMap(json, 'restoreWorkspaceCheckpoint'),
    );
  }

  Future<List<WorkspaceWorktreeItem>> fetchWorkspaceWorktrees(
    String workspace,
  ) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/worktrees',
      query: {'workspace': workspace},
    );
    final map = _expectMap(json, 'fetchWorkspaceWorktrees');
    final raw = map['worktrees'];
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map(
          (e) => WorkspaceWorktreeItem.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<WorkspaceWorktreeDiff> diffAgentWorktree(
    String agentId, {
    bool includePatch = true,
  }) async {
    final json = await _request(
      'GET',
      '/api/hub/agents/$agentId/worktree/diff',
      query: {'patch': includePatch ? 'true' : 'false'},
    );
    return WorkspaceWorktreeDiff.fromJson(
      _expectMap(json, 'diffAgentWorktree'),
    );
  }

  Future<WorkspaceWorktreeApplyReport> applyAgentWorktree(
    String agentId, {
    bool removeAfter = true,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/agents/$agentId/worktree/apply',
      body: {'removeAfter': removeAfter},
    );
    return WorkspaceWorktreeApplyReport.fromJson(
      _expectMap(json, 'applyAgentWorktree'),
    );
  }

  Future<void> discardAgentWorktree(String agentId) async {
    await _request(
      'POST',
      '/api/hub/agents/$agentId/worktree/discard',
      body: const {},
    );
  }

  Future<WorkspaceGitChangesInfo> listWorkspaceGitChanges(
    String workspace,
  ) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/changes',
      query: {'workspace': workspace},
    );
    return WorkspaceGitChangesInfo.fromJson(
      _expectMap(json, 'listWorkspaceGitChanges'),
    );
  }

  Future<WorkspaceGitFileDiffInfo> getWorkspaceGitFileDiff(
    String workspace, {
    required String path,
    String status = 'M',
  }) async {
    final json = await _request(
      'GET',
      '/api/hub/workspaces/changes/diff',
      query: {'workspace': workspace, 'path': path, 'status': status},
    );
    return WorkspaceGitFileDiffInfo.fromJson(
      _expectMap(json, 'getWorkspaceGitFileDiff'),
    );
  }

  Future<void> stageWorkspaceGitFile(
    String workspace, {
    required String path,
    required bool staged,
  }) async {
    await _request(
      'POST',
      '/api/hub/workspaces/changes/stage',
      body: {'workspace': workspace, 'path': path, 'staged': staged},
    );
  }

  Future<Map<String, dynamic>> commitWorkspaceGitChanges(
    String workspace, {
    required String message,
    List<String>? paths,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/changes/commit',
      body: {'workspace': workspace, 'message': message, 'paths': ?paths},
    );
    return _expectMap(json, 'commitWorkspaceGitChanges');
  }

  Future<WorkspaceDocProposalInfo> proposeWorkspaceInstructions(
    String workspace, {
    required String prompt,
    String? agentId,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/instructions/propose',
      body: {
        'workspace': workspace,
        'prompt': prompt,
        if (agentId != null && agentId.isNotEmpty) 'agentId': agentId,
      },
    );
    return WorkspaceDocProposalInfo.fromJson(
      _expectMap(json, 'proposeWorkspaceInstructions'),
    );
  }

  Future<WorkspaceDocApplyResultInfo> applyWorkspaceInstructions(
    String workspace, {
    required String content,
    String? baseSha256,
    String? agentId,
  }) async {
    final json = await _request(
      'POST',
      '/api/hub/workspaces/instructions/apply',
      body: {
        'workspace': workspace,
        'content': content,
        if (baseSha256 != null && baseSha256.isNotEmpty)
          'baseSha256': baseSha256,
        if (agentId != null && agentId.isNotEmpty) 'agentId': agentId,
      },
    );
    final map = _expectMap(json, 'applyWorkspaceInstructions');
    return WorkspaceDocApplyResultInfo(
      content: map['content']?.toString() ?? content,
      sha256: map['sha256']?.toString() ?? '',
      checkpointId: map['checkpointId']?.toString(),
    );
  }

  WorkspaceChangesAdapter toChangesAdapter(String workspace) {
    return WorkspaceChangesAdapter(
      listChanges: () => listWorkspaceGitChanges(workspace),
      getFileDiff: ({required path, status = 'M'}) =>
          getWorkspaceGitFileDiff(workspace, path: path, status: status),
      stageFile: ({required path, required staged}) =>
          stageWorkspaceGitFile(workspace, path: path, staged: staged),
    );
  }

  WorkspaceDocProposalAdapter toDocProposalAdapter(
    String workspace, {
    String? agentId,
  }) {
    return WorkspaceDocProposalAdapter(
      propose: (prompt) => proposeWorkspaceInstructions(
        workspace,
        prompt: prompt,
        agentId: agentId,
      ),
      apply: ({required content, baseSha256}) => applyWorkspaceInstructions(
        workspace,
        content: content,
        baseSha256: baseSha256,
        agentId: agentId,
      ),
    );
  }

  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) {
    return _transport.subscribeEvents(
      '/api/hub/events',
      lastEventId: lastEventId,
      onOpen: onOpen,
    );
  }

  void close() {
    _latestTurnIds.clear();
    _transport.close();
  }
}

class HubWorkspaceBinaryStatus {
  const HubWorkspaceBinaryStatus({
    required this.id,
    required this.label,
    required this.description,
    required this.replaces,
    required this.executable,
    required this.preferredRelPath,
    required this.source,
    this.resolvedPath,
    required this.workspaceBinPath,
    this.cacheBinPath,
    this.recommendedHosts = const [],
    this.installable = false,
  });

  final String id;
  final String label;
  final String description;
  final String replaces;
  final String executable;
  final String preferredRelPath;
  final String source;
  final String? resolvedPath;
  final String workspaceBinPath;
  final String? cacheBinPath;
  final List<String> recommendedHosts;
  final bool installable;

  bool get isInstalledInWorkspace => source == 'workspace';

  factory HubWorkspaceBinaryStatus.fromJson(Map<String, dynamic> json) {
    final hosts = json['recommended_hosts'];
    return HubWorkspaceBinaryStatus(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      replaces: json['replaces']?.toString() ?? '',
      executable: json['executable']?.toString() ?? '',
      preferredRelPath: json['preferred_rel_path']?.toString() ?? '',
      source: json['source']?.toString() ?? 'none',
      resolvedPath: json['resolved_path']?.toString(),
      workspaceBinPath: json['workspace_bin_path']?.toString() ?? '',
      cacheBinPath: json['cache_bin_path']?.toString(),
      recommendedHosts: hosts is List
          ? hosts.map((e) => e.toString()).toList(growable: false)
          : const [],
      installable: json['installable'] == true,
    );
  }
}
