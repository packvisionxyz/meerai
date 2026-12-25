import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';

import '../api/protocol_models.dart';

class ShellChromeState extends ChangeNotifier {
  bool _disposed = false;
  bool _notifyScheduled = false;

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
    super.dispose();
  }

  bool agentLeftRailOpen = true;
  bool agentRightRailOpen = false;
  bool agentDiagnoseOpen = false;
  double agentLeftWidth = 240;
  double agentRightWidth = 640;
  List<AgentSessionSummary> agentSessions = const [];
  AgentSessionSummary? agentActiveSession;
  AgentTurnMetrics agentMetrics = const AgentTurnMetrics();
  Map<String, dynamic>? agentContext;
  AgentHostInfo? agentHostInfo;
  String? agentWorkspaceRoot;
  int agentQueuedCount = 0;
  int agentChangedFilesCount = 0;
  int agentDiffAdditions = 0;
  int agentDiffDeletions = 0;
  bool agentHasDiffTotals = false;
  int agentActiveTasksCount = 0;
  List<AgentApprovalRequest> agentPendingApprovals = const [];
  List<AgentQuestionRequest> agentPendingQuestions = const [];

  bool hubLeftRailOpen = true;
  bool hubRightRailOpen = false;
  bool hubDiagnoseOpen = false;
  double hubLeftWidth = 240;
  double hubRightWidth = 360;

  bool studioLeftRailOpen = true;
  bool studioRightRailOpen = true;
  double studioLeftWidth = 240;
  double studioRightWidth = 320;
  String? studioActiveProjectId;
  String? studioActiveProjectName;
  String? studioActiveKind;
  List<String> studioActiveModules = const [];
  String? studioActiveTab;
  String? hubWorkspacePath;
  String? hubWorkspaceName;
  String? hubActiveAgentId;
  String? hubActiveAgentName;
  String? hubActiveSessionId;
  String? hubActiveChatTitle;
  String? hubActiveRunState;
  int hubAttentionCount = 0;
  List<HubNotification> hubNotifications = const [];
  int hubUnreadNotificationCount = 0;
  AgentTurnMetrics hubMetrics = const AgentTurnMetrics();
  Map<String, dynamic>? hubContext;
  bool hubIsRunning = false;

  int get totalNotificationCount =>
      agentPendingApprovals.length +
      agentPendingQuestions.length +
      hubAttentionCount +
      hubUnreadNotificationCount;

  VoidCallback? onAgentNewSession;
  ValueChanged<String>? onAgentSelectSession;
  ValueChanged<String>? onAgentCloseSession;
  Future<void> Function(String sessionId)? onAgentNavigateTo;
  VoidCallback? onAgentOpenCommandPalette;
  VoidCallback? onAgentOpenModelPicker;
  VoidCallback? onAgentCycleMode;
  VoidCallback? onAgentOpenDiff;
  VoidCallback? onAgentOpenFiles;
  VoidCallback? onAgentOpenReview;
  VoidCallback? onAgentOpenArtifacts;
  VoidCallback? onAgentOpenTerminal;
  VoidCallback? onAgentOpenContext;
  VoidCallback? onAgentOpenMemory;
  VoidCallback? onAgentOpenRuns;
  VoidCallback? onAgentOpenSearch;
  VoidCallback? onAgentOpenMcp;
  VoidCallback? onAgentSwitchWorkspace;
  VoidCallback? onAgentReload;

  VoidCallback? onHubRefresh;
  VoidCallback? onHubOpenVault;
  VoidCallback? onHubToggleAttention;
  VoidCallback? onHubNewChat;
  VoidCallback? onHubOpenSearch;
  VoidCallback? onHubOpenModelPicker;
  VoidCallback? onHubCycleMode;
  VoidCallback? onHubOpenWorkspaceSettings;
  ValueChanged<int>? onHubOpenWorkspaceSettingsSection;
  Future<void> Function(String workspace, {String? agentId, String? sessionId})?
  onHubNavigateTo;
  ValueChanged<String>? onHubAckNotification;
  VoidCallback? onHubAckAllNotifications;
  VoidCallback? onHubClearNotifications;

  VoidCallback? onStudioNewProject;
  VoidCallback? onStudioOpenSearch;
  VoidCallback? onStudioRefresh;
  Future<void> Function(String projectId, {String? tab})? onStudioNavigateTo;

  void toggleAgentLeftRail() {
    agentLeftRailOpen = !agentLeftRailOpen;
    _emit();
  }

  void toggleAgentRightRail() {
    agentRightRailOpen = !agentRightRailOpen;
    _emit();
  }

  void setAgentRightRailOpen(bool open) {
    if (agentRightRailOpen == open) return;
    agentRightRailOpen = open;
    _emit();
  }

  void setAgentLeftWidth(double width) {
    final next = width.clamp(200.0, 420.0);
    if (agentLeftWidth == next) return;
    agentLeftWidth = next;
    _emit();
  }

  void setAgentRightWidth(double width) {
    final next = width.clamp(320.0, 920.0);
    if (agentRightWidth == next) return;
    agentRightWidth = next;
    _emit();
  }

  void toggleAgentDiagnose({bool? open}) {
    agentDiagnoseOpen = open ?? !agentDiagnoseOpen;
    _emit();
  }

  void toggleHubLeftRail() {
    hubLeftRailOpen = !hubLeftRailOpen;
    _emit();
  }

  void toggleHubRightRail({bool? open}) {
    hubRightRailOpen = open ?? !hubRightRailOpen;
    _emit();
  }

  void setHubLeftWidth(double width) {
    final next = width.clamp(200.0, 420.0);
    if (hubLeftWidth == next) return;
    hubLeftWidth = next;
    _emit();
  }

  void setHubRightWidth(double width) {
    final next = width.clamp(280.0, 540.0);
    if (hubRightWidth == next) return;
    hubRightWidth = next;
    _emit();
  }

  void toggleHubDiagnose({bool? open}) {
    hubDiagnoseOpen = open ?? !hubDiagnoseOpen;
    _emit();
  }

  void toggleStudioLeftRail() {
    studioLeftRailOpen = !studioLeftRailOpen;
    _emit();
  }

  void toggleStudioRightRail({bool? open}) {
    studioRightRailOpen = open ?? !studioRightRailOpen;
    _emit();
  }

  void setStudioLeftWidth(double width) {
    final next = width.clamp(200.0, 420.0);
    if (studioLeftWidth == next) return;
    studioLeftWidth = next;
    _emit();
  }

  void setStudioRightWidth(double width) {
    final next = width.clamp(260.0, 540.0);
    if (studioRightWidth == next) return;
    studioRightWidth = next;
    _emit();
  }

  void updateStudio({
    required String? activeProjectId,
    required String? activeProjectName,
    required String? activeKind,
    required List<String> activeModules,
    required String? activeTab,
  }) {
    studioActiveProjectId = activeProjectId;
    studioActiveProjectName = activeProjectName;
    studioActiveKind = activeKind;
    studioActiveModules = activeModules;
    studioActiveTab = activeTab;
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
  }) {
    agentSessions = sessions;
    agentActiveSession = activeSession;
    agentMetrics = metrics;
    agentContext = context;
    agentHostInfo = hostInfo;
    agentWorkspaceRoot = workspaceRoot;
    agentQueuedCount = queuedCount;
    agentChangedFilesCount = changedFilesCount;
    agentDiffAdditions = diffAdditions;
    agentDiffDeletions = diffDeletions;
    agentHasDiffTotals = hasDiffTotals;
    agentActiveTasksCount = activeTasksCount;
    agentPendingApprovals = pendingApprovals;
    agentPendingQuestions = pendingQuestions;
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
    required AgentTurnMetrics metrics,
    required Map<String, dynamic>? context,
    required bool isRunning,
  }) {
    hubWorkspacePath = workspacePath;
    hubWorkspaceName = workspaceName;
    hubActiveAgentId = activeAgentId;
    hubActiveAgentName = activeAgentName;
    hubActiveSessionId = activeSessionId;
    hubActiveChatTitle = activeChatTitle;
    hubActiveRunState = activeRunState;
    hubAttentionCount = attentionCount;
    hubNotifications = notifications;
    hubUnreadNotificationCount = unreadNotificationCount;
    hubMetrics = metrics;
    hubContext = context;
    hubIsRunning = isRunning;
    _emit();
  }
}
