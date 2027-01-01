import 'dart:async';
import 'dart:ui' show AppExitResponse;

import 'package:material_ui/material_ui.dart';

import '../api/agent_api_client.dart';
import '../api/client_factories.dart';
import '../api/hub_api_client.dart';
import '../api/protocol_models.dart';
import '../api/server_target.dart';
import '../bridge/rust_bridge.dart';
import '../config/desktop_config.dart';
import '../config/pane_size_store.dart';
import '../daemon/daemon_controller.dart';
import '../features/agent/agent_mode_view.dart';
import '../features/hub/hub_env_vault_dialog.dart';
import '../features/hub/hub_mode_view.dart';
import '../features/studio/studio_mode_view.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import '../theme/app_theme.dart';
import '../ui/pick_directory.dart';
import '../ui/shared/hf_models_panel.dart';
import '../ui/shared/provider_vault_panel.dart';
import '../ui/widgets/composer_draft_store.dart';
import '../ui/widgets/confirm_dialog.dart';
import '../ui/widgets/resizable_pane.dart';
import 'desktop_services.dart';
import 'hf_download_coordinator.dart';
import 'ide_launcher.dart';
import 'navigation_history.dart';
import 'notification_service.dart';
import 'shell_chrome_state.dart';
import 'shell_notifications_dialog.dart';
import 'shell_overlays.dart';
import 'shell_settings_modal.dart';
import 'shell_shortcuts.dart';
import 'shell_title_bar.dart';

export '../api/client_factories.dart';

class MeeraiShell extends StatefulWidget {
  const MeeraiShell({
    super.key,
    required this.controller,
    required this.requestedTabIndex,
    this.activeMode,
    this.openSettingsSignal,
    this.pluginManager,
    this.bridge,
    this.attentionNotifier,
    this.pickDirectory,
    this.pickFile,
    this.themeMode = DesktopThemeMode.system,
    this.onThemeModeChanged,
    this.onHostThemeChanged,
    this.onModeChanged,
    this.onRemoteServerUrlChanged,
    this.agentClientFactory,
    this.hubClientFactory,
    this.studioClientFactory,
    this.ideLauncher,
    this.draftStore,
    this.paneSizeStore,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final ValueNotifier<DesktopAppMode>? activeMode;
  final ValueNotifier<int>? openSettingsSignal;
  final DesktopPluginManager? pluginManager;
  final MeeraiRustBridge? bridge;
  final AttentionNotifier? attentionNotifier;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
  final DesktopThemeMode themeMode;
  final ValueChanged<DesktopThemeMode>? onThemeModeChanged;
  final ValueChanged<ThemeTokens>? onHostThemeChanged;
  final ValueChanged<DesktopAppMode>? onModeChanged;
  final ValueChanged<String?>? onRemoteServerUrlChanged;
  final AgentClientFactory? agentClientFactory;
  final HubClientFactory? hubClientFactory;
  final StudioClientFactory? studioClientFactory;
  final IdeLauncher? ideLauncher;
  final ComposerDraftStore? draftStore;
  final PaneSizeStore? paneSizeStore;

  static final ValueNotifier<String?> startupWarning = ValueNotifier<String?>(
    null,
  );
  static VoidCallback? onWillExit;
  static _MeeraiShellState? _activeState;

  static bool requestAgentAttention() {
    final state = _activeState;
    if (state == null || !state.mounted) return false;
    state._openAgentAttention();
    return true;
  }

  static bool requestHubInbox() {
    final state = _activeState;
    if (state == null || !state.mounted) return false;
    state._openHubInbox();
    return true;
  }

  static bool requestStudioReview() {
    final state = _activeState;
    if (state == null || !state.mounted) return false;
    state._openStudioReview();
    return true;
  }

  static bool requestStopServer() {
    final state = _activeState;
    if (state == null || !state.mounted) return false;
    unawaited(state._confirmStopServer());
    return true;
  }

  static bool requestStopExternal() {
    final state = _activeState;
    if (state == null || !state.mounted) return false;
    unawaited(state._confirmStopExternal());
    return true;
  }

  static bool requestQuitConfirm(Future<void> Function() onConfirmed) {
    final state = _activeState;
    if (state == null || !state.mounted) return false;
    unawaited(state._confirmQuitWithPending(onConfirmed));
    return true;
  }

  @override
  State<MeeraiShell> createState() => _MeeraiShellState();
}

class _MeeraiShellState extends State<MeeraiShell> {
  late ValueNotifier<DesktopAppMode> _modeNotifier;
  late DesktopAppMode _lastMode;
  final ShellChromeState _chrome = ShellChromeState();
  final ShellNavigationHistory _navHistory = ShellNavigationHistory();
  final ValueNotifier<int> _hubAttentionOpenSignal = ValueNotifier<int>(0);
  AppLifecycleListener? _lifecycleListener;
  PaneSizeStore? _ownedPaneSizeStore;
  bool _ownsModeNotifier = false;
  bool _settingsOpen = false;
  bool _quitting = false;
  int _lastOpenSettingsSignal = 0;
  bool _lastDaemonRunning = false;
  late final HfDownloadCoordinator _hfDownloads;

  bool get _hasActiveWork =>
      _chrome.agentActiveSession?.activeTurnId != null ||
      _chrome.agentActiveSession?.status == 'running' ||
      _chrome.hubIsRunning ||
      widget.controller.pendingHubCount > 0 ||
      _chrome.studioIsRunning;

  PaneSizeStore get _effectivePaneSizeStore =>
      widget.paneSizeStore ??
      (_ownedPaneSizeStore ??= PaneSizeStore(
        repository: widget.pluginManager?.configRepository,
      ));

  @override
  void initState() {
    super.initState();
    MeeraiShell._activeState = this;
    _chrome.attachPaneSizeStore(_effectivePaneSizeStore);
    if (widget.activeMode != null) {
      _modeNotifier = widget.activeMode!;
    } else {
      _modeNotifier = ValueNotifier<DesktopAppMode>(DesktopAppMode.agent);
      _ownsModeNotifier = true;
    }
    _lastMode = _modeNotifier.value;
    _modeNotifier.addListener(_onExternalModeChanged);
    _lastOpenSettingsSignal = widget.openSettingsSignal?.value ?? 0;
    widget.openSettingsSignal?.addListener(_onOpenSettingsSignal);
    widget.controller.addListener(_onControllerUpdated);
    _chrome.addListener(_onChromeUpdated);
    _navHistory.addListener(_onNavHistoryChanged);
    _navHistory.record(_currentNavEntry(_modeNotifier.value));
    _hfDownloads = HfDownloadCoordinator(
      daemonController: widget.controller,
      agentClientFactory: widget.agentClientFactory,
      bridge: widget.bridge,
      onChanged: () {
        if (mounted) setState(() {});
      },
      isMounted: () => mounted,
    );
    hfDownloadActivityNotifier.addListener(_onHfActivityChanged);
    _lastDaemonRunning = widget.controller.isRunning;
    if (_lastDaemonRunning) {
      unawaited(_hfDownloads.probe());
    }
    _lifecycleListener = AppLifecycleListener(
      onExitRequested: _handleExitRequested,
    );
    _syncAttentionNotifications();
  }

  @override
  void didUpdateWidget(covariant MeeraiShell oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.removeListener(_onControllerUpdated);
      widget.controller.addListener(_onControllerUpdated);
    }
    if (oldWidget.activeMode != widget.activeMode) {
      _modeNotifier.removeListener(_onExternalModeChanged);
      if (_ownsModeNotifier) {
        _modeNotifier.dispose();
        _ownsModeNotifier = false;
      }
      if (widget.activeMode != null) {
        _modeNotifier = widget.activeMode!;
      } else {
        _modeNotifier = ValueNotifier<DesktopAppMode>(_lastMode);
        _ownsModeNotifier = true;
      }
      _lastMode = _modeNotifier.value;
      _modeNotifier.addListener(_onExternalModeChanged);
    }
    if (oldWidget.openSettingsSignal != widget.openSettingsSignal) {
      oldWidget.openSettingsSignal?.removeListener(_onOpenSettingsSignal);
      _lastOpenSettingsSignal = widget.openSettingsSignal?.value ?? 0;
      widget.openSettingsSignal?.addListener(_onOpenSettingsSignal);
    }
  }

  @override
  void dispose() {
    if (identical(MeeraiShell._activeState, this)) {
      MeeraiShell._activeState = null;
    }
    _hfDownloads.dispose();
    hfDownloadActivityNotifier.removeListener(_onHfActivityChanged);
    _lifecycleListener?.dispose();
    _modeNotifier.removeListener(_onExternalModeChanged);
    widget.openSettingsSignal?.removeListener(_onOpenSettingsSignal);
    widget.controller.removeListener(_onControllerUpdated);
    _chrome.removeListener(_onChromeUpdated);
    _navHistory.removeListener(_onNavHistoryChanged);
    _hubAttentionOpenSignal.dispose();
    _navHistory.dispose();
    _chrome.dispose();
    _ownedPaneSizeStore?.dispose();
    if (_ownsModeNotifier) {
      _modeNotifier.dispose();
    }
    super.dispose();
  }

  Future<AppExitResponse> _handleExitRequested() async {
    if (_quitting) return AppExitResponse.exit;
    _quitting = true;
    try {
      await widget.draftStore?.flush();
    } catch (_) {}
    try {
      MeeraiShell.onWillExit?.call();
    } catch (_) {}
    try {
      await widget.pluginManager?.handleAppQuit();
    } catch (_) {}
    try {
      await widget.controller.handleAppQuit();
    } catch (_) {}
    return AppExitResponse.exit;
  }

  void _onExternalModeChanged() {
    final mode = _modeNotifier.value;
    if (mode == _lastMode) return;
    _lastMode = mode;
    _navHistory.record(_currentNavEntry(mode));
    widget.onModeChanged?.call(mode);
    if (mounted) setState(() {});
  }

  void _openAgentAttention() {
    _setMode(DesktopAppMode.agent);
    final hasActivePending =
        _chrome.agentPendingApprovals.isNotEmpty ||
        _chrome.agentPendingQuestions.isNotEmpty;
    if (!hasActivePending && _chrome.agentWaitingSessions.isNotEmpty) {
      unawaited(
        _chrome.onAgentNavigateTo?.call(
              _chrome.agentWaitingSessions.first.id,
            ) ??
            Future<void>.value(),
      );
    }
  }

  void _openHubInbox() {
    _setMode(DesktopAppMode.hub);
    _hubAttentionOpenSignal.value++;
  }

  void _openStudioReview() {
    _setMode(DesktopAppMode.studio);
    _chrome.onStudioOpenReview?.call();
  }

  void _syncAttentionNotifications() {
    final notifier = widget.attentionNotifier;
    if (notifier == null) return;
    final counts = <(DesktopAppMode, int)>[
      (DesktopAppMode.agent, _chrome.agentPendingRequestCount),
      (DesktopAppMode.hub, widget.controller.pendingHubCount),
      (DesktopAppMode.studio, _chrome.studioNeedsReviewCount),
    ];
    for (final (mode, count) in counts) {
      notifier.updateModePending(
        mode,
        count,
        detail: count > 0
            ? _chrome.attentionDetailFor(mode, expectedCount: count)
            : null,
      );
    }
  }

  Future<void> _confirmStopServer() async {
    if (!mounted) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Stop server?',
      message:
          'Stop the local meerai server running on port ${widget.controller.activePort}?',
      confirmLabel: 'Stop Server',
    );
    if (!confirmed || !mounted) return;
    await widget.controller.stopServer();
  }

  Future<void> _confirmStopExternal() async {
    if (!mounted) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Stop external server?',
      message:
          'Stop the external meerai server running on port ${widget.controller.activePort} (PID ${widget.controller.activePid ?? "?"})?',
      confirmLabel: 'Stop External Server',
    );
    if (!confirmed || !mounted) return;
    await widget.controller.stopExternalServer();
  }

  Future<void> _confirmQuitWithPending(
    Future<void> Function() onConfirmed,
  ) async {
    if (!mounted) return;
    final pending = widget.controller.pendingHubCount;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Quit Meerai?',
      message: pending == 1
          ? '1 Hub item is waiting for review. Quitting now will close the desktop app.'
          : '$pending Hub items are waiting for review. Quitting now will close the desktop app.',
      confirmLabel: 'Quit',
    );
    if (!confirmed) return;
    await onConfirmed();
  }

  ShellNavEntry _currentNavEntry(DesktopAppMode mode) {
    if (mode == DesktopAppMode.agent) {
      return ShellNavEntry(
        mode: DesktopAppMode.agent,
        agentSessionId: _chrome.agentActiveSession?.id,
      );
    }
    if (mode == DesktopAppMode.studio) {
      return ShellNavEntry(
        mode: DesktopAppMode.studio,
        studioProjectId: _chrome.studioActiveProjectId,
        studioTab: _chrome.studioActiveTab,
      );
    }
    return ShellNavEntry(
      mode: DesktopAppMode.hub,
      hubWorkspace: _chrome.hubWorkspacePath,
      hubAgentId: _chrome.hubActiveAgentId,
      hubSessionId: _chrome.hubActiveSessionId,
    );
  }

  void _onChromeUpdated() {
    _navHistory.record(_currentNavEntry(_modeNotifier.value));
    _syncAttentionNotifications();
  }

  void _onNavHistoryChanged() {
    if (mounted) setState(() {});
  }

  void _onControllerUpdated() {
    final running = widget.controller.isRunning;
    if (running && !_lastDaemonRunning) {
      unawaited(_hfDownloads.probe());
    } else if (!running && _lastDaemonRunning) {
      _hfDownloads.stop();
    }
    _lastDaemonRunning = running;
    _syncAttentionNotifications();
    if (mounted) setState(() {});
  }

  void _onHfActivityChanged() {
    _hfDownloads.syncPollTimer();
    if (mounted) setState(() {});
  }

  AgentApiClient _openAgentClient(ServerTarget target) =>
      widget.agentClientFactory != null
      ? widget.agentClientFactory!(target)
      : AgentApiClient(target: target, bridge: widget.bridge);

  HubApiClient _openHubClient(ServerTarget target) =>
      widget.hubClientFactory != null
      ? widget.hubClientFactory!(target)
      : HubApiClient(target: target, bridge: widget.bridge);

  void _onOpenSettingsSignal() {
    final current = widget.openSettingsSignal?.value ?? 0;
    if (current != _lastOpenSettingsSignal) {
      _lastOpenSettingsSignal = current;
      if (_settingsOpen) return;
      unawaited(_openSettingsModal(initialTab: widget.requestedTabIndex.value));
    }
  }

  void _setMode(DesktopAppMode mode) {
    if (_modeNotifier.value == mode && _lastMode == mode) return;
    _lastMode = mode;
    _modeNotifier.value = mode;
    _navHistory.record(_currentNavEntry(mode));
    widget.onModeChanged?.call(mode);
    setState(() {});
  }

  Future<void> _applyNavEntry(ShellNavEntry entry) async {
    await _navHistory.runRestoring(() async {
      if (_modeNotifier.value != entry.mode) {
        _lastMode = entry.mode;
        _modeNotifier.value = entry.mode;
        widget.onModeChanged?.call(entry.mode);
        if (mounted) setState(() {});
      }
      if (entry.mode == DesktopAppMode.agent) {
        final sid = entry.agentSessionId;
        if (sid != null && _chrome.agentActiveSession?.id != sid) {
          await _chrome.onAgentNavigateTo?.call(sid);
        }
      } else if (entry.mode == DesktopAppMode.studio) {
        final pid = entry.studioProjectId;
        if (pid != null) {
          await _chrome.onStudioNavigateTo?.call(pid, tab: entry.studioTab);
        }
      } else {
        final ws = entry.hubWorkspace;
        if (ws != null) {
          await _chrome.onHubNavigateTo?.call(
            ws,
            agentId: entry.hubAgentId,
            sessionId: entry.hubSessionId,
          );
        }
      }
    });
  }

  void _goBack() {
    final target = _navHistory.stepBack();
    if (target != null) {
      unawaited(_applyNavEntry(target));
    }
  }

  void _goForward() {
    final target = _navHistory.stepForward();
    if (target != null) {
      unawaited(_applyNavEntry(target));
    }
  }

  void _openGlobalSearch(DesktopAppMode mode) {
    if (!widget.controller.isRunning) return;
    if (mode == DesktopAppMode.agent) {
      _chrome.onAgentOpenCommandPalette?.call();
    } else if (mode == DesktopAppMode.studio) {
      _chrome.onStudioOpenSearch?.call();
    } else {
      _chrome.onHubOpenSearch?.call();
    }
  }

  Future<void> _openNotificationsDialog() async {
    if (!mounted || !widget.controller.isRunning) return;
    await showDialog<void>(
      context: context,
      builder: (_) => NotificationsCenterDialog(
        chrome: _chrome,
        daemonController: widget.controller,
        onOpenAgent: _openAgentAttention,
        onOpenStudioReview: _openStudioReview,
        onOpenHubAttention: _openHubInbox,
        onOpenHubNotification: (notif) {
          _setMode(DesktopAppMode.hub);
          final handler = _chrome.onHubOpenNotification;
          if (handler != null) {
            handler(notif);
          } else {
            _chrome.onHubAckNotification?.call(notif.id);
            unawaited(
              _chrome.onHubNavigateTo?.call(
                notif.workspace,
                agentId: notif.agentId,
              ),
            );
          }
        },
      ),
    );
  }

  Future<void> _openHelpDialog() async {
    if (!mounted) return;
    await showDialog<void>(
      context: context,
      builder: (_) => const ShortcutsHelpDialog(),
    );
  }

  Future<void> _openSettingsModal({
    SettingsSection initialSection = SettingsSection.general,
    int? initialTab,
  }) async {
    if (_settingsOpen || !mounted) return;
    final section = switch (initialTab) {
      0 => SettingsSection.general,
      1 => SettingsSection.access,
      2 => SettingsSection.plugins,
      3 => SettingsSection.logs,
      _ => initialSection,
    };
    if (initialTab != null) {
      widget.requestedTabIndex.value = initialTab;
    }
    _settingsOpen = true;
    try {
      await showDialog<void>(
        context: context,
        barrierDismissible: true,
        builder: (_) => SettingsAndVaultDialog(
          controller: widget.controller,
          requestedTabIndex: widget.requestedTabIndex,
          openSettingsSignal: widget.openSettingsSignal,
          initialSection: section,
          hasActiveWork: _hasActiveWork,
          pluginManager: widget.pluginManager,
          bridge: widget.bridge,
          hostInfo: _chrome.agentHostInfo,
          pickDirectory: widget.pickDirectory,
          pickFile: widget.pickFile,
          themeMode: widget.themeMode,
          onThemeModeChanged: widget.onThemeModeChanged,
          agentClientFactory: widget.agentClientFactory,
          hubClientFactory: widget.hubClientFactory,
          studioClientFactory: widget.studioClientFactory,
          onAgentSettingsSaved: () => _chrome.onAgentReload?.call(),
          onRemoteServerUrlChanged: widget.onRemoteServerUrlChanged,
          onOpenShortcuts: () => unawaited(_openHelpDialog()),
        ),
      );
    } finally {
      _settingsOpen = false;
    }
  }

  ServerTarget? _resolveValidTargetOrNotify() {
    final target = widget.controller.validServerTarget;
    if (target != null) return target;
    final err =
        widget.controller.remoteTargetError ?? 'Invalid server target URL.';
    if (mounted) {
      ScaffoldMessenger.maybeOf(context)
          ?.showSnackBar(SnackBar(content: Text(err)));
    }
    return null;
  }

  Future<void> _openAgentVault([String? providerId]) {
    final target = _resolveValidTargetOrNotify();
    if (target == null) return Future<void>.value();
    final client = _openAgentClient(target);
    return showDialog<void>(
      context: context,
      builder: (_) => ProviderVaultDialog(
        adapter: ProviderVaultAdapter.agent(client),
        initialProviderId: providerId,
        daemonRunning: widget.controller.isRunning,
        onOpenHfModels: _openHfModels,
      ),
    ).whenComplete(client.close);
  }

  Future<void> _openHubProviders([String? providerId]) {
    final target = _resolveValidTargetOrNotify();
    if (target == null) return Future<void>.value();
    final client = _openHubClient(target);
    return showDialog<void>(
      context: context,
      builder: (_) => ProviderVaultDialog(
        adapter: ProviderVaultAdapter.hub(client),
        initialProviderId: providerId,
        daemonRunning: widget.controller.isRunning,
        onOpenHfModels: _openHfModels,
      ),
    ).whenComplete(client.close);
  }

  Future<void> _openHfModels() {
    final target = _resolveValidTargetOrNotify();
    if (target == null) return Future<void>.value();
    final agentClient = _openAgentClient(target);
    final hubClient = _openHubClient(target);
    return showDialog<void>(
      context: context,
      builder: (_) => HfModelsDialog(
        adapter: HfModelsAdapter.shared(agentClient),
        daemonRunning: widget.controller.isRunning,
        pickDirectory: widget.pickDirectory,
      ),
    ).whenComplete(() {
      agentClient.close();
      hubClient.close();
    });
  }

  void _openHubEnvVault() {
    final target = _resolveValidTargetOrNotify();
    if (target == null) return;
    final client = _openHubClient(target);
    showDialog<void>(
      context: context,
      builder: (_) => HubEnvVaultDialog(
        client: client,
        daemonRunning: widget.controller.isRunning,
      ),
    ).whenComplete(client.close);
  }

  void _toggleLeftSidebar(DesktopAppMode mode) {
    if (mode == DesktopAppMode.hub) {
      _chrome.toggleHubLeftRail();
    } else if (mode == DesktopAppMode.studio) {
      _chrome.toggleStudioLeftRail();
    } else {
      _chrome.toggleAgentLeftRail();
    }
  }

  void _toggleRightPane(DesktopAppMode mode) {
    if (!widget.controller.isRunning && mode != DesktopAppMode.studio) return;
    if (mode == DesktopAppMode.hub) {
      _chrome.toggleHubRightRail();
    } else if (mode == DesktopAppMode.studio) {
      _chrome.toggleStudioRightRail();
    } else {
      _chrome.toggleAgentRightRail();
    }
  }

  int _notificationCount(DaemonController controller) {
    return _chrome.agentPendingRequestCount +
        controller.pendingHubCount +
        _chrome.hubUnreadNotificationCount +
        _chrome.studioNeedsReviewCount;
  }

  Widget _buildSidebarHeader(DesktopAppMode mode, bool ready) {
    return ListenableBuilder(
      listenable: _chrome,
      builder: (context, _) {
        if (!_chrome.railLayoutFor(mode).leftOpen) {
          return const SizedBox.shrink();
        }
        return SidebarModeHeader(
          mode: mode,
          notificationCount: _notificationCount(widget.controller),
          onModeChanged: _setMode,
          onNotificationsTap: ready
              ? () => unawaited(_openNotificationsDialog())
              : null,
          onSearchTap: ready ? () => _openGlobalSearch(mode) : null,
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final bridge = widget.bridge ?? MeeraiRustBridge.instance;
    final services = DesktopShellServices(
      daemonController: controller,
      bridge: bridge,
      ideLauncher: widget.ideLauncher,
      draftStore: widget.draftStore,
      pickDirectory: widget.pickDirectory,
      pickFile: widget.pickFile,
      pluginManager: widget.pluginManager,
    );

    final content = DesktopServicesScope(
      services: services,
      child: ValueListenableBuilder<DesktopAppMode>(
        valueListenable: _modeNotifier,
        builder: (context, mode, _) {
          final ready = controller.isRunning;

          return ShellShortcutsHost(
            mode: mode,
            ready: ready,
            chrome: _chrome,
            onSetMode: _setMode,
            onToggleLeftSidebar: _toggleLeftSidebar,
            onToggleRightPane: _toggleRightPane,
            onGoBack: _goBack,
            onGoForward: _goForward,
            onOpenGlobalSearch: _openGlobalSearch,
            onOpenSettings: () => unawaited(_openSettingsModal()),
            onOpenAgentVault: () => unawaited(_openAgentVault()),
            onOpenHubProviders: () => unawaited(_openHubProviders()),
            onOpenHubEnvVault: _openHubEnvVault,
            onOpenHubAttention: _openHubInbox,
            onOpenStudioProviders: () => unawaited(
              _openSettingsModal(
                initialSection: SettingsSection.studioProviders,
              ),
            ),
            onOpenStudioMcpVault: () => unawaited(
              _openSettingsModal(
                initialSection: SettingsSection.studioMcpVault,
              ),
            ),
            onOpenHelp: () => unawaited(_openHelpDialog()),
            child: Scaffold(
              backgroundColor: colors.background,
              body: Column(
                children: [
                  ListenableBuilder(
                    listenable: _chrome,
                    builder: (context, _) {
                      final layout = _chrome.railLayoutFor(mode);
                      return WindowTitleBar(
                        controller: controller,
                        mode: mode,
                        chrome: _chrome,
                        leftOpen: layout.leftOpen,
                        leftWidth: layout.leftWidth,
                        canGoBack: _navHistory.canGoBack,
                        canGoForward: _navHistory.canGoForward,
                        notificationCount: _notificationCount(controller),
                        onGoBack: _goBack,
                        onGoForward: _goForward,
                        onNotificationsTap: ready
                            ? () => unawaited(_openNotificationsDialog())
                            : null,
                        onSearchTap: ready
                            ? () => _openGlobalSearch(mode)
                            : null,
                        onModeChanged: _setMode,
                        onAttentionTap: _openHubInbox,
                        onReconnect: () => unawaited(
                          controller.hasRemoteTarget
                              ? controller.refreshStatus()
                              : controller.startServer(),
                        ),
                        onOpenSettings: () => unawaited(_openSettingsModal()),
                        ideLauncher: widget.ideLauncher,
                      );
                    },
                  ),
                  ValueListenableBuilder<String?>(
                    valueListenable: MeeraiShell.startupWarning,
                    builder: (context, warning, _) {
                      if (warning == null || warning.isEmpty) {
                        return const SizedBox.shrink();
                      }
                      return Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 14,
                          vertical: 7,
                        ),
                        decoration: BoxDecoration(
                          color: colors.tintFill(colors.warning),
                          border: Border(
                            bottom: BorderSide(color: colors.hairline),
                          ),
                        ),
                        child: Row(
                          children: [
                            Icon(
                              Icons.warning_amber_rounded,
                              size: 15,
                              color: colors.warning,
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: Text(
                                warning,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 13.5,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                            IconButton(
                              tooltip: 'Dismiss',
                              onPressed: () =>
                                  MeeraiShell.startupWarning.value = null,
                              icon: Icon(
                                Icons.close,
                                size: 14,
                                color: colors.mutedForeground,
                              ),
                              constraints: const BoxConstraints.tightFor(
                                width: 24,
                                height: 24,
                              ),
                              padding: EdgeInsets.zero,
                            ),
                          ],
                        ),
                      );
                    },
                  ),
                  ValueListenableBuilder<HfDownloadActivity?>(
                    valueListenable: hfDownloadActivityNotifier,
                    builder: (context, activity, _) {
                      if (activity == null) {
                        return const SizedBox.shrink();
                      }
                      return HfDownloadBackgroundBanner(
                        activity: activity,
                        busy: _hfDownloads.cancelBusy,
                        onOpen: () => unawaited(
                          _openSettingsModal(
                            initialSection: SettingsSection.hfModels,
                          ),
                        ),
                        onCancel: () {
                          final target = _resolveValidTargetOrNotify();
                          if (target != null) {
                            unawaited(_hfDownloads.cancel(target));
                          }
                        },
                        onDismiss: () =>
                            hfDownloadActivityNotifier.value = null,
                      );
                    },
                  ),
                  Expanded(
                    child: IndexedStack(
                      index: switch (mode) {
                        DesktopAppMode.agent => 0,
                        DesktopAppMode.hub => 1,
                        DesktopAppMode.studio => 2,
                      },
                      children: [
                        TickerMode(
                          enabled: mode == DesktopAppMode.agent,
                          child: AgentModeView(
                            daemonController: controller,
                            bridge: bridge,
                            chrome: _chrome,
                            sidebarHeader: mode == DesktopAppMode.agent
                                ? _buildSidebarHeader(mode, ready)
                                : null,
                            clientFactory: widget.agentClientFactory,
                            pickDirectory: resolvePickDirectory(
                              widget.pickDirectory,
                            ),
                            pickFile: widget.pickFile,
                            ideLauncher: widget.ideLauncher,
                            onHostThemeChanged: widget.onHostThemeChanged,
                            onOpenProviders: _openAgentVault,
                            onOpenHfModels: _openHfModels,
                            onOpenSettings: () => unawaited(
                              _openSettingsModal(
                                initialSection:
                                    SettingsSection.agentPreferences,
                              ),
                            ),
                            onOpenGlobalSettings: () =>
                                unawaited(_openSettingsModal()),
                            sessionOrder:
                                widget.pluginManager?.sessionOrder ??
                                const <String, List<String>>{},
                            onReorderSessions: (groupKey, orderedIds) {
                              unawaited(
                                widget.pluginManager?.setSessionOrder(
                                  groupKey,
                                  orderedIds,
                                ),
                              );
                            },
                            hiddenWorkspaces:
                                widget.pluginManager?.hiddenWorkspaces ??
                                const <String>[],
                            onSetWorkspaceHidden: (path, hidden) async {
                              await widget.pluginManager?.setWorkspaceHidden(
                                path,
                                hidden,
                              );
                            },
                            draftStore: widget.draftStore,
                          ),
                        ),
                        TickerMode(
                          enabled: mode == DesktopAppMode.hub,
                          child: HubModeView(
                            daemonController: controller,
                            bridge: bridge,
                            chrome: _chrome,
                            sidebarHeader: mode == DesktopAppMode.hub
                                ? _buildSidebarHeader(mode, ready)
                                : null,
                            clientFactory: widget.hubClientFactory,
                            pickDirectory: resolvePickDirectory(
                              widget.pickDirectory,
                            ),
                            ideLauncher: widget.ideLauncher,
                            openAttentionSignal: _hubAttentionOpenSignal,
                            onOpenVault: _openHubEnvVault,
                            onOpenProviders: _openHubProviders,
                            onOpenHfModels: _openHfModels,
                            onOpenGlobalSettings: () =>
                                unawaited(_openSettingsModal()),
                            sessionOrder:
                                widget.pluginManager?.sessionOrder ??
                                const <String, List<String>>{},
                            onReorderSessions: (groupKey, orderedIds) {
                              unawaited(
                                widget.pluginManager?.setSessionOrder(
                                  groupKey,
                                  orderedIds,
                                ),
                              );
                            },
                            draftStore: widget.draftStore,
                          ),
                        ),
                        TickerMode(
                          enabled: mode == DesktopAppMode.studio,
                          child: StudioModeView(
                            daemonController: controller,
                            bridge: bridge,
                            chrome: _chrome,
                            sidebarHeader: mode == DesktopAppMode.studio
                                ? _buildSidebarHeader(mode, ready)
                                : null,
                            clientFactory: widget.studioClientFactory,
                            pickDirectory: resolvePickDirectory(
                              widget.pickDirectory,
                            ),
                            pickFile: widget.pickFile,
                            ideLauncher: widget.ideLauncher,
                            onOpenHub: () => _setMode(DesktopAppMode.hub),
                            onOpenProviders: () => unawaited(
                              _openSettingsModal(
                                initialSection: SettingsSection.studioProviders,
                              ),
                            ),
                            onOpenStudioDefaults: () => unawaited(
                              _openSettingsModal(
                                initialSection: SettingsSection.studioDefaults,
                              ),
                            ),
                            onOpenHfModels: _openHfModels,
                            onOpenStudioMcpVault: () => unawaited(
                              _openSettingsModal(
                                initialSection: SettingsSection.studioMcpVault,
                              ),
                            ),
                            onOpenGlobalSettings: () =>
                                unawaited(_openSettingsModal()),
                            onNavStateChanged: () => _navHistory.record(
                              _currentNavEntry(_modeNotifier.value),
                            ),
                            draftStore: widget.draftStore,
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
    if (PaneSizeScope.maybeOf(context) != null) {
      return content;
    }
    return PaneSizeScope(store: _effectivePaneSizeStore, child: content);
  }
}
