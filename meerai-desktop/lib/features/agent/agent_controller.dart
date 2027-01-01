import 'dart:async';

import 'package:flutter/foundation.dart';

import '../../api/agent_api_client.dart';
import '../../api/api_errors.dart';
import '../../api/protocol_models.dart';
import '../../core/context_handoff.dart';
import '../../api/sse_client.dart';
import '../../shell/file_drop_service.dart';
import '../../ui/widgets/transcript.dart' show ActivityStatusInfo;

enum ArtifactReviewStatus { draft, changesRequested, approved }

class ArtifactComment {
  const ArtifactComment({
    required this.id,
    required this.text,
    this.section = '',
    this.quote = '',
    this.resolved = false,
    required this.createdAtMs,
  });

  final String id;
  final String text;
  final String section;
  final String quote;
  final bool resolved;
  final int createdAtMs;
}

class AgentMcpAuthAlert {
  const AgentMcpAuthAlert({
    required this.server,
    required this.state,
    this.message,
  });

  final String server;
  final String state;
  final String? message;
}

class AgentController extends ChangeNotifier {
  AgentController({required this.client});

  final AgentApiClient client;

  StreamSubscription<SseEvent>? _sseSub;
  Timer? _workspaceRefreshTimer;
  String? _lastEventId;
  int _selectSeq = 0;
  int _refreshSeq = 0;
  int _diffSeq = 0;
  bool _disposed = false;
  bool _loading = false;
  bool _sending = false;
  String? _error;
  String? _notice;

  AgentSnapshot? _snapshot;
  AgentSessionDetail? _activeSession;
  String? _lastCreatedSessionId;
  List<AgentStoredSession> _history = const [];
  List<CommandItem> _commands = const [];
  List<String> _workspaceFiles = const [];
  List<AgentFileChange> _workspaceFileChanges = const [];
  String? _selectedDiffPath;
  AgentFileDiff? _selectedDiff;
  List<AgentMemory> _memories = const [];
  Map<String, dynamic>? _contextBreakdown;
  ProvidersCatalog? _providersCatalog;
  final Map<String, List<String>> _queuedPrompts = {};
  final Map<String, Set<String>> _pendingApprovalIds = {};
  final Map<String, Set<String>> _pendingQuestionIds = {};
  final Set<String> _drainingSessions = {};
  final Set<String> _busyApprovals = {};
  final Set<String> _busyQuestions = {};
  final List<String> _attachments = [];
  final List<String> _terminalLines = [];
  final Map<String, AgentFileDiff> _diffCache = {};
  final Map<String, AgentSessionDetail> _sessionCache = {};
  static const int _maxSessionCacheEntries = 24;
  final Map<String, List<ArtifactComment>> _artifactComments = {};
  final Map<String, ArtifactReviewStatus> _artifactStatuses = {};
  final Map<String, ActivityStatusInfo> _turnActivityBySession = {};
  int _artifactCommentSeq = 0;
  bool _clearingView = false;

  bool get loading => _loading;
  bool get sending => _sending;
  String? get error => _error;
  String? get notice => _notice;

  AgentSnapshot? get snapshot => _snapshot;
  AgentSessionDetail? get activeSession => _activeSession;
  String? get activeSessionId => _activeSession?.summary.id;
  ActivityStatusInfo? get activeTurnActivity {
    final sid = activeSessionId;
    if (sid == null) return null;
    return _turnActivityBySession[sid];
  }

  String? get lastCreatedSessionId => _lastCreatedSessionId;
  List<AgentSessionSummary> get sessions => _snapshot?.sessions ?? const [];
  List<AgentStoredSession> get history => _history;
  List<CommandItem> get commands => _commands;
  List<String> get workspaceFiles => _workspaceFiles;
  List<AgentFileChange> get workspaceFileChanges => _workspaceFileChanges;
  List<AgentFileChange> get fileChanges => _workspaceFileChanges;
  String? get selectedDiffPath => _selectedDiffPath;
  AgentFileDiff? get selectedDiff => _selectedDiff;
  List<AgentMemory> get memories => _memories;
  ProvidersCatalog? get providersCatalog => _providersCatalog;
  List<String> get queuedPrompts {
    final sid = activeSessionId;
    if (sid == null) return const [];
    return List.unmodifiable(_queuedPrompts[sid] ?? const []);
  }

  List<String> get attachments => List.unmodifiable(_attachments);
  List<String> get terminalLines => List.unmodifiable(_terminalLines);
  AgentFileDiff? cachedDiff(String path) => _diffCache[path];
  Map<String, dynamic>? get contextBreakdown =>
      _contextBreakdown ?? _activeSession?.context;
  AgentHostInfo? get hostInfo => _snapshot?.hostInfo;

  String get workspaceRoot =>
      _activeSession?.summary.cwd ?? _snapshot?.hostInfo?.workspaceRoot ?? '';

  bool get isRunning =>
      (_activeSession?.summary.status ?? 'idle') != 'idle' ||
      (_activeSession?.streamingText.isNotEmpty ?? false) ||
      (_activeSession?.streamingReasoning.isNotEmpty ?? false) ||
      (_activeSession?.pendingApprovals.isNotEmpty ?? false) ||
      (_activeSession?.pendingQuestions.isNotEmpty ?? false);

  List<AgentSessionSummary> get waitingSessions =>
      sessions.where((s) => hasPendingAttention(s.id)).toList(growable: false);

  int get totalPendingRequestCount {
    var total = 0;
    final activeId = activeSessionId;
    var activeCounted = false;
    for (final s in sessions) {
      if (s.id == activeId) {
        total +=
            (_activeSession?.pendingApprovals.length ?? 0) +
            (_activeSession?.pendingQuestions.length ?? 0);
        activeCounted = true;
      } else {
        final tracked =
            (_pendingApprovalIds[s.id]?.length ?? 0) +
            (_pendingQuestionIds[s.id]?.length ?? 0);
        if (tracked > 0) {
          total += tracked;
        } else if (s.status == 'waitingApproval' ||
            s.status == 'waitingQuestion') {
          total += 1;
        }
      }
    }
    if (!activeCounted && activeId != null && _activeSession != null) {
      total +=
          _activeSession!.pendingApprovals.length +
          _activeSession!.pendingQuestions.length;
    }
    return total;
  }

  bool hasPendingAttention(String sessionId) {
    if (sessionId == activeSessionId &&
        ((_activeSession?.pendingApprovals.isNotEmpty ?? false) ||
            (_activeSession?.pendingQuestions.isNotEmpty ?? false))) {
      return true;
    }
    if ((_pendingApprovalIds[sessionId]?.isNotEmpty ?? false) ||
        (_pendingQuestionIds[sessionId]?.isNotEmpty ?? false)) {
      return true;
    }
    final summary = _findSessionSummary(sessionId);
    return summary?.status == 'waitingApproval' ||
        summary?.status == 'waitingQuestion';
  }

  AgentSessionSummary? _findSessionSummary(String sessionId) {
    final list = _snapshot?.sessions;
    if (list == null) return null;
    for (final s in list) {
      if (s.id == sessionId) return s;
    }
    return null;
  }

  bool get isClearedView => _clearingView;

  final List<AgentMcpAuthAlert> _pendingMcpAlerts = <AgentMcpAuthAlert>[];

  List<AgentMcpAuthAlert> takePendingMcpAlerts() {
    if (_pendingMcpAlerts.isEmpty) return const <AgentMcpAuthAlert>[];
    final drained = List<AgentMcpAuthAlert>.from(_pendingMcpAlerts);
    _pendingMcpAlerts.clear();
    return drained;
  }

  ({int additions, int deletions, bool hasTotals}) get diffTotals {
    var additions = 0;
    var deletions = 0;
    var loaded = false;
    for (final change in fileChanges) {
      final cached = cachedDiff(change.path);
      if (cached != null) {
        additions += cached.additions;
        deletions += cached.deletions;
        loaded = true;
      }
    }
    return (additions: additions, deletions: deletions, hasTotals: loaded);
  }

  bool _isUnauthorizedError(Object err) {
    final lower = err.toString().toLowerCase();
    return lower.contains('(401)') ||
        lower.contains('status 401') ||
        lower.contains('unauthorized');
  }

  void _setUnauthorizedError() {
    unawaited(_sseSub?.cancel());
    _sseSub = null;
    _loading = false;
    _error = 'Authentication failed (401). Check your connection token or sign in again.';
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

  void addAttachment(String path) {
    final trimmed = path.trim();
    if (trimmed.isEmpty || _attachments.contains(trimmed)) return;
    _attachments.add(trimmed);
    _notify();
  }

  void removeAttachment(String path) {
    _attachments.remove(path);
    _notify();
  }

  void removeQueuedPrompt(int index) {
    final sid = activeSessionId;
    if (sid == null) return;
    final queue = _queuedPrompts[sid];
    if (queue != null && index >= 0 && index < queue.length) {
      queue.removeAt(index);
      if (queue.isEmpty) _queuedPrompts.remove(sid);
      _notify();
    }
  }

  void clearTerminal() {
    if (_terminalLines.isEmpty) return;
    _terminalLines.clear();
    _notify();
  }

  void _appendTerminal(String line) {
    _terminalLines.add(line);
    if (_terminalLines.length > 500) {
      _terminalLines.removeRange(0, _terminalLines.length - 500);
    }
  }

  Future<void> initialize() async {
    _subscribeSse();
    await refresh(clearError: true);
  }

  void _subscribeSse() {
    _sseSub?.cancel();
    client.onSseUnauthorized = (_) {
      if (_disposed) return;
      _setUnauthorizedError();
    };
    _sseSub = client
        .subscribeEvents(lastEventId: _lastEventId)
        .listen(
          _handleViewEvent,
          onError: (Object err) {
            if (_disposed) return;
            if (_isUnauthorizedError(err)) {
              _setUnauthorizedError();
            }
          },
        );
  }

  void _scheduleWorkspaceRefresh() {
    _workspaceRefreshTimer?.cancel();
    _workspaceRefreshTimer = Timer(const Duration(milliseconds: 200), () {
      if (!_disposed) {
        unawaited(refresh());
      }
    });
  }

  bool _upsertSessionSummary(AgentSessionSummary summary) {
    final snap = _snapshot;
    if (snap == null) return false;
    final next = List<AgentSessionSummary>.from(snap.sessions);
    final idx = next.indexWhere((s) => s.id == summary.id);
    if (idx == -1) {
      next.add(summary);
    } else {
      next[idx] = summary;
    }
    _snapshot = snap.copyWith(sessions: next);
    return true;
  }

  bool _patchSessionStatus(String sessionId, String status) {
    var changed = false;
    final snap = _snapshot;
    if (snap != null) {
      final idx = snap.sessions.indexWhere((s) => s.id == sessionId);
      if (idx != -1 && snap.sessions[idx].status != status) {
        final next = List<AgentSessionSummary>.from(snap.sessions);
        next[idx] = next[idx].copyWith(status: status);
        _snapshot = snap.copyWith(sessions: next);
        changed = true;
      }
    }
    if (sessionId == activeSessionId &&
        _activeSession != null &&
        _activeSession!.summary.status != status) {
      _activeSession = _activeSession!.copyWith(
        summary: _activeSession!.summary.copyWith(status: status),
      );
      changed = true;
    }
    return changed;
  }

  void _handleViewEvent(SseEvent event) {
    if (_disposed) return;
    final id = event.id;
    if (id != null && id.isNotEmpty) {
      _lastEventId = id;
    }
    final json = event.tryDecodeJson();
    if (json == null) return;
    final type = json['type']?.toString();
    final rawData = json['data'];
    final data = rawData is Map
        ? Map<String, dynamic>.from(rawData)
        : const <String, dynamic>{};

    switch (type) {
      case 'textDelta':
        final sid = data['sessionId']?.toString();
        final delta = data['delta']?.toString() ?? '';
        if (sid == activeSessionId && _activeSession != null) {
          _activeSession = _activeSession!.copyWith(
            streamingText: '${_activeSession!.streamingText}$delta',
          );
          _notify();
        }
      case 'reasoningDelta':
        final sid = data['sessionId']?.toString();
        final delta = data['delta']?.toString() ?? '';
        if (sid == activeSessionId && _activeSession != null) {
          _activeSession = _activeSession!.copyWith(
            streamingReasoning: '${_activeSession!.streamingReasoning}$delta',
          );
          _notify();
        }
      case 'turnActivityUpdated':
        final sid = data['sessionId']?.toString();
        final rawActivity = data['activity'];
        if (sid != null && rawActivity is Map) {
          _turnActivityBySession[sid] = ActivityStatusInfo.fromTurnActivityJson(
            Map<String, dynamic>.from(rawActivity),
          );
          if (sid == activeSessionId) {
            _notify();
          }
        }
      case 'streamDiscarded':
        final sid = data['sessionId']?.toString();
        if (sid != null) {
          _turnActivityBySession.remove(sid);
        }
        if (sid == activeSessionId && _activeSession != null) {
          _activeSession = _activeSession!.copyWith(
            streamingText: '',
            streamingReasoning: '',
          );
          _notify();
        }
      case 'userPromptSubmitted':
        final sid = data['sessionId']?.toString();
        final entryId = data['entryId']?.toString() ?? '';
        final text = data['text']?.toString() ?? '';
        if (sid == activeSessionId &&
            _activeSession != null &&
            entryId.isNotEmpty) {
          final exists = _activeSession!.entries.any((e) => e.id == entryId);
          if (!exists) {
            _clearingView = false;
            final next = List<AgentTranscriptEntry>.from(
              _activeSession!.entries,
            )..add(AgentTranscriptEntry(type: 'user', id: entryId, text: text));
            _activeSession = _activeSession!.copyWith(entries: next);
            _notify();
          }
        }
      case 'entryCompleted':
      case 'entryUpdated':
        final sid = data['sessionId']?.toString();
        final rawEntry = data['entry'];
        if (sid == activeSessionId &&
            _activeSession != null &&
            rawEntry is Map) {
          _clearingView = false;
          final entry = AgentTranscriptEntry.fromJson(
            Map<String, dynamic>.from(rawEntry),
          );
          final next = List<AgentTranscriptEntry>.from(_activeSession!.entries);
          final idx = next.indexWhere((e) => e.id == entry.id);
          if (idx == -1) {
            next.add(entry);
          } else {
            next[idx] = entry;
          }
          _activeSession = _activeSession!.copyWith(
            entries: next,
            streamingText: '',
            streamingReasoning: '',
          );
          _notify();
        }
      case 'approvalRequested':
        final sid = data['sessionId']?.toString();
        final rawReq = data['request'];
        if (sid != null && rawReq is Map) {
          final req = AgentApprovalRequest.fromJson(
            Map<String, dynamic>.from(rawReq),
          );
          _pendingApprovalIds
              .putIfAbsent(sid, () => <String>{})
              .add(req.requestId);
          var changed = _patchSessionStatus(sid, 'waitingApproval');
          if (sid == activeSessionId && _activeSession != null) {
            final next =
                List<AgentApprovalRequest>.from(
                    _activeSession!.pendingApprovals,
                  )
                  ..removeWhere((a) => a.requestId == req.requestId)
                  ..add(req);
            _activeSession = _activeSession!.copyWith(pendingApprovals: next);
            changed = true;
          }
          if (changed) _notify();
        }
      case 'approvalResolved':
        final sid = data['sessionId']?.toString();
        final rid = data['requestId']?.toString();
        if (sid != null && rid != null) {
          final set = _pendingApprovalIds[sid];
          set?.remove(rid);
          if (set != null && set.isEmpty) _pendingApprovalIds.remove(sid);
          var changed = false;
          if (sid == activeSessionId && _activeSession != null) {
            final next = _activeSession!.pendingApprovals
                .where((a) => a.requestId != rid)
                .toList(growable: false);
            _activeSession = _activeSession!.copyWith(pendingApprovals: next);
            changed = true;
          }
          if (!(_pendingApprovalIds[sid]?.isNotEmpty ?? false)) {
            final nextStatus = (_pendingQuestionIds[sid]?.isNotEmpty ?? false)
                ? 'waitingQuestion'
                : 'running';
            final cur = sid == activeSessionId
                ? _activeSession?.summary.status
                : _findSessionSummary(sid)?.status;
            if (cur == 'waitingApproval') {
              changed = _patchSessionStatus(sid, nextStatus) || changed;
            }
          }
          if (changed || sid != activeSessionId) _notify();
        }
      case 'questionAsked':
        final sid = data['sessionId']?.toString();
        final rawReq = data['request'];
        if (sid != null && rawReq is Map) {
          final req = AgentQuestionRequest.fromJson(
            Map<String, dynamic>.from(rawReq),
          );
          _pendingQuestionIds
              .putIfAbsent(sid, () => <String>{})
              .add(req.requestId);
          var changed = _patchSessionStatus(sid, 'waitingQuestion');
          if (sid == activeSessionId && _activeSession != null) {
            final next =
                List<AgentQuestionRequest>.from(
                    _activeSession!.pendingQuestions,
                  )
                  ..removeWhere((q) => q.requestId == req.requestId)
                  ..add(req);
            _activeSession = _activeSession!.copyWith(pendingQuestions: next);
            changed = true;
          }
          if (changed) _notify();
        }
      case 'questionResolved':
        final sid = data['sessionId']?.toString();
        final rid = data['requestId']?.toString();
        if (sid != null && rid != null) {
          final set = _pendingQuestionIds[sid];
          set?.remove(rid);
          if (set != null && set.isEmpty) _pendingQuestionIds.remove(sid);
          var changed = false;
          if (sid == activeSessionId && _activeSession != null) {
            final next = _activeSession!.pendingQuestions
                .where((q) => q.requestId != rid)
                .toList(growable: false);
            _activeSession = _activeSession!.copyWith(pendingQuestions: next);
            changed = true;
          }
          if (!(_pendingQuestionIds[sid]?.isNotEmpty ?? false)) {
            final nextStatus = (_pendingApprovalIds[sid]?.isNotEmpty ?? false)
                ? 'waitingApproval'
                : 'running';
            final cur = sid == activeSessionId
                ? _activeSession?.summary.status
                : _findSessionSummary(sid)?.status;
            if (cur == 'waitingQuestion') {
              changed = _patchSessionStatus(sid, nextStatus) || changed;
            }
          }
          if (changed || sid != activeSessionId) _notify();
        }
      case 'usageUpdated':
        final sid = data['sessionId']?.toString();
        if (sid == activeSessionId && _activeSession != null) {
          final rawUsage = data['usage'];
          final rawMetrics = data['metrics'];
          _activeSession = _activeSession!.copyWith(
            usage: rawUsage is Map
                ? Map<String, dynamic>.from(rawUsage)
                : _activeSession!.usage,
            metrics: rawMetrics is Map
                ? AgentTurnMetrics.fromJson(
                    Map<String, dynamic>.from(rawMetrics),
                  )
                : _activeSession!.metrics,
          );
          _notify();
        }
      case 'contextUpdated':
        final sid = data['sessionId']?.toString();
        final rawBreakdown = data['breakdown'];
        if (sid == activeSessionId && rawBreakdown is Map) {
          final breakdown = Map<String, dynamic>.from(rawBreakdown);
          _contextBreakdown = breakdown;
          if (_activeSession != null) {
            _activeSession = _activeSession!.copyWith(context: breakdown);
          }
          _notify();
        }
      case 'mcpAuthUpdated':
        final rawServers = data['mcpServers'] ?? data['mcp_servers'];
        final info = _snapshot?.hostInfo;
        var changed = false;
        if (rawServers is List && info != null && _snapshot != null) {
          final servers = rawServers
              .whereType<Map>()
              .map((e) => AgentMcpServer.fromJson(Map<String, dynamic>.from(e)))
              .toList(growable: false);
          _snapshot = _snapshot!.copyWith(
            hostInfo: info.copyWith(mcpServers: servers),
          );
          changed = true;
        }
        final authState = data['state']?.toString().trim() ?? '';
        final serverName = data['server']?.toString().trim() ?? '';
        final authMessage = data['message']?.toString().trim();
        if (serverName.isNotEmpty &&
            (authState == 'unauthorized' ||
                authState == 'completed' ||
                authState == 'cleared' ||
                authState == 'failed')) {
          _pendingMcpAlerts.add(
            AgentMcpAuthAlert(
              server: serverName,
              state: authState,
              message: (authMessage == null || authMessage.isEmpty)
                  ? null
                  : authMessage,
            ),
          );
          changed = true;
        }
        if (changed) _notify();
      case 'fileChangesUpdated':
        final rawChanges = data['changes'];
        if (rawChanges is List) {
          final nextChanges = rawChanges
              .whereType<Map>()
              .map(
                (e) => AgentFileChange.fromJson(Map<String, dynamic>.from(e)),
              )
              .toList(growable: false);
          _workspaceFileChanges = nextChanges;
          final selected = _selectedDiffPath;
          if (selected != null) {
            _diffCache.remove(selected);
            AgentFileChange? match;
            for (final c in nextChanges) {
              if (c.path == selected) {
                match = c;
                break;
              }
            }
            if (match == null) {
              _selectedDiffPath = null;
              _selectedDiff = null;
            } else {
              unawaited(loadDiff(match.path, status: match.status));
            }
          } else {
            _diffCache.clear();
          }
          _notify();
        }
      case 'sessionOpened':
        final rawSession = data['session'];
        if (rawSession is Map) {
          final summary = AgentSessionSummary.fromJson(
            Map<String, dynamic>.from(rawSession),
          );
          if (_upsertSessionSummary(summary)) _notify();
        }
      case 'sessionClosed':
        final sid = data['sessionId']?.toString();
        if (sid != null) {
          _queuedPrompts.remove(sid);
          _pendingApprovalIds.remove(sid);
          _pendingQuestionIds.remove(sid);
          final snap = _snapshot;
          if (snap != null) {
            _snapshot = snap.copyWith(
              sessions: snap.sessions
                  .where((s) => s.id != sid)
                  .toList(growable: false),
            );
          }
          if (sid == activeSessionId) {
            final nextId = data['nextActiveSessionId']?.toString();
            if (nextId != null && nextId.isNotEmpty) {
              unawaited(selectSession(nextId));
            } else {
              unawaited(refresh());
            }
          } else {
            _notify();
          }
        }
      case 'sessionReset':
        final sid = data['sessionId']?.toString();
        if (sid == activeSessionId && _activeSession != null) {
          _clearingView = false;
          _contextBreakdown = null;
          _pendingApprovalIds.remove(sid);
          _pendingQuestionIds.remove(sid);
          _activeSession = AgentSessionDetail(
            summary: _activeSession!.summary.copyWith(status: 'idle'),
          );
          _reconcileSelectedDiff();
          _notify();
        }
      case 'sessionActivated':
        final sid = data['sessionId']?.toString();
        if (sid != null && sid.isNotEmpty && sid != activeSessionId) {
          unawaited(selectSession(sid, remoteOnly: true));
        }
      case 'turnStarted':
        final sid = data['sessionId']?.toString();
        if (sid != null) {
          if (_patchSessionStatus(sid, 'running')) {
            _notify();
          }
        }
      case 'sessionUpdated':
        final rawSession = data['session'];
        if (rawSession is Map) {
          final summary = AgentSessionSummary.fromJson(
            Map<String, dynamic>.from(rawSession),
          );
          final updatedList = _upsertSessionSummary(summary);
          var changed = updatedList;
          if (summary.id == activeSessionId && _activeSession != null) {
            _activeSession = _activeSession!.copyWith(summary: summary);
            changed = true;
          }
          if (changed) _notify();
          if (summary.status == 'idle') {
            unawaited(_drainQueueForSession(summary.id));
          }
        }
      case 'turnCompleted':
        final sid = data['sessionId']?.toString();
        if (sid != null) {
          _turnActivityBySession.remove(sid);
          _pendingApprovalIds.remove(sid);
          _pendingQuestionIds.remove(sid);
          _patchSessionStatus(sid, 'idle');
          if (sid == activeSessionId && _activeSession != null) {
            _activeSession = _activeSession!.copyWith(
              streamingText: '',
              streamingReasoning: '',
              pendingApprovals: const [],
              pendingQuestions: const [],
            );
          }
          _notify();
          unawaited(_drainQueueForSession(sid));
        }
        unawaited(refresh());
      case 'error':
        final sid = data['sessionId']?.toString();
        final message = data['message']?.toString() ?? '';
        if (sid == activeSessionId && message.isNotEmpty) {
          _error = message;
          _notify();
        }
      case 'workspaceChanged':
        _scheduleWorkspaceRefresh();
      case 'sessionRewound':
      case 'resyncRequired':
      case 'reloaded':
      case 'providersUpdated':
        unawaited(refresh());
    }
  }

  Future<void> _drainQueueForSession(String sessionId) async {
    if (_disposed || _drainingSessions.contains(sessionId)) return;
    final queue = _queuedPrompts[sessionId];
    if (queue == null || queue.isEmpty) return;
    if (hasPendingAttention(sessionId)) return;
    if (sessionId == activeSessionId && _sending) return;
    _drainingSessions.add(sessionId);
    try {
      final next = queue.removeAt(0);
      if (queue.isEmpty) _queuedPrompts.remove(sessionId);
      _notify();
      if (sessionId == activeSessionId) {
        await sendPrompt(next);
      } else {
        try {
          await client.submitPrompt(sessionId, next);
        } catch (err) {
          _error = formatApiError(err);
          _notify();
        }
      }
    } finally {
      _drainingSessions.remove(sessionId);
    }
  }

  Future<T> _safe<T>(Future<T> Function() fn, T fallback) async {
    try {
      return await fn();
    } catch (_) {
      return fallback;
    }
  }

  void _reconcileSelectedDiff() {
    final selected = _selectedDiffPath;
    if (selected == null) return;
    if (!fileChanges.any((c) => c.path == selected)) {
      _selectedDiffPath = null;
      _selectedDiff = null;
    }
  }

  Future<void> refresh({bool clearError = false}) async {
    final refreshSeq = ++_refreshSeq;
    final seqAtStart = _selectSeq;
    final prevActiveId = activeSessionId;
    _loading = _snapshot == null;
    if (clearError) _error = null;
    _notify();
    try {
      final results = await Future.wait([
        client.fetchSnapshot(),
        _safe(client.fetchCommands, _commands),
        _safe(client.listWorkspaceFiles, _workspaceFiles),
        _safe(client.listFileChanges, _workspaceFileChanges),
        _safe(client.listSessionHistory, _history),
        _safe<ProvidersCatalog?>(
          client.fetchProvidersCatalog,
          _providersCatalog,
        ),
      ]);
      if (_disposed || refreshSeq != _refreshSeq) return;
      final snap = results[0] as AgentSnapshot;
      _snapshot = snap;
      if (_lastEventId == null && snap.eventId > 0) {
        _lastEventId = '${snap.eventId}';
      }
      _commands = results[1] as List<CommandItem>;
      _workspaceFiles = results[2] as List<String>;
      _workspaceFileChanges = results[3] as List<AgentFileChange>;
      _history = results[4] as List<AgentStoredSession>;
      _providersCatalog = results[5] as ProvidersCatalog?;
      if (_selectSeq == seqAtStart) {
        var nextActive = snap.activeSession;
        if (nextActive == null && snap.activeSessionId != null) {
          nextActive = await client.fetchSessionDetail(snap.activeSessionId!);
          if (_disposed || _selectSeq != seqAtStart) {
            _loading = false;
            _notify();
            return;
          }
        }
        final nextActiveId = nextActive?.summary.id;
        if (nextActiveId != prevActiveId) {
          _contextBreakdown = null;
        }
        _activeSession = nextActive;
      }
      _reconcileSelectedDiff();
      _loading = false;
      _notify();
    } catch (err) {
      if (_isUnauthorizedError(err)) {
        _setUnauthorizedError();
        return;
      }
      _loading = false;
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> createSession({String? cwd, String? acpPreset}) async {
    final seq = ++_selectSeq;
    try {
      _clearingView = false;
      _contextBreakdown = null;
      final created = await client.createSession(
        cwd: cwd,
        acpPreset: acpPreset,
      );
      final detail = await client.fetchSessionDetail(created.id);
      if (_disposed || seq != _selectSeq) return;
      _activeSession = detail;
      _lastCreatedSessionId = detail.summary.id;
      _reconcileSelectedDiff();
      await refresh();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  void _cacheSessionDetail(AgentSessionDetail detail) {
    final id = detail.summary.id;
    _sessionCache.remove(id);
    _sessionCache[id] = detail;
    while (_sessionCache.length > _maxSessionCacheEntries) {
      _sessionCache.remove(_sessionCache.keys.first);
    }
  }

  Future<void> selectSession(
    String sessionId, {
    bool remoteOnly = false,
  }) async {
    final seq = ++_selectSeq;
    _lastCreatedSessionId = null;
    try {
      _clearingView = false;
      _contextBreakdown = null;
      final cached = _sessionCache[sessionId];
      if (cached != null && _activeSession?.summary.id != sessionId) {
        _activeSession = cached;
        _notify();
      }
      final AgentSessionDetail detail;
      if (remoteOnly) {
        detail = await client.fetchSessionDetail(sessionId);
      } else {
        final alreadyOpen =
            _snapshot?.sessions.any((s) => s.id == sessionId) ?? false;
        if (alreadyOpen) {
          final results = await Future.wait<Object?>([
            client.activateSession(sessionId),
            client.fetchSessionDetail(sessionId),
          ]);
          detail = results[1]! as AgentSessionDetail;
        } else {
          await client.openSession(sessionId);
          detail = await client.fetchSessionDetail(sessionId);
        }
      }
      _cacheSessionDetail(detail);
      if (_disposed || seq != _selectSeq) return;
      _activeSession = detail;
      _contextBreakdown = null;
      _reconcileSelectedDiff();
      _notify();
    } catch (err) {
      if (_disposed || seq != _selectSeq) return;
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> closeSession(String sessionId) async {
    _lastCreatedSessionId = null;
    try {
      await client.closeSession(sessionId);
      _sessionCache.remove(sessionId);
      await refresh();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> forkSession(String sessionId, {String? turnId}) async {
    await forkSessionById(sessionId, turnId: turnId);
  }

  Future<bool> forkSessionById(String sessionId, {String? turnId}) async {
    try {
      _contextBreakdown = null;
      final forked = await client.forkSession(sessionId, turnId: turnId);
      await refresh();
      if (_disposed) return false;
      await selectSession(forked.id);
      _notice = 'Forked session.';
      _notify();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<void> compactSession({String? focus}) async {
    final sid = activeSessionId;
    if (sid == null) return;
    await compactSessionById(sid, focus: focus);
  }

  Future<bool> compactSessionById(String sessionId, {String? focus}) async {
    final trimmed = focus?.trim();
    final resolvedFocus = (trimmed != null && trimmed.isNotEmpty)
        ? trimmed
        : null;
    try {
      await client.compactSession(sessionId, focus: resolvedFocus);
      _notice = 'Session compacted.';
      if (sessionId == activeSessionId) {
        await refresh();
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

  Future<bool> mergeSessionContext({
    required String sourceSessionId,
    required String targetSessionId,
    bool compactTargetFirst = false,
  }) async {
    if (sourceSessionId == targetSessionId) {
      _error = 'Choose a different target task to merge context into.';
      _notify();
      return false;
    }
    try {
      final detail = await client.fetchSessionDetail(sourceSessionId);
      final handoff = _buildAgentContextHandoff(detail);
      if (compactTargetFirst) {
        await client.compactSession(targetSessionId);
      }
      await client.submitPrompt(targetSessionId, handoff);
      await selectSession(targetSessionId);
      _notice = 'Merged task context.';
      _notify();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  String _artifactStorageKey(String path) => '${activeSessionId ?? ''}::$path';

  List<ArtifactComment> artifactComments(String path) => List.unmodifiable(
    _artifactComments[_artifactStorageKey(path)] ?? const [],
  );

  ArtifactReviewStatus artifactStatus(String path) =>
      _artifactStatuses[_artifactStorageKey(path)] ??
      ArtifactReviewStatus.draft;

  void addArtifactComment(
    String path, {
    required String text,
    String section = '',
    String quote = '',
  }) {
    final trimmed = text.trim();
    if (trimmed.isEmpty) return;
    final key = _artifactStorageKey(path);
    final now = DateTime.now().millisecondsSinceEpoch;
    final id = 'cmt-$now-${++_artifactCommentSeq}';
    _artifactComments
        .putIfAbsent(key, () => <ArtifactComment>[])
        .add(
          ArtifactComment(
            id: id,
            text: trimmed,
            section: section.trim(),
            quote: quote.trim(),
            resolved: false,
            createdAtMs: now,
          ),
        );
    _notify();
  }

  void toggleArtifactCommentResolved(String path, String commentId) {
    final list = _artifactComments[_artifactStorageKey(path)];
    if (list == null) return;
    final idx = list.indexWhere((c) => c.id == commentId);
    if (idx == -1) return;
    final prev = list[idx];
    list[idx] = ArtifactComment(
      id: prev.id,
      text: prev.text,
      section: prev.section,
      quote: prev.quote,
      resolved: !prev.resolved,
      createdAtMs: prev.createdAtMs,
    );
    _notify();
  }

  void updateArtifactComment(String path, String commentId, String text) {
    final trimmed = text.trim();
    if (trimmed.isEmpty) return;
    final list = _artifactComments[_artifactStorageKey(path)];
    if (list == null) return;
    final idx = list.indexWhere((c) => c.id == commentId);
    if (idx == -1) return;
    final prev = list[idx];
    list[idx] = ArtifactComment(
      id: prev.id,
      text: trimmed,
      section: prev.section,
      quote: prev.quote,
      resolved: prev.resolved,
      createdAtMs: prev.createdAtMs,
    );
    _notify();
  }

  void deleteArtifactComment(String path, String commentId) {
    final key = _artifactStorageKey(path);
    final list = _artifactComments[key];
    if (list == null) return;
    final before = list.length;
    list.removeWhere((c) => c.id == commentId);
    if (list.length == before) return;
    if (list.isEmpty) _artifactComments.remove(key);
    _notify();
  }

  void setArtifactStatus(String path, ArtifactReviewStatus status) {
    final key = _artifactStorageKey(path);
    if (_artifactStatuses[key] == status) return;
    _artifactStatuses[key] = status;
    _notify();
  }

  void _writeFormattedArtifactComment(
    StringBuffer buf,
    int index,
    ArtifactComment comment,
  ) {
    final scope = comment.section.isNotEmpty
        ? '[${comment.section}]'
        : '[Whole document]';
    if (comment.quote.isNotEmpty) {
      final compactQuote = comment.quote.replaceAll(RegExp(r'\s+'), ' ').trim();
      buf.writeln('${index + 1}. $scope Regarding: "$compactQuote"');
      buf.writeln('   Comment: ${comment.text}');
    } else {
      buf.writeln('${index + 1}. $scope ${comment.text}');
    }
  }

  Future<bool> sendArtifactComments(
    String path, {
    String? contentSummary,
  }) async {
    final key = _artifactStorageKey(path);
    final unresolved = (_artifactComments[key] ?? const <ArtifactComment>[])
        .where((c) => !c.resolved)
        .toList(growable: false);
    final summary = contentSummary?.trim() ?? '';
    if (unresolved.isEmpty && summary.isEmpty) return false;
    final buf = StringBuffer()
      ..writeln(
        'Please revise the artifact `$path` based on these review comments:',
      );
    if (summary.isNotEmpty) {
      buf
        ..writeln()
        ..writeln('Context: $summary');
    }
    if (unresolved.isNotEmpty) {
      buf.writeln();
      for (var i = 0; i < unresolved.length; i++) {
        _writeFormattedArtifactComment(buf, i, unresolved[i]);
      }
    }
    buf
      ..writeln()
      ..write('Update the artifact and summarize what changed.');
    final prev = _artifactStatuses[key];
    _artifactStatuses[key] = ArtifactReviewStatus.changesRequested;
    _notify();
    final ok = await sendPrompt(buf.toString());
    if (!ok) {
      if (prev == null) {
        _artifactStatuses.remove(key);
      } else {
        _artifactStatuses[key] = prev;
      }
      _notify();
    }
    return ok;
  }

  Future<bool> approveArtifact(String path) async {
    final key = _artifactStorageKey(path);
    final unresolved = (_artifactComments[key] ?? const <ArtifactComment>[])
        .where((c) => !c.resolved)
        .toList(growable: false);
    final buf = StringBuffer()
      ..writeln('Approved artifact: `$path`.')
      ..writeln(
        'Proceed with implementing and executing the approved artifact.',
      );
    if (unresolved.isNotEmpty) {
      buf
        ..writeln()
        ..writeln('Incorporate these noted decisions:');
      for (var i = 0; i < unresolved.length; i++) {
        _writeFormattedArtifactComment(buf, i, unresolved[i]);
      }
    }
    final prev = _artifactStatuses[key];
    _artifactStatuses[key] = ArtifactReviewStatus.approved;
    _notify();
    final ok = await sendPrompt(buf.toString().trimRight());
    if (!ok) {
      if (prev == null) {
        _artifactStatuses.remove(key);
      } else {
        _artifactStatuses[key] = prev;
      }
      _notify();
    }
    return ok;
  }

  String _buildAgentContextHandoff(AgentSessionDetail detail) {
    final title = (detail.summary.title?.trim().isNotEmpty ?? false)
        ? detail.summary.title!.trim()
        : detail.summary.id;
    return buildContextHandoff(
      header: 'Context merged from task "$title" (${detail.summary.id}):',
      entries: detail.entries.map(
        (entry) => ContextHandoffEntry(
          type: entry.type,
          text: entry.text,
          name: entry.name,
          args: entry.args,
          hasEditDiff: entry.editDiff.isNotEmpty,
        ),
      ),
    );
  }

  Future<void> resetSession() async {
    final sid = activeSessionId;
    if (sid == null) return;
    try {
      await client.resetSession(sid);
      _sessionCache.remove(sid);
      _clearingView = false;
      _notice = 'Conversation reset.';
      await refresh();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  void clearTranscriptView() {
    _clearingView = true;
    _notify();
  }

  Future<void> deleteSession(String sessionId) async {
    _lastCreatedSessionId = null;
    try {
      await client.deleteSession(sessionId);
      _sessionCache.remove(sessionId);
      if (activeSessionId == sessionId) {
        _activeSession = null;
      }
      await refresh();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<bool> compactAndReplaceSession(
    String sessionId, {
    String? focus,
  }) async {
    try {
      final newId = await client.compactAndReplaceSession(
        sessionId,
        focus: focus,
      );
      _sessionCache.remove(sessionId);
      await refresh();
      if (newId != null && newId.isNotEmpty) {
        await selectSession(newId);
      }
      _notice = 'Compacted memory into a new task.';
      _notify();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<void> switchWorkspace(String path) async {
    try {
      final sid = activeSessionId;
      if (sid != null) {
        await client.switchWorkspace(sid, path);
      } else {
        await client.createSession(cwd: path);
      }
      _selectedDiffPath = null;
      _selectedDiff = null;
      await refresh();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<bool> sendPrompt(String text, {List<String>? attachments}) async {
    final trimmed = text.trim();
    final activeAttachments = attachments ?? _attachments;
    if ((trimmed.isEmpty && activeAttachments.isEmpty) || _sending) {
      return false;
    }
    final currentSid = activeSessionId;
    if (isRunning && currentSid != null && trimmed.isNotEmpty) {
      _queuedPrompts.putIfAbsent(currentSid, () => <String>[]).add(trimmed);
      _notify();
      return true;
    }
    if (isRunning && currentSid != null) return false;
    _clearingView = false;
    _sending = true;
    _error = null;
    _notify();
    try {
      var sid = currentSid;
      if (sid == null) {
        final created = await client.createSession();
        sid = created.id;
      }
      final payloadAttachments = activeAttachments
          .map(
            (path) => <String, dynamic>{
              'path': path,
              'kind': isDirectoryDropPath(path) ? 'dir' : 'file',
            },
          )
          .toList(growable: false);
      final seqAtStart = _selectSeq;
      await client.submitPrompt(sid, trimmed, attachments: payloadAttachments);
      if (attachments == null) {
        _attachments.clear();
      }
      final detail = await client.fetchSessionDetail(sid);
      if (!_disposed && _selectSeq == seqAtStart && activeSessionId == sid) {
        _activeSession = detail;
      }
      return true;
    } catch (err) {
      _error = formatApiError(err);
      return false;
    } finally {
      _sending = false;
      _notify();
    }
  }

  Future<void> steerQueued(int index) async {
    final sid = activeSessionId;
    if (sid == null) return;
    final queue = _queuedPrompts[sid];
    if (queue == null || index < 0 || index >= queue.length) return;
    final text = queue.removeAt(index);
    if (queue.isEmpty) _queuedPrompts.remove(sid);
    _notify();
    try {
      await client.steerPrompt(sid, text);
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<String> _ensureActiveSessionId() async {
    final existing = activeSessionId;
    if (existing != null) return existing;
    final created = await client.createSession();
    final detail = await client.fetchSessionDetail(created.id);
    if (_disposed) return created.id;
    _activeSession = detail;
    _lastCreatedSessionId = detail.summary.id;
    _upsertSessionSummary(detail.summary);
    _notify();
    return created.id;
  }

  Future<bool> runShell(String command) async {
    final trimmed = command.trim();
    if (trimmed.isEmpty) return false;
    _appendTerminal('\$ $trimmed');
    _notify();
    try {
      final sid = await _ensureActiveSessionId();
      final out = await client.runShell(sid, trimmed);
      if (out.trim().isNotEmpty) {
        for (final line in out.split('\n')) {
          _appendTerminal(line);
        }
      }
      _notice = out.trim().isEmpty ? 'Command finished.' : out.trim();
      _notify();
      return true;
    } catch (err) {
      _appendTerminal('error: $err');
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<void> runHostAction(String command) async {
    try {
      final text = await client.runHostAction(command);
      if (text.trim().isNotEmpty) {
        _notice = text.trim();
      }
      await refresh();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> cancelActive() async {
    final sid = activeSessionId;
    if (sid == null) return;
    final seqAtStart = _selectSeq;
    try {
      await client.cancelSession(sid);
      final detail = await client.fetchSessionDetail(sid);
      if (!_disposed && _selectSeq == seqAtStart && activeSessionId == sid) {
        _activeSession = detail;
        _notify();
      }
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> decideApproval(
    AgentApprovalRequest request,
    String decisionType, {
    String? scope,
    String? reason,
  }) async {
    final sid = activeSessionId;
    if (sid == null || _busyApprovals.contains(request.requestId)) return;
    _busyApprovals.add(request.requestId);
    try {
      await client.decideApproval(
        sid,
        request.requestId,
        decisionType,
        scope: scope,
        reason: reason,
      );
      _pendingApprovalIds[sid]?.remove(request.requestId);
      if (_pendingApprovalIds[sid]?.isEmpty ?? false) {
        _pendingApprovalIds.remove(sid);
      }
      if (_activeSession != null) {
        final next = _activeSession!.pendingApprovals
            .where((a) => a.requestId != request.requestId)
            .toList(growable: false);
        _activeSession = _activeSession!.copyWith(pendingApprovals: next);
      }
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    } finally {
      _busyApprovals.remove(request.requestId);
    }
  }

  Future<void> answerQuestion(
    AgentQuestionRequest request,
    List<Map<String, dynamic>> answers, {
    bool cancel = false,
  }) async {
    final sid = activeSessionId;
    if (sid == null || _busyQuestions.contains(request.requestId)) return;
    _busyQuestions.add(request.requestId);
    try {
      await client.answerQuestion(
        sid,
        request.requestId,
        answers,
        cancel: cancel,
      );
      _pendingQuestionIds[sid]?.remove(request.requestId);
      if (_pendingQuestionIds[sid]?.isEmpty ?? false) {
        _pendingQuestionIds.remove(sid);
      }
      if (_activeSession != null) {
        final next = _activeSession!.pendingQuestions
            .where((q) => q.requestId != request.requestId)
            .toList(growable: false);
        _activeSession = _activeSession!.copyWith(pendingQuestions: next);
      }
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    } finally {
      _busyQuestions.remove(request.requestId);
    }
  }

  Future<String?> rewindTurn(String turnId, {String scope = 'both'}) async {
    final sid = activeSessionId;
    if (sid == null) return null;
    try {
      final restored = await client.rewindSession(sid, turnId, scope: scope);
      await refresh();
      return restored;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return null;
    }
  }

  Future<void> setModel(String provider, String model) async {
    try {
      final sid = await _ensureActiveSessionId();
      final updated = await client.setModel(sid, provider, model);
      if (_activeSession != null) {
        _activeSession = _activeSession!.copyWith(summary: updated);
      }
      _upsertSessionSummary(updated);
      _providersCatalog = await _safe(
        client.fetchProvidersCatalog,
        _providersCatalog,
      );
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> setMode(String mode) async {
    try {
      final sid = await _ensureActiveSessionId();
      final seqAtStart = _selectSeq;
      await client.setMode(sid, mode);
      final detail = await client.fetchSessionDetail(sid);
      if (_disposed) return;
      _upsertSessionSummary(detail.summary);
      if (_selectSeq == seqAtStart && activeSessionId == sid) {
        _activeSession = detail;
      }
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> cycleMode() async {
    final current = _activeSession?.summary.approvalMode ?? 'ask';
    const order = ['ask', 'auto', 'plan'];
    final next = order[(order.indexOf(current) + 1) % order.length];
    await setMode(next);
  }

  Future<void> setEffort(String effort) async {
    try {
      final sid = await _ensureActiveSessionId();
      final updated = await client.setSampling(sid, effort: effort);
      if (_activeSession != null) {
        _activeSession = _activeSession!.copyWith(summary: updated);
      }
      _upsertSessionSummary(updated);
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> setTemperature(double? temperature) async {
    try {
      final sid = await _ensureActiveSessionId();
      final updated = await client.setSampling(sid, temperature: temperature);
      if (_activeSession != null) {
        _activeSession = _activeSession!.copyWith(summary: updated);
      }
      _upsertSessionSummary(updated);
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      rethrow;
    }
  }

  Future<void> setModelContextWindow(
    String provider,
    String model,
    int? contextWindowTokens,
  ) async {
    _providersCatalog = await client.setModelContextWindow(
      provider,
      model,
      contextWindowTokens,
    );
    _notify();
  }

  Future<void> forgetModel(String provider, String model) async {
    await client.updateSettings({
      'forgetModel': {'provider': provider, 'model': model},
    });
    _providersCatalog = await client.fetchProvidersCatalog();
    _notify();
  }

  Future<void> loadDiff(String path, {String status = 'M'}) async {
    final seq = ++_diffSeq;
    _selectedDiffPath = path;
    _notify();
    try {
      final loaded = await client.fetchFileDiff(path, status: status);
      if (_disposed || seq != _diffSeq) return;
      _selectedDiff = loaded;
      _diffCache[path] = loaded;
      _notify();
    } catch (err) {
      if (_disposed || seq != _diffSeq) return;
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> stageFile(String path, {required bool stage}) async {
    try {
      await client.stageFile(path, stage: stage);
      _workspaceFileChanges = await client.listFileChanges();
      final sessionChanges = fileChanges;
      if (_selectedDiffPath == path) {
        var status = 'M';
        for (final c in sessionChanges) {
          if (c.path == path) {
            status = c.status;
            break;
          }
        }
        final diffSeq = ++_diffSeq;
        final loaded = await client.fetchFileDiff(path, status: status);
        if (_disposed) return;
        _diffCache[path] = loaded;
        if (diffSeq == _diffSeq && _selectedDiffPath == path) {
          _selectedDiff = loaded;
        }
      }
      _reconcileSelectedDiff();
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> applyAllChanges() async {
    final unstaged = fileChanges
        .where((c) => !c.staged)
        .toList(growable: false);
    if (unstaged.isEmpty) {
      _notice = 'All changes are already accepted.';
      _notify();
      return;
    }
    try {
      for (final file in unstaged) {
        await client.stageFile(file.path, stage: true);
      }
      _workspaceFileChanges = await client.listFileChanges();
      _reconcileSelectedDiff();
      _notice = 'Accepted ${unstaged.length} changed file(s).';
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> revertFile(
    String path, {
    String status = 'M',
    bool staged = false,
    bool unstaged = true,
  }) async {
    final escaped = path.replaceAll("'", "'\\''");
    if (status == '??') {
      final ok = await runShell("git clean -f -- '$escaped'");
      if (!ok) return;
      try {
        _workspaceFileChanges = await client.listFileChanges();
        _diffCache.remove(path);
        _reconcileSelectedDiff();
        if (_selectedDiffPath == path) {
          _selectedDiffPath = null;
          _selectedDiff = null;
        }
        _notice = 'Deleted untracked file $path.';
        _notify();
      } catch (err) {
        _error = formatApiError(err);
        _notify();
      }
      return;
    }

    if (status.toUpperCase().startsWith('A')) {
      try {
        await client.stageFile(path, stage: false);
        _workspaceFileChanges = await client.listFileChanges();
        _diffCache.remove(path);
        _reconcileSelectedDiff();
        if (_selectedDiffPath == path) {
          _selectedDiffPath = null;
          _selectedDiff = null;
        }
        _notice = 'Unstaged new file $path (file kept on disk).';
        _notify();
      } catch (err) {
        _error = formatApiError(err);
        _notify();
      }
      return;
    }

    if (staged) {
      try {
        await client.stageFile(path, stage: false);
      } catch (err) {
        _error = formatApiError(err);
        _notify();
        return;
      }
    }

    if (unstaged || staged) {
      final ok = await runShell("git checkout -- '$escaped'");
      if (!ok) return;
    }

    try {
      _workspaceFileChanges = await client.listFileChanges();
      _diffCache.remove(path);
      _reconcileSelectedDiff();
      if (_selectedDiffPath == path) {
        _selectedDiffPath = null;
        _selectedDiff = null;
      }
      _notice = 'Reverted $path.';
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<void> loadMemories() async {
    try {
      _memories = await client.listMemories();
      _notify();
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<bool> deleteMemory(String id) async {
    try {
      final deleted = await client.deleteMemory(id);
      if (!deleted) {
        _error = 'Memory not found.';
        _notify();
        return false;
      }
      _memories = _memories.where((m) => m.id != id).toList(growable: false);
      _notify();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<bool> toggleMemoryPin(AgentMemory memory) async {
    try {
      final updated = await client.setMemoryPinned(memory.id, !memory.pinned);
      if (updated == null) {
        _error = 'Memory not found.';
        _notify();
        return false;
      }
      _memories = [for (final m in _memories) m.id == memory.id ? updated : m];
      _notify();
      return true;
    } catch (err) {
      _error = formatApiError(err);
      _notify();
      return false;
    }
  }

  Future<int> clearMemoriesByKind(String kind) async {
    final targets = _memories
        .where((m) => m.kind == kind)
        .toList(growable: false);
    if (targets.isEmpty) return 0;
    var removed = 0;
    String? lastError;
    for (final memory in targets) {
      try {
        if (await client.deleteMemory(memory.id)) {
          removed++;
        }
      } catch (err) {
        lastError = formatApiError(err);
      }
    }
    try {
      _memories = await client.listMemories();
    } catch (err) {
      lastError ??= formatApiError(err);
    }
    if (removed > 0) {
      final noun = removed == 1 ? 'memory' : 'memories';
      _notice = 'Removed $removed $kind $noun.';
    }
    if (lastError != null) {
      _error = lastError;
    }
    _notify();
    return removed;
  }

  Future<void> loadContext() async {
    final sid = activeSessionId;
    if (sid == null) return;
    final seq = _selectSeq;
    try {
      final breakdown = await client.fetchContextBreakdown(sid);
      if (_disposed || seq != _selectSeq || sid != activeSessionId) return;
      _contextBreakdown = breakdown.isEmpty ? null : breakdown;
      _notify();
    } catch (err) {
      if (_disposed || seq != _selectSeq) return;
      final msg = err.toString();
      if (msg.contains('(404)') || msg.contains('notFound')) {
        _contextBreakdown = null;
        _notify();
        return;
      }
      _error = formatApiError(err);
      _notify();
    }
  }

  Future<List<WorkspaceSearchMatch>> searchWorkspace(
    String mode,
    String query,
  ) {
    return client.searchWorkspace(mode, query);
  }

  Future<void> refreshMcpAuth() async {
    try {
      final servers = await client.fetchMcpAuthStatus(refresh: true);
      _replaceMcpServers(servers);
    } catch (err) {
      _error = formatApiError(err);
      _notify();
    }
  }

  void _replaceMcpServers(List<AgentMcpServer> servers) {
    final snapshot = _snapshot;
    final info = snapshot?.hostInfo;
    if (info == null || snapshot == null) return;
    _snapshot = AgentSnapshot(
      eventId: snapshot.eventId,
      activeSessionId: snapshot.activeSessionId,
      sessions: snapshot.sessions,
      activeSession: snapshot.activeSession,
      fileChanges: snapshot.fileChanges,
      hostInfo: info.copyWith(mcpServers: servers),
      raw: snapshot.raw,
    );
    _notify();
  }

  Future<String> startMcpOAuth(String server) => client.startMcpOAuth(server);

  Future<void> completeMcpOAuth(String server, String callbackInput) async {
    _replaceMcpServers(await client.completeMcpOAuth(server, callbackInput));
  }

  Future<void> clearMcpAuth(String server) async {
    _replaceMcpServers(await client.clearMcpAuth(server));
  }

  void _notify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _workspaceRefreshTimer?.cancel();
    _sseSub?.cancel();
    super.dispose();
  }
}
