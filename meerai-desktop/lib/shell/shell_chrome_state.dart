import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';

import '../api/protocol_models.dart';
import '../api/studio_api_client.dart';
import '../config/desktop_config.dart';
import '../config/pane_size_store.dart';

class ModeRailLayout {
  const ModeRailLayout({
    this.leftOpen = true,
    this.rightOpen = false,
    this.leftWidth = 240,
    this.rightWidth = 520,
  });

  final bool leftOpen;
  final bool rightOpen;
  final double leftWidth;
  final double rightWidth;

  ModeRailLayout copyWith({
    bool? leftOpen,
    bool? rightOpen,
    double? leftWidth,
    double? rightWidth,
  }) {
    return ModeRailLayout(
      leftOpen: leftOpen ?? this.leftOpen,
      rightOpen: rightOpen ?? this.rightOpen,
      leftWidth: leftWidth ?? this.leftWidth,
      rightWidth: rightWidth ?? this.rightWidth,
    );
  }

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is ModeRailLayout &&
            other.leftOpen == leftOpen &&
            other.rightOpen == rightOpen &&
            other.leftWidth == leftWidth &&
            other.rightWidth == rightWidth;
  }

  @override
  int get hashCode => Object.hash(leftOpen, rightOpen, leftWidth, rightWidth);
}

class AgentChromeSnapshot {
  const AgentChromeSnapshot({
    this.sessions = const [],
    this.activeSession,
    this.metrics = const AgentTurnMetrics(),
    this.context,
    this.hostInfo,
    this.workspaceRoot,
    this.queuedCount = 0,
    this.changedFilesCount = 0,
    this.diffAdditions = 0,
    this.diffDeletions = 0,
    this.hasDiffTotals = false,
    this.activeTasksCount = 0,
    this.pendingApprovals = const [],
    this.pendingQuestions = const [],
    this.pendingRequestCount = 0,
    this.waitingSessions = const [],
  });

  final List<AgentSessionSummary> sessions;
  final AgentSessionSummary? activeSession;
  final AgentTurnMetrics metrics;
  final Map<String, dynamic>? context;
  final AgentHostInfo? hostInfo;
  final String? workspaceRoot;
  final int queuedCount;
  final int changedFilesCount;
  final int diffAdditions;
  final int diffDeletions;
  final bool hasDiffTotals;
  final int activeTasksCount;
  final List<AgentApprovalRequest> pendingApprovals;
  final List<AgentQuestionRequest> pendingQuestions;
  final int pendingRequestCount;
  final List<AgentSessionSummary> waitingSessions;

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is AgentChromeSnapshot &&
        other.activeSession?.id == activeSession?.id &&
        other.activeSession?.title == activeSession?.title &&
        other.activeSession?.cwd == activeSession?.cwd &&
        other.activeSession?.status == activeSession?.status &&
        other.activeSession?.activeTurnId == activeSession?.activeTurnId &&
        other.activeSession?.model == activeSession?.model &&
        other.sessions.length == sessions.length &&
        other.workspaceRoot == workspaceRoot &&
        other.queuedCount == queuedCount &&
        other.changedFilesCount == changedFilesCount &&
        other.diffAdditions == diffAdditions &&
        other.diffDeletions == diffDeletions &&
        other.hasDiffTotals == hasDiffTotals &&
        other.activeTasksCount == activeTasksCount &&
        other.pendingRequestCount == pendingRequestCount &&
        listEquals(
          [for (final a in other.pendingApprovals) a.requestId],
          [for (final a in pendingApprovals) a.requestId],
        ) &&
        listEquals(
          [for (final q in other.pendingQuestions) q.requestId],
          [for (final q in pendingQuestions) q.requestId],
        ) &&
        listEquals(
          [for (final s in other.waitingSessions) s.id],
          [for (final s in waitingSessions) s.id],
        ) &&
        identical(other.hostInfo, hostInfo);
  }

  @override
  int get hashCode => Object.hash(
    activeSession?.id,
    activeSession?.title,
    activeSession?.status,
    activeSession?.activeTurnId,
    sessions.length,
    workspaceRoot,
    queuedCount,
    changedFilesCount,
    diffAdditions,
    diffDeletions,
    hasDiffTotals,
    activeTasksCount,
    pendingRequestCount,
    Object.hashAll([for (final a in pendingApprovals) a.requestId]),
    Object.hashAll([for (final q in pendingQuestions) q.requestId]),
    Object.hashAll([for (final s in waitingSessions) s.id]),
    identityHashCode(hostInfo),
  );
}

class HubChromeSnapshot {
  const HubChromeSnapshot({
    this.workspacePath,
    this.workspaceName,
    this.activeAgentId,
    this.activeAgentName,
    this.activeSessionId,
    this.activeChatTitle,
    this.activeRunState,
    this.attentionCount = 0,
    this.notifications = const [],
    this.unreadNotificationCount = 0,
    this.inboxItems = const [],
    this.permissionRequests = const [],
    this.envRequests = const [],
    this.metrics = const AgentTurnMetrics(),
    this.context,
    this.isRunning = false,
  });

  final String? workspacePath;
  final String? workspaceName;
  final String? activeAgentId;
  final String? activeAgentName;
  final String? activeSessionId;
  final String? activeChatTitle;
  final String? activeRunState;
  final int attentionCount;
  final List<HubNotification> notifications;
  final int unreadNotificationCount;
  final List<HubInboxItem> inboxItems;
  final List<HubPermissionRequest> permissionRequests;
  final List<HubEnvRequest> envRequests;
  final AgentTurnMetrics metrics;
  final Map<String, dynamic>? context;
  final bool isRunning;

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is HubChromeSnapshot &&
        other.workspacePath == workspacePath &&
        other.workspaceName == workspaceName &&
        other.activeAgentId == activeAgentId &&
        other.activeAgentName == activeAgentName &&
        other.activeSessionId == activeSessionId &&
        other.activeChatTitle == activeChatTitle &&
        other.activeRunState == activeRunState &&
        other.attentionCount == attentionCount &&
        other.unreadNotificationCount == unreadNotificationCount &&
        other.isRunning == isRunning &&
        listEquals(
          [
            for (final n in other.notifications)
              '${n.id}:${n.acknowledged}:${n.summary}',
          ],
          [
            for (final n in notifications)
              '${n.id}:${n.acknowledged}:${n.summary}',
          ],
        ) &&
        listEquals(
          [for (final i in other.inboxItems) '${i.sessionId}:${i.requestId}'],
          [for (final i in inboxItems) '${i.sessionId}:${i.requestId}'],
        ) &&
        listEquals(
          [for (final r in other.permissionRequests) r.id],
          [for (final r in permissionRequests) r.id],
        ) &&
        listEquals(
          [for (final r in other.envRequests) r.id],
          [for (final r in envRequests) r.id],
        );
  }

  @override
  int get hashCode => Object.hash(
    workspacePath,
    workspaceName,
    activeAgentId,
    activeAgentName,
    activeSessionId,
    activeChatTitle,
    activeRunState,
    attentionCount,
    unreadNotificationCount,
    isRunning,
    Object.hashAll([
      for (final n in notifications) '${n.id}:${n.acknowledged}:${n.summary}',
    ]),
    Object.hashAll([
      for (final i in inboxItems) '${i.sessionId}:${i.requestId}',
    ]),
    Object.hashAll([for (final r in permissionRequests) r.id]),
    Object.hashAll([for (final r in envRequests) r.id]),
  );
}

class StudioChromeSnapshot {
  const StudioChromeSnapshot({
    this.activeProjectId,
    this.activeProjectName,
    this.activeProjectPath,
    this.activeKind,
    this.activeModules = const [],
    this.activeTab,
    this.activeTabLabel,
    this.isRunning = false,
    this.needsReviewCount = 0,
    this.needsReview,
  });

  final String? activeProjectId;
  final String? activeProjectName;
  final String? activeProjectPath;
  final String? activeKind;
  final List<String> activeModules;
  final String? activeTab;
  final String? activeTabLabel;
  final bool isRunning;
  final int needsReviewCount;
  final StudioNeedsReviewInfo? needsReview;

  StudioChromeSnapshot copyWith({
    bool? isRunning,
    int? needsReviewCount,
    StudioNeedsReviewInfo? needsReview,
    bool clearNeedsReview = false,
  }) {
    return StudioChromeSnapshot(
      activeProjectId: activeProjectId,
      activeProjectName: activeProjectName,
      activeProjectPath: activeProjectPath,
      activeKind: activeKind,
      activeModules: activeModules,
      activeTab: activeTab,
      activeTabLabel: activeTabLabel,
      isRunning: isRunning ?? this.isRunning,
      needsReviewCount: needsReviewCount ?? this.needsReviewCount,
      needsReview: clearNeedsReview ? null : (needsReview ?? this.needsReview),
    );
  }

  static String _needsReviewSignature(StudioNeedsReviewInfo? nr) {
    if (nr == null) return '';
    return [
      for (final a in nr.approvals) 'a:${a.requestId}',
      for (final q in nr.questions) 'q:${q.requestId}',
      for (final p in nr.permissionRequests) 'p:${p.id}',
      for (final c in nr.changeRequests) 'c:${c.id}:${c.status}',
      if (nr.changeRequests.isEmpty)
        for (final id in nr.changeRequestsInReview) 'ci:$id',
    ].join(',');
  }

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is StudioChromeSnapshot &&
        other.activeProjectId == activeProjectId &&
        other.activeProjectName == activeProjectName &&
        other.activeProjectPath == activeProjectPath &&
        other.activeKind == activeKind &&
        listEquals(other.activeModules, activeModules) &&
        other.activeTab == activeTab &&
        other.activeTabLabel == activeTabLabel &&
        other.isRunning == isRunning &&
        other.needsReviewCount == needsReviewCount &&
        _needsReviewSignature(other.needsReview) ==
            _needsReviewSignature(needsReview);
  }

  @override
  int get hashCode => Object.hash(
    activeProjectId,
    activeProjectName,
    activeProjectPath,
    activeKind,
    Object.hashAll(activeModules),
    activeTab,
    activeTabLabel,
    isRunning,
    needsReviewCount,
    _needsReviewSignature(needsReview),
  );
}

class AgentChromeActions {
  VoidCallback? onNewSession;
  ValueChanged<String>? onSelectSession;
  ValueChanged<String>? onCloseSession;
  Future<void> Function(String sessionId)? onNavigateTo;
  VoidCallback? onOpenCommandPalette;
  VoidCallback? onOpenModelPicker;
  VoidCallback? onCycleMode;
  VoidCallback? onOpenDiff;
  VoidCallback? onOpenFiles;
  VoidCallback? onOpenReview;
  VoidCallback? onOpenArtifacts;
  VoidCallback? onOpenTerminal;
  VoidCallback? onOpenContext;
  VoidCallback? onOpenMemory;
  VoidCallback? onOpenRuns;
  VoidCallback? onOpenSearch;
  VoidCallback? onOpenMcp;
  VoidCallback? onSwitchWorkspace;
  VoidCallback? onReload;

  void clear() {
    onNewSession = null;
    onSelectSession = null;
    onCloseSession = null;
    onNavigateTo = null;
    onOpenCommandPalette = null;
    onOpenModelPicker = null;
    onCycleMode = null;
    onOpenDiff = null;
    onOpenFiles = null;
    onOpenReview = null;
    onOpenArtifacts = null;
    onOpenTerminal = null;
    onOpenContext = null;
    onOpenMemory = null;
    onOpenRuns = null;
    onOpenSearch = null;
    onOpenMcp = null;
    onSwitchWorkspace = null;
    onReload = null;
  }
}

class HubChromeActions {
  VoidCallback? onRefresh;
  VoidCallback? onOpenVault;
  VoidCallback? onToggleAttention;
  VoidCallback? onNewChat;
  VoidCallback? onOpenSearch;
  VoidCallback? onOpenModelPicker;
  VoidCallback? onCycleMode;
  VoidCallback? onOpenWorkspaceSettings;
  ValueChanged<int>? onOpenWorkspaceSettingsSection;
  Future<void> Function(String workspace, {String? agentId, String? sessionId})?
  onNavigateTo;
  ValueChanged<String>? onAckNotification;
  VoidCallback? onAckAllNotifications;
  VoidCallback? onClearNotifications;
  ValueChanged<String>? onDismissNotification;
  ValueChanged<HubNotification>? onOpenNotification;

  void clear() {
    onRefresh = null;
    onOpenVault = null;
    onToggleAttention = null;
    onNewChat = null;
    onOpenSearch = null;
    onOpenModelPicker = null;
    onCycleMode = null;
    onOpenWorkspaceSettings = null;
    onOpenWorkspaceSettingsSection = null;
    onNavigateTo = null;
    onAckNotification = null;
    onAckAllNotifications = null;
    onClearNotifications = null;
    onDismissNotification = null;
    onOpenNotification = null;
  }
}

class StudioChromeActions {
  VoidCallback? onNewProject;
  VoidCallback? onOpenSearch;
  VoidCallback? onOpenModelPicker;
  VoidCallback? onOpenProjectSettings;
  VoidCallback? onToggleTerminal;
  VoidCallback? onOpenChat;
  VoidCallback? onOpenReview;
  VoidCallback? onOpenFiles;
  VoidCallback? onOpenWorkers;
  VoidCallback? onOpenRuns;
  VoidCallback? onOpenProjectTab;
  VoidCallback? onRefresh;
  Future<void> Function(String projectId, {String? tab})? onNavigateTo;

  void clear() {
    onNewProject = null;
    onOpenSearch = null;
    onOpenModelPicker = null;
    onOpenProjectSettings = null;
    onToggleTerminal = null;
    onOpenChat = null;
    onOpenReview = null;
    onOpenFiles = null;
    onOpenWorkers = null;
    onOpenRuns = null;
    onOpenProjectTab = null;
    onRefresh = null;
    onNavigateTo = null;
  }
}

class ShellChromeState extends ChangeNotifier {
  bool _disposed = false;
  bool _notifyScheduled = false;

  final Map<DesktopAppMode, ModeRailLayout> _layouts = {
    DesktopAppMode.agent: const ModeRailLayout(),
    DesktopAppMode.hub: const ModeRailLayout(),
    DesktopAppMode.studio: const ModeRailLayout(),
  };

  final ValueNotifier<AgentChromeSnapshot> agentChrome =
      ValueNotifier<AgentChromeSnapshot>(const AgentChromeSnapshot());
  final ValueNotifier<HubChromeSnapshot> hubChrome =
      ValueNotifier<HubChromeSnapshot>(const HubChromeSnapshot());
  final ValueNotifier<StudioChromeSnapshot> studioChrome =
      ValueNotifier<StudioChromeSnapshot>(const StudioChromeSnapshot());

  final AgentChromeActions agentActions = AgentChromeActions();
  final HubChromeActions hubActions = HubChromeActions();
  final StudioChromeActions studioActions = StudioChromeActions();
  PaneSizeStore? _paneSizeStore;

  void attachPaneSizeStore(PaneSizeStore store) {
    _paneSizeStore = store;
    var changed = false;
    for (final mode in DesktopAppMode.values) {
      final current = railLayoutFor(mode);
      final left = store
          .read(
            '${mode.wireName}.left',
            current.leftWidth,
          )
          .clamp(200.0, 420.0);
      final right = store
          .read(
            '${mode.wireName}.right',
            current.rightWidth,
          )
          .clamp(320.0, 1400.0);
      final next = current.copyWith(leftWidth: left, rightWidth: right);
      if (next != current) {
        _layouts[mode] = next;
        changed = true;
      }
    }
    if (changed) _emit();
  }

  void _emit() {
    if (_disposed) return;
    final phase = SchedulerBinding.instance.schedulerPhase;
    if (phase == SchedulerPhase.idle ||
        phase == SchedulerPhase.postFrameCallbacks) {
      notifyListeners();
      return;
    }
    if (_notifyScheduled) return;
    _notifyScheduled = true;
    SchedulerBinding.instance.addPostFrameCallback((_) {
      _notifyScheduled = false;
      if (!_disposed) {
        notifyListeners();
      }
    });
  }

  @override
  void dispose() {
    _disposed = true;
    agentChrome.dispose();
    hubChrome.dispose();
    studioChrome.dispose();
    super.dispose();
  }

  ModeRailLayout railLayoutFor(DesktopAppMode mode) =>
      _layouts[mode] ?? const ModeRailLayout();

  void _updateLayout(
    DesktopAppMode mode,
    ModeRailLayout Function(ModeRailLayout current) mutate,
  ) {
    final current = railLayoutFor(mode);
    final next = mutate(current);
    if (next == current) return;
    _layouts[mode] = next;
    _emit();
  }

  void toggleLeftRailFor(DesktopAppMode mode) =>
      _updateLayout(mode, (l) => l.copyWith(leftOpen: !l.leftOpen));

  void toggleRightRailFor(DesktopAppMode mode, {bool? open}) =>
      _updateLayout(mode, (l) => l.copyWith(rightOpen: open ?? !l.rightOpen));

  void setLeftWidthFor(DesktopAppMode mode, double width) {
    final clamped = width.clamp(200.0, 420.0);
    _paneSizeStore?.write('${mode.wireName}.left', clamped);
    _updateLayout(mode, (l) => l.copyWith(leftWidth: clamped));
  }

  void setRightWidthFor(DesktopAppMode mode, double width) {
    final clamped = width.clamp(320.0, 1400.0);
    _paneSizeStore?.write('${mode.wireName}.right', clamped);
    _updateLayout(mode, (l) => l.copyWith(rightWidth: clamped));
  }

  bool get agentLeftRailOpen => railLayoutFor(DesktopAppMode.agent).leftOpen;
  bool get agentRightRailOpen => railLayoutFor(DesktopAppMode.agent).rightOpen;
  double get agentLeftWidth => railLayoutFor(DesktopAppMode.agent).leftWidth;
  double get agentRightWidth => railLayoutFor(DesktopAppMode.agent).rightWidth;

  bool get hubLeftRailOpen => railLayoutFor(DesktopAppMode.hub).leftOpen;
  bool get hubRightRailOpen => railLayoutFor(DesktopAppMode.hub).rightOpen;
  double get hubLeftWidth => railLayoutFor(DesktopAppMode.hub).leftWidth;
  double get hubRightWidth => railLayoutFor(DesktopAppMode.hub).rightWidth;

  bool get studioLeftRailOpen => railLayoutFor(DesktopAppMode.studio).leftOpen;
  bool get studioRightRailOpen =>
      railLayoutFor(DesktopAppMode.studio).rightOpen;
  double get studioLeftWidth => railLayoutFor(DesktopAppMode.studio).leftWidth;
  double get studioRightWidth =>
      railLayoutFor(DesktopAppMode.studio).rightWidth;

  List<AgentSessionSummary> get agentSessions => agentChrome.value.sessions;
  AgentSessionSummary? get agentActiveSession =>
      agentChrome.value.activeSession;
  AgentTurnMetrics get agentMetrics => agentChrome.value.metrics;
  Map<String, dynamic>? get agentContext => agentChrome.value.context;
  AgentHostInfo? get agentHostInfo => agentChrome.value.hostInfo;
  String? get agentWorkspaceRoot => agentChrome.value.workspaceRoot;
  int get agentQueuedCount => agentChrome.value.queuedCount;
  int get agentChangedFilesCount => agentChrome.value.changedFilesCount;
  int get agentDiffAdditions => agentChrome.value.diffAdditions;
  int get agentDiffDeletions => agentChrome.value.diffDeletions;
  bool get agentHasDiffTotals => agentChrome.value.hasDiffTotals;
  int get agentActiveTasksCount => agentChrome.value.activeTasksCount;
  List<AgentApprovalRequest> get agentPendingApprovals =>
      agentChrome.value.pendingApprovals;
  List<AgentQuestionRequest> get agentPendingQuestions =>
      agentChrome.value.pendingQuestions;
  int get agentPendingRequestCount {
    final activeCount =
        agentPendingApprovals.length + agentPendingQuestions.length;
    return agentChrome.value.pendingRequestCount > activeCount
        ? agentChrome.value.pendingRequestCount
        : activeCount;
  }

  List<AgentSessionSummary> get agentWaitingSessions =>
      agentChrome.value.waitingSessions;

  String? get hubWorkspacePath => hubChrome.value.workspacePath;
  String? get hubWorkspaceName => hubChrome.value.workspaceName;
  String? get hubActiveAgentId => hubChrome.value.activeAgentId;
  String? get hubActiveAgentName => hubChrome.value.activeAgentName;
  String? get hubActiveSessionId => hubChrome.value.activeSessionId;
  String? get hubActiveChatTitle => hubChrome.value.activeChatTitle;
  String? get hubActiveRunState => hubChrome.value.activeRunState;
  int get hubAttentionCount => hubChrome.value.attentionCount;
  List<HubNotification> get hubNotifications => hubChrome.value.notifications;
  int get hubUnreadNotificationCount => hubChrome.value.unreadNotificationCount;
  List<HubInboxItem> get hubInboxItems => hubChrome.value.inboxItems;
  List<HubPermissionRequest> get hubPermissionRequests =>
      hubChrome.value.permissionRequests;
  List<HubEnvRequest> get hubEnvRequests => hubChrome.value.envRequests;
  AgentTurnMetrics get hubMetrics => hubChrome.value.metrics;
  Map<String, dynamic>? get hubContext => hubChrome.value.context;
  bool get hubIsRunning => hubChrome.value.isRunning;

  String? get studioActiveProjectId => studioChrome.value.activeProjectId;
  String? get studioActiveProjectName => studioChrome.value.activeProjectName;
  String? get studioActiveProjectPath => studioChrome.value.activeProjectPath;
  String? get studioActiveKind => studioChrome.value.activeKind;
  List<String> get studioActiveModules => studioChrome.value.activeModules;
  String? get studioActiveTab => studioChrome.value.activeTab;
  String? get studioActiveTabLabel => studioChrome.value.activeTabLabel;
  bool get studioIsRunning => studioChrome.value.isRunning;
  int get studioNeedsReviewCount => studioChrome.value.needsReviewCount;
  StudioNeedsReviewInfo? get studioNeedsReview =>
      studioChrome.value.needsReview;

  int get totalNotificationCount =>
      agentPendingRequestCount +
      hubAttentionCount +
      hubUnreadNotificationCount +
      studioNeedsReviewCount;

  String? attentionDetailFor(DesktopAppMode mode, {int? expectedCount}) {
    return switch (mode) {
      DesktopAppMode.agent => _agentAttentionDetail(
        expectedCount: expectedCount,
      ),
      DesktopAppMode.hub => _hubAttentionDetail(expectedCount: expectedCount),
      DesktopAppMode.studio => _studioAttentionDetail(
        expectedCount: expectedCount,
      ),
    };
  }

  static String _plural(int count, String singular, [String? plural]) =>
      count == 1 ? '1 $singular' : '$count ${plural ?? '${singular}s'}';

  String? _agentAttentionDetail({int? expectedCount}) {
    final approvals = agentPendingApprovals;
    final questions = agentPendingQuestions;
    final waiting = agentWaitingSessions;
    final knownCount = approvals.length + questions.length;
    if (expectedCount != null &&
        knownCount < expectedCount &&
        waiting.length < expectedCount) {
      return null;
    }
    if (knownCount == 1 && waiting.length <= 1) {
      if (approvals.isNotEmpty) {
        final title = approvals.first.title.trim();
        if (title.isNotEmpty) return 'Approve: $title';
      }
      if (questions.isNotEmpty) {
        final header = questions.first.questions.isNotEmpty
            ? questions.first.questions.first.header.trim()
            : '';
        if (header.isNotEmpty) return 'Question: $header';
      }
    }
    final parts = <String>[
      if (approvals.isNotEmpty) _plural(approvals.length, 'approval'),
      if (questions.isNotEmpty) _plural(questions.length, 'question'),
    ];
    if (parts.isNotEmpty) {
      if (waiting.length > 1) {
        parts.add(_plural(waiting.length, 'session'));
      }
      return parts.join(' · ');
    }
    if (waiting.isNotEmpty) {
      final firstTitle = waiting.first.title?.trim() ?? '';
      if (firstTitle.isNotEmpty) return firstTitle;
      return _plural(waiting.length, 'session');
    }
    return null;
  }

  String? _studioAttentionDetail({int? expectedCount}) {
    final nr = studioNeedsReview;
    if (nr == null) return null;
    if (expectedCount != null && nr.totalCount < expectedCount) return null;
    final crCount = nr.changeRequests.isNotEmpty
        ? nr.changeRequests.length
        : nr.changeRequestsInReview.length;
    if (nr.totalCount == 1) {
      if (nr.changeRequests.isNotEmpty) {
        final cr = nr.changeRequests.first;
        return cr.issueKey.isNotEmpty
            ? '${cr.issueKey} · ${cr.title}'
            : cr.title;
      }
      if (nr.approvals.isNotEmpty) {
        final a = nr.approvals.first;
        return '${a.roleId} · ${a.toolName}';
      }
      if (nr.permissionRequests.isNotEmpty) {
        final p = nr.permissionRequests.first;
        return '${p.kind}: ${p.target}';
      }
      if (nr.questions.isNotEmpty) {
        final q = nr.questions.first;
        final header = q.questions.isNotEmpty
            ? q.questions.first.header.trim()
            : '';
        return header.isNotEmpty
            ? '${q.roleId} · $header'
            : '${q.roleId} question';
      }
    }
    final parts = <String>[
      if (crCount > 0) _plural(crCount, 'change request'),
      if (nr.approvals.isNotEmpty) _plural(nr.approvals.length, 'approval'),
      if (nr.permissionRequests.isNotEmpty)
        _plural(nr.permissionRequests.length, 'access request'),
      if (nr.questions.isNotEmpty) _plural(nr.questions.length, 'question'),
    ];
    return parts.isNotEmpty ? parts.join(' · ') : null;
  }

  String? _hubAttentionDetail({int? expectedCount}) {
    final inbox = hubInboxItems;
    final perms = hubPermissionRequests;
    final envs = hubEnvRequests;
    final total = inbox.length + perms.length + envs.length;
    if (total == 0 || (expectedCount != null && total < expectedCount)) {
      return null;
    }
    if (total == 1) {
      if (inbox.isNotEmpty) {
        final item = inbox.first;
        final title = item.title.trim().isNotEmpty
            ? item.title.trim()
            : (item.isQuestion ? 'Question waiting' : 'Approval waiting');
        return item.agentName.isNotEmpty ? '${item.agentName} · $title' : title;
      }
      if (perms.isNotEmpty) {
        final p = perms.first;
        return '${p.kind}: ${p.target}';
      }
      if (envs.isNotEmpty) {
        final e = envs.first;
        return e.kind == 'request_access'
            ? 'Secret access: ${e.key}'
            : 'Secret needed: ${e.key}';
      }
    }
    var approvals = 0;
    var questions = 0;
    for (final item in inbox) {
      if (item.isQuestion) {
        questions++;
      } else {
        approvals++;
      }
    }
    final parts = <String>[
      if (approvals > 0) _plural(approvals, 'approval'),
      if (questions > 0) _plural(questions, 'question'),
      if (perms.isNotEmpty) _plural(perms.length, 'access request'),
      if (envs.isNotEmpty) _plural(envs.length, 'secret request'),
    ];
    return parts.isNotEmpty ? parts.join(' · ') : null;
  }

  VoidCallback? get onAgentNewSession => agentActions.onNewSession;
  set onAgentNewSession(VoidCallback? v) => agentActions.onNewSession = v;
  ValueChanged<String>? get onAgentSelectSession =>
      agentActions.onSelectSession;
  set onAgentSelectSession(ValueChanged<String>? v) =>
      agentActions.onSelectSession = v;
  ValueChanged<String>? get onAgentCloseSession => agentActions.onCloseSession;
  set onAgentCloseSession(ValueChanged<String>? v) =>
      agentActions.onCloseSession = v;
  Future<void> Function(String sessionId)? get onAgentNavigateTo =>
      agentActions.onNavigateTo;
  set onAgentNavigateTo(Future<void> Function(String sessionId)? v) =>
      agentActions.onNavigateTo = v;
  VoidCallback? get onAgentOpenCommandPalette =>
      agentActions.onOpenCommandPalette;
  set onAgentOpenCommandPalette(VoidCallback? v) =>
      agentActions.onOpenCommandPalette = v;
  VoidCallback? get onAgentOpenModelPicker => agentActions.onOpenModelPicker;
  set onAgentOpenModelPicker(VoidCallback? v) =>
      agentActions.onOpenModelPicker = v;
  VoidCallback? get onAgentCycleMode => agentActions.onCycleMode;
  set onAgentCycleMode(VoidCallback? v) => agentActions.onCycleMode = v;
  VoidCallback? get onAgentOpenDiff => agentActions.onOpenDiff;
  set onAgentOpenDiff(VoidCallback? v) => agentActions.onOpenDiff = v;
  VoidCallback? get onAgentOpenFiles => agentActions.onOpenFiles;
  set onAgentOpenFiles(VoidCallback? v) => agentActions.onOpenFiles = v;
  VoidCallback? get onAgentOpenReview => agentActions.onOpenReview;
  set onAgentOpenReview(VoidCallback? v) => agentActions.onOpenReview = v;
  VoidCallback? get onAgentOpenArtifacts => agentActions.onOpenArtifacts;
  set onAgentOpenArtifacts(VoidCallback? v) => agentActions.onOpenArtifacts = v;
  VoidCallback? get onAgentOpenTerminal => agentActions.onOpenTerminal;
  set onAgentOpenTerminal(VoidCallback? v) => agentActions.onOpenTerminal = v;
  VoidCallback? get onAgentOpenContext => agentActions.onOpenContext;
  set onAgentOpenContext(VoidCallback? v) => agentActions.onOpenContext = v;
  VoidCallback? get onAgentOpenMemory => agentActions.onOpenMemory;
  set onAgentOpenMemory(VoidCallback? v) => agentActions.onOpenMemory = v;
  VoidCallback? get onAgentOpenRuns => agentActions.onOpenRuns;
  set onAgentOpenRuns(VoidCallback? v) => agentActions.onOpenRuns = v;
  VoidCallback? get onAgentOpenSearch => agentActions.onOpenSearch;
  set onAgentOpenSearch(VoidCallback? v) => agentActions.onOpenSearch = v;
  VoidCallback? get onAgentOpenMcp => agentActions.onOpenMcp;
  set onAgentOpenMcp(VoidCallback? v) => agentActions.onOpenMcp = v;
  VoidCallback? get onAgentSwitchWorkspace => agentActions.onSwitchWorkspace;
  set onAgentSwitchWorkspace(VoidCallback? v) =>
      agentActions.onSwitchWorkspace = v;
  VoidCallback? get onAgentReload => agentActions.onReload;
  set onAgentReload(VoidCallback? v) => agentActions.onReload = v;

  VoidCallback? get onHubRefresh => hubActions.onRefresh;
  set onHubRefresh(VoidCallback? v) => hubActions.onRefresh = v;
  VoidCallback? get onHubOpenVault => hubActions.onOpenVault;
  set onHubOpenVault(VoidCallback? v) => hubActions.onOpenVault = v;
  VoidCallback? get onHubToggleAttention => hubActions.onToggleAttention;
  set onHubToggleAttention(VoidCallback? v) => hubActions.onToggleAttention = v;
  VoidCallback? get onHubNewChat => hubActions.onNewChat;
  set onHubNewChat(VoidCallback? v) => hubActions.onNewChat = v;
  VoidCallback? get onHubOpenSearch => hubActions.onOpenSearch;
  set onHubOpenSearch(VoidCallback? v) => hubActions.onOpenSearch = v;
  VoidCallback? get onHubOpenModelPicker => hubActions.onOpenModelPicker;
  set onHubOpenModelPicker(VoidCallback? v) => hubActions.onOpenModelPicker = v;
  VoidCallback? get onHubCycleMode => hubActions.onCycleMode;
  set onHubCycleMode(VoidCallback? v) => hubActions.onCycleMode = v;
  VoidCallback? get onHubOpenWorkspaceSettings =>
      hubActions.onOpenWorkspaceSettings;
  set onHubOpenWorkspaceSettings(VoidCallback? v) =>
      hubActions.onOpenWorkspaceSettings = v;
  ValueChanged<int>? get onHubOpenWorkspaceSettingsSection =>
      hubActions.onOpenWorkspaceSettingsSection;
  set onHubOpenWorkspaceSettingsSection(ValueChanged<int>? v) =>
      hubActions.onOpenWorkspaceSettingsSection = v;
  Future<void> Function(String workspace, {String? agentId, String? sessionId})?
  get onHubNavigateTo => hubActions.onNavigateTo;
  set onHubNavigateTo(
    Future<void> Function(
      String workspace, {
      String? agentId,
      String? sessionId,
    })?
    v,
  ) => hubActions.onNavigateTo = v;
  ValueChanged<String>? get onHubAckNotification =>
      hubActions.onAckNotification;
  set onHubAckNotification(ValueChanged<String>? v) =>
      hubActions.onAckNotification = v;
  VoidCallback? get onHubAckAllNotifications =>
      hubActions.onAckAllNotifications;
  set onHubAckAllNotifications(VoidCallback? v) =>
      hubActions.onAckAllNotifications = v;
  VoidCallback? get onHubClearNotifications => hubActions.onClearNotifications;
  set onHubClearNotifications(VoidCallback? v) =>
      hubActions.onClearNotifications = v;
  ValueChanged<String>? get onHubDismissNotification =>
      hubActions.onDismissNotification;
  set onHubDismissNotification(ValueChanged<String>? v) =>
      hubActions.onDismissNotification = v;
  ValueChanged<HubNotification>? get onHubOpenNotification =>
      hubActions.onOpenNotification;
  set onHubOpenNotification(ValueChanged<HubNotification>? v) =>
      hubActions.onOpenNotification = v;

  VoidCallback? get onStudioNewProject => studioActions.onNewProject;
  set onStudioNewProject(VoidCallback? v) => studioActions.onNewProject = v;
  VoidCallback? get onStudioOpenSearch => studioActions.onOpenSearch;
  set onStudioOpenSearch(VoidCallback? v) => studioActions.onOpenSearch = v;
  VoidCallback? get onStudioOpenModelPicker => studioActions.onOpenModelPicker;
  set onStudioOpenModelPicker(VoidCallback? v) =>
      studioActions.onOpenModelPicker = v;
  VoidCallback? get onStudioOpenProjectSettings =>
      studioActions.onOpenProjectSettings;
  set onStudioOpenProjectSettings(VoidCallback? v) =>
      studioActions.onOpenProjectSettings = v;
  VoidCallback? get onStudioToggleTerminal => studioActions.onToggleTerminal;
  set onStudioToggleTerminal(VoidCallback? v) =>
      studioActions.onToggleTerminal = v;
  VoidCallback? get onStudioOpenChat => studioActions.onOpenChat;
  set onStudioOpenChat(VoidCallback? v) => studioActions.onOpenChat = v;
  VoidCallback? get onStudioOpenReview => studioActions.onOpenReview;
  set onStudioOpenReview(VoidCallback? v) => studioActions.onOpenReview = v;
  VoidCallback? get onStudioOpenFiles => studioActions.onOpenFiles;
  set onStudioOpenFiles(VoidCallback? v) => studioActions.onOpenFiles = v;
  VoidCallback? get onStudioOpenWorkers => studioActions.onOpenWorkers;
  set onStudioOpenWorkers(VoidCallback? v) => studioActions.onOpenWorkers = v;
  VoidCallback? get onStudioOpenRuns => studioActions.onOpenRuns;
  set onStudioOpenRuns(VoidCallback? v) => studioActions.onOpenRuns = v;
  VoidCallback? get onStudioOpenProjectTab => studioActions.onOpenProjectTab;
  set onStudioOpenProjectTab(VoidCallback? v) =>
      studioActions.onOpenProjectTab = v;
  VoidCallback? get onStudioRefresh => studioActions.onRefresh;
  set onStudioRefresh(VoidCallback? v) => studioActions.onRefresh = v;
  Future<void> Function(String projectId, {String? tab})?
  get onStudioNavigateTo => studioActions.onNavigateTo;
  set onStudioNavigateTo(
    Future<void> Function(String projectId, {String? tab})? v,
  ) => studioActions.onNavigateTo = v;

  void toggleAgentLeftRail() => toggleLeftRailFor(DesktopAppMode.agent);
  void toggleAgentRightRail() => toggleRightRailFor(DesktopAppMode.agent);
  void setAgentRightRailOpen(bool open) =>
      toggleRightRailFor(DesktopAppMode.agent, open: open);
  void setAgentLeftWidth(double width) =>
      setLeftWidthFor(DesktopAppMode.agent, width);
  void setAgentRightWidth(double width) =>
      setRightWidthFor(DesktopAppMode.agent, width);

  void toggleHubLeftRail() => toggleLeftRailFor(DesktopAppMode.hub);
  void toggleHubRightRail({bool? open}) =>
      toggleRightRailFor(DesktopAppMode.hub, open: open);
  void setHubLeftWidth(double width) =>
      setLeftWidthFor(DesktopAppMode.hub, width);
  void setHubRightWidth(double width) =>
      setRightWidthFor(DesktopAppMode.hub, width);

  void toggleStudioLeftRail() => toggleLeftRailFor(DesktopAppMode.studio);
  void toggleStudioRightRail({bool? open}) =>
      toggleRightRailFor(DesktopAppMode.studio, open: open);
  void setStudioLeftWidth(double width) =>
      setLeftWidthFor(DesktopAppMode.studio, width);
  void setStudioRightWidth(double width) =>
      setRightWidthFor(DesktopAppMode.studio, width);

  void updateStudio({
    required String? activeProjectId,
    required String? activeProjectName,
    String? activeProjectPath,
    required String? activeKind,
    required List<String> activeModules,
    required String? activeTab,
    String? activeTabLabel,
  }) {
    final current = studioChrome.value;
    final next = StudioChromeSnapshot(
      activeProjectId: activeProjectId,
      activeProjectName: activeProjectName,
      activeProjectPath: activeProjectPath,
      activeKind: activeKind,
      activeModules: activeModules,
      activeTab: activeTab,
      activeTabLabel: activeTabLabel,
      isRunning: current.isRunning,
      needsReviewCount: current.needsReviewCount,
      needsReview: current.needsReview,
    );
    if (next == current) return;
    studioChrome.value = next;
    _emit();
  }

  void updateStudioRuntimeState({
    bool? isRunning,
    int? needsReviewCount,
    StudioNeedsReviewInfo? needsReview,
    bool clearNeedsReview = false,
  }) {
    final current = studioChrome.value;
    final next = current.copyWith(
      isRunning: isRunning,
      needsReviewCount: needsReviewCount,
      needsReview: needsReview,
      clearNeedsReview: clearNeedsReview,
    );
    if (next == current) return;
    studioChrome.value = next;
    _emit();
  }

  void updateAgent({
    required List<AgentSessionSummary> sessions,
    required AgentSessionSummary? activeSession,
    required AgentTurnMetrics metrics,
    required Map<String, dynamic>? context,
    required AgentHostInfo? hostInfo,
    required int queuedCount,
    String? workspaceRoot,
    int changedFilesCount = 0,
    int diffAdditions = 0,
    int diffDeletions = 0,
    bool hasDiffTotals = false,
    int activeTasksCount = 0,
    List<AgentApprovalRequest> pendingApprovals = const [],
    List<AgentQuestionRequest> pendingQuestions = const [],
    int? pendingRequestCount,
    List<AgentSessionSummary> waitingSessions = const [],
  }) {
    final next = AgentChromeSnapshot(
      sessions: sessions,
      activeSession: activeSession,
      metrics: metrics,
      context: context,
      hostInfo: hostInfo,
      workspaceRoot: workspaceRoot,
      queuedCount: queuedCount,
      changedFilesCount: changedFilesCount,
      diffAdditions: diffAdditions,
      diffDeletions: diffDeletions,
      hasDiffTotals: hasDiffTotals,
      activeTasksCount: activeTasksCount,
      pendingApprovals: pendingApprovals,
      pendingQuestions: pendingQuestions,
      pendingRequestCount:
          pendingRequestCount ??
          (pendingApprovals.length + pendingQuestions.length),
      waitingSessions: waitingSessions,
    );
    if (next == agentChrome.value) return;
    agentChrome.value = next;
    _emit();
  }

  void updateHub({
    required String? workspacePath,
    String? workspaceName,
    String? activeAgentId,
    required String? activeAgentName,
    String? activeSessionId,
    String? activeChatTitle,
    required String? activeRunState,
    required int attentionCount,
    List<HubNotification> notifications = const [],
    int unreadNotificationCount = 0,
    List<HubInboxItem> inboxItems = const [],
    List<HubPermissionRequest> permissionRequests = const [],
    List<HubEnvRequest> envRequests = const [],
    required AgentTurnMetrics metrics,
    required Map<String, dynamic>? context,
    required bool isRunning,
  }) {
    final next = HubChromeSnapshot(
      workspacePath: workspacePath,
      workspaceName: workspaceName,
      activeAgentId: activeAgentId,
      activeAgentName: activeAgentName,
      activeSessionId: activeSessionId,
      activeChatTitle: activeChatTitle,
      activeRunState: activeRunState,
      attentionCount: attentionCount,
      notifications: notifications,
      unreadNotificationCount: unreadNotificationCount,
      inboxItems: inboxItems,
      permissionRequests: permissionRequests,
      envRequests: envRequests,
      metrics: metrics,
      context: context,
      isRunning: isRunning,
    );
    if (next == hubChrome.value) return;
    hubChrome.value = next;
    _emit();
  }
}
