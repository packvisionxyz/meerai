import 'dart:async';

import 'package:flutter/foundation.dart';

import '../../api/api_errors.dart';
import '../../api/hub_api_client.dart';
import '../../api/protocol_models.dart';
import '../../core/context_handoff.dart';
import '../../api/sse_client.dart';

enum _HubRefreshTopic {
  workspaces,
  providers,
  agents,
  runs,
  tasks,
  triggers,
  notifications,
  attention,
  activity,
  links,
  catalog,
}

class HubController extends ChangeNotifier {
  HubController({required this.client});

  final HubApiClient client;

  StreamSubscription<SseEvent>? _sseSub;
  Timer? _sseDebounceTimer;
  final Set<_HubRefreshTopic> _pendingRefreshes = {};
  final Set<String> _pendingSessionIds = {};

  int _workspaceEpoch = 0;
  int _agentEpoch = 0;
  int _workspacesRefreshSeq = 0;
  int _attentionRefreshSeq = 0;
  int _attentionSyncVersion = 0;
  int _sessionLoadSeq = 0;
  int _threadEpoch = 0;
  bool _disposed = false;
  bool _loading = false;
  bool _loadingEvents = false;
  bool _sending = false;
  String? _error;
  String? _notice;
  String _activeMemoryScope = 'workspace';

  List<HubWorkspace> _workspaces = const [];
  String? _selectedWorkspace;
  String? _selectedAgentId;
  List<HubAgent> _agents = const [];
  List<WorkerTypeSummary> _workerTypes = const [];
  List<HubRun> _runs = const [];
  List<HubTask> _tasks = const [];
  List<HubNotification> _notifications = const [];
  List<HubThreadSummary> _threads = const [];
  String? _activeSessionId;
  String? _lastCreatedSessionId;
  HubSessionEvents? _activeEvents;
  List<HubInboxItem> _allInboxItems = const [];
  List<HubPermissionRequest> _allPermissionRequests = const [];
  List<HubEnvRequest> _allEnvRequests = const [];
  List<HubTrigger> _triggers = const [];
  List<HubMemory> _memories = const [];
  List<WorkspaceEnvEntry> _workspaceEnv = const [];
  List<HubWorkspaceBinaryStatus> _workspaceBinaries = const [];
  List<HubWorkspaceLink> _workspaceLinks = const [];
  List<HubWorkspaceSkill> _workspaceSkills = const [];
  List<String> _workspaceFiles = const [];
  List<HubAgentActivity> _activity = const [];
  HubWorkspaceCatalog? _catalog;
  ProvidersCatalog? _providersCatalog;

  final Map<String, List<HubThreadSummary>> _workspaceThreads = {};
  final Map<String, List<HubThreadSummary>> _agentThreads = {};
  final Map<String, List<HubMemory>> _memoriesByScope = {};
  final Map<String, HubSessionEvents> _workerTranscripts = {};
  final Map<String, int> _mcpOAuthResolvedSeq = {};
  final Map<String, String> _mcpOAuthResolvedStatus = {};
  final Set<String> _loadingWorkerSessions = {};
  final Set<String> _inFlightInboxKeys = {};

  String _inboxItemKey(HubInboxItem item) =>
      '${item.sessionId}:${item.requestId}';

  bool isInboxItemBusy(HubInboxItem item) =>
      _inFlightInboxKeys.contains(_inboxItemKey(item));

  int mcpOAuthResolutionSeq(String server) => _mcpOAuthResolvedSeq[server] ?? 0;

  String? mcpOAuthResolutionStatus(String server) =>
      _mcpOAuthResolvedStatus[server];

  Future<void> refreshCatalog() => _refreshCatalogAndEnv();
  final Set<String> _sessionSeenWorkerIds = {};
  bool _userStartedDraft = false;
  int _composerFocusTick = 0;

  List<HubThreadSummary> threadsForWorkspace(String workspace) =>
      _workspaceThreads[workspace] ?? const [];

  List<HubThreadSummary> threadsForAgent(String agentId) =>
      _agentThreads[agentId] ?? const [];

  List<HubMemory> memoriesForScope(String scope) =>
      _memoriesByScope[scope] ?? const [];

  int get composerFocusTick => _composerFocusTick;

  List<HubThreadSummary> _sortedThreads(List<HubThreadSummary> list) {
    final sorted = [...list];
    sorted.sort((a, b) {
      final timeCmp = b.updatedAtMs.compareTo(a.updatedAtMs);
      if (timeCmp != 0) return timeCmp;
      return a.sessionId.compareTo(b.sessionId);
    });
    return sorted;
  }

  bool get loading => _loading;
  bool get loadingEvents => _loadingEvents;
  bool get sending => _sending;
  String? get error => _error;
  String? get notice => _notice;

  List<HubWorkspace> get workspaces => _workspaces;
  String? get selectedWorkspace => _selectedWorkspace;
  HubWorkspace? get currentWorkspace {
    final target = _selectedWorkspace;
    if (target == null) return null;
    for (final ws in _workspaces) {
      if (ws.workspace == target) return ws;
    }
    return null;
  }

  List<HubAgent> get agents => _agents;
  HubAgent? get orchestrator {
    for (final a in _agents) {
      if (a.isOrchestrator && !a.isTerminated) return a;
    }
    return currentWorkspace?.orchestrator;
  }

  HubAgent? get activeChatAgent {
    final target = _selectedAgentId;
    if (target != null) {
      for (final a in _agents) {
        if (a.id == target) return a;
      }
    }
    return orchestrator;
  }

  bool get isActiveChatAgentPaused => activeChatAgent?.isPaused == true;
  bool get isActiveChatAgentTerminated => activeChatAgent?.isTerminated == true;

  String? get selectedAgentId => activeChatAgent?.id;

  List<HubAgent> get workers =>
      _agents.where((a) => !a.isOrchestrator).toList(growable: false);

  List<HubWorkspaceSkill> get workspaceSkills => _workspaceSkills;
  List<String> get workspaceFiles => _workspaceFiles;

  List<WorkerTypeSummary> get workerTypes => _workerTypes;
  List<HubRun> get runs => _runs;
  List<HubTask> get tasks => _tasks;
  List<HubNotification> get notifications => _notifications;
  List<HubNotification> get workspaceNotifications {
    final ws = _selectedWorkspace;
    if (ws == null) return _notifications;
    return _notifications
        .where((n) => n.workspace == ws)
        .toList(growable: false);
  }

  int get attentionSyncVersion => _attentionSyncVersion;
  int get allUnreadNotificationCount =>
      _notifications.where((n) => !n.acknowledged).length;

  int get unreadNotificationCount =>
      workspaceNotifications.where((n) => !n.acknowledged).length;

  List<HubThreadSummary> get threads => _threads;
  String? get activeSessionId => _activeSessionId;
  String? get lastCreatedSessionId => _lastCreatedSessionId;
  HubSessionEvents? get activeEvents => _activeEvents;

  List<HubInboxItem> get allInboxItems => _allInboxItems;
  List<HubPermissionRequest> get allPermissionRequests =>
      _allPermissionRequests;
  List<HubEnvRequest> get allEnvRequests => _allEnvRequests;

  List<HubInboxItem> get inboxItems {
    final ws = _selectedWorkspace;
    if (ws == null) return const [];
    return _allInboxItems
        .where((item) => item.workspace.isEmpty || item.workspace == ws)
        .toList(growable: false);
  }

  List<HubPermissionRequest> get permissionRequests {
    final ws = _selectedWorkspace;
    if (ws == null) return const [];
    return _allPermissionRequests
        .where((req) => req.workspace.isEmpty || req.workspace == ws)
        .toList(growable: false);
  }

  List<HubEnvRequest> get envRequests {
    final ws = _selectedWorkspace;
    if (ws == null) return const [];
    return _allEnvRequests
        .where((req) => req.workspace.isEmpty || req.workspace == ws)
        .toList(growable: false);
  }

  List<HubTrigger> get triggers => _triggers;
  List<HubMemory> get memories => _memories;
  List<WorkspaceEnvEntry> get workspaceEnv => _workspaceEnv;
  List<HubWorkspaceBinaryStatus> get workspaceBinaries => _workspaceBinaries;
  List<HubWorkspaceLink> get workspaceLinks => _workspaceLinks;
  List<HubAgentActivity> get activity => _activity;
  HubWorkspaceCatalog? get catalog => _catalog;
  ProvidersCatalog? get providersCatalog => _providersCatalog;

  String? latestRewindTurnId(String sessionId) =>
      client.latestRewindTurnId(sessionId);

  void showError(String message) {
    _error = message;
    _notice = null;
    _notify();
  }

  void showNotice(String message) {
    _notice = message;
    _error = null;
    _notify();
  }

  void dismissError() {
    if (_error == null) return;
    _error = null;
    _notify();
  }

  void dismissNotice() {
    if (_notice == null) return;
    _notice = null;
    _notify();
  }

  void _clearWorkspaceScopedState() {
    _workspaceEpoch++;
    _agentEpoch++;
    _sessionLoadSeq++;
    _threadEpoch++;
    _agents = const [];
    _workerTypes = const [];
    _runs = const [];
    _tasks = const [];
    _triggers = const [];
    _memories = const [];
    _memoriesByScope.clear();
    _activeMemoryScope = 'workspace';
    _agentThreads.clear();
    _workspaceEnv = const [];
    _workspaceBinaries = const [];
    _workspaceSkills = const [];
    _workspaceFiles = const [];
    _activity = const [];
    _catalog = null;
    _workerTranscripts.clear();
    _loadingWorkerSessions.clear();
    _sessionSeenWorkerIds.clear();
    _pendingSessionIds.clear();
    _loadingEvents = false;
    _userStartedDraft = false;
  }

  Future<void> selectChatAgent(String agentId) async {
    if (_selectedAgentId == agentId) return;
    final ws = _selectedWorkspace;
    final wsEpoch = _workspaceEpoch;
    final agentEpoch = ++_agentEpoch;
    _selectedAgentId = agentId;
    _activeSessionId = null;
    _lastCreatedSessionId = null;
    _activeEvents = null;
    _userStartedDraft = false;
    _threads = _agentThreads[agentId] ?? const [];
    _sessionSeenWorkerIds.clear();
    _notify();
    try {
      final threadList = _sortedThreads(await client.listAgentThreads(agentId));
      if (_disposed ||
          wsEpoch != _workspaceEpoch ||
          agentEpoch != _agentEpoch ||
          ws != _selectedWorkspace) {
        return;
      }
      _agentThreads[agentId] = threadList;
      _threads = threadList;
      if (ws != null && agentId == orchestrator?.id) {
        _workspaceThreads[ws] = threadList;
      }
      if (threadList.isNotEmpty) {
        _activeSessionId = threadList.first.sessionId;
        await _loadActiveSessionEvents(_activeSessionId!);
      }
      _notify();
    } catch (err) {
      if (_disposed ||
          wsEpoch != _workspaceEpoch ||
          agentEpoch != _agentEpoch) {
        return;
      }
      _error = formatApiError(err);
      _notify();
    }
  }

  int get totalAttentionCount =>
      _allInboxItems.length +
      _allPermissionRequests.length +
      _allEnvRequests.length;

  List<HubAgent> get activeWorkers {
    return _agents
        .where((a) {
          if (a.isOrchestrator || a.isTerminated) return false;
          final run = latestRunForAgent(a.id);
          return run != null && run.isActive;
        })
        .toList(growable: false);
  }

  void _trackActiveWorkers() {
    for (final agent in _agents) {
      if (!agent.isOrchestrator && !agent.isTerminated) {
        _sessionSeenWorkerIds.add(agent.id);
      }
    }
  }

  List<HubAgent> get chatWorkers {
    int priorityOf(HubAgent a) {
      final runState = (latestRunForAgent(a.id)?.state ?? a.state)
          .toLowerCase();
      if (runState == 'parked' ||
          runState == 'failed' ||
          runState == 'interrupted') {
        return 0;
      }
      if (latestRunForAgent(a.id)?.isActive == true ||
          runState == 'running' ||
          runState == 'queued' ||
          runState == 'active') {
        return 1;
      }
      if (a.isPaused || runState == 'paused') return 2;
      return 3;
    }

    final list = _agents
        .where((a) {
          if (a.isOrchestrator || a.isTerminated) return false;
          final run = latestRunForAgent(a.id);
          final runState = (run?.state ?? a.state).toLowerCase();
          if (runState == 'terminated' ||
              runState == 'cancelled' ||
              runState == 'done') {
            return false;
          }
          return priorityOf(a) < 3;
        })
        .toList(growable: false);
    final sorted = [...list];
    sorted.sort((a, b) {
      final pCmp = priorityOf(a).compareTo(priorityOf(b));
      if (pCmp != 0) return pCmp;
      final aTime = latestRunForAgent(a.id)?.startedAtMs ?? 0;
      final bTime = latestRunForAgent(b.id)?.startedAtMs ?? 0;
      return bTime.compareTo(aTime);
    });
    return sorted;
  }

  HubRun? latestRunForAgent(String agentId) {
    HubRun? latest;
    for (final run in _runs) {
      if (run.agentId != agentId) continue;
      if (latest == null || run.startedAtMs >= latest.startedAtMs) {
        latest = run;
      }
    }
    return latest;
  }

  bool get isSecretaryRunning {
    final sid = _activeSessionId;
    if (sid != null) {
      return isSessionRunning(sid);
    }
    final events = _activeEvents;
    return events != null &&
        (events.status == 'running' || events.streamingText.isNotEmpty);
  }

  List<HubRun> get activeQueuedRuns {
    final sid = _activeSessionId;
    final agentId = activeChatAgent?.id;
    final queued = _runs
        .where((r) {
          if (r.state != 'queued') return false;
          if (sid != null) return r.sessionId == sid;
          return agentId != null && r.agentId == agentId;
        })
        .toList(growable: false);
    queued.sort((a, b) => a.startedAtMs.compareTo(b.startedAtMs));
    return queued;
  }

  bool isSessionRunning(String sessionId) {
    if (_runs.any((r) => r.sessionId == sessionId && r.isActive)) {
      return true;
    }
    if (sessionId == _activeSessionId) {
      final events = _activeEvents;
      if (events != null &&
          (events.status == 'running' || events.streamingText.isNotEmpty)) {
        return true;
      }
    }
    return false;
  }

  HubSessionEvents? workerTranscript(String sessionId) =>
      _workerTranscripts[sessionId];

  bool isWorkerTranscriptLoading(String sessionId) =>
      _loadingWorkerSessions.contains(sessionId);

  Future<void> initialize() async {
    _subscribeSse();
    unawaited(loadProviders());
    await refreshWorkspaces();
  }

  void _subscribeSse() {
    _sseSub?.cancel();
    _sseSub = client
        .subscribeEvents(
          onOpen: (isReconnect) {
            if (isReconnect && !_disposed) {
              unawaited(refreshWorkspaces(isBackground: true));
            }
          },
        )
        .listen(
          _handleSseEvent,
          onError: (Object err) {
            if (_disposed) return;
            final text = err.toString();
            if (text.contains('401') || text.contains('403')) {
              _error = formatApiError(err);
              _notify();
            }
          },
          onDone: () {
            if (_disposed) return;
          },
        );
  }

  void _handleSseEvent(SseEvent event) {
    if (_disposed) return;
    final json = event.tryDecodeJson();
    if (json == null) return;
    final type = json['type']?.toString();
    if (type == null || type.isEmpty) return;
    final rawData = json['data'];
    final data = rawData is Map ? rawData : null;

    switch (type) {
      case 'workspace_updated':
      case 'workspace_removed':
      case 'resync_required':
        _pendingRefreshes.add(_HubRefreshTopic.workspaces);
      case 'providers_updated':
        _pendingRefreshes.add(_HubRefreshTopic.providers);
      case 'agent_updated':
      case 'agent_deleted':
        _pendingRefreshes.add(_HubRefreshTopic.agents);
      case 'run_updated':
        _pendingRefreshes.add(_HubRefreshTopic.runs);
      case 'task_updated':
        _pendingRefreshes.add(_HubRefreshTopic.tasks);
      case 'trigger_updated':
      case 'trigger_deleted':
        _pendingRefreshes.add(_HubRefreshTopic.triggers);
      case 'notification_added':
      case 'notification_acked':
      case 'notifications_acked':
      case 'notification_dismissed':
      case 'notifications_cleared':
        _pendingRefreshes.add(_HubRefreshTopic.notifications);
      case 'inbox_updated':
        _pendingRefreshes.add(_HubRefreshTopic.attention);
      case 'session_updated':
        final sid = data?['session_id']?.toString();
        if (sid != null && sid.isNotEmpty) {
          _pendingSessionIds.add(sid);
        }
      case 'agent_activity':
        _pendingRefreshes.add(_HubRefreshTopic.activity);
      case 'workspace_links_updated':
        _pendingRefreshes.add(_HubRefreshTopic.links);
      case 'mcp_oauth_pending':
        _pendingRefreshes.add(_HubRefreshTopic.catalog);
        final serverName =
            data?['server']?.toString() ??
            data?['name']?.toString() ??
            'MCP server';
        _notice =
            'Complete OAuth sign-in for $serverName in Workspace Settings.';
        _notify();
      case 'mcp_oauth_resolved':
        _pendingRefreshes.add(_HubRefreshTopic.catalog);
        final serverName =
            data?['server']?.toString() ?? data?['name']?.toString() ?? '';
        final status = data?['status']?.toString() ?? 'completed';
        if (serverName.isNotEmpty) {
          _mcpOAuthResolvedSeq[serverName] =
              (_mcpOAuthResolvedSeq[serverName] ?? 0) + 1;
          _mcpOAuthResolvedStatus[serverName] = status;
        }
        final displayName = serverName.isNotEmpty ? serverName : 'MCP server';
        _notice = switch (status) {
          'completed' => 'Connected MCP server "$displayName".',
          'failed' => 'OAuth sign-in failed for "$displayName".',
          'cleared' => 'Cleared auth for "$displayName".',
          _ => 'MCP OAuth updated for $displayName.',
        };
        _notify();
        unawaited(_refreshCatalogAndEnv());
      default:
        return;
    }

    _sseDebounceTimer ??= Timer(
      const Duration(milliseconds: 180),
      _flushSseRefresh,
    );
  }

  void _flushSseRefresh() {
    _sseDebounceTimer = null;
    if (_disposed) return;

    final pending = Set<_HubRefreshTopic>.from(_pendingRefreshes);
    final sessionIds = Set<String>.from(_pendingSessionIds);
    _pendingRefreshes.clear();
    _pendingSessionIds.clear();

    final refreshWs = pending.contains(_HubRefreshTopic.workspaces);
    final refreshRuns = pending.contains(_HubRefreshTopic.runs);

    if (pending.contains(_HubRefreshTopic.providers)) {
      unawaited(loadProviders());
    }
    if (pending.contains(_HubRefreshTopic.links)) {
      unawaited(loadWorkspaceLinks());
    }
    if (pending.contains(_HubRefreshTopic.activity)) {
      unawaited(loadActivity());
    }
    if (pending.contains(_HubRefreshTopic.catalog)) {
      unawaited(_refreshCatalogAndEnv());
    }
    if (refreshWs) {
      unawaited(refreshWorkspaces(isBackground: true));
      for (final sid in sessionIds) {
        if (_workerTranscripts.containsKey(sid)) {
          unawaited(loadWorkerTranscript(sid));
        }
      }
      return;
    }
    if (refreshRuns) {
      unawaited(_refreshRunsAndTranscripts());
    }
    if (pending.contains(_HubRefreshTopic.agents)) {
      unawaited(_refreshAgentsAndWorkerTypes());
    }
    if (pending.contains(_HubRefreshTopic.attention)) {
      unawaited(_refreshAttention());
    } else if (pending.contains(_HubRefreshTopic.notifications)) {
      unawaited(_refreshNotifications());
    }
    if (pending.contains(_HubRefreshTopic.triggers)) {
      unawaited(_refreshTriggers());
    }
    if (pending.contains(_HubRefreshTopic.tasks)) {
      unawaited(_refreshTasks());
    }
    if (!refreshRuns && sessionIds.isNotEmpty) {
      final activeSid = _activeSessionId;
      if (activeSid != null && sessionIds.contains(activeSid)) {
        unawaited(_loadActiveSessionEvents(activeSid, isBackground: true));
      }
      unawaited(_refreshActiveThreads());
      for (final sid in sessionIds) {
        if (_workerTranscripts.containsKey(sid)) {
          unawaited(loadWorkerTranscript(sid));
        }
      }
    }
  }

  Future<void> _refreshCatalogAndEnv() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final results = await Future.wait([
        client.fetchWorkspaceCatalog(ws),
        _safeFetch(() => client.listWorkspaceEnv(ws), _workspaceEnv),
        _safeFetch(() => client.listWorkspaceBinaries(ws), _workspaceBinaries),
      ]);
      if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
        return;
      }
      _catalog = results[0] as HubWorkspaceCatalog;
      _workspaceEnv = results[1] as List<WorkspaceEnvEntry>;
      _workspaceBinaries = results[2] as List<HubWorkspaceBinaryStatus>;
      _notify();
    } catch (_) {}
  }

  Future<void> refreshWorkspaces({bool isBackground = false}) async {
    final seq = ++_workspacesRefreshSeq;
    final prevWorkspace = _selectedWorkspace;
    if (!isBackground) {
      _loading = _workspaces.isEmpty;
      _error = null;
      _notify();
    }
    try {
      final list = await client.listWorkspaces();
      if (_disposed || seq != _workspacesRefreshSeq) return;
      _workspaces = list;
      final validWorkspaces = list.map((w) => w.workspace).toSet();
      _workspaceThreads.removeWhere((key, _) => !validWorkspaces.contains(key));
      var workspaceChanged = false;
      if (_selectedWorkspace == null && list.isNotEmpty) {
        _selectedWorkspace = list.first.workspace;
        workspaceChanged = true;
      } else if (_selectedWorkspace != null &&
          !list.any((w) => w.workspace == _selectedWorkspace)) {
        _selectedWorkspace = list.isNotEmpty ? list.first.workspace : null;
        _selectedAgentId = null;
        _activeSessionId = null;
        _activeEvents = null;
        _clearWorkspaceScopedState();
        workspaceChanged = true;
      } else if (_selectedWorkspace != prevWorkspace) {
        workspaceChanged = true;
      }
      final threadEntries = await Future.wait([
        for (final ws in list)
          if (ws.orchestrator?.id.isNotEmpty == true)
            _safeFetch(
              () => client.listAgentThreads(ws.orchestrator!.id),
              _workspaceThreads[ws.workspace] ?? const <HubThreadSummary>[],
            ).then(
              (threads) => MapEntry(ws.workspace, _sortedThreads(threads)),
            ),
      ]);
      if (_disposed || seq != _workspacesRefreshSeq) return;
      for (final entry in threadEntries) {
        _workspaceThreads[entry.key] = entry.value;
      }
      final currentAgent = activeChatAgent;
      if (workspaceChanged ||
          currentAgent == null ||
          currentAgent.isOrchestrator) {
        _threads = _selectedWorkspace != null
            ? (_workspaceThreads[_selectedWorkspace!] ?? const [])
            : const [];
      }
      _loading = false;
      _notify();
      if (_selectedWorkspace != null) {
        await refreshCurrentWorkspace(
          autoSelectFirstThread: _activeSessionId == null && !_userStartedDraft,
          isBackground: isBackground,
        );
      } else {
        await _refreshAttention();
      }
    } catch (err) {
      if (_disposed || seq != _workspacesRefreshSeq) return;
      _loading = false;
      if (!isBackground) {
        _error = formatApiError(err);
      }
      _notify();
    }
  }

  Future<void> selectWorkspace(String workspace) async {
    if (_selectedWorkspace == workspace) return;
    _selectedWorkspace = workspace;
    _selectedAgentId = null;
    _activeSessionId = null;
    _lastCreatedSessionId = null;
    _activeEvents = null;
    _threads = _workspaceThreads[workspace] ?? const [];
    _clearWorkspaceScopedState();
    _notify();
    await refreshCurrentWorkspace();
  }

  Future<void> selectWorkspaceThread(
    String workspace,
    String sessionId, {
    String? agentId,
  }) async {
    final targetAgentId = (agentId != null && agentId.isNotEmpty)
        ? agentId
        : orchestrator?.id;
    if (_selectedWorkspace == workspace) {
      final isOrch = targetAgentId == null || targetAgentId == orchestrator?.id;
      final desiredAgentId = isOrch ? null : targetAgentId;
      if (_selectedAgentId != desiredAgentId) {
        _agentEpoch++;
        _selectedAgentId = desiredAgentId;
        _threads = isOrch
            ? (_workspaceThreads[workspace] ?? const [])
            : const [];
        _activeEvents = null;
      }
      _activeSessionId = sessionId;
      _lastCreatedSessionId = null;
      if (_activeEvents?.sessionId != sessionId) {
        _activeEvents = null;
        _loadingEvents = true;
      }
      _userStartedDraft = false;
      _sessionSeenWorkerIds.clear();
      _ackNotificationsForSession(
        sessionId,
        agentId: desiredAgentId ?? targetAgentId,
      );
      _notify();
      if (desiredAgentId != null) {
        final wsEpoch = _workspaceEpoch;
        final agentEpoch = _agentEpoch;
        final list = await _safeFetch(
          () => client.listAgentThreads(desiredAgentId),
          const <HubThreadSummary>[],
        );
        if (!_disposed &&
            wsEpoch == _workspaceEpoch &&
            agentEpoch == _agentEpoch &&
            _selectedWorkspace == workspace) {
          final sorted = _sortedThreads(list);
          _agentThreads[desiredAgentId] = sorted;
          _threads = sorted;
          _notify();
        }
      }
      await _loadActiveSessionEvents(sessionId);
      return;
    }
    String? targetOrchId;
    for (final ws in _workspaces) {
      if (ws.workspace == workspace) {
        targetOrchId = ws.orchestrator?.id;
        break;
      }
    }
    final isTargetOrch =
        agentId == null || agentId.isEmpty || agentId == targetOrchId;
    _selectedWorkspace = workspace;
    _selectedAgentId = isTargetOrch ? null : agentId;
    _activeSessionId = sessionId;
    _lastCreatedSessionId = null;
    _userStartedDraft = false;
    _activeEvents = null;
    _threads = isTargetOrch
        ? (_workspaceThreads[workspace] ?? const [])
        : const [];
    _clearWorkspaceScopedState();
    _notify();
    await refreshCurrentWorkspace(autoSelectFirstThread: false);
    _ackNotificationsForSession(sessionId, agentId: agentId);
  }

  Future<void> startNewChatInWorkspace(String workspace) async {
    await createNewChat(workspace: workspace);
  }

  Future<T> _safeFetch<T>(Future<T> Function() fn, T fallback) async {
    try {
      return await fn();
    } catch (_) {
      return fallback;
    }
  }

  Future<void> refreshCurrentWorkspace({
    bool autoSelectFirstThread = true,
    bool isBackground = false,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null || ws.isEmpty) return;
    final wsEpoch = _workspaceEpoch;
    final memScope = _activeMemoryScope;
    final errors = <String>[];
    Future<T> tracked<T>(Future<T> Function() fn, T fallback) async {
      try {
        return await fn();
      } catch (err) {
        errors.add(formatApiError(err));
        return fallback;
      }
    }

    final results = await Future.wait([
      tracked(
        () => client.listAgents(workspace: ws, includeTerminated: true),
        const <HubAgent>[],
      ),
      _safeFetch(() => client.listWorkerTypes(ws), const <WorkerTypeSummary>[]),
      _safeFetch(() => client.listRuns(workspace: ws), const <HubRun>[]),
      tracked(() => client.listInbox(), _allInboxItems),
      tracked(() => client.listPermissionRequests(), _allPermissionRequests),
      tracked(() => client.listEnvRequests(), _allEnvRequests),
      _safeFetch(
        () => client.listTriggers(workspace: ws),
        const <HubTrigger>[],
      ),
      _safeFetch(() => client.listTasks(workspace: ws), const <HubTask>[]),
      _safeFetch(() => client.listNotifications(), const <HubNotification>[]),
      _safeFetch<HubWorkspaceCatalog?>(
        () => client.fetchWorkspaceCatalog(ws),
        null,
      ),
      _safeFetch(
        () => client.listMemories(ws, scope: memScope),
        _memoriesByScope[memScope] ?? const <HubMemory>[],
      ),
      _safeFetch(() => client.listWorkspaceEnv(ws), _workspaceEnv),
      _safeFetch(() => client.listWorkspaceSkills(ws), _workspaceSkills),
      _safeFetch(
        () => client.listWorkspaceFiles(workspace: ws, limit: 200),
        _workspaceFiles,
      ),
      _safeFetch(() => client.listWorkspaceBinaries(ws), _workspaceBinaries),
    ]);
    if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
      return;
    }
    _agents = results[0] as List<HubAgent>;
    _trackActiveWorkers();
    _workerTypes = results[1] as List<WorkerTypeSummary>;
    _runs = results[2] as List<HubRun>;
    _allInboxItems = results[3] as List<HubInboxItem>;
    _allPermissionRequests = (results[4] as List<HubPermissionRequest>)
        .where((r) => r.isPending)
        .toList(growable: false);
    _allEnvRequests = (results[5] as List<HubEnvRequest>)
        .where((r) => r.isPending)
        .toList(growable: false);
    _attentionSyncVersion++;
    _triggers = results[6] as List<HubTrigger>;
    _tasks = results[7] as List<HubTask>;
    _notifications = results[8] as List<HubNotification>;
    final fetchedCatalog = results[9] as HubWorkspaceCatalog?;
    if (fetchedCatalog != null) _catalog = fetchedCatalog;
    final scopedMemories = results[10] as List<HubMemory>;
    _memoriesByScope[memScope] = scopedMemories;
    if (_activeMemoryScope == memScope || _memories.isEmpty) {
      _memories = scopedMemories;
    }
    _workspaceEnv = results[11] as List<WorkspaceEnvEntry>;
    _workspaceSkills = results[12] as List<HubWorkspaceSkill>;
    _workspaceFiles = results[13] as List<String>;
    _workspaceBinaries = results[14] as List<HubWorkspaceBinaryStatus>;
    if (!isBackground) {
      _error = errors.isEmpty ? null : errors.first;
    } else if (errors.isNotEmpty) {
      _error ??= errors.first;
    }
    _notify();

    final threadEpoch = ++_threadEpoch;
    final threadFetches = await Future.wait([
      for (final agent in _agents)
        _safeFetch(
          () => client.listAgentThreads(agent.id),
          _agentThreads[agent.id] ?? const <HubThreadSummary>[],
        ).then((list) => MapEntry(agent, _sortedThreads(list))),
    ]);
    if (_disposed ||
        wsEpoch != _workspaceEpoch ||
        threadEpoch != _threadEpoch ||
        ws != _selectedWorkspace) {
      return;
    }
    for (final entry in threadFetches) {
      _agentThreads[entry.key.id] = entry.value;
      if (entry.key.isOrchestrator && !entry.key.isTerminated) {
        _workspaceThreads[ws] = entry.value;
      }
    }

    final chatAgent = activeChatAgent;
    if (chatAgent != null) {
      final threadList =
          _agentThreads[chatAgent.id] ?? const <HubThreadSummary>[];
      _threads = threadList;
      if (chatAgent.isOrchestrator) {
        _workspaceThreads[ws] = threadList;
      }
      if (_activeSessionId != null &&
          threadList.isNotEmpty &&
          !threadList.any((t) => t.sessionId == _activeSessionId)) {
        _activeSessionId = null;
        _activeEvents = null;
      }
      if (autoSelectFirstThread &&
          !_userStartedDraft &&
          _activeSessionId == null &&
          threadList.isNotEmpty) {
        _activeSessionId = threadList.first.sessionId;
      }
      _notify();
      if (_activeSessionId != null) {
        await _loadActiveSessionEvents(
          _activeSessionId!,
          isBackground: isBackground,
        );
      }
    }
  }

  Future<void> _refreshAgentsAndWorkerTypes() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final results = await Future.wait([
        client.listAgents(workspace: ws, includeTerminated: true),
        client.listWorkerTypes(ws),
      ]);
      if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
        return;
      }
      _agents = results[0] as List<HubAgent>;
      _trackActiveWorkers();
      _workerTypes = results[1] as List<WorkerTypeSummary>;
      _notify();
    } catch (_) {}
  }

  Future<void> _refreshRunsAndTranscripts() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final results = await Future.wait([
        client.listRuns(workspace: ws),
        client.listAgents(workspace: ws, includeTerminated: true),
        client.listInbox(),
      ]);
      if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
        return;
      }
      _runs = results[0] as List<HubRun>;
      _agents = results[1] as List<HubAgent>;
      _trackActiveWorkers();
      _allInboxItems = results[2] as List<HubInboxItem>;
      _notify();
      if (_activeSessionId != null) {
        await _loadActiveSessionEvents(_activeSessionId!, isBackground: true);
      }
      await _refreshActiveThreads();
      for (final sid in _workerTranscripts.keys.toList(growable: false)) {
        try {
          final updated = await client.fetchSessionEvents(sid);
          if (_disposed || wsEpoch != _workspaceEpoch) return;
          if (_workerTranscripts.containsKey(sid)) {
            _workerTranscripts[sid] = updated;
          }
        } catch (_) {}
      }
      if (!_disposed && wsEpoch == _workspaceEpoch) {
        _notify();
      }
    } catch (_) {}
  }

  Future<void> _refreshActiveThreads() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    final agentEpoch = _agentEpoch;
    final orchId = orchestrator?.id;
    final selectedAgent = _selectedAgentId;
    try {
      var changed = false;
      bool threadsDiffer(List<HubThreadSummary> a, List<HubThreadSummary> b) {
        if (a.length != b.length) return true;
        for (var i = 0; i < a.length; i++) {
          if (a[i].sessionId != b[i].sessionId ||
              a[i].title != b[i].title ||
              a[i].updatedAtMs != b[i].updatedAtMs) {
            return true;
          }
        }
        return false;
      }

      if (orchId != null && orchId.isNotEmpty) {
        final next = _sortedThreads(
          await _safeFetch(
            () => client.listAgentThreads(orchId),
            _workspaceThreads[ws] ?? const <HubThreadSummary>[],
          ),
        );
        if (_disposed ||
            wsEpoch != _workspaceEpoch ||
            ws != _selectedWorkspace) {
          return;
        }
        final prevWs = _workspaceThreads[ws] ?? const <HubThreadSummary>[];
        if (threadsDiffer(prevWs, next)) {
          _workspaceThreads[ws] = next;
          changed = true;
        }
        if ((selectedAgent == null || selectedAgent == orchId) &&
            agentEpoch == _agentEpoch &&
            threadsDiffer(_threads, next)) {
          _threads = next;
          changed = true;
        }
      }
      if (selectedAgent != null &&
          selectedAgent.isNotEmpty &&
          selectedAgent != orchId) {
        final next = _sortedThreads(
          await _safeFetch(
            () => client.listAgentThreads(selectedAgent),
            _threads,
          ),
        );
        if (_disposed ||
            wsEpoch != _workspaceEpoch ||
            agentEpoch != _agentEpoch ||
            ws != _selectedWorkspace ||
            _selectedAgentId != selectedAgent) {
          return;
        }
        if (threadsDiffer(_threads, next)) {
          _threads = next;
          changed = true;
        }
      }
      if (changed) _notify();
    } catch (_) {}
  }

  Future<void> _refreshAttention() async {
    final seq = ++_attentionRefreshSeq;
    try {
      final results = await Future.wait([
        _safeFetch(() => client.listInbox(), _allInboxItems),
        _safeFetch(
          () => client.listPermissionRequests(),
          _allPermissionRequests,
        ),
        _safeFetch(() => client.listEnvRequests(), _allEnvRequests),
        _safeFetch(() => client.listNotifications(), _notifications),
      ]);
      if (_disposed || seq != _attentionRefreshSeq) {
        return;
      }
      _allInboxItems = results[0] as List<HubInboxItem>;
      _allPermissionRequests = (results[1] as List<HubPermissionRequest>)
          .where((r) => r.isPending)
          .toList(growable: false);
      _allEnvRequests = (results[2] as List<HubEnvRequest>)
          .where((r) => r.isPending)
          .toList(growable: false);
      _attentionSyncVersion++;
      _notifications = results[3] as List<HubNotification>;
      _notify();
    } catch (_) {}
  }

  Future<void> _refreshTriggers() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final next = await client.listTriggers(workspace: ws);
      if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
        return;
      }
      _triggers = next;
      _notify();
    } catch (_) {}
  }

  Future<void> _refreshTasks() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final next = await client.listTasks(workspace: ws);
      if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
        return;
      }
      _tasks = next;
      _notify();
    } catch (_) {}
  }

  Future<void> _refreshNotifications() async {
    try {
      final next = await client.listNotifications();
      if (_disposed) return;
      _notifications = next;
      _notify();
    } catch (_) {}
  }

  Future<void> selectThread(String sessionId) async {
    _activeSessionId = sessionId;
    _lastCreatedSessionId = null;
    if (_activeEvents?.sessionId != sessionId) {
      _activeEvents = null;
      _loadingEvents = true;
    }
    _userStartedDraft = false;
    _sessionSeenWorkerIds.clear();
    _ackNotificationsForSession(sessionId, agentId: activeChatAgent?.id);
    _notify();
    await _loadActiveSessionEvents(sessionId);
  }

  void startNewChat({bool forOrchestrator = false}) {
    final targetAgentId = forOrchestrator
        ? null
        : (activeChatAgent?.isTerminated == true ? null : _selectedAgentId);
    unawaited(createNewChat(agentId: targetAgentId));
  }

  Future<HubThreadSummary?> createNewChat({
    String? workspace,
    String? agentId,
  }) async {
    final targetWs = workspace ?? _selectedWorkspace;
    if (targetWs == null || targetWs.isEmpty) {
      _error = 'Create or select a workspace first.';
      _notify();
      return null;
    }
    if (_selectedWorkspace != targetWs) {
      _selectedWorkspace = targetWs;
      _selectedAgentId = null;
      _activeSessionId = null;
      _activeEvents = null;
      _threads = _workspaceThreads[targetWs] ?? const [];
      _clearWorkspaceScopedState();
      _notify();
      await refreshCurrentWorkspace(autoSelectFirstThread: false);
    }

    final wsEpoch = _workspaceEpoch;
    _error = null;
    try {
      HubAgent? target;
      final explicitAgentId = (agentId != null && agentId.isNotEmpty)
          ? agentId
          : null;
      if (explicitAgentId != null) {
        for (final a in _agents) {
          if (a.id == explicitAgentId) {
            target = a;
            break;
          }
        }
      }
      final wantsOrchestrator = target == null || target.isOrchestrator;
      if (wantsOrchestrator) {
        target = orchestrator;
        if (target == null || target.isPaused || target.isTerminated) {
          final ensured = await client.ensureWorkspaceOrchestrator(targetWs);
          if (_disposed || wsEpoch != _workspaceEpoch) return null;
          target = ensured;
          final idx = _agents.indexWhere((a) => a.id == ensured.id);
          if (idx == -1) {
            _agents = [ensured, ..._agents];
          } else {
            final next = [..._agents];
            next[idx] = ensured;
            _agents = next;
          }
        }
      } else if (target.isTerminated) {
        _error =
            'Worker "${target.name}" is stopped. Spawn a new helper to chat.';
        _notify();
        return null;
      } else if (target.isPaused) {
        await client.resumeAgent(target.id);
        await _refreshAgentsAndWorkerTypes();
        if (_disposed || wsEpoch != _workspaceEpoch) return null;
      }

      final created = await client.createAgentThread(target.id);
      if (_disposed || wsEpoch != _workspaceEpoch) return null;

      _userStartedDraft = false;
      _selectedAgentId = target.isOrchestrator ? null : target.id;
      final existing = _agentThreads[target.id] ?? const <HubThreadSummary>[];
      final nextThreads = _sortedThreads([
        created,
        ...existing.where((t) => t.sessionId != created.sessionId),
      ]);
      _agentThreads[target.id] = nextThreads;
      if (target.isOrchestrator) {
        _workspaceThreads[targetWs] = nextThreads;
      }
      _threads = nextThreads;
      _activeSessionId = created.sessionId;
      _lastCreatedSessionId = created.sessionId;
      _activeEvents = HubSessionEvents(
        sessionId: created.sessionId,
        provider: created.provider ?? target.provider,
        model: created.model ?? target.model,
        effort: created.effort ?? target.effort,
        temperature: created.temperature ?? target.temperature,
        approvalMode: created.approvalMode ?? target.approvalMode,
      );
      _composerFocusTick++;
      _notify();
      return created;
    } catch (err) {
      if (_disposed || wsEpoch != _workspaceEpoch) return null;
      _error = formatApiError(err);
      _notify();
      return null;
    }
  }

  Future<HubAgent?> ensureOrchestrator() async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    try {
      final agent = await client.ensureWorkspaceOrchestrator(ws);
      await refreshCurrentWorkspace(autoSelectFirstThread: false);
      _notice = 'Assistant "${agent.name}" is ready.';
      _notify();
      return agent;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return null;
    }
  }

  Future<HubAgent?> spawnAndSelectWorker(
    String workerType, {
    bool createThread = true,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    final wsEpoch = _workspaceEpoch;
    try {
      final worker = await client.spawnWorker(
        workspace: ws,
        workerType: workerType,
      );
      if (_disposed || wsEpoch != _workspaceEpoch) return null;
      _agents = [..._agents.where((a) => a.id != worker.id), worker];
      _sessionSeenWorkerIds.add(worker.id);
      _selectedAgentId = worker.id;
      _activeSessionId = null;
      _activeEvents = null;
      _threads = const [];
      _notify();
      if (createThread) {
        await createNewChat(workspace: ws, agentId: worker.id);
      }
      await _refreshAgentsAndWorkerTypes();
      return worker;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return null;
    }
  }

  Future<bool> updateAgentBehavior(
    String agentId, {
    String? instructions,
    bool updateInstructions = false,
    String? provider,
    bool updateProvider = false,
    String? model,
    bool updateModel = false,
    String? effort,
    bool updateEffort = false,
    double? temperature,
    bool updateTemperature = false,
    String? approvalMode,
    String? toolProfile,
    String? workspaceIsolation,
    String? notifyManager,
    double? maxCostUsd,
    bool updateMaxCostUsd = false,
    int? maxSessionTokens,
    bool updateMaxSessionTokens = false,
    int? maxConcurrency,
    bool updateMaxConcurrency = false,
    int? runDeadlineSecs,
    bool updateRunDeadlineSecs = false,
  }) async {
    final wsEpoch = _workspaceEpoch;
    final patch = <String, dynamic>{
      if (updateInstructions)
        'instructions': (instructions?.trim().isNotEmpty == true)
            ? instructions!.trim()
            : null,
      if (updateProvider)
        'provider': (provider?.trim().isNotEmpty == true)
            ? provider!.trim()
            : null,
      if (updateModel)
        'model': (model?.trim().isNotEmpty == true) ? model!.trim() : null,
      if (updateEffort)
        'effort': (effort?.trim().isNotEmpty == true) ? effort!.trim() : null,
      if (updateTemperature) 'temperature': temperature,
      'approval_mode': ?approvalMode,
      'tool_profile': ?toolProfile,
      'workspace_isolation': ?workspaceIsolation,
      'notify_manager': ?notifyManager,
      if (updateMaxCostUsd) 'max_cost_usd': maxCostUsd,
      if (updateMaxSessionTokens) 'max_session_tokens': maxSessionTokens,
      if (updateMaxConcurrency) 'max_concurrency': maxConcurrency,
      if (updateRunDeadlineSecs && runDeadlineSecs != null)
        'run_deadline_secs': runDeadlineSecs,
    };
    try {
      final updated = await client.updateAgent(agentId, patch);
      if (_disposed || wsEpoch != _workspaceEpoch) return true;
      _agents = [for (final a in _agents) a.id == updated.id ? updated : a];
      if (_activeSessionId != null && activeChatAgent?.id == updated.id) {
        await _loadActiveSessionEvents(_activeSessionId!);
      }
      _notice = 'Saved behaviors for "${updated.name}".';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> saveWorkerTypePrompt(
    String workerType,
    String? instructions, {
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
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.saveWorkerTypePrompt(
        workspace: ws,
        workerType: workerType,
        instructions: instructions,
        updateInstructions: updateInstructions,
        updateConfig: updateConfig,
        resetConfig: resetConfig,
        provider: provider,
        model: model,
        effort: effort,
        temperature: temperature,
        toolProfile: toolProfile,
        approvalMode: approvalMode,
        workspaceIsolation: workspaceIsolation,
        notifyManager: notifyManager,
      );
      if (_disposed || wsEpoch != _workspaceEpoch) return true;
      _workerTypes = updated;
      _notice = resetConfig
          ? 'Reset defaults for $workerType.'
          : 'Saved default configuration for $workerType.';
      _notify();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<bool> applySkillToActiveSession(String skillName) async {
    final trimmed = skillName.trim();
    if (trimmed.isEmpty) {
      showError('Skill name is required.');
      return false;
    }
    var sid = _activeSessionId;
    if (sid == null) {
      final created = await createNewChat(
        agentId: activeChatAgent?.isTerminated == true ? null : selectedAgentId,
      );
      if (created == null) return false;
      sid = created.sessionId;
    }
    try {
      await client.applySessionSkill(sid, trimmed);
      await _loadActiveSessionEvents(sid, isBackground: true);
      showNotice('Loaded skill @$trimmed');
      return true;
    } catch (err) {
      showError(formatApiError(err));
      return false;
    }
  }

  Future<void> _loadActiveSessionEvents(
    String sessionId, {
    bool isBackground = false,
  }) async {
    final wsEpoch = _workspaceEpoch;
    final seq = ++_sessionLoadSeq;
    if (!isBackground) {
      _loadingEvents = true;
      _notify();
    }
    try {
      final events = await client.fetchSessionEvents(sessionId);
      if (_disposed ||
          wsEpoch != _workspaceEpoch ||
          seq != _sessionLoadSeq ||
          _activeSessionId != sessionId) {
        return;
      }
      final prev = _activeEvents;
      if (prev != null &&
          prev.sessionId == sessionId &&
          prev.entries.length > events.entries.length &&
          events.hasMore &&
          events.nextBefore != null) {
        final existingCount = prev.entries.length - events.entries.length;
        if (existingCount > 0) {
          final merged = [
            ...prev.entries.sublist(0, existingCount),
            ...events.entries,
          ];
          _activeEvents = HubSessionEvents(
            sessionId: events.sessionId,
            live: events.live,
            status: events.status,
            provider: events.provider,
            model: events.model,
            effort: events.effort,
            temperature: events.temperature,
            approvalMode: events.approvalMode,
            entries: merged,
            streamingText: events.streamingText,
            streamingReasoning: events.streamingReasoning,
            activeTool: events.activeTool,
            totalEntries: events.totalEntries,
            hasMore: events.totalEntries > merged.length,
            nextBefore: events.nextBefore,
            loopState: events.loopState,
            usage: events.usage,
            context: events.context,
            metrics: events.metrics,
          );
        } else {
          _activeEvents = events;
        }
      } else {
        _activeEvents = events;
      }
      _loadingEvents = false;
      _notify();
    } catch (err) {
      if (_disposed ||
          wsEpoch != _workspaceEpoch ||
          seq != _sessionLoadSeq ||
          _activeSessionId != sessionId) {
        return;
      }
      _loadingEvents = false;
      if (!isBackground) {
        _error = formatApiError(err);
      }
      _notify();
    }
  }

  Future<bool> loadOlderSessionEvents() async {
    final sid = _activeSessionId;
    final current = _activeEvents;
    if (sid == null || current == null || !current.hasMore) return false;
    final before = current.nextBefore;
    if (before == null || before <= 0) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final page = await client.fetchSessionEvents(sid, before: before);
      if (_disposed || wsEpoch != _workspaceEpoch || _activeSessionId != sid) {
        return false;
      }
      final merged = [...page.entries, ...current.entries];
      _activeEvents = HubSessionEvents(
        sessionId: current.sessionId,
        live: current.live,
        status: current.status,
        provider: current.provider,
        model: current.model,
        effort: current.effort,
        temperature: current.temperature,
        approvalMode: current.approvalMode,
        entries: merged,
        streamingText: current.streamingText,
        streamingReasoning: current.streamingReasoning,
        activeTool: current.activeTool,
        totalEntries: page.totalEntries > current.totalEntries
            ? page.totalEntries
            : current.totalEntries,
        hasMore: page.hasMore,
        nextBefore: page.nextBefore,
        loopState: current.loopState,
        usage: current.usage,
        context: current.context,
        metrics: current.metrics,
      );
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<void> loadWorkerTranscript(String sessionId) async {
    if (_loadingWorkerSessions.contains(sessionId)) return;
    final wsEpoch = _workspaceEpoch;
    _loadingWorkerSessions.add(sessionId);
    _notify();
    try {
      final transcript = await client.fetchSessionEvents(sessionId);
      if (_disposed || wsEpoch != _workspaceEpoch) return;
      _workerTranscripts[sessionId] = transcript;
    } catch (err) {
      if (_disposed || wsEpoch != _workspaceEpoch) return;
      _error = formatApiError(err);
    } finally {
      _loadingWorkerSessions.remove(sessionId);
      _notify();
    }
  }

  Future<bool> sendMessage(
    String prompt, {
    String? display,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    final trimmed = prompt.trim();
    if ((trimmed.isEmpty && attachments.isEmpty) || _sending) return false;
    final targetAgent = activeChatAgent;
    if (targetAgent == null) {
      _error = 'No Assistant is active for this workspace. Click "Create Assistant" to start.';
      _notify();
      return false;
    }
    if (targetAgent.isTerminated) {
      _error =
          'Worker "${targetAgent.name}" is stopped. Spawn a new helper to continue.';
      _notify();
      return false;
    }
    if (targetAgent.isPaused) {
      _error = '"${targetAgent.name}" is paused. Resume it to continue.';
      _notify();
      return false;
    }

    final ws = _selectedWorkspace;
    final wsEpoch = _workspaceEpoch;
    final agentEpoch = _agentEpoch;
    _sending = true;
    _error = null;
    _notify();
    try {
      final currentSid = _activeSessionId;
      final Map<String, dynamic> started;
      if (currentSid == null) {
        started = await client.runAgent(
          targetAgent.id,
          trimmed,
          newThread: true,
          attachments: attachments,
        );
      } else {
        started = await client.submitSessionPrompt(
          currentSid,
          trimmed,
          display: display,
          attachments: attachments,
        );
      }
      if (_disposed ||
          wsEpoch != _workspaceEpoch ||
          agentEpoch != _agentEpoch) {
        return true;
      }
      final newSid =
          started['session_id']?.toString() ??
          (started['run'] is Map
              ? (started['run'] as Map)['session_id']?.toString()
              : null);
      if (newSid != null && newSid.isNotEmpty) {
        _activeSessionId = newSid;
      }
      _userStartedDraft = false;
      final threadList = _sortedThreads(
        await client.listAgentThreads(targetAgent.id),
      );
      if (_disposed ||
          wsEpoch != _workspaceEpoch ||
          agentEpoch != _agentEpoch) {
        return true;
      }
      _agentThreads[targetAgent.id] = threadList;
      _threads = threadList;
      if (ws != null && targetAgent.isOrchestrator) {
        _workspaceThreads[ws] = threadList;
      }
      if (_activeSessionId != null) {
        _ackNotificationsForSession(_activeSessionId!, agentId: targetAgent.id);
        await _loadActiveSessionEvents(_activeSessionId!);
      }
      await _refreshRunsAndTranscripts();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
      }
      return false;
    } finally {
      _sending = false;
      _notify();
    }
  }

  Future<void> setSessionModel(
    String provider,
    String model, {
    String? effort,
    double? temperature,
  }) async {
    final sid = _activeSessionId;
    try {
      if (sid != null) {
        await client.setSessionModel(
          sid,
          provider,
          model,
          effort: effort,
          temperature: temperature,
        );
        await _loadActiveSessionEvents(sid);
      } else {
        final ok = await updateWorkspaceModels(
          provider: provider,
          model: model,
          effort: effort,
          temperature: temperature,
        );
        if (!ok) {
          throw StateError(_error ?? 'Failed to update default model.');
        }
      }
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> setSessionSampling({
    String? effort,
    double? temperature,
    bool updateTemperature = false,
  }) async {
    final sid = _activeSessionId;
    try {
      if (sid != null) {
        await client.setSessionSampling(
          sid,
          effort: effort,
          temperature: temperature,
          clearTemperature: updateTemperature && temperature == null,
        );
        await _loadActiveSessionEvents(sid);
      } else {
        final ok = await updateWorkspaceModels(
          provider: currentWorkspace?.defaultProvider,
          model: currentWorkspace?.defaultModel,
          effort: effort ?? currentWorkspace?.defaultEffort,
          temperature: updateTemperature
              ? temperature
              : _catalog?.defaultTemperature,
        );
        if (!ok) {
          throw StateError(_error ?? 'Failed to update default sampling.');
        }
      }
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> setSessionMode(String mode) async {
    final sid = _activeSessionId;
    if (sid == null) return;
    try {
      await client.setSessionMode(sid, mode);
      await _loadActiveSessionEvents(sid);
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> compactActiveSession({String? focus}) async {
    final sid = _activeSessionId;
    if (sid == null) return;
    await compactThread(sid, focus: focus);
  }

  Future<bool> compactThread(String sessionId, {String? focus}) async {
    final trimmed = focus?.trim();
    final resolvedFocus = (trimmed != null && trimmed.isNotEmpty)
        ? trimmed
        : null;
    try {
      await client.compactSession(sessionId, focus: resolvedFocus);
      _notice = 'Conversation compacted.';
      if (sessionId == _activeSessionId) {
        await _loadActiveSessionEvents(sessionId);
      } else {
        _notify();
      }
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<bool> summarizeAndDeleteThread(
    String sessionId, {
    String? focus,
    String? scope,
  }) async {
    try {
      final result = await client.summarizeAndDeleteThread(
        sessionId,
        focus: focus,
        scope: scope,
      );
      for (final key in _workspaceThreads.keys.toList(growable: false)) {
        final list = _workspaceThreads[key];
        if (list != null && list.any((t) => t.sessionId == sessionId)) {
          _workspaceThreads[key] = list
              .where((t) => t.sessionId != sessionId)
              .toList(growable: false);
        }
      }
      for (final key in _agentThreads.keys.toList(growable: false)) {
        final list = _agentThreads[key];
        if (list != null && list.any((t) => t.sessionId == sessionId)) {
          _agentThreads[key] = list
              .where((t) => t.sessionId != sessionId)
              .toList(growable: false);
        }
      }
      _workerTranscripts.remove(sessionId);
      if (_activeSessionId == sessionId) {
        _activeSessionId = null;
        _activeEvents = null;
      }
      _threads = _threads
          .where((t) => t.sessionId != sessionId)
          .toList(growable: false);
      final savedScope = result.memory?.scope ?? scope;
      if (savedScope != null && savedScope.isNotEmpty) {
        await loadMemories(scope: savedScope);
      }
      await _refreshAgentsAndWorkerTypes();
      if (result.memory != null) {
        final targetLabel = result.memory!.scope == 'workspace'
            ? 'Hub Brain'
            : result.memory!.scope;
        _notice = 'Summarized to $targetLabel and deleted conversation.';
      } else {
        _notice = 'Deleted empty conversation.';
      }
      _notify();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<bool> mergeThreadContext({
    required String sourceSessionId,
    required String targetSessionId,
    bool compactTargetFirst = false,
  }) async {
    if (sourceSessionId == targetSessionId) {
      _error = 'Choose a different target chat to merge context into.';
      _notify();
      return false;
    }
    final wsEpoch = _workspaceEpoch;
    try {
      final events = await client.fetchSessionEvents(sourceSessionId);
      if (_disposed || wsEpoch != _workspaceEpoch) return false;
      final handoff = _buildHubContextHandoff(
        events,
        sourceId: sourceSessionId,
        sourceTitle: _findThreadTitle(sourceSessionId),
      );
      if (compactTargetFirst) {
        await client.compactSession(targetSessionId);
        if (_disposed || wsEpoch != _workspaceEpoch) return false;
      }
      await client.submitSessionPrompt(targetSessionId, handoff);
      if (_disposed || wsEpoch != _workspaceEpoch) return true;
      String? targetWorkspace;
      String? targetAgentId;
      for (final entry in _workspaceThreads.entries) {
        for (final thread in entry.value) {
          if (thread.sessionId == targetSessionId) {
            targetWorkspace = entry.key;
            targetAgentId = thread.agentId.isNotEmpty ? thread.agentId : null;
            break;
          }
        }
        if (targetWorkspace != null) break;
      }
      if (targetWorkspace != null) {
        await selectWorkspaceThread(
          targetWorkspace,
          targetSessionId,
          agentId: targetAgentId,
        );
      } else {
        _activeSessionId = targetSessionId;
        await _loadActiveSessionEvents(targetSessionId);
      }
      await _refreshRunsAndTranscripts();
      _notice = 'Merged conversation context.';
      _notify();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  String _findThreadTitle(String sessionId) {
    for (final thread in _threads) {
      if (thread.sessionId == sessionId) {
        final title = thread.title?.trim() ?? '';
        if (title.isNotEmpty) return title;
      }
    }
    for (final list in _workspaceThreads.values) {
      for (final thread in list) {
        if (thread.sessionId == sessionId) {
          final title = thread.title?.trim() ?? '';
          if (title.isNotEmpty) return title;
        }
      }
    }
    return sessionId;
  }

  String _buildHubContextHandoff(
    HubSessionEvents events, {
    required String sourceId,
    required String sourceTitle,
  }) {
    return buildContextHandoff(
      header: 'Context merged from chat "$sourceTitle" ($sourceId):',
      entries: events.entries.map(
        (entry) => ContextHandoffEntry(
          type: entry.type == 'toolCall' ? 'tool' : entry.type,
          text: entry.text,
          name: entry.name,
          args: entry.args,
        ),
      ),
    );
  }

  Future<String?> rewindActiveSession(
    String turnId, {
    String scope = 'both',
  }) async {
    final sid = _activeSessionId;
    if (sid == null) return null;
    try {
      final restored = await client.rewindSession(sid, turnId, scope: scope);
      _notice = 'Rewound latest turn ($scope).';
      await _loadActiveSessionEvents(sid);
      return restored;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return null;
    }
  }

  Future<void> loadProviders() async {
    try {
      _providersCatalog = await client.fetchProvidersCatalog();
      _notify();
    } catch (_) {}
  }

  Future<WorkspaceGitDefaults> fetchGitDefaults() async {
    try {
      return await client.getGitDefaults();
    } catch (_) {
      return const WorkspaceGitDefaults();
    }
  }

  Future<void> createWorkspace({
    required String name,
    required String path,
    String? provider,
    String? model,
    List<Map<String, String>> dirs = const [],
    String? orchestratorInstructions,
    String? gitUserName,
    String? gitUserEmail,
  }) async {
    try {
      final created = await client.createWorkspace(
        name: name,
        path: path,
        provider: provider,
        model: model,
        dirs: dirs,
        orchestratorInstructions: orchestratorInstructions,
        gitUserName: gitUserName,
        gitUserEmail: gitUserEmail,
      );
      await refreshWorkspaces();
      await selectWorkspace(created.workspace);
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> startWorkspace(String workspace) async {
    try {
      await client.startWorkspace(workspace);
      await refreshWorkspaces();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> stopWorkspace(String workspace) async {
    try {
      await client.stopWorkspace(workspace);
      await refreshWorkspaces();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> cleanupWorkspace(String scope, {String? agentId}) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    try {
      await client.cleanupWorkspace(ws, scope: scope, agentId: agentId);
      await refreshCurrentWorkspace();
      _notice = scope == 'idle_sessions'
          ? 'Cleaned up idle sessions.'
          : 'Cleared finished runs.';
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> pauseAgent(String agentId) async {
    try {
      await client.pauseAgent(agentId);
      await _refreshAgentsAndWorkerTypes();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> resumeAgent(String agentId) async {
    try {
      await client.resumeAgent(agentId);
      await _refreshAgentsAndWorkerTypes();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> stopRun(String runId) async {
    try {
      await client.stopRun(runId);
      await _refreshRunsAndTranscripts();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> dismissRun(String runId) async {
    try {
      await client.dismissRun(runId);
      await _refreshRunsAndTranscripts();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<bool> upsertTask({
    String? id,
    required String title,
    String goal = '',
    String? status,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      await client.upsertTask(
        id: id,
        workspace: ws,
        title: title,
        goal: goal,
        status: status,
      );
      final next = await client.listTasks(workspace: ws);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _tasks = next;
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<void> deleteTask(String taskId) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      await client.deleteTask(taskId);
      final next = await client.listTasks(workspace: ws);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _tasks = next;
        _notify();
      }
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  void _ackNotificationsForSession(String sessionId, {String? agentId}) {
    if (_notifications.isEmpty) return;
    final matchingRunIds = <String>{
      for (final run in _runs)
        if (run.sessionId == sessionId) run.id,
    };
    final ws = _selectedWorkspace;
    for (final n in _notifications) {
      if (n.acknowledged) continue;
      final runMatch = matchingRunIds.contains(n.runId);
      final suggestionMatch =
          ws != null &&
          n.workspace == ws &&
          agentId != null &&
          agentId.isNotEmpty &&
          n.agentId == agentId &&
          n.runId == 'suggestion';
      if (runMatch || suggestionMatch) {
        unawaited(ackNotification(n.id));
      }
    }
  }

  Future<void> openNotification(HubNotification n) async {
    if (!n.acknowledged) {
      unawaited(ackNotification(n.id));
    }
    if (n.workspace.isEmpty) return;
    if (_selectedWorkspace != n.workspace) {
      await selectWorkspace(n.workspace);
    }
    String? sessionId;
    for (final run in _runs) {
      if (run.id == n.runId && run.sessionId.isNotEmpty) {
        sessionId = run.sessionId;
        break;
      }
    }
    if (sessionId != null) {
      await selectWorkspaceThread(
        n.workspace,
        sessionId,
        agentId: n.agentId,
      );
    } else if (n.agentId.isNotEmpty) {
      await selectChatAgent(n.agentId);
    }
  }

  Future<void> ackNotification(String id) async {
    try {
      await client.ackNotification(id);
      _notifications = await client.listNotifications();
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> ackAllNotifications({bool allWorkspaces = false}) async {
    try {
      await client.ackAllNotifications(
        workspace: allWorkspaces ? null : _selectedWorkspace,
      );
      _notifications = await client.listNotifications();
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> clearNotifications({
    bool acknowledgedOnly = false,
    bool allWorkspaces = false,
  }) async {
    try {
      await client.clearNotifications(
        workspace: allWorkspaces ? null : _selectedWorkspace,
        acknowledgedOnly: acknowledgedOnly,
      );
      _notifications = await client.listNotifications();
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> deleteNotification(String id) async {
    try {
      await client.deleteNotification(id);
      _notifications = await client.listNotifications();
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> updateWorkspaceNetwork(
    String mode,
    List<String> allowlist,
  ) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.updateWorkspaceNetwork(
        workspace: ws,
        mode: mode,
        allowlist: allowlist,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Updated workspace network policy.';
        _notify();
      }
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<void> installWorkspaceBinary(String binaryId) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      await client.installWorkspaceBinary(workspace: ws, binaryId: binaryId);
      final updated = await client.listWorkspaceBinaries(ws);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _workspaceBinaries = updated;
        _notice = 'Installed "$binaryId" under .meerai/bin/.';
        _notify();
      }
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<void> removeWorkspaceBinary(String binaryId) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      await client.removeWorkspaceBinary(workspace: ws, binaryId: binaryId);
      final updated = await client.listWorkspaceBinaries(ws);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _workspaceBinaries = updated;
        _notice = 'Removed "$binaryId" from .meerai/bin/.';
        _notify();
      }
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<void> setWorkspaceEnv({
    required String key,
    required String value,
    String? description,
    bool isSecret = true,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      await client.setWorkspaceEnv(
        workspace: ws,
        key: key,
        value: value,
        description: description,
        isSecret: isSecret,
      );
      final updated = await client.listWorkspaceEnv(ws);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _workspaceEnv = updated;
        _notice = 'Saved variable "$key".';
        _notify();
      }
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> deleteWorkspaceEnv(String key) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      await client.deleteWorkspaceEnv(workspace: ws, key: key);
      final updated = await client.listWorkspaceEnv(ws);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _workspaceEnv = updated;
        _notice = 'Deleted variable "$key".';
        _notify();
      }
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> cancelActiveRun() async {
    final sid = _activeSessionId;
    if (sid == null) return;
    try {
      await client.cancelSession(sid);
      await _refreshRunsAndTranscripts();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> terminateWorker(String agentId) async {
    try {
      await client.terminateAgent(agentId);
      await _refreshRunsAndTranscripts();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> decideApproval(
    HubInboxItem item,
    String decisionType, {
    String? reason,
    String? scope,
    bool rerun = false,
    String? prompt,
  }) async {
    final key = _inboxItemKey(item);
    if (_inFlightInboxKeys.contains(key)) return;
    _inFlightInboxKeys.add(key);
    _notify();
    try {
      await client.decideApproval(
        item.sessionId,
        item.requestId,
        decisionType,
        reason: reason,
        scope: scope,
        rerun: rerun,
        prompt: prompt,
      );
      await _refreshAttention();
      await _refreshRunsAndTranscripts();
    } catch (err) {
      if (isNotFoundApiError(err)) {
        _allInboxItems = _allInboxItems
            .where((entry) => _inboxItemKey(entry) != key)
            .toList(growable: false);
        if (!_disposed) {
          _error = null;
          _notice = item.isQuestion
              ? 'This question was already answered or cancelled.'
              : 'This approval was already resolved or cancelled.';
          _notify();
        }
        await _refreshAttention();
        await _refreshRunsAndTranscripts();
      } else {
        if (!_disposed) {
          _error = formatApiError(err);
          _notify();
        }
        await _refreshAttention();
      }
    } finally {
      _inFlightInboxKeys.remove(key);
      if (!_disposed) {
        _notify();
      }
    }
  }

  Future<void> answerQuestion(
    HubInboxItem item,
    List<Map<String, dynamic>>? answers, {
    bool rerun = false,
    String? prompt,
  }) async {
    final key = _inboxItemKey(item);
    if (_inFlightInboxKeys.contains(key)) return;
    _inFlightInboxKeys.add(key);
    _notify();
    try {
      await client.answerQuestion(
        item.sessionId,
        item.requestId,
        answers,
        rerun: rerun,
        prompt: prompt,
      );
      await _refreshAttention();
      await _refreshRunsAndTranscripts();
    } catch (err) {
      if (isNotFoundApiError(err)) {
        _allInboxItems = _allInboxItems
            .where((entry) => _inboxItemKey(entry) != key)
            .toList(growable: false);
        if (!_disposed) {
          _error = null;
          _notice = item.isQuestion
              ? 'This question was already answered or cancelled.'
              : 'This approval was already resolved or cancelled.';
          _notify();
        }
        await _refreshAttention();
        await _refreshRunsAndTranscripts();
      } else {
        if (!_disposed) {
          _error = formatApiError(err);
          _notify();
        }
        await _refreshAttention();
      }
    } finally {
      _inFlightInboxKeys.remove(key);
      if (!_disposed) {
        _notify();
      }
    }
  }

  Future<void> decidePermission(
    HubPermissionRequest req, {
    required bool approve,
    String? target,
    String? note,
  }) async {
    try {
      await client.decidePermissionRequest(
        req.id,
        approve: approve,
        target: target,
        note: note,
      );
      await _refreshAttention();
      await _refreshRunsAndTranscripts();
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<void> provideEnv(
    HubEnvRequest req,
    String value, {
    bool isSecret = true,
  }) async {
    try {
      await client.provideEnvRequest(req.id, value, isSecret: isSecret);
      await _refreshAttention();
      await _refreshRunsAndTranscripts();
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<void> approveEnvAccess(HubEnvRequest req, {String? note}) async {
    try {
      await client.decideEnvRequest(req.id, approve: true, note: note);
      await _refreshAttention();
      await _refreshRunsAndTranscripts();
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<void> declineEnv(HubEnvRequest req, {String? note}) async {
    try {
      await client.decideEnvRequest(req.id, approve: false, note: note);
      await _refreshAttention();
      await _refreshRunsAndTranscripts();
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<void> registerWorkspace(String path) async {
    try {
      final created = await client.registerWorkspace(path);
      await refreshWorkspaces();
      await selectWorkspace(created.workspace);
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> deleteThread(String sessionId) async {
    final ws = _selectedWorkspace;
    if (ws != null) {
      await deleteThreadInWorkspace(ws, sessionId);
      return;
    }
    try {
      await client.deleteThread(sessionId);
      if (_activeSessionId == sessionId) {
        _activeSessionId = null;
        _activeEvents = null;
      }
      final agent = activeChatAgent ?? orchestrator;
      if (agent != null) {
        _threads = _sortedThreads(await client.listAgentThreads(agent.id));
      }
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> deleteThreadInWorkspace(
    String workspace,
    String sessionId,
  ) async {
    final wsEpoch = _workspaceEpoch;
    try {
      await client.deleteThread(sessionId);
      if (_disposed) return;
      final existing = _workspaceThreads[workspace];
      if (existing != null) {
        _workspaceThreads[workspace] = existing
            .where((t) => t.sessionId != sessionId)
            .toList(growable: false);
      }
      for (final key in _agentThreads.keys.toList(growable: false)) {
        final list = _agentThreads[key];
        if (list != null && list.any((t) => t.sessionId == sessionId)) {
          _agentThreads[key] = list
              .where((t) => t.sessionId != sessionId)
              .toList(growable: false);
        }
      }
      if (workspace == _selectedWorkspace && wsEpoch == _workspaceEpoch) {
        if (_activeSessionId == sessionId) {
          _activeSessionId = null;
          _activeEvents = null;
        }
        final currentAgent = activeChatAgent;
        if (currentAgent == null || currentAgent.isOrchestrator) {
          _threads =
              _workspaceThreads[workspace] ??
              _threads
                  .where((t) => t.sessionId != sessionId)
                  .toList(growable: false);
        } else {
          _threads = _threads
              .where((t) => t.sessionId != sessionId)
              .toList(growable: false);
        }
      }
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> loadWorkspaceSettings() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final results = await Future.wait([
        client.fetchWorkspaceCatalog(ws),
        client.listTriggers(workspace: ws),
        client.listMemories(ws, scope: 'workspace'),
        _safeFetch(
          () => client.listWorkspaceEnv(ws),
          const <WorkspaceEnvEntry>[],
        ),
        _safeFetch<ProvidersCatalog?>(
          () => client.fetchProvidersCatalog(),
          null,
        ),
        _safeFetch<List<HubWorkspace>?>(() => client.listWorkspaces(), null),
        _safeFetch(() => client.listWorkspaceBinaries(ws), _workspaceBinaries),
      ]);
      if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
        return;
      }
      _catalog = results[0] as HubWorkspaceCatalog;
      _triggers = results[1] as List<HubTrigger>;
      _memories = results[2] as List<HubMemory>;
      _memoriesByScope['workspace'] = _memories;
      _workspaceEnv = results[3] as List<WorkspaceEnvEntry>;
      final fetchedProviders = results[4] as ProvidersCatalog?;
      if (fetchedProviders != null) _providersCatalog = fetchedProviders;
      final fetchedWorkspaces = results[5] as List<HubWorkspace>?;
      if (fetchedWorkspaces != null) _workspaces = fetchedWorkspaces;
      _workspaceBinaries = results[6] as List<HubWorkspaceBinaryStatus>;
      _notify();
    } catch (err) {
      if (_disposed || wsEpoch != _workspaceEpoch) rethrow;
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> loadMemories({required String scope, String? query}) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    _activeMemoryScope = scope;
    try {
      final list = await client.listMemories(ws, scope: scope, query: query);
      if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
        return;
      }
      _memoriesByScope[scope] = list;
      _memories = list;
      _notify();
    } catch (err) {
      if (_disposed || wsEpoch != _workspaceEpoch) return;
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<bool> updateMemory(
    HubMemory memory, {
    required String kind,
    required String title,
    required String body,
    bool? pinned,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    try {
      await client.saveMemory(
        workspace: ws,
        scope: memory.scope,
        id: memory.id,
        kind: kind,
        title: title,
        body: body,
        pinned: pinned ?? memory.pinned,
      );
      _notice = 'Updated note "$title".';
      await loadMemories(scope: memory.scope);
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<bool> saveMemory({
    required String scope,
    required String kind,
    required String title,
    required String body,
    bool pinned = false,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    try {
      await client.saveMemory(
        workspace: ws,
        scope: scope,
        kind: kind,
        title: title,
        body: body,
        pinned: pinned,
      );
      _notice = 'Saved note "$title".';
      await loadMemories(scope: scope);
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<void> pinMemory(HubMemory memory, bool pinned) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    try {
      await client.pinMemory(
        memory.id,
        workspace: ws,
        scope: memory.scope,
        pinned: pinned,
      );
      await loadMemories(scope: memory.scope);
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> deleteMemory(HubMemory memory) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    try {
      await client.deleteMemory(memory.id, workspace: ws, scope: memory.scope);
      await loadMemories(scope: memory.scope);
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> compactMemories(
    String scope, {
    bool includePinned = false,
    String? focus,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    try {
      await client.compactMemories(
        workspace: ws,
        scope: scope,
        includePinned: includePinned,
        focus: focus,
      );
      _notice = 'Summarized notes.';
      await loadMemories(scope: scope);
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<bool> createTrigger({
    required String targetWorkerType,
    required String spec,
    required String prompt,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    try {
      await client.createTrigger(
        workspace: ws,
        targetWorkerType: targetWorkerType,
        spec: spec,
        prompt: prompt,
      );
      _notice = 'Added automation.';
      await _refreshTriggers();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<void> toggleTrigger(HubTrigger trigger, bool enabled) async {
    try {
      await client.toggleTrigger(trigger.id, enabled);
      await _refreshTriggers();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> deleteTrigger(String triggerId) async {
    try {
      await client.deleteTrigger(triggerId);
      await _refreshTriggers();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<bool> updateWorkspaceModels({
    String? provider,
    String? model,
    String? effort,
    double? temperature,
    bool applyToAgents = false,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.updateWorkspaceModels(
        workspace: ws,
        defaultProvider: provider,
        defaultModel: model,
        defaultEffort: effort,
        defaultTemperature: temperature,
        applyToAgents: applyToAgents,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Saved default model settings.';
      }
      await refreshWorkspaces();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<bool> updateWorkspaceBudget(
    double? maxCostUsd, {
    String? costWindow,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.updateWorkspaceBudget(
        workspace: ws,
        maxCostUsd: maxCostUsd,
        costWindow: costWindow,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = maxCostUsd == null
            ? 'Removed spending limit.'
            : 'Updated spending limit to \$${maxCostUsd.toStringAsFixed(2)}.';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<void> updateWorkspaceHold(bool held) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.updateWorkspaceHold(ws, held);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notify();
      }
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> updateWorkspaceAutoCommit(bool enabled) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.updateWorkspaceAutoCommit(ws, enabled);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notify();
      }
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> trustWorkspace(String kind) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    try {
      await client.trustWorkspace(ws, kind);
      _notice = 'Approved $kind for this workspace.';
      await refreshWorkspaces();
      await loadWorkspaceSettings();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> untrustWorkspace(String kind) async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    try {
      await client.untrustWorkspace(ws, kind);
      _notice = 'Revoked trust for $kind.';
      await refreshWorkspaces();
      await loadWorkspaceSettings();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> resetWorkspace() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      await client.resetWorkspace(ws);
      if (_disposed || wsEpoch != _workspaceEpoch || ws != _selectedWorkspace) {
        return;
      }
      _activeSessionId = null;
      _activeEvents = null;
      _workerTranscripts.clear();
      _sessionSeenWorkerIds.clear();
      _notice = 'Workspace reset.';
      await refreshCurrentWorkspace();
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
    }
  }

  Future<bool> deleteWorkspace([String? workspace]) async {
    final ws = (workspace != null && workspace.isNotEmpty)
        ? workspace
        : _selectedWorkspace;
    if (ws == null) return false;
    try {
      await client.deleteWorkspace(ws);
      if (_disposed) return true;
      _workspaceThreads.remove(ws);
      if (_selectedWorkspace == ws) {
        _selectedWorkspace = null;
        _selectedAgentId = null;
        _activeSessionId = null;
        _activeEvents = null;
        _clearWorkspaceScopedState();
      }
      await refreshWorkspaces();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> continueRun(
    String runId, {
    String? prompt,
    bool inspected = false,
    String? inspectionNote,
  }) async {
    try {
      await client.continueRun(
        runId,
        prompt: prompt,
        inspected: inspected,
        inspectionNote: inspectionNote,
      );
      await _refreshRunsAndTranscripts();
      _notice = 'Continued run.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> amendRun(
    String runId, {
    String? steer,
    String? approvalMode,
    int? maxSessionTokens,
    double? maxCostUsd,
  }) async {
    try {
      await client.amendRun(
        runId,
        steer: steer,
        approvalMode: approvalMode,
        maxSessionTokens: maxSessionTokens,
        maxCostUsd: maxCostUsd,
      );
      await _refreshRunsAndTranscripts();
      _notice = 'Updated run.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> updateQueuedPrompt(String runId, String prompt) async {
    try {
      await client.updateQueuedPrompt(runId, prompt);
      await _refreshRunsAndTranscripts();
      _notice = 'Updated queued message.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> steerQueuedRun(String runId) async {
    try {
      await client.steerQueuedRun(runId);
      await _refreshRunsAndTranscripts();
      _notice = 'Sent queued message as steer.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> deleteRun(String runId) async {
    try {
      await client.deleteRun(runId);
      await _refreshRunsAndTranscripts();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> deleteAgent(String agentId) async {
    try {
      await client.deleteAgent(agentId);
      _agentThreads.remove(agentId);
      if (_selectedAgentId == agentId) {
        _selectedAgentId = null;
        _activeSessionId = null;
        _activeEvents = null;
      }
      await _refreshAgentsAndWorkerTypes();
      await _refreshRunsAndTranscripts();
      _notice = 'Deleted worker.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<List<HubAuditEntry>> fetchAuditLog({
    String? action,
    String? outcome,
    int limit = 100,
  }) async {
    final ws = _selectedWorkspace;
    try {
      return await client.fetchAuditLog(
        workspace: ws,
        action: action,
        outcome: outcome,
        limit: limit,
      );
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return const [];
    }
  }

  Future<void> loadActivity() async {
    final ws = _selectedWorkspace;
    if (ws == null) return;
    final wsEpoch = _workspaceEpoch;
    try {
      final list = await client.fetchActivity(workspace: ws);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _activity = list;
        _notify();
      }
    } catch (_) {}
  }

  Future<void> loadWorkspaceLinks() async {
    try {
      final list = await client.listWorkspaceLinks();
      if (!_disposed) {
        _workspaceLinks = list;
        _notify();
      }
    } catch (_) {}
  }

  Future<bool> createWorkspaceLink({
    required String fromWorkspace,
    required String toWorkspace,
    bool enabled = true,
  }) async {
    try {
      await client.createWorkspaceLink(
        fromWorkspace: fromWorkspace,
        toWorkspace: toWorkspace,
        enabled: enabled,
      );
      await loadWorkspaceLinks();
      _notice = 'Linked workspaces.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> deleteWorkspaceLink({
    required String fromWorkspace,
    required String toWorkspace,
  }) async {
    try {
      await client.deleteWorkspaceLink(
        fromWorkspace: fromWorkspace,
        toWorkspace: toWorkspace,
      );
      await loadWorkspaceLinks();
      _notice = 'Removed workspace link.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> updateWorkspaceDirs(List<Map<String, String>> dirs) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.updateWorkspaceDirs(
        workspace: ws,
        dirs: dirs,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Updated workspace folders.';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<Map<String, dynamic>?> generateWorkspaceInstructions({
    String? prompt,
    String? workerRole,
    String? existingInstructions,
    String? provider,
    String? model,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    try {
      final res = await client.generateWorkspaceInstructions(
        workspace: ws,
        prompt: prompt,
        workerRole: workerRole,
        existingInstructions: existingInstructions,
        provider: provider,
        model: model,
      );
      await _refreshCatalogAndEnv();
      _notice = 'Generated instructions.';
      _notify();
      return res;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return null;
    }
  }

  Future<HubBlueprintPreview?> fetchBlueprint() async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    try {
      return await client.fetchBlueprint(ws);
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return null;
    }
  }

  Future<bool> importBlueprint() async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    try {
      await client.importBlueprint(ws);
      await refreshCurrentWorkspace();
      _notice = 'Imported workspace blueprint.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<Map<String, dynamic>?> exportBlueprint({String? baseSha256}) async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    try {
      final res = await client.exportBlueprint(
        workspace: ws,
        baseSha256: baseSha256,
      );
      _notice = 'Exported workspace blueprint.';
      _notify();
      return res;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return null;
    }
  }

  Future<HubCreateTriggerResult?> createTriggerWithResult({
    String? targetWorkerType,
    String? agentId,
    required String spec,
    required String prompt,
    String kind = 'schedule',
    String? timezone,
    String? authMode,
    bool enabled = true,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    try {
      final res = await client.createTriggerWithResult(
        workspace: ws,
        targetWorkerType: targetWorkerType,
        agentId: agentId,
        spec: spec,
        prompt: prompt,
        kind: kind,
        timezone: timezone,
        authMode: authMode,
        enabled: enabled,
      );
      _notice = kind == 'webhook' ? 'Added webhook.' : 'Added schedule.';
      await _refreshTriggers();
      return res;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return null;
    }
  }

  Future<bool> updateTrigger(
    String triggerId, {
    String? agentId,
    String? targetWorkerType,
    bool clearTargetWorkerType = false,
    String? spec,
    String? timezone,
    String? prompt,
  }) async {
    try {
      await client.updateTrigger(
        triggerId,
        agentId: agentId,
        targetWorkerType: targetWorkerType,
        clearTargetWorkerType: clearTargetWorkerType,
        spec: spec,
        timezone: timezone,
        prompt: prompt,
      );
      await _refreshTriggers();
      _notice = 'Updated automation.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<HubCreateTriggerResult?> rotateTriggerToken(String triggerId) async {
    try {
      final res = await client.rotateTriggerToken(triggerId);
      await _refreshTriggers();
      _notice = 'Rotated webhook token.';
      _notify();
      return res;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return null;
    }
  }

  Future<bool> revokeTriggerToken(String triggerId) async {
    try {
      await client.revokeTriggerToken(triggerId);
      await _refreshTriggers();
      _notice = 'Revoked webhook token.';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> upsertMcp(Map<String, dynamic> server) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.upsertMcp(workspace: ws, server: server);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Saved MCP server.';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> toggleMcp(String name, bool enabled) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.toggleMcp(
        workspace: ws,
        name: name,
        enabled: enabled,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> deleteMcp(String name) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.deleteMcp(workspace: ws, name: name);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Deleted MCP server "$name".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<Map<String, dynamic>?> startMcpOAuth(String name) async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    try {
      return await client.startMcpOAuth(workspace: ws, name: name);
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return null;
    }
  }

  Future<bool> completeMcpOAuth(String name, String input) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    try {
      await client.completeMcpOAuth(workspace: ws, name: name, input: input);
      await _refreshCatalogAndEnv();
      _notice = 'Completed OAuth for "$name".';
      _notify();
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> saveMcpCredentials(
    String name, {
    String? bearerToken,
    Map<String, String> envValues = const {},
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.saveMcpCredentials(
        workspace: ws,
        name: name,
        bearerToken: bearerToken,
        envValues: envValues,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Saved credentials for "$name".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> clearMcpAuth(String name) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.clearMcpAuth(workspace: ws, name: name);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Cleared auth for "$name".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> reconnectMcp({String? name}) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.reconnectMcp(workspace: ws, name: name);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = name != null && name.trim().isNotEmpty
            ? 'Reconnected MCP server "$name".'
            : 'Reconnected MCP servers.';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> upsertWorkspaceTool(Map<String, dynamic> tool) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.upsertWorkspaceTool(
        workspace: ws,
        tool: tool,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Saved tool.';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> toggleWorkspaceTool(String id, bool enabled) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.toggleWorkspaceTool(
        workspace: ws,
        id: id,
        enabled: enabled,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> deleteWorkspaceTool(String id) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.deleteWorkspaceTool(workspace: ws, id: id);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Deleted tool "$id".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> upsertWorkspaceSubagent(Map<String, dynamic> subagent) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.upsertWorkspaceSubagent(
        workspace: ws,
        subagent: subagent,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Saved subagent.';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> toggleWorkspaceSubagent(String id, bool enabled) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.toggleWorkspaceSubagent(
        workspace: ws,
        id: id,
        enabled: enabled,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> deleteWorkspaceSubagent(String id) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.deleteWorkspaceSubagent(
        workspace: ws,
        id: id,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Deleted subagent "$id".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> installConnectorPack(String packId) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.installConnectorPack(
        workspace: ws,
        packId: packId,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Installed connector pack "$packId".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> saveConnector({
    required String id,
    bool? enabled,
    Map<String, dynamic> config = const {},
    Map<String, String> secrets = const {},
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.saveConnector(
        workspace: ws,
        id: id,
        enabled: enabled,
        config: config,
        secrets: secrets,
      );
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Saved connector "$id".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<Map<String, dynamic>?> testConnector(String id) async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    try {
      return await client.testConnector(workspace: ws, id: id);
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return null;
    }
  }

  Future<bool> deleteConnector(String id) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.deleteConnector(workspace: ws, id: id);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Deleted connector "$id".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<bool> trustConnector(String id) async {
    final ws = _selectedWorkspace;
    if (ws == null) return false;
    final wsEpoch = _workspaceEpoch;
    try {
      final updated = await client.trustConnector(workspace: ws, id: id);
      if (!_disposed &&
          wsEpoch == _workspaceEpoch &&
          ws == _selectedWorkspace) {
        _catalog = updated;
        _notice = 'Trusted connector "$id".';
        _notify();
      }
      return true;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return false;
    }
  }

  Future<Map<String, dynamic>?> runConnectorAction({
    required String id,
    required String endpoint,
    String? actionId,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return null;
    try {
      final res = await client.runConnectorAction(
        workspace: ws,
        id: id,
        endpoint: endpoint,
        actionId: actionId,
      );
      await _refreshCatalogAndEnv();
      return res;
    } catch (err) {
      if (!_disposed) {
        _error = formatApiError(err);
        _notify();
      }
      return null;
    }
  }

  Future<List<String>> listWorkspaceFiles({
    String? query,
    int limit = 50,
  }) async {
    final ws = _selectedWorkspace;
    if (ws == null) return const [];
    try {
      return await client.listWorkspaceFiles(
        workspace: ws,
        query: query,
        limit: limit,
      );
    } catch (_) {
      return const [];
    }
  }

  void _notify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _sseDebounceTimer?.cancel();
    _sseDebounceTimer = null;
    _sseSub?.cancel();
    super.dispose();
  }
}
