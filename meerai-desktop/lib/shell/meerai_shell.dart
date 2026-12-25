import 'dart:async';
import 'dart:io';
import 'dart:ui' show AppExitResponse;

import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:window_manager/window_manager.dart';

import '../api/agent_api_client.dart';
import '../api/hub_api_client.dart';
import '../api/protocol_models.dart';
import '../api/server_target.dart';
import '../api/studio_api_client.dart';
import '../bridge/rust_bridge.dart';
import '../config/desktop_config.dart';
import '../config/server_config.dart';
import '../daemon/daemon_controller.dart';
import '../features/agent/agent_mode_view.dart';
import '../features/hub/hub_mode_view.dart';
import '../features/studio/studio_mcp_vault_panel.dart';
import '../features/studio/studio_mode_view.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import '../theme/app_theme.dart';
import '../ui/access_security_tab.dart';
import '../ui/general_tab.dart';
import '../ui/plugins_tab.dart';
import '../ui/settings_window.dart';
import '../ui/shared/agent_settings_panel.dart';
import '../ui/shared/env_vault_panel.dart';
import '../ui/shared/hf_models_panel.dart';
import '../ui/shared/provider_vault_panel.dart';
import '../ui/status_logs_tab.dart';
import '../ui/widgets/confirm_dialog.dart';
import '../ui/widgets/copy_button.dart';
import '../ui/widgets/fade_menu.dart';
import '../ui/widgets/app_icons.dart';
import '../ui/widgets/open_ide_button.dart';
import '../ui/widgets/page_body.dart';
import '../ui/widgets/popup_menu.dart';
import '../ui/widgets/search_field.dart';
import '../ui/widgets/select.dart';
import '../ui/widgets/settings_group.dart';
import '../ui/widgets/shells.dart';
import '../ui/widgets/status_badge.dart';
import '../ui/widgets/tap_surface.dart';
import 'ide_launcher.dart';
import 'navigation_history.dart';
import 'notification_service.dart';
import 'shell_chrome_state.dart';
import 'shell_overlays.dart';

typedef AgentClientFactory = AgentApiClient Function(ServerTarget target);
typedef HubClientFactory = HubApiClient Function(ServerTarget target);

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

  static final ValueNotifier<String?> startupWarning = ValueNotifier<String?>(
    null,
  );
  static VoidCallback? onWillExit;
  static _MeeraiShellState? _activeState;

  static bool requestHubInbox() {
    final state = _activeState;
    if (state == null || !state.mounted) return false;
    state._openHubInbox();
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

enum _SettingsSection {
  general,
  shortcuts,
  agentPreferences,
  agentProviders,
  hubProviders,
  hubVault,
  studioProviders,
  studioMcpVault,
  hfModels,
  access,
  plugins,
  logs,
}

class _MeeraiShellState extends State<MeeraiShell> {
  late ValueNotifier<DesktopAppMode> _modeNotifier;
  late DesktopAppMode _lastMode;
  final ShellChromeState _chrome = ShellChromeState();
  final ShellNavigationHistory _navHistory = ShellNavigationHistory();
  final ValueNotifier<int> _hubAttentionOpenSignal = ValueNotifier<int>(0);
  AppLifecycleListener? _lifecycleListener;
  bool _ownsModeNotifier = false;
  bool _settingsOpen = false;
  bool _quitting = false;
  int _lastOpenSettingsSignal = 0;
  bool _lastDaemonRunning = false;
  Timer? _hfPollTimer;
  bool _pollingHf = false;
  bool _hfCancelBusy = false;

  bool get _hasActiveWork =>
      _chrome.agentActiveSession?.activeTurnId != null ||
      _chrome.agentActiveSession?.status == 'running' ||
      _chrome.hubIsRunning ||
      widget.controller.pendingHubCount > 0;

  @override
  void initState() {
    super.initState();
    MeeraiShell._activeState = this;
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
    hfDownloadActivityNotifier.addListener(_onHfActivityChanged);
    _lastDaemonRunning = widget.controller.isRunning;
    if (_lastDaemonRunning) {
      unawaited(_probeActiveHfDownloads());
    }
    _lifecycleListener = AppLifecycleListener(
      onExitRequested: _handleExitRequested,
    );
    widget.attentionNotifier?.updatePendingCount(
      widget.controller.pendingHubCount,
    );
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
    _hfPollTimer?.cancel();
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
    if (_ownsModeNotifier) {
      _modeNotifier.dispose();
    }
    super.dispose();
  }

  Future<AppExitResponse> _handleExitRequested() async {
    if (_quitting) return AppExitResponse.exit;
    _quitting = true;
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

  void _openHubInbox() {
    _setMode(DesktopAppMode.hub);
    _hubAttentionOpenSignal.value++;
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
  }

  void _onNavHistoryChanged() {
    if (mounted) setState(() {});
  }

  void _onControllerUpdated() {
    final running = widget.controller.isRunning;
    if (running && !_lastDaemonRunning) {
      unawaited(_probeActiveHfDownloads());
    } else if (!running && _lastDaemonRunning) {
      _hfPollTimer?.cancel();
      _hfPollTimer = null;
    }
    _lastDaemonRunning = running;
    widget.attentionNotifier?.updatePendingCount(
      widget.controller.pendingHubCount,
    );
    if (mounted) setState(() {});
  }

  void _onHfActivityChanged() {
    _syncHfPollTimer();
    if (mounted) setState(() {});
  }

  void _syncHfPollTimer() {
    final act = hfDownloadActivityNotifier.value;
    if (widget.controller.isRunning && act != null && act.status.isRunning) {
      _hfPollTimer ??= Timer.periodic(const Duration(seconds: 2), (_) {
        unawaited(_pollBackgroundHfDownload());
      });
    } else {
      _hfPollTimer?.cancel();
      _hfPollTimer = null;
    }
  }

  Future<void> _probeActiveHfDownloads() async {
    if (!widget.controller.isRunning || _pollingHf) return;
    final target = widget.controller.validServerTarget;
    if (target == null) return;
    final agentClient = widget.agentClientFactory != null
        ? widget.agentClientFactory!(target)
        : AgentApiClient(target: target, bridge: widget.bridge);
    try {
      final status = await agentClient.fetchHfDownloadStatus();
      if (!mounted) return;
      if (status.isRunning) {
        hfDownloadActivityNotifier.value = HfDownloadActivity(
          profile: 'shared',
          status: status,
        );
      }
    } catch (_) {} finally {
      agentClient.close();
    }
  }

  Future<void> _pollBackgroundHfDownload() async {
    final act = hfDownloadActivityNotifier.value;
    if (act == null ||
        !act.status.isRunning ||
        !widget.controller.isRunning ||
        _pollingHf) {
      return;
    }
    final target = widget.controller.validServerTarget;
    if (target == null) return;
    _pollingHf = true;
    final client = widget.agentClientFactory != null
        ? widget.agentClientFactory!(target)
        : AgentApiClient(target: target, bridge: widget.bridge);
    try {
      final next = await client.fetchHfDownloadStatus();
      if (!mounted) return;
      hfDownloadActivityNotifier.value = HfDownloadActivity(
        profile: 'shared',
        status: next,
      );
    } catch (_) {} finally {
      client.close();
      _pollingHf = false;
    }
  }

  Future<void> _cancelBackgroundHfDownload(HfDownloadActivity act) async {
    if (_hfCancelBusy || !widget.controller.isRunning) return;
    final target = _resolveValidTargetOrNotify();
    if (target == null) return;
    setState(() => _hfCancelBusy = true);
    final client = widget.agentClientFactory != null
        ? widget.agentClientFactory!(target)
        : AgentApiClient(target: target, bridge: widget.bridge);
    try {
      final next = await client.cancelHfDownload();
      if (!mounted) return;
      hfDownloadActivityNotifier.value = HfDownloadActivity(
        profile: 'shared',
        status: next,
      );
    } catch (_) {} finally {
      client.close();
      if (mounted) setState(() => _hfCancelBusy = false);
    }
  }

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
      builder: (_) => _NotificationsCenterDialog(
        chrome: _chrome,
        daemonController: widget.controller,
        onOpenAgent: () => _setMode(DesktopAppMode.agent),
        onOpenHubAttention: () {
          _setMode(DesktopAppMode.hub);
          _hubAttentionOpenSignal.value++;
        },
        onOpenHubNotification: (notif) {
          _chrome.onHubAckNotification?.call(notif.id);
          _setMode(DesktopAppMode.hub);
          unawaited(
            _chrome.onHubNavigateTo?.call(
              notif.workspace,
              agentId: notif.agentId,
            ),
          );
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
    _SettingsSection initialSection = _SettingsSection.general,
    int? initialTab,
  }) async {
    if (_settingsOpen || !mounted) return;
    final section = switch (initialTab) {
      0 => _SettingsSection.general,
      1 => _SettingsSection.access,
      2 => _SettingsSection.plugins,
      3 => _SettingsSection.logs,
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
        builder: (dialogContext) {
          return _SettingsAndVaultDialog(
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
          );
        },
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
    final client = widget.agentClientFactory != null
        ? widget.agentClientFactory!(target)
        : AgentApiClient(target: target, bridge: widget.bridge);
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
    final client = widget.hubClientFactory != null
        ? widget.hubClientFactory!(target)
        : HubApiClient(target: target, bridge: widget.bridge);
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
    final agentClient = widget.agentClientFactory != null
        ? widget.agentClientFactory!(target)
        : AgentApiClient(target: target, bridge: widget.bridge);
    final hubClient = widget.hubClientFactory != null
        ? widget.hubClientFactory!(target)
        : HubApiClient(target: target, bridge: widget.bridge);
    return showDialog<void>(
      context: context,
      builder: (_) => HfModelsDialog(
        adapter: HfModelsAdapter.shared(agentClient, hub: hubClient),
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
    final client = widget.hubClientFactory != null
        ? widget.hubClientFactory!(target)
        : HubApiClient(target: target, bridge: widget.bridge);
    showDialog<void>(
      context: context,
      builder: (_) => _HubEnvVaultDialog(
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

  Widget _wrapWithPlatformMenus(
    DesktopAppMode mode,
    Widget child, {
    required bool ready,
  }) {
    final isMac = Platform.isMacOS;
    final bindings = <ShortcutActivator, VoidCallback>{
      if (isMac) ...{
        const SingleActivator(LogicalKeyboardKey.digit1, meta: true): () =>
            _setMode(DesktopAppMode.agent),
        const SingleActivator(LogicalKeyboardKey.digit2, meta: true): () =>
            _setMode(DesktopAppMode.hub),
        const SingleActivator(LogicalKeyboardKey.digit3, meta: true): () =>
            _setMode(DesktopAppMode.studio),
        const SingleActivator(LogicalKeyboardKey.keyB, meta: true): () =>
            _toggleLeftSidebar(mode),
        const SingleActivator(
          LogicalKeyboardKey.keyG,
          meta: true,
          alt: true,
        ): () =>
            _toggleRightPane(mode),
        const SingleActivator(LogicalKeyboardKey.bracketLeft, meta: true):
            _goBack,
        const SingleActivator(LogicalKeyboardKey.bracketRight, meta: true):
            _goForward,
        const SingleActivator(LogicalKeyboardKey.keyK, meta: true): () =>
            _openGlobalSearch(mode),
        const SingleActivator(
          LogicalKeyboardKey.keyM,
          meta: true,
          alt: true,
        ): () {
          if (ready && mode == DesktopAppMode.agent) {
            _chrome.onAgentOpenModelPicker?.call();
          } else if (ready && mode == DesktopAppMode.hub) {
            _chrome.onHubOpenModelPicker?.call();
          }
        },
        const SingleActivator(
          LogicalKeyboardKey.keyD,
          meta: true,
          alt: true,
        ): () {
          if (ready && mode == DesktopAppMode.agent) {
            _chrome.onAgentOpenDiff?.call();
          }
        },
        const SingleActivator(
          LogicalKeyboardKey.keyF,
          meta: true,
          alt: true,
        ): () {
          if (ready && mode == DesktopAppMode.agent) {
            _chrome.onAgentOpenSearch?.call();
          }
        },
        const SingleActivator(
          LogicalKeyboardKey.keyS,
          meta: true,
          alt: true,
        ): () {
          if (ready && mode == DesktopAppMode.agent) {
            _chrome.onAgentCycleMode?.call();
          } else if (ready && mode == DesktopAppMode.hub) {
            _chrome.onHubCycleMode?.call();
          }
        },
        const SingleActivator(LogicalKeyboardKey.comma, meta: true): () =>
            unawaited(_openSettingsModal()),
      } else ...{
        const SingleActivator(LogicalKeyboardKey.digit1, alt: true): () =>
            _setMode(DesktopAppMode.agent),
        const SingleActivator(LogicalKeyboardKey.digit2, alt: true): () =>
            _setMode(DesktopAppMode.hub),
        const SingleActivator(LogicalKeyboardKey.digit3, alt: true): () =>
            _setMode(DesktopAppMode.studio),
        const SingleActivator(LogicalKeyboardKey.keyB, control: true): () =>
            _toggleLeftSidebar(mode),
        const SingleActivator(LogicalKeyboardKey.keyG, alt: true): () =>
            _toggleRightPane(mode),
        const SingleActivator(LogicalKeyboardKey.arrowLeft, alt: true): _goBack,
        const SingleActivator(LogicalKeyboardKey.arrowRight, alt: true):
            _goForward,
        const SingleActivator(LogicalKeyboardKey.keyK, alt: true): () =>
            _openGlobalSearch(mode),
        const SingleActivator(LogicalKeyboardKey.keyK, control: true): () =>
            _openGlobalSearch(mode),
        const SingleActivator(LogicalKeyboardKey.keyM, alt: true): () {
          if (ready && mode == DesktopAppMode.agent) {
            _chrome.onAgentOpenModelPicker?.call();
          } else if (ready && mode == DesktopAppMode.hub) {
            _chrome.onHubOpenModelPicker?.call();
          }
        },
        const SingleActivator(LogicalKeyboardKey.keyD, alt: true): () {
          if (ready && mode == DesktopAppMode.agent) {
            _chrome.onAgentOpenDiff?.call();
          }
        },
        const SingleActivator(LogicalKeyboardKey.keyF, alt: true): () {
          if (ready && mode == DesktopAppMode.agent) {
            _chrome.onAgentOpenSearch?.call();
          }
        },
        const SingleActivator(LogicalKeyboardKey.keyS, alt: true): () {
          if (ready && mode == DesktopAppMode.agent) {
            _chrome.onAgentCycleMode?.call();
          } else if (ready && mode == DesktopAppMode.hub) {
            _chrome.onHubCycleMode?.call();
          }
        },
        const SingleActivator(LogicalKeyboardKey.keyX, alt: true): () =>
            unawaited(_openSettingsModal()),
        const SingleActivator(LogicalKeyboardKey.comma, control: true): () =>
            unawaited(_openSettingsModal()),
      },
    };

    final shortcutWrapped = CallbackShortcuts(
      bindings: bindings,
      child: Focus(autofocus: false, child: child),
    );

    if (!isMac) return shortcutWrapped;

    return PlatformMenuBar(
      menus: [
        PlatformMenu(
          label: 'Meerai',
          menus: [
            if (PlatformProvidedMenuItem.hasMenu(
              PlatformProvidedMenuItemType.about,
            ))
              const PlatformProvidedMenuItem(
                type: PlatformProvidedMenuItemType.about,
              ),
            PlatformMenuItemGroup(
              members: [
                PlatformMenuItem(
                  label: 'Settings…',
                  shortcut: const SingleActivator(
                    LogicalKeyboardKey.comma,
                    meta: true,
                  ),
                  onSelected: () => unawaited(_openSettingsModal()),
                ),
                PlatformMenuItem(
                  label: 'Agent AI Providers…',
                  onSelected: ready ? () => _openAgentVault() : null,
                ),
                PlatformMenuItem(
                  label: 'Hub AI Providers…',
                  onSelected: ready ? () => _openHubProviders() : null,
                ),
                PlatformMenuItem(
                  label: 'Hub Secrets Vault…',
                  onSelected: ready ? () => _openHubEnvVault() : null,
                ),
              ],
            ),
            if (PlatformProvidedMenuItem.hasMenu(
                  PlatformProvidedMenuItemType.hide,
                ) ||
                PlatformProvidedMenuItem.hasMenu(
                  PlatformProvidedMenuItemType.hideOtherApplications,
                ) ||
                PlatformProvidedMenuItem.hasMenu(
                  PlatformProvidedMenuItemType.showAllApplications,
                ))
              PlatformMenuItemGroup(
                members: [
                  if (PlatformProvidedMenuItem.hasMenu(
                    PlatformProvidedMenuItemType.hide,
                  ))
                    const PlatformProvidedMenuItem(
                      type: PlatformProvidedMenuItemType.hide,
                    ),
                  if (PlatformProvidedMenuItem.hasMenu(
                    PlatformProvidedMenuItemType.hideOtherApplications,
                  ))
                    const PlatformProvidedMenuItem(
                      type: PlatformProvidedMenuItemType.hideOtherApplications,
                    ),
                  if (PlatformProvidedMenuItem.hasMenu(
                    PlatformProvidedMenuItemType.showAllApplications,
                  ))
                    const PlatformProvidedMenuItem(
                      type: PlatformProvidedMenuItemType.showAllApplications,
                    ),
                ],
              ),
            if (PlatformProvidedMenuItem.hasMenu(
              PlatformProvidedMenuItemType.quit,
            ))
              const PlatformProvidedMenuItem(
                type: PlatformProvidedMenuItemType.quit,
              ),
          ],
        ),
        PlatformMenu(
          label: 'View',
          menus: [
            PlatformMenuItem(
              label: 'Agent Mode',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.digit1,
                meta: true,
              ),
              onSelected: () => _setMode(DesktopAppMode.agent),
            ),
            PlatformMenuItem(
              label: 'Hub Mode',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.digit2,
                meta: true,
              ),
              onSelected: () => _setMode(DesktopAppMode.hub),
            ),
            PlatformMenuItem(
              label: 'Studio Mode',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.digit3,
                meta: true,
              ),
              onSelected: () => _setMode(DesktopAppMode.studio),
            ),
            PlatformMenuItem(
              label: 'Toggle Sidebar',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyB,
                meta: true,
              ),
              onSelected: () => _toggleLeftSidebar(mode),
            ),
            PlatformMenuItem(
              label: 'Toggle Right Pane',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyG,
                meta: true,
                alt: true,
              ),
              onSelected: () => _toggleRightPane(mode),
            ),
          ],
        ),
        PlatformMenu(
          label: 'Agent',
          menus: [
            PlatformMenuItem(
              label: 'New Task',
              onSelected: ready
                  ? () {
                      _setMode(DesktopAppMode.agent);
                      _chrome.onAgentNewSession?.call();
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Switch Task / Commands…',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyK,
                meta: true,
              ),
              onSelected: ready
                  ? () {
                      _setMode(DesktopAppMode.agent);
                      _chrome.onAgentOpenCommandPalette?.call();
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Model & Sampling…',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyM,
                meta: true,
                alt: true,
              ),
              onSelected: ready
                  ? () {
                      _setMode(DesktopAppMode.agent);
                      _chrome.onAgentOpenModelPicker?.call();
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Git Diff',
              shortcut: const SingleActivator(
                LogicalKeyboardKey.keyD,
                meta: true,
                alt: true,
              ),
              onSelected: ready
                  ? () {
                      _setMode(DesktopAppMode.agent);
                      _chrome.onAgentOpenDiff?.call();
                    }
                  : null,
            ),
          ],
        ),
        PlatformMenu(
          label: 'Hub',
          menus: [
            PlatformMenuItem(
              label: 'New Chat',
              onSelected: ready
                  ? () {
                      _setMode(DesktopAppMode.hub);
                      _chrome.onHubNewChat?.call();
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Needs Review',
              onSelected: ready
                  ? () {
                      _setMode(DesktopAppMode.hub);
                      _hubAttentionOpenSignal.value++;
                    }
                  : null,
            ),
            PlatformMenuItem(
              label: 'Workspace & Team…',
              onSelected: ready
                  ? () {
                      _setMode(DesktopAppMode.hub);
                      _chrome.onHubOpenWorkspaceSettings?.call();
                    }
                  : null,
            ),
          ],
        ),
        if (PlatformProvidedMenuItem.hasMenu(
              PlatformProvidedMenuItemType.minimizeWindow,
            ) ||
            PlatformProvidedMenuItem.hasMenu(
              PlatformProvidedMenuItemType.zoomWindow,
            ))
          PlatformMenu(
            label: 'Window',
            menus: [
              if (PlatformProvidedMenuItem.hasMenu(
                PlatformProvidedMenuItemType.minimizeWindow,
              ))
                const PlatformProvidedMenuItem(
                  type: PlatformProvidedMenuItemType.minimizeWindow,
                ),
              if (PlatformProvidedMenuItem.hasMenu(
                PlatformProvidedMenuItemType.zoomWindow,
              ))
                const PlatformProvidedMenuItem(
                  type: PlatformProvidedMenuItemType.zoomWindow,
                ),
            ],
          ),
        PlatformMenu(
          label: 'Help',
          menus: [
            PlatformMenuItem(
              label: 'Keyboard Shortcuts',
              onSelected: () => unawaited(_openHelpDialog()),
            ),
          ],
        ),
      ],
      child: shortcutWrapped,
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final bridge = widget.bridge ?? MeeraiRustBridge.instance;

    return ValueListenableBuilder<DesktopAppMode>(
      valueListenable: _modeNotifier,
      builder: (context, mode, _) {
        return ListenableBuilder(
          listenable: _chrome,
          builder: (context, _) {
            final leftOpen = mode == DesktopAppMode.hub
                ? _chrome.hubLeftRailOpen
                : mode == DesktopAppMode.studio
                ? _chrome.studioLeftRailOpen
                : _chrome.agentLeftRailOpen;
            final leftWidth = mode == DesktopAppMode.hub
                ? _chrome.hubLeftWidth
                : mode == DesktopAppMode.studio
                ? _chrome.studioLeftWidth
                : _chrome.agentLeftWidth;
            final ready = controller.isRunning;
            final dockLeftZone = leftOpen;
            final notificationCount =
                _chrome.agentPendingApprovals.length +
                _chrome.agentPendingQuestions.length +
                (controller.pendingHubCount > 0
                    ? controller.pendingHubCount
                    : _chrome.hubAttentionCount) +
                _chrome.hubUnreadNotificationCount;
            final sidebarHeader = dockLeftZone
                ? _SidebarModeHeader(
                    mode: mode,
                    notificationCount: notificationCount,
                    onModeChanged: _setMode,
                    onNotificationsTap: ready
                        ? () => unawaited(_openNotificationsDialog())
                        : null,
                    onSearchTap: ready ? () => _openGlobalSearch(mode) : null,
                  )
                : null;

            return _wrapWithPlatformMenus(
              mode,
              Scaffold(
                backgroundColor: colors.background,
                body: Column(
                  children: [
                    _WindowTitleBar(
                      controller: controller,
                      mode: mode,
                      chrome: _chrome,
                      leftOpen: leftOpen,
                      leftWidth: leftWidth,
                      canGoBack: _navHistory.canGoBack,
                      canGoForward: _navHistory.canGoForward,
                      notificationCount: notificationCount,
                      onGoBack: _goBack,
                      onGoForward: _goForward,
                      onNotificationsTap: ready
                          ? () => unawaited(_openNotificationsDialog())
                          : null,
                      onSearchTap: ready ? () => _openGlobalSearch(mode) : null,
                      onModeChanged: _setMode,
                      onAttentionTap: () {
                        if (!widget.controller.isRunning) return;
                        _setMode(DesktopAppMode.hub);
                        _hubAttentionOpenSignal.value++;
                      },
                      onReconnect: () => unawaited(
                        controller.hasRemoteTarget
                            ? controller.refreshStatus()
                            : controller.startServer(),
                      ),
                      onOpenSettings: () => unawaited(_openSettingsModal()),
                      ideLauncher: widget.ideLauncher,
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
                                    fontSize: 12.5,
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
                          busy: _hfCancelBusy,
                          onOpen: () => unawaited(
                            _openSettingsModal(
                              initialSection: _SettingsSection.hfModels,
                            ),
                          ),
                          onCancel: () =>
                              unawaited(_cancelBackgroundHfDownload(activity)),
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
                                  ? sidebarHeader
                                  : null,
                              clientFactory: widget.agentClientFactory,
                              pickDirectory: widget.pickDirectory,
                              pickFile: widget.pickFile,
                              onHostThemeChanged: widget.onHostThemeChanged,
                              onOpenProviders: _openAgentVault,
                              onOpenHfModels: _openHfModels,
                              onOpenSettings: () => unawaited(
                                _openSettingsModal(
                                  initialSection:
                                      _SettingsSection.agentPreferences,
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
                            ),
                          ),
                          TickerMode(
                            enabled: mode == DesktopAppMode.hub,
                            child: HubModeView(
                              daemonController: controller,
                              bridge: bridge,
                              chrome: _chrome,
                              sidebarHeader: mode == DesktopAppMode.hub
                                  ? sidebarHeader
                                  : null,
                              clientFactory: widget.hubClientFactory,
                              pickDirectory: widget.pickDirectory,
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
                            ),
                          ),
                          TickerMode(
                            enabled: mode == DesktopAppMode.studio,
                            child: StudioModeView(
                              daemonController: controller,
                              chrome: _chrome,
                              sidebarHeader: mode == DesktopAppMode.studio
                                  ? sidebarHeader
                                  : null,
                              clientFactory: widget.studioClientFactory,
                              pickDirectory: widget.pickDirectory,
                              onOpenHub: () => _setMode(DesktopAppMode.hub),
                              onOpenProviders: () => unawaited(
                                _openSettingsModal(
                                  initialSection:
                                      _SettingsSection.studioProviders,
                                ),
                              ),
                              onOpenGlobalSettings: () =>
                                  unawaited(_openSettingsModal()),
                              onNavStateChanged: () => _navHistory.record(
                                _currentNavEntry(_modeNotifier.value),
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
              ready: ready,
            );
          },
        );
      },
    );
  }
}

class _WindowTitleBar extends StatelessWidget {
  const _WindowTitleBar({
    required this.controller,
    required this.mode,
    required this.chrome,
    required this.leftOpen,
    required this.leftWidth,
    required this.canGoBack,
    required this.canGoForward,
    required this.notificationCount,
    required this.onGoBack,
    required this.onGoForward,
    required this.onNotificationsTap,
    required this.onSearchTap,
    required this.onModeChanged,
    required this.onAttentionTap,
    required this.onReconnect,
    required this.onOpenSettings,
    this.ideLauncher,
  });

  final DaemonController controller;
  final DesktopAppMode mode;
  final ShellChromeState chrome;
  final bool leftOpen;
  final double leftWidth;
  final bool canGoBack;
  final bool canGoForward;
  final int notificationCount;
  final VoidCallback onGoBack;
  final VoidCallback onGoForward;
  final VoidCallback? onNotificationsTap;
  final VoidCallback? onSearchTap;
  final ValueChanged<DesktopAppMode> onModeChanged;
  final VoidCallback onAttentionTap;
  final VoidCallback onReconnect;
  final VoidCallback onOpenSettings;
  final IdeLauncher? ideLauncher;

  static final RegExp _rawSessionIdPattern = RegExp(r'^ses-[a-f0-9-]+$');

  String _cleanSessionTitle(String? raw, {required String fallback}) {
    final trimmed = raw?.trim() ?? '';
    if (trimmed.isEmpty || _rawSessionIdPattern.hasMatch(trimmed)) {
      return fallback;
    }
    return trimmed;
  }

  String _workspaceBasename(String? raw) {
    var path = raw?.trim() ?? '';
    while (path.length > 1 && (path.endsWith('/') || path.endsWith('\\'))) {
      path = path.substring(0, path.length - 1);
    }
    if (path.isEmpty) return '';
    final lastSlash = path.lastIndexOf(RegExp(r'[/\\]'));
    if (lastSlash < 0) return path;
    final name = path.substring(lastSlash + 1).trim();
    return name.isEmpty ? path : name;
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final pending = controller.pendingHubCount > 0
        ? controller.pendingHubCount
        : chrome.hubAttentionCount;
    final rightOpen = mode == DesktopAppMode.hub
        ? chrome.hubRightRailOpen
        : mode == DesktopAppMode.studio
        ? chrome.studioRightRailOpen
        : chrome.agentRightRailOpen;
    final showTrafficLightPad =
        Platform.isMacOS && !Platform.environment.containsKey('FLUTTER_TEST');
    final dockLeftZone = leftOpen;
    final ready = controller.isRunning;
    final showOfflinePill =
        !controller.isInitializing &&
        (controller.status == DaemonStatus.error ||
            controller.status == DaemonStatus.stopped);
    final offlineLabel = controller.status == DaemonStatus.error
        ? 'Offline · Retry'
        : 'Offline · Connect';

    final projectLabel = !ready
        ? ''
        : mode == DesktopAppMode.agent
        ? _workspaceBasename(
            chrome.agentActiveSession?.cwd ?? chrome.agentWorkspaceRoot,
          )
        : mode == DesktopAppMode.studio
        ? (chrome.studioActiveProjectName ?? 'Studio')
        : (chrome.hubWorkspaceName?.trim().isNotEmpty == true
              ? chrome.hubWorkspaceName!.trim()
              : _workspaceBasename(chrome.hubWorkspacePath));
    final title = !ready
        ? ''
        : mode == DesktopAppMode.agent
        ? (chrome.agentActiveSession != null
              ? _cleanSessionTitle(
                  chrome.agentActiveSession!.title,
                  fallback: 'New task',
                )
              : '')
        : mode == DesktopAppMode.studio
        ? (chrome.studioActiveTab ?? '')
        : _cleanSessionTitle(
            chrome.hubActiveChatTitle,
            fallback: chrome.hubActiveAgentName?.trim().isNotEmpty == true
                ? chrome.hubActiveAgentName!.trim()
                : '',
          );

    final leftSidebarToggle = IconButton(
      key: const Key('shell-toggle-left-rail'),
      tooltip: leftOpen
          ? (Platform.isMacOS ? 'Hide sidebar (⌘B)' : 'Hide sidebar (Ctrl+B)')
          : (Platform.isMacOS ? 'Show sidebar (⌘B)' : 'Show sidebar (Ctrl+B)'),
      onPressed: mode == DesktopAppMode.hub
          ? chrome.toggleHubLeftRail
          : mode == DesktopAppMode.studio
          ? chrome.toggleStudioLeftRail
          : chrome.toggleAgentLeftRail,
      icon: SidebarIcon(
        size: 16,
        active: leftOpen,
        color: leftOpen ? colors.foreground : colors.mutedForeground,
      ),
      constraints: const BoxConstraints.tightFor(width: 26, height: 26),
      padding: EdgeInsets.zero,
    );

    final navArrows = Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        _NavArrowButton(
          buttonKey: const Key('shell-nav-back'),
          direction: ChevronDirection.left,
          tooltip: Platform.isMacOS ? 'Go back (⌘[)' : 'Go back (Alt+←)',
          onPressed: canGoBack ? onGoBack : null,
        ),
        _NavArrowButton(
          buttonKey: const Key('shell-nav-forward'),
          direction: ChevronDirection.right,
          tooltip: Platform.isMacOS ? 'Go forward (⌘])' : 'Go forward (Alt+→)',
          onPressed: canGoForward ? onGoForward : null,
        ),
      ],
    );

    return LayoutBuilder(
      builder: (context, constraints) {
        final compact = constraints.maxWidth < 760;
        return SizedBox(
          height: 38,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (dockLeftZone) ...[
                Container(
                  width: leftWidth.clamp(200.0, 420.0),
                  color: colors.sidebar,
                  padding: EdgeInsets.only(
                    left: showTrafficLightPad ? 80 : 10,
                    right: 8,
                  ),
                  child: Row(
                    children: [
                      leftSidebarToggle,
                      const Expanded(
                        child: _WindowDragArea(child: SizedBox.expand()),
                      ),
                      navArrows,
                    ],
                  ),
                ),
              ] else
                Container(
                  decoration: BoxDecoration(
                    color: colors.topBar,
                  ),
                  padding: EdgeInsets.only(
                    left: showTrafficLightPad ? 80 : 10,
                    right: 6,
                  ),
                  alignment: Alignment.centerLeft,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      leftSidebarToggle,
                      const SizedBox(width: 4),
                      navArrows,
                      const SizedBox(width: 8),
                      _ModeDropdownButton(
                        buttonKey: const Key('mode-switcher'),
                        mode: mode,
                        compact: true,
                        onChanged: onModeChanged,
                      ),
                      const SizedBox(width: 4),
                      _NotificationBellButton(
                        count: notificationCount,
                        onTap: onNotificationsTap,
                      ),
                      _SearchIconButton(onTap: onSearchTap),
                    ],
                  ),
                ),
              Expanded(
                child: Container(
                  key: const Key('shell-top-bar'),
                  decoration: BoxDecoration(
                    color: colors.topBar,
                  ),
                  padding: const EdgeInsets.symmetric(horizontal: 14),
                  child: Row(
                    children: [
                      Expanded(
                        child: _WindowDragArea(
                          child: Align(
                            alignment: Alignment.centerLeft,
                            child: compact
                                ? const SizedBox.expand()
                                : (projectLabel.isNotEmpty && title.isNotEmpty)
                                ? Text.rich(
                                    TextSpan(
                                      style: const TextStyle(
                                        fontSize: 13,
                                        fontWeight: FontWeight.w500,
                                      ),
                                      children: [
                                        TextSpan(
                                          text: projectLabel,
                                          style: TextStyle(
                                            color: colors.secondaryForeground,
                                          ),
                                        ),
                                        TextSpan(
                                          text: ' / ',
                                          style: TextStyle(
                                            color: colors.mutedForeground
                                                .withValues(alpha: 0.6),
                                          ),
                                        ),
                                        TextSpan(
                                          text: title,
                                          style: TextStyle(
                                            color: colors.foreground,
                                          ),
                                        ),
                                      ],
                                    ),
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                  )
                                : projectLabel.isNotEmpty
                                ? Text(
                                    projectLabel,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 13,
                                      fontWeight: FontWeight.w500,
                                      color: colors.mutedForeground,
                                    ),
                                  )
                                : title.isEmpty
                                ? const SizedBox.expand()
                                : Text(
                                    title,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 13,
                                      fontWeight: FontWeight.w400,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                          ),
                        ),
                      ),
                      if (mode == DesktopAppMode.agent) ...[
                        const SizedBox(width: 8),
                        OpenIdeButton(
                          buttonKey: const Key('shell-open-ide-button'),
                          targetPath:
                              chrome.agentActiveSession?.cwd ??
                              chrome.agentWorkspaceRoot,
                          launcher: ideLauncher,
                        ),
                        const SizedBox(width: 6),
                        _OverviewMenuButton(
                          mode: mode,
                          chrome: chrome,
                          pendingCount: pending,
                          enabled: ready,
                          onAttentionTap: onAttentionTap,
                        ),
                        const SizedBox(width: 4),
                        IconButton(
                          key: const Key('shell-toggle-right-rail'),
                          tooltip: Platform.isMacOS
                              ? 'Toggle side pane (⌘⌥G)'
                              : 'Toggle side pane (Alt+G)',
                          onPressed: ready ? chrome.toggleAgentRightRail : null,
                          icon: InspectorIcon(
                            size: 15.5,
                            active: rightOpen,
                            color: rightOpen
                                ? colors.foreground
                                : colors.mutedForeground.withValues(
                                    alpha: ready ? 1.0 : 0.4,
                                  ),
                          ),
                          constraints: const BoxConstraints.tightFor(
                            width: 26,
                            height: 26,
                          ),
                          padding: EdgeInsets.zero,
                        ),
                      ],
                      if (mode == DesktopAppMode.hub) ...[
                        const SizedBox(width: 8),
                        OpenIdeButton(
                          buttonKey: const Key('shell-open-ide-button'),
                          targetPath: chrome.hubWorkspacePath,
                          launcher: ideLauncher,
                        ),
                        const SizedBox(width: 6),
                        _OverviewMenuButton(
                          mode: mode,
                          chrome: chrome,
                          pendingCount: pending,
                          enabled: ready,
                          onAttentionTap: onAttentionTap,
                        ),
                        const SizedBox(width: 4),
                        if (ready && pending > 0)
                          Tooltip(
                            message: '$pending item(s) waiting for review',
                            child: _HoverPillSurface(
                              surfaceKey: const Key('hub-attention-pill'),
                              onTap: onAttentionTap,
                              color: colors.tintFill(colors.warning),
                              hoverColor: Color.alphaBlend(
                                colors.warning.withValues(alpha: 0.12),
                                colors.tintFill(colors.warning),
                              ),
                              padding: EdgeInsets.symmetric(
                                horizontal: compact ? 9 : 11,
                                vertical: 4,
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  Icon(
                                    Icons.notifications_active_outlined,
                                    size: 13,
                                    color: colors.warning,
                                  ),
                                  const SizedBox(width: 5),
                                  Text(
                                    compact ? '$pending' : '$pending Attention',
                                    style: TextStyle(
                                      fontSize: 12.5,
                                      fontWeight: FontWeight.w600,
                                      color: colors.warning,
                                      fontFeatures:
                                          AppTypography.tabularFeatures,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          )
                        else
                          IconButton(
                            key: const Key('hub-toggle-attention-button'),
                            tooltip: Platform.isMacOS
                                ? 'Needs Review (⌘⌥G)'
                                : 'Needs Review (Alt+G)',
                            onPressed: ready
                                ? chrome.onHubToggleAttention
                                : null,
                            icon: InspectorIcon(
                              size: 15.5,
                              active: rightOpen,
                              color: rightOpen
                                  ? colors.foreground
                                  : colors.mutedForeground.withValues(
                                      alpha: ready ? 1.0 : 0.4,
                                    ),
                            ),
                            constraints: const BoxConstraints.tightFor(
                              width: 26,
                              height: 26,
                            ),
                            padding: EdgeInsets.zero,
                          ),
                      ],
                      if (showOfflinePill) ...[
                        const SizedBox(width: 6),
                        Tooltip(
                          message: controller.lastError ?? offlineLabel,
                          child: _HoverPillSurface(
                            surfaceKey: const Key('shell-reconnect-button'),
                            onTap: onReconnect,
                            color: controller.status == DaemonStatus.error
                                ? colors.tintFill(colors.destructive)
                                : colors.hoverSurface,
                            hoverColor: controller.status == DaemonStatus.error
                                ? Color.alphaBlend(
                                    colors.destructive.withValues(alpha: 0.12),
                                    colors.tintFill(colors.destructive),
                                  )
                                : Color.alphaBlend(
                                    colors.hoverSurface,
                                    colors.hoverSurface,
                                  ),
                            padding: const EdgeInsets.symmetric(
                              horizontal: 9,
                              vertical: 3,
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                PulsingDot(
                                  color:
                                      controller.status == DaemonStatus.error
                                      ? colors.destructive
                                      : colors.mutedForeground,
                                  size: 5.5,
                                  pulse: false,
                                ),
                                const SizedBox(width: 5),
                                Text(
                                  offlineLabel,
                                  style: TextStyle(
                                    fontSize: 11.5,
                                    fontWeight: FontWeight.w500,
                                    color:
                                        controller.status == DaemonStatus.error
                                        ? colors.destructive
                                        : colors.mutedForeground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ],
                      if (!leftOpen) ...[
                        const SizedBox(width: 2),
                        IconButton(
                          key: const Key('open-settings-button'),
                          tooltip: Platform.isMacOS
                              ? 'Settings (⌘,)'
                              : 'Settings (Ctrl+,)',
                          onPressed: onOpenSettings,
                          icon: Icon(
                            Icons.settings_outlined,
                            size: 15.5,
                            color: colors.mutedForeground,
                          ),
                          constraints: const BoxConstraints.tightFor(
                            width: 26,
                            height: 26,
                          ),
                          padding: EdgeInsets.zero,
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

class _SettingsAndVaultDialog extends StatefulWidget {
  const _SettingsAndVaultDialog({
    required this.controller,
    required this.requestedTabIndex,
    this.openSettingsSignal,
    required this.initialSection,
    this.hasActiveWork = false,
    this.pluginManager,
    this.bridge,
    this.hostInfo,
    this.pickDirectory,
    this.pickFile,
    this.themeMode = DesktopThemeMode.system,
    this.onThemeModeChanged,
    this.agentClientFactory,
    this.hubClientFactory,
    this.studioClientFactory,
    this.onAgentSettingsSaved,
    this.onRemoteServerUrlChanged,
    this.onOpenShortcuts,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final ValueNotifier<int>? openSettingsSignal;
  final _SettingsSection initialSection;
  final bool hasActiveWork;
  final DesktopPluginManager? pluginManager;
  final MeeraiRustBridge? bridge;
  final AgentHostInfo? hostInfo;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
  final DesktopThemeMode themeMode;
  final ValueChanged<DesktopThemeMode>? onThemeModeChanged;
  final AgentClientFactory? agentClientFactory;
  final HubClientFactory? hubClientFactory;
  final StudioClientFactory? studioClientFactory;
  final VoidCallback? onAgentSettingsSaved;
  final ValueChanged<String?>? onRemoteServerUrlChanged;
  final VoidCallback? onOpenShortcuts;

  @override
  State<_SettingsAndVaultDialog> createState() =>
      _SettingsAndVaultDialogState();
}

class _SettingsAndVaultDialogState extends State<_SettingsAndVaultDialog> {
  late _SettingsSection _section;
  late ServerConfig _draft;
  late String _remoteUrlDraft;
  String? _remoteUrlError;
  late DesktopThemeMode _themeMode;
  late final AgentApiClient _agentClient;
  late final HubApiClient _hubClient;
  late final StudioApiClient _studioClient;
  bool _dirty = false;
  bool _saving = false;
  bool _confirmingClose = false;
  int _lastOpenSignal = 0;
  String? _statusMessage;
  bool _statusIsError = false;
  final TextEditingController _searchCtrl = TextEditingController();

  bool get _remoteUrlDirty =>
      _remoteUrlDraft.trim() !=
      (widget.controller.remoteServerUrl ?? '').trim();

  bool get _hasUnsavedChanges => _dirty || _remoteUrlDirty;

  _SettingsSection _sectionForTab(int idx) {
    return switch (idx) {
      0 => _SettingsSection.general,
      1 => _SettingsSection.access,
      2 => _SettingsSection.plugins,
      _ => _SettingsSection.logs,
    };
  }

  @override
  void initState() {
    super.initState();
    _section = widget.initialSection;
    _draft = widget.controller.config;
    _remoteUrlDraft = widget.controller.remoteServerUrl ?? '';
    _themeMode = widget.themeMode;
    _lastOpenSignal = widget.openSettingsSignal?.value ?? 0;
    final target =
        widget.controller.validServerTarget ??
        widget.controller.localServerTarget;
    _agentClient = widget.agentClientFactory != null
        ? widget.agentClientFactory!(target)
        : AgentApiClient(target: target, bridge: widget.bridge);
    _hubClient = widget.hubClientFactory != null
        ? widget.hubClientFactory!(target)
        : HubApiClient(target: target, bridge: widget.bridge);
    _studioClient = widget.studioClientFactory != null
        ? widget.studioClientFactory!(target)
        : StudioApiClient(target: target);
    widget.requestedTabIndex.addListener(_onRequestedTabChanged);
    widget.openSettingsSignal?.addListener(_onOpenSignalUpdated);
    widget.controller.addListener(_onControllerUpdated);
    widget.pluginManager?.addListener(_onPluginsUpdated);
  }

  @override
  void dispose() {
    _searchCtrl.dispose();
    widget.requestedTabIndex.removeListener(_onRequestedTabChanged);
    widget.openSettingsSignal?.removeListener(_onOpenSignalUpdated);
    widget.controller.removeListener(_onControllerUpdated);
    widget.pluginManager?.removeListener(_onPluginsUpdated);
    _agentClient.close();
    _hubClient.close();
    _studioClient.dispose();
    super.dispose();
  }

  void _onRequestedTabChanged() {
    if (!mounted) return;
    final next = _sectionForTab(widget.requestedTabIndex.value);
    if (next != _section) {
      setState(() => _section = next);
    }
  }

  void _onOpenSignalUpdated() {
    final current = widget.openSettingsSignal?.value ?? 0;
    if (current != _lastOpenSignal) {
      _lastOpenSignal = current;
      _onRequestedTabChanged();
    }
  }

  void _onControllerUpdated() {
    if (!mounted) return;
    final nextTarget = widget.controller.validServerTarget;
    if (nextTarget != null) {
      if (nextTarget != _agentClient.target) {
        _agentClient.updateTarget(nextTarget);
      }
      if (nextTarget != _hubClient.target) {
        _hubClient.updateTarget(nextTarget);
      }
      if (nextTarget != _studioClient.target) {
        _studioClient.updateTarget(nextTarget);
      }
    }
    setState(() {
      if (!_dirty) {
        _draft = widget.controller.config;
      }
      if (!_remoteUrlDirty) {
        _remoteUrlDraft = widget.controller.remoteServerUrl ?? '';
      }
    });
  }

  void _onPluginsUpdated() {
    if (!mounted) return;
    setState(() {
      if (widget.pluginManager != null) {
        _themeMode = widget.pluginManager!.themeMode;
      }
    });
  }

  void _updateDraft(ServerConfig next) {
    setState(() {
      _draft = next;
      _dirty = next != widget.controller.config;
      _statusMessage = null;
      _statusIsError = false;
    });
  }

  void _updateRemoteUrlDraft(String raw) {
    setState(() {
      _remoteUrlDraft = raw;
      _remoteUrlError = null;
      _statusMessage = null;
      _statusIsError = false;
    });
  }

  void _handleThemeModeChanged(DesktopThemeMode mode) {
    setState(() => _themeMode = mode);
    widget.onThemeModeChanged?.call(mode);
  }

  Future<String?> _defaultPickDirectory({String? initialDirectory}) {
    return getDirectoryPath(initialDirectory: initialDirectory);
  }

  String? _validateRemoteUrl(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return null;
    final uri = Uri.tryParse(trimmed);
    if (uri == null ||
        (uri.scheme != 'https' && uri.scheme != 'http') ||
        uri.host.isEmpty) {
      return 'Remote server URL must be a valid http:// or https:// URL.';
    }
    return null;
  }

  Future<void> _requestClose() async {
    if (_confirmingClose || !mounted) return;
    if (!_hasUnsavedChanges) {
      Navigator.of(context).pop();
      return;
    }
    _confirmingClose = true;
    final discard = await showConfirmDialog(
      context,
      title: 'Discard unsaved changes?',
      message:
          'You have unsaved settings changes. Close Settings and discard them?',
      confirmLabel: 'Discard',
      cancelLabel: 'Keep Editing',
    );
    _confirmingClose = false;
    if (discard && mounted) {
      Navigator.of(context).pop();
    }
  }

  Future<void> _save({bool restart = false}) async {
    if (_remoteUrlDirty) {
      final remoteErr = _validateRemoteUrl(_remoteUrlDraft);
      if (remoteErr != null) {
        setState(() {
          _section = _SettingsSection.access;
          _remoteUrlError = remoteErr;
          _statusIsError = true;
          _statusMessage = remoteErr;
        });
        return;
      }
    }

    if (restart && widget.controller.isRunning) {
      final msg = widget.hasActiveWork
          ? 'Active Agent or Hub work is in progress. Save settings and restart the server now?'
          : 'Save settings and restart the running Meerai server?';
      final confirmed = await showConfirmDialog(
        context,
        title: 'Save & restart server?',
        message: msg,
        confirmLabel: 'Save & Restart',
      );
      if (!confirmed || !mounted) return;
    }

    setState(() {
      _saving = true;
      _statusMessage = null;
      _statusIsError = false;
      _remoteUrlError = null;
    });
    final errors = await widget.controller.saveConfig(
      _draft,
      restartIfRunning: restart,
    );
    if (!mounted) return;
    if (errors.isEmpty && _remoteUrlDirty) {
      final trimmedRemote = _remoteUrlDraft.trim();
      _remoteUrlDraft = trimmedRemote;
      widget.onRemoteServerUrlChanged?.call(
        trimmedRemote.isEmpty ? null : trimmedRemote,
      );
    }
    setState(() {
      _saving = false;
      if (errors.isEmpty) {
        _dirty = false;
        _statusIsError = false;
        _statusMessage = restart
            ? 'Configuration saved and server restarted.'
            : 'Configuration saved.';
      } else {
        _statusIsError = true;
        _statusMessage = errors.first;
      }
    });
  }

  void _navigateServerTab(int idx) {
    setState(() {
      _section = _sectionForTab(idx);
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final pickDir = widget.pickDirectory ?? _defaultPickDirectory;
    final showSaveFooter =
        _section == _SettingsSection.general ||
        _section == _SettingsSection.access;
    final hasPluginError =
        widget.pluginManager?.plugins.any(
          (plugin) =>
              plugin.isEnabled &&
              plugin.runtimeStatus == PluginRuntimeStatus.error,
        ) ==
        true;
    final hasAttention =
        controller.status == DaemonStatus.error ||
        controller.pendingHubCount > 0;

    final query = _searchCtrl.text.trim().toLowerCase();
    final navGroups =
        <
          (
            String label,
            List<
              ({
                Key key,
                IconData icon,
                String label,
                String keywords,
                _SettingsSection section,
                Color? badgeColor,
              })
            >
            items,
          )
        >[
          (
            'PREFERENCES',
            [
              (
                key: const Key('settings-nav-general'),
                icon: Icons.tune_outlined,
                label: 'General',
                keywords: 'theme light dark system host port workspace quit login autostart appearance',
                section: _SettingsSection.general,
                badgeColor: null,
              ),
              (
                key: const Key('settings-nav-shortcuts'),
                icon: Icons.keyboard_outlined,
                label: 'Keyboard Shortcuts',
                keywords: 'shortcuts hotkeys keybindings keyboard navigation composer',
                section: _SettingsSection.shortcuts,
                badgeColor: null,
              ),
            ],
          ),
          (
            'AGENT',
            [
              (
                key: const Key('settings-nav-agent-preferences'),
                icon: Icons.code,
                label: 'Agent Preferences',
                keywords: 'agent preferences sandbox cache reasoning flex limits prune verbatim',
                section: _SettingsSection.agentPreferences,
                badgeColor: null,
              ),
              (
                key: const Key('settings-nav-agent-providers'),
                icon: Icons.key_outlined,
                label: 'Agent Providers',
                keywords:
                    'agent providers api key model anthropic openai gemini',
                section: _SettingsSection.agentProviders,
                badgeColor: null,
              ),
            ],
          ),
          (
            'HUB',
            [
              (
                key: const Key('settings-nav-hub-providers'),
                icon: Icons.forum_outlined,
                label: 'Hub Providers',
                keywords: 'hub providers api key model anthropic openai gemini',
                section: _SettingsSection.hubProviders,
                badgeColor: null,
              ),
              (
                key: const Key('settings-nav-hub-vault'),
                icon: Icons.vpn_key_outlined,
                label: 'Secrets Vault',
                keywords: 'hub secrets env environment variables vault',
                section: _SettingsSection.hubVault,
                badgeColor: null,
              ),
            ],
          ),
          (
            'STUDIO',
            [
              (
                key: const Key('settings-nav-studio-providers'),
                icon: Icons.auto_awesome_mosaic_outlined,
                label: 'Studio Providers',
                keywords: 'studio providers api key model isolated vault',
                section: _SettingsSection.studioProviders,
                badgeColor: null,
              ),
              (
                key: const Key('settings-nav-studio-mcp-vault'),
                icon: Icons.extension_outlined,
                label: 'Studio MCP Vault',
                keywords: 'studio mcp vault comfyui blender wan trellis kokoro',
                section: _SettingsSection.studioMcpVault,
                badgeColor: null,
              ),
            ],
          ),
          (
            'MODELS',
            [
              (
                key: const Key('settings-nav-hf-models'),
                icon: Icons.downloading_outlined,
                label: 'Hugging Face',
                keywords:
                    'hugging face hf gguf local models download ollama llama shared',
                section: _SettingsSection.hfModels,
                badgeColor: null,
              ),
            ],
          ),
          (
            'SYSTEM',
            [
              (
                key: const Key('settings-nav-access'),
                icon: Icons.shield_outlined,
                label: 'Access & Remote',
                keywords: 'remote network cloudflare token bind origins cors security',
                section: _SettingsSection.access,
                badgeColor: null,
              ),
              (
                key: const Key('settings-nav-plugins'),
                icon: Icons.extension_outlined,
                label: 'Plugins',
                keywords: 'plugins cloudflared tunnel extensions',
                section: _SettingsSection.plugins,
                badgeColor: hasPluginError ? colors.destructive : null,
              ),
              (
                key: const Key('settings-nav-logs'),
                icon: Icons.article_outlined,
                label: 'Status & Logs',
                keywords: 'status logs daemon server health diagnostics',
                section: _SettingsSection.logs,
                badgeColor: hasAttention
                    ? (controller.status == DaemonStatus.error
                          ? colors.destructive
                          : colors.warning)
                    : null,
              ),
            ],
          ),
        ];

    final filteredGroups = [
      for (final group in navGroups)
        (
          label: group.$1,
          items: [
            for (final item in group.$2)
              if (query.isEmpty ||
                  item.label.toLowerCase().contains(query) ||
                  item.keywords.contains(query))
                item,
          ],
        ),
    ].where((g) => g.items.isNotEmpty).toList(growable: false);

    final (
      Color daemonDotColor,
      String daemonLabel,
    ) = switch (controller.status) {
      DaemonStatus.running || DaemonStatus.runningNeedsAttention => (
        colors.success,
        controller.remoteServerUrl != null &&
                controller.remoteServerUrl!.isNotEmpty
            ? 'Remote'
            : 'Local :${controller.activePort}',
      ),
      DaemonStatus.starting => (colors.mutedForeground, 'Not connected'),
      DaemonStatus.error => (colors.destructive, 'Error'),
      DaemonStatus.stopped => (colors.mutedForeground, 'Stopped'),
    };
    final versionLabel = controller.statusInfo?.version;

    return PopScope(
      canPop: !_hasUnsavedChanges,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) {
          unawaited(_requestClose());
        }
      },
      child: SplitModalShell(
        sidebarTitle: 'Settings',
        sidebarWidth: 236,
        maxWidth: 1120,
        maxHeight: 760,
        closeButtonKey: const Key('close-settings-button'),
        onClose: () => unawaited(_requestClose()),
        sidebarHeader: SearchField(
          fieldKey: const Key('settings-search-input'),
          controller: _searchCtrl,
          compact: true,
          pill: true,
          hintText: 'Search settings',
          onChanged: (_) => setState(() {}),
        ),
        sidebar: filteredGroups.isEmpty
            ? Padding(
                padding: const EdgeInsets.all(10),
                child: Text(
                  'No matching settings.',
                  style: AppTypography.controlLabel(
                    colors.mutedForeground,
                    fontWeight: FontWeight.w400,
                  ),
                ),
              )
            : ListView(
                children: [
                  for (var g = 0; g < filteredGroups.length; g++) ...[
                    ModalNavGroupLabel(
                      label: filteredGroups[g].label,
                      first: g == 0,
                    ),
                    for (final item in filteredGroups[g].items)
                      ModalNavItem(
                        itemKey: item.key,
                        icon: item.icon,
                        label: item.label,
                        selected: _section == item.section,
                        badgeColor: item.badgeColor,
                        onTap: () => setState(() => _section = item.section),
                      ),
                  ],
                ],
              ),
        sidebarFooter: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
          child: Row(
            children: [
              PulsingDot(color: daemonDotColor, size: 6, pulse: false),
              const SizedBox(width: 8),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      'Meerai Daemon',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w500,
                        color: colors.foreground,
                      ),
                    ),
                    Text(
                      daemonLabel,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.monoStyle(
                        11.5,
                        color: colors.mutedForeground,
                        height: 1.2,
                      ),
                    ),
                  ],
                ),
              ),
              if (versionLabel != null && versionLabel.isNotEmpty)
                Text(
                  versionLabel,
                  style: AppTypography.monoStyle(
                    11,
                    color: colors.mutedForeground,
                    height: 1.2,
                  ),
                ),
            ],
          ),
        ),
        footer: showSaveFooter
            ? SizedBox(
                height: 36,
                child: Row(
                  children: [
                    Expanded(
                      child: _statusMessage != null
                          ? Text(
                              _statusMessage!,
                              style: TextStyle(
                                fontSize: 13,
                                fontWeight: FontWeight.w500,
                                color: _statusIsError
                                    ? colors.destructive
                                    : colors.success,
                              ),
                              overflow: TextOverflow.ellipsis,
                            )
                          : Text(
                              _hasUnsavedChanges
                                  ? 'Unsaved changes'
                                  : 'All changes saved',
                              style: TextStyle(
                                fontSize: 13,
                                color: colors.mutedForeground,
                              ),
                              overflow: TextOverflow.ellipsis,
                            ),
                    ),
                    const SizedBox(width: AppSpacing.md),
                    if (_hasUnsavedChanges) ...[
                      TextButton(
                        onPressed: _saving
                            ? null
                            : () {
                                FocusScope.of(context).unfocus();
                                setState(() {
                                  _draft = controller.config;
                                  _remoteUrlDraft =
                                      controller.remoteServerUrl ?? '';
                                  _remoteUrlError = null;
                                  _dirty = false;
                                  _statusMessage = null;
                                });
                              },
                        child: const Text('Revert'),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                    ],
                    OutlinedButton(
                      onPressed: _saving ? null : () => _save(restart: false),
                      child: const Text('Save'),
                    ),
                    const SizedBox(width: AppSpacing.sm),
                    FilledButton(
                      onPressed: (_saving || !controller.isRunning)
                          ? null
                          : () => _save(restart: true),
                      child: const Text('Save & Restart'),
                    ),
                  ],
                ),
              )
            : null,
        body: switch (_section) {
          _SettingsSection.general => GeneralTab(
            config: _draft,
            onChanged: _updateDraft,
            pickDirectory: pickDir,
            themeMode: _themeMode,
            onThemeModeChanged: _handleThemeModeChanged,
          ),
          _SettingsSection.shortcuts => const _ShortcutsSettingsSection(),
          _SettingsSection.access => AccessSecurityTab(
            config: _draft,
            controller: controller,
            onChanged: _updateDraft,
            remoteServerUrl: controller.remoteServerUrl,
            remoteUrlDraft: _remoteUrlDraft,
            remoteUrlError: _remoteUrlError,
            onRemoteUrlDraftChanged: _updateRemoteUrlDraft,
            onRemoteServerUrlChanged: (url) {
              setState(() {
                _remoteUrlDraft = url ?? '';
                _remoteUrlError = null;
              });
              widget.onRemoteServerUrlChanged?.call(url);
            },
          ),
          _SettingsSection.plugins => PluginsTab(
            controller: controller,
            pluginManager: widget.pluginManager,
            onNavigateTab: _navigateServerTab,
            pickFile: widget.pickFile,
          ),
          _SettingsSection.logs => StatusLogsTab(
            controller: controller,
            pluginManager: widget.pluginManager,
          ),
          _SettingsSection.agentPreferences => AgentSettingsPanel(
            client: _agentClient,
            hostInfo: widget.hostInfo,
            themeMode: _themeMode,
            onThemeModeChanged: _handleThemeModeChanged,
            daemonRunning: controller.isRunning,
            onSettingsSaved: widget.onAgentSettingsSaved,
          ),
          _SettingsSection.agentProviders => ProviderVaultPanel(
            key: const ValueKey('agent-providers-view'),
            adapter: ProviderVaultAdapter.agent(_agentClient),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
            onOpenHfModels: () => showDialog<void>(
              context: context,
              builder: (_) => HfModelsDialog(
                adapter: HfModelsAdapter.shared(_agentClient, hub: _hubClient),
                daemonRunning: controller.isRunning,
                pickDirectory: pickDir,
              ),
            ),
          ),
          _SettingsSection.hubProviders => ProviderVaultPanel(
            key: const ValueKey('hub-providers-view'),
            adapter: ProviderVaultAdapter.hub(_hubClient),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
            onOpenHfModels: () => showDialog<void>(
              context: context,
              builder: (_) => HfModelsDialog(
                adapter: HfModelsAdapter.shared(_agentClient, hub: _hubClient),
                daemonRunning: controller.isRunning,
                pickDirectory: pickDir,
              ),
            ),
          ),
          _SettingsSection.hfModels => HfModelsPanel(
            key: const ValueKey('shared-hf-models-view'),
            adapter: HfModelsAdapter.shared(_agentClient, hub: _hubClient),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
          ),
          _SettingsSection.hubVault => _HubEnvVaultView(
            client: _hubClient,
            daemonRunning: controller.isRunning,
          ),
          _SettingsSection.studioProviders => ProviderVaultPanel(
            key: const ValueKey('studio-providers-view'),
            adapter: ProviderVaultAdapter.studio(_studioClient),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
          ),
          _SettingsSection.studioMcpVault => StudioMcpVaultPanel(
            key: const ValueKey('studio-mcp-vault-view'),
            client: _studioClient,
            daemonRunning: controller.isRunning,
          ),
        },
      ),
    );
  }
}

class _WindowDragArea extends StatelessWidget {
  const _WindowDragArea({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (Platform.environment.containsKey('FLUTTER_TEST')) {
      return child;
    }
    return DragToMoveArea(child: child);
  }
}

class _HoverPillSurface extends StatefulWidget {
  const _HoverPillSurface({
    this.surfaceKey,
    required this.onTap,
    required this.color,
    required this.hoverColor,
    required this.padding,
    required this.child,
  });

  final Key? surfaceKey;
  final VoidCallback onTap;
  final Color color;
  final Color hoverColor;
  final EdgeInsetsGeometry padding;
  final Widget child;

  @override
  State<_HoverPillSurface> createState() => _HoverPillSurfaceState();
}

class _HoverPillSurfaceState extends State<_HoverPillSurface> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        key: widget.surfaceKey,
        behavior: HitTestBehavior.opaque,
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          curve: Curves.easeOut,
          padding: widget.padding,
          decoration: BoxDecoration(
            color: _hovered ? widget.hoverColor : widget.color,
            borderRadius: AppRadii.radiusFull,
          ),
          child: widget.child,
        ),
      ),
    );
  }
}

class _NavArrowButton extends StatelessWidget {
  const _NavArrowButton({
    required this.buttonKey,
    required this.direction,
    required this.tooltip,
    required this.onPressed,
  });

  final Key buttonKey;
  final ChevronDirection direction;
  final String tooltip;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final enabled = onPressed != null;
    return IconButton(
      key: buttonKey,
      tooltip: tooltip,
      onPressed: onPressed,
      icon: ChevronIcon(
        direction: direction,
        size: 16,
        opticalOffsetY: 0,
        color: enabled
            ? colors.foreground
            : colors.mutedForeground.withValues(alpha: 0.30),
      ),
      constraints: const BoxConstraints.tightFor(width: 26, height: 26),
      padding: EdgeInsets.zero,
    );
  }
}

enum _OverviewMenuChoice {
  files,
  review,
  artifacts,
  terminal,
  context,
  memory,
  mcp,
  runs,
  hubNeedsReview,
  hubTeam,
  hubAutomations,
  hubVault,
}

class _OverviewMenuButton extends StatefulWidget {
  const _OverviewMenuButton({
    required this.mode,
    required this.chrome,
    required this.pendingCount,
    required this.enabled,
    required this.onAttentionTap,
  });

  final DesktopAppMode mode;
  final ShellChromeState chrome;
  final int pendingCount;
  final bool enabled;
  final VoidCallback onAttentionTap;

  @override
  State<_OverviewMenuButton> createState() => _OverviewMenuButtonState();
}

class _OverviewMenuButtonState extends State<_OverviewMenuButton> {
  bool _open = false;
  bool _hovered = false;

  void _handleSelected(_OverviewMenuChoice choice) {
    if (mounted) setState(() => _open = false);
    final chrome = widget.chrome;
    switch (choice) {
      case _OverviewMenuChoice.files:
        chrome.onAgentOpenFiles?.call();
      case _OverviewMenuChoice.review:
        (chrome.onAgentOpenReview ?? chrome.onAgentOpenDiff)?.call();
      case _OverviewMenuChoice.artifacts:
        chrome.onAgentOpenArtifacts?.call();
      case _OverviewMenuChoice.terminal:
        chrome.onAgentOpenTerminal?.call();
      case _OverviewMenuChoice.context:
        chrome.onAgentOpenContext?.call();
      case _OverviewMenuChoice.memory:
        chrome.onAgentOpenMemory?.call();
      case _OverviewMenuChoice.mcp:
        chrome.onAgentOpenMcp?.call();
      case _OverviewMenuChoice.runs:
        chrome.onAgentOpenRuns?.call();
      case _OverviewMenuChoice.hubNeedsReview:
        widget.onAttentionTap();
      case _OverviewMenuChoice.hubTeam:
        chrome.onHubOpenWorkspaceSettingsSection?.call(1);
      case _OverviewMenuChoice.hubAutomations:
        chrome.onHubOpenWorkspaceSettingsSection?.call(3);
      case _OverviewMenuChoice.hubVault:
        chrome.onHubOpenVault?.call();
    }
  }

  Widget _countPill(AppColors colors, int count) {
    return Container(
      constraints: const BoxConstraints(minWidth: 20, minHeight: 18),
      padding: const EdgeInsets.symmetric(horizontal: 6),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: colors.secondary,
        borderRadius: AppRadii.radiusFull,
      ),
      child: Text(
        '$count',
        style: TextStyle(
          fontSize: 11.0,
          fontWeight: FontWeight.w500,
          color: colors.mutedForeground,
          fontFeatures: AppTypography.tabularFeatures,
        ),
      ),
    );
  }

  Widget _menuItem(
    BuildContext menuContext, {
    Key? key,
    required _OverviewMenuChoice value,
    required IconData icon,
    required String label,
    Widget? trailing,
  }) {
    final colors = AppColors.of(menuContext);
    return Material(
      color: Colors.transparent,
      child: InkWell(
        key: key,
        hoverColor: colors.hoverSurface,
        onTap: () => Navigator.of(
          menuContext,
        ).pop(MenuResult<_OverviewMenuChoice>(value)),
        child: Container(
          height: 34,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          alignment: Alignment.centerLeft,
          child: Row(
            children: [
              Icon(icon, size: 15, color: colors.mutedForeground),
              const SizedBox(width: 9),
              Flexible(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 13.0,
                    fontWeight: FontWeight.w400,
                    color: colors.foreground,
                  ),
                ),
              ),
              if (trailing != null) ...[
                const SizedBox(width: 8),
                trailing,
              ] else
                const Spacer(),
            ],
          ),
        ),
      ),
    );
  }

  List<Widget> _buildItems(BuildContext menuContext, AppColors colors) {
    final header = Container(
      height: 30,
      padding: const EdgeInsets.symmetric(horizontal: 12),
      alignment: Alignment.centerLeft,
      child: Text(
        'Overview',
        style: TextStyle(
          fontSize: 12.0,
          fontWeight: FontWeight.w500,
          color: colors.mutedForeground,
        ),
      ),
    );

    if (widget.mode == DesktopAppMode.agent) {
      final chrome = widget.chrome;
      final Widget? reviewTrailing = chrome.agentHasDiffTotals
          ? Expanded(
              child: Row(
                children: [
                  Text(
                    '+${chrome.agentDiffAdditions}',
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.successText,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  const SizedBox(width: 6),
                  Text(
                    '-${chrome.agentDiffDeletions}',
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.destructiveText,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                ],
              ),
            )
          : (chrome.agentChangedFilesCount > 0
                ? Expanded(
                    child: Align(
                      alignment: Alignment.centerRight,
                      child: _countPill(colors, chrome.agentChangedFilesCount),
                    ),
                  )
                : null);

      return <Widget>[
        header,
        _menuItem(
          menuContext,
          key: const Key('overview-menu-files'),
          value: _OverviewMenuChoice.files,
          icon: Icons.folder_outlined,
          label: 'Files',
        ),
        _menuItem(
          menuContext,
          key: const Key('overview-menu-review'),
          value: _OverviewMenuChoice.review,
          icon: Icons.difference_outlined,
          label: 'Review',
          trailing: reviewTrailing,
        ),
        _menuItem(
          menuContext,
          key: const Key('overview-menu-artifacts'),
          value: _OverviewMenuChoice.artifacts,
          icon: Icons.article_outlined,
          label: 'Artifacts',
        ),
        _menuItem(
          menuContext,
          key: const Key('overview-menu-terminal'),
          value: _OverviewMenuChoice.terminal,
          icon: Icons.terminal,
          label: 'Terminal',
        ),
        _menuItem(
          menuContext,
          key: const Key('overview-menu-context'),
          value: _OverviewMenuChoice.context,
          icon: Icons.donut_large_outlined,
          label: 'Context',
        ),
        _menuItem(
          menuContext,
          key: const Key('overview-menu-memory'),
          value: _OverviewMenuChoice.memory,
          icon: Icons.psychology_outlined,
          label: 'Memory',
        ),
        _menuItem(
          menuContext,
          key: const Key('overview-menu-mcp'),
          value: _OverviewMenuChoice.mcp,
          icon: Icons.extension_outlined,
          label: 'MCP Servers',
          trailing: Expanded(
            child: Align(
              alignment: Alignment.centerRight,
              child: ChevronIcon(
                direction: ChevronDirection.right,
                size: 15,
                color: colors.mutedForeground,
              ),
            ),
          ),
        ),
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Divider(height: 1, thickness: 1, color: colors.hairline),
        ),
        Material(
          color: Colors.transparent,
          child: InkWell(
            key: const Key('overview-menu-runs'),
            hoverColor: colors.hoverSurface,
            onTap: () => Navigator.of(
              menuContext,
            ).pop(const MenuResult<_OverviewMenuChoice>(
              _OverviewMenuChoice.runs,
            )),
            child: Container(
              height: 36,
              padding: const EdgeInsets.symmetric(horizontal: 12),
              alignment: Alignment.centerLeft,
              child: Row(
                children: [
                  Flexible(
                    child: Text(
                      'Background Tasks',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.0,
                        fontWeight: FontWeight.w400,
                        color: colors.foreground,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  _countPill(colors, chrome.agentActiveTasksCount),
                ],
              ),
            ),
          ),
        ),
      ];
    }

    return <Widget>[
      header,
      _menuItem(
        menuContext,
        key: const Key('overview-menu-hub-review'),
        value: _OverviewMenuChoice.hubNeedsReview,
        icon: Icons.notifications_active_outlined,
        label: 'Needs Review',
        trailing: widget.pendingCount > 0
            ? Expanded(
                child: Align(
                  alignment: Alignment.centerRight,
                  child: _countPill(colors, widget.pendingCount),
                ),
              )
            : null,
      ),
      _menuItem(
        menuContext,
        key: const Key('overview-menu-hub-team'),
        value: _OverviewMenuChoice.hubTeam,
        icon: Icons.group_outlined,
        label: 'Workspace & Team',
      ),
      _menuItem(
        menuContext,
        key: const Key('overview-menu-hub-automations'),
        value: _OverviewMenuChoice.hubAutomations,
        icon: Icons.schedule_outlined,
        label: 'Automations',
      ),
      _menuItem(
        menuContext,
        key: const Key('overview-menu-hub-vault'),
        value: _OverviewMenuChoice.hubVault,
        icon: Icons.key_outlined,
        label: 'Secrets Vault',
      ),
    ];
  }

  Future<void> _openMenu(BuildContext btnContext) async {
    if (!widget.enabled) return;
    final anchorRect = anchorRectForContext(btnContext);
    if (anchorRect == null) return;
    setState(() => _open = true);
    final result = await showFadeMenu<_OverviewMenuChoice>(
      context: btnContext,
      anchorRect: anchorRect,
      fixedWidth: 264,
      offset: const Offset(0, 6),
      builder: (menuContext) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: _buildItems(menuContext, AppColors.of(menuContext)),
      ),
    );
    if (result != null) {
      _handleSelected(result.value);
    } else if (mounted) {
      setState(() => _open = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final activeHover = _hovered && widget.enabled;
    return Tooltip(
      message: 'Overview',
      waitDuration: const Duration(milliseconds: 400),
      child: Builder(
        builder: (btnContext) => MouseRegion(
          cursor: widget.enabled
              ? SystemMouseCursors.click
              : SystemMouseCursors.basic,
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: GestureDetector(
            key: const Key('shell-overview-menu-button'),
            behavior: HitTestBehavior.opaque,
            onTap: widget.enabled ? () => unawaited(_openMenu(btnContext)) : null,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              width: 28,
              height: 28,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: _open
                    ? colors.secondary
                    : (activeHover ? colors.hoverSurface : Colors.transparent),
                shape: BoxShape.circle,
              ),
              child: Icon(
                Icons.article_outlined,
                size: 15.5,
                color: widget.enabled
                    ? ((_open || activeHover)
                          ? colors.foreground
                          : colors.mutedForeground)
                    : colors.mutedForeground.withValues(alpha: 0.4),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _SidebarModeHeader extends StatelessWidget {
  const _SidebarModeHeader({
    required this.mode,
    required this.notificationCount,
    required this.onModeChanged,
    required this.onNotificationsTap,
    required this.onSearchTap,
  });

  final DesktopAppMode mode;
  final int notificationCount;
  final ValueChanged<DesktopAppMode> onModeChanged;
  final VoidCallback? onNotificationsTap;
  final VoidCallback? onSearchTap;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 42,
      child: Row(
        children: [
          Expanded(
            child: Align(
              alignment: Alignment.centerLeft,
              child: _ModeDropdownButton(
                buttonKey: const Key('mode-switcher'),
                mode: mode,
                compact: false,
                onChanged: onModeChanged,
              ),
            ),
          ),
          const SizedBox(width: 4),
          _NotificationBellButton(
            count: notificationCount,
            onTap: onNotificationsTap,
          ),
          const SizedBox(width: 2),
          _SearchIconButton(onTap: onSearchTap),
        ],
      ),
    );
  }
}

class _ModeDropdownButton extends StatelessWidget {
  const _ModeDropdownButton({
    required this.buttonKey,
    required this.mode,
    required this.compact,
    required this.onChanged,
  });

  final Key buttonKey;
  final DesktopAppMode mode;
  final bool compact;
  final ValueChanged<DesktopAppMode> onChanged;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return PopupMenu<DesktopAppMode>(
      key: buttonKey,
      tooltip: Platform.isMacOS
          ? 'Switch mode (⌘1 / ⌘2 / ⌘3)'
          : 'Switch mode (Alt+1 / Alt+2 / Alt+3)',
      offset: Offset(0, compact ? 4 : 6),
      menuWidth: 250,
      onSelected: onChanged,
      items: [
        MenuItem<DesktopAppMode>(
          itemKey: const Key('mode-switcher-agent'),
          value: DesktopAppMode.agent,
          label: 'Agent',
          subtitle: 'Code & chat in one workspace',
          selected: mode == DesktopAppMode.agent,
        ),
        MenuItem<DesktopAppMode>(
          itemKey: const Key('mode-switcher-hub'),
          value: DesktopAppMode.hub,
          label: 'Hub',
          subtitle: 'Automate teams, schedules & channels',
          selected: mode == DesktopAppMode.hub,
        ),
        MenuItem<DesktopAppMode>(
          itemKey: const Key('mode-switcher-studio'),
          value: DesktopAppMode.studio,
          label: 'Studio',
          subtitle: 'Create games, video, audio, design & AI',
          selected: mode == DesktopAppMode.studio,
        ),
      ],
      child: Container(
        height: compact ? 28 : 34,
        padding: EdgeInsets.symmetric(horizontal: compact ? 4 : 6),
        decoration: const BoxDecoration(
          color: Colors.transparent,
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Flexible(
              child: Text(
                mode.label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: compact ? 14.5 : 18.0,
                  fontWeight: FontWeight.w700,
                  letterSpacing: compact ? -0.25 : -0.45,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            const SizedBox(width: 2),
            ChevronIcon(
              direction: ChevronDirection.down,
              size: compact ? 15 : 18,
              color: colors.mutedForeground,
            ),
          ],
        ),
      ),
    );
  }
}

class _NotificationBellButton extends StatelessWidget {
  const _NotificationBellButton({required this.count, required this.onTap});

  final int count;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return IconButton(
      key: const Key('shell-notifications-button'),
      tooltip: count > 0 ? 'Notifications ($count)' : 'Notifications',
      onPressed: onTap,
      style: IconButton.styleFrom(
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      constraints: const BoxConstraints.tightFor(width: 28, height: 28),
      padding: EdgeInsets.zero,
      icon: Stack(
        clipBehavior: Clip.none,
        children: [
          Icon(
            Icons.notifications_outlined,
            size: 16.5,
            color: count > 0 ? colors.foreground : colors.mutedForeground,
          ),
          if (count > 0)
            Positioned(
              right: -2,
              top: -2,
              child: Container(
                width: 7,
                height: 7,
                decoration: BoxDecoration(
                  color: colors.warning,
                  shape: BoxShape.circle,
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class _SearchIconButton extends StatelessWidget {
  const _SearchIconButton({required this.onTap});

  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return IconButton(
      key: const Key('shell-search-button'),
      tooltip: Platform.isMacOS ? 'Search (⌘K)' : 'Search (Ctrl+K)',
      onPressed: onTap,
      style: IconButton.styleFrom(
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      constraints: const BoxConstraints.tightFor(width: 28, height: 28),
      padding: EdgeInsets.zero,
      icon: Icon(Icons.search, size: 16.5, color: colors.mutedForeground),
    );
  }
}

class _NotificationsCenterDialog extends StatelessWidget {
  const _NotificationsCenterDialog({
    required this.chrome,
    required this.daemonController,
    required this.onOpenAgent,
    required this.onOpenHubAttention,
    required this.onOpenHubNotification,
  });

  final ShellChromeState chrome;
  final DaemonController daemonController;
  final VoidCallback onOpenAgent;
  final VoidCallback onOpenHubAttention;
  final ValueChanged<HubNotification> onOpenHubNotification;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final agentCount =
        chrome.agentPendingApprovals.length +
        chrome.agentPendingQuestions.length;
    final hubPending = daemonController.pendingHubCount > 0
        ? daemonController.pendingHubCount
        : chrome.hubAttentionCount;
    final notifications = chrome.hubNotifications;
    final hasUnread = notifications.any((n) => !n.acknowledged);
    final hasAny = agentCount > 0 || hubPending > 0 || notifications.isNotEmpty;

    return DialogShell(
      key: const Key('shell-notifications-dialog'),
      title: 'Notifications',
      icon: Icons.notifications_outlined,
      maxWidth: 460,
      maxHeight: 520,
      footer: notifications.isEmpty
          ? null
          : Row(
              children: [
                TextButton(
                  key: const Key('notifications-ack-all'),
                  onPressed: hasUnread
                      ? () {
                          chrome.onHubAckAllNotifications?.call();
                          Navigator.of(context).pop();
                        }
                      : null,
                  child: const Text('Mark all read'),
                ),
                const Spacer(),
                TextButton(
                  key: const Key('notifications-clear'),
                  onPressed: () async {
                    final confirmed = await showConfirmDialog(
                      context,
                      title: 'Clear notifications?',
                      message:
                          'Remove all notifications for this workspace?',
                      confirmLabel: 'Clear',
                    );
                    if (!confirmed || !context.mounted) return;
                    chrome.onHubClearNotifications?.call();
                    Navigator.of(context).pop();
                  },
                  child: const Text('Clear'),
                ),
              ],
            ),
      child: !hasAny
          ? Center(
              child: Padding(
                padding: const EdgeInsets.all(AppSpacing.xl),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      Icons.notifications_none_outlined,
                      size: 28,
                      color: colors.mutedForeground.withValues(alpha: 0.6),
                    ),
                    const SizedBox(height: 8),
                    Text(
                      'All caught up',
                      style: TextStyle(
                        fontSize: 14,
                        fontWeight: FontWeight.w500,
                        color: colors.foreground,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      'No pending approvals or recent updates.',
                      style: TextStyle(
                        fontSize: 12.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
            )
          : ListView(
              padding: const EdgeInsets.all(AppSpacing.md),
              children: [
                if (agentCount > 0 || hubPending > 0) ...[
                  Padding(
                    padding: const EdgeInsets.fromLTRB(6, 2, 6, 6),
                    child: Text(
                      'NEEDS ACTION',
                      style: TextStyle(
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                        letterSpacing: 0.6,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ),
                  if (agentCount > 0)
                    _NotificationRow(
                      icon: Icons.code,
                      accentColor: colors.warning,
                      title: agentCount == 1
                          ? '1 Agent request waiting'
                          : '$agentCount Agent requests waiting',
                      subtitle: 'Review pending approval or question in Agent.',
                      unread: true,
                      onTap: () {
                        Navigator.of(context).pop();
                        onOpenAgent();
                      },
                    ),
                  if (hubPending > 0)
                    _NotificationRow(
                      icon: Icons.inbox_outlined,
                      accentColor: colors.warning,
                      title: hubPending == 1
                          ? '1 Hub item needs review'
                          : '$hubPending Hub items need review',
                      subtitle: 'Open Needs Review in Hub.',
                      unread: true,
                      onTap: () {
                        Navigator.of(context).pop();
                        onOpenHubAttention();
                      },
                    ),
                  if (notifications.isNotEmpty) const SizedBox(height: 12),
                ],
                if (notifications.isNotEmpty) ...[
                  Padding(
                    padding: const EdgeInsets.fromLTRB(6, 2, 6, 6),
                    child: Text(
                      'RECENT UPDATES',
                      style: TextStyle(
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                        letterSpacing: 0.6,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ),
                  for (final notif in notifications)
                    _NotificationRow(
                      icon: notif.state == 'failed'
                          ? Icons.error_outline
                          : Icons.check_circle_outline,
                      accentColor: notif.state == 'failed'
                          ? colors.destructive
                          : colors.success,
                      title: notif.agentName,
                      subtitle: notif.summary,
                      unread: !notif.acknowledged,
                      onTap: () {
                        Navigator.of(context).pop();
                        onOpenHubNotification(notif);
                      },
                    ),
                ],
              ],
            ),
    );
  }
}

class _NotificationRow extends StatelessWidget {
  const _NotificationRow({
    required this.icon,
    required this.accentColor,
    required this.title,
    required this.subtitle,
    required this.unread,
    required this.onTap,
  });

  final IconData icon;
  final Color accentColor;
  final String title;
  final String subtitle;
  final bool unread;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: TapSurface(
        semanticLabel: title,
        semanticHint: subtitle,
        onTap: onTap,
        color: unread ? colors.surfaceElevated : null,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Icon(icon, size: 16, color: accentColor),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: unread ? FontWeight.w600 : FontWeight.w400,
                        color: colors.foreground,
                      ),
                    ),
                    const SizedBox(height: 1),
                    Text(
                      subtitle,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
              if (unread) ...[
                const SizedBox(width: 8),
                Padding(
                  padding: const EdgeInsets.only(top: 5),
                  child: Container(
                    width: 6,
                    height: 6,
                    decoration: BoxDecoration(
                      color: colors.warning,
                      shape: BoxShape.circle,
                    ),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _ShortcutsSettingsSection extends StatefulWidget {
  const _ShortcutsSettingsSection();

  @override
  State<_ShortcutsSettingsSection> createState() =>
      _ShortcutsSettingsSectionState();
}

class _ShortcutsSettingsSectionState extends State<_ShortcutsSettingsSection> {
  final TextEditingController _searchCtrl = TextEditingController();

  static List<(String group, List<(String action, String keys)>)> _groups() {
    final isMac = Platform.isMacOS;
    return [
      (
        'Navigation',
        [
          ('Switch to Agent mode', isMac ? 'Cmd+1' : 'Alt+1'),
          ('Switch to Hub mode', isMac ? 'Cmd+2' : 'Alt+2'),
          ('Go Back', isMac ? 'Cmd+[' : 'Alt+←'),
          ('Go Forward', isMac ? 'Cmd+]' : 'Alt+→'),
          ('Toggle left sidebar', isMac ? 'Cmd+B' : 'Ctrl+B'),
          (
            'Toggle right inspector / Needs Review',
            isMac ? 'Cmd+Option+G' : 'Alt+G',
          ),
          ('Open Settings', isMac ? 'Cmd+,' : 'Ctrl+, / Alt+X'),
        ],
      ),
      (
        'Agent & Hub',
        [
          ('Switch task / Command Palette / Search', isMac ? 'Cmd+K' : 'Ctrl+K'),
          ('Open Model & Sampling picker', isMac ? 'Cmd+Option+M' : 'Alt+M'),
          ('Cycle approval mode', isMac ? 'Cmd+Option+S' : 'Alt+S'),
          ('Open Diff & Terminal pane (Agent)', isMac ? 'Cmd+Option+D' : 'Alt+D'),
          ('Search workspace (Agent)', isMac ? 'Cmd+Option+F' : 'Alt+F'),
        ],
      ),
      (
        'Composer',
        [
          ('Send message', isMac ? 'Enter / Cmd+Enter' : 'Enter / Ctrl+Enter'),
          ('Insert new line', 'Shift+Enter'),
          ('Navigate & accept autocomplete', '↑ / ↓ / Tab'),
          ('Close popup or stop active run', 'Esc'),
        ],
      ),
    ];
  }

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final query = _searchCtrl.text.trim().toLowerCase();
    final filtered = [
      for (final group in _groups())
        (
          title: group.$1,
          rows: [
            for (final item in group.$2)
              if (query.isEmpty ||
                  item.$1.toLowerCase().contains(query) ||
                  item.$2.toLowerCase().contains(query) ||
                  group.$1.toLowerCase().contains(query))
                item,
          ],
        ),
    ].where((g) => g.rows.isNotEmpty).toList(growable: false);

    return PageBody(
      maxWidth: 880,
      children: [
        const SettingsPageHeader(
          title: 'Shortcuts',
          subtitle: 'Keyboard shortcuts for quick navigation and control.',
        ),
        const SizedBox(height: 18),
        SearchField(
          fieldKey: const Key('shortcuts-search-input'),
          controller: _searchCtrl,
          hintText: 'Filter shortcuts…',
          onChanged: (_) => setState(() {}),
        ),
        const SizedBox(height: 20),
        if (filtered.isEmpty)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 16),
            child: Text(
              'No shortcuts match "$query".',
              style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
            ),
          )
        else
          for (var i = 0; i < filtered.length; i++) ...[
            if (i > 0) const SizedBox(height: 20),
            SettingsGroup(
              title: filtered[i].title,
              children: [
                for (final row in filtered[i].rows)
                  SettingsRow(
                    title: row.$1,
                    trailing: KeycapBadge(keys: row.$2),
                  ),
              ],
            ),
          ],
      ],
    );
  }
}

class _HubEnvVaultView extends StatefulWidget {
  const _HubEnvVaultView({required this.client, required this.daemonRunning});

  final HubApiClient client;
  final bool daemonRunning;

  @override
  State<_HubEnvVaultView> createState() => _HubEnvVaultViewState();
}

class _HubEnvVaultViewState extends State<_HubEnvVaultView> {
  List<HubWorkspace> _workspaces = const [];
  String? _workspace;
  int _workspaceEpoch = 0;
  List<WorkspaceEnvEntry> _entries = const [];
  bool _loading = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    if (widget.daemonRunning) {
      unawaited(_loadWorkspaces());
    }
  }

  @override
  void didUpdateWidget(covariant _HubEnvVaultView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!oldWidget.daemonRunning && widget.daemonRunning) {
      unawaited(_loadWorkspaces());
    }
  }

  Future<void> _loadWorkspaces() async {
    final epoch = ++_workspaceEpoch;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final list = await widget.client.listWorkspaces();
      if (!mounted || epoch != _workspaceEpoch) return;
      setState(() {
        _workspaces = list;
        _workspace = list.isNotEmpty ? list.first.workspace : null;
      });
      await _loadEntries();
    } catch (err) {
      if (mounted && epoch == _workspaceEpoch) {
        setState(() {
          _loading = false;
          _error = 'Failed to load Hub workspaces: $err';
        });
      }
    }
  }

  Future<void> _loadEntries() async {
    final ws = _workspace;
    final epoch = _workspaceEpoch;
    if (ws == null) {
      if (mounted) setState(() => _loading = false);
      return;
    }
    try {
      final entries = await widget.client.listWorkspaceEnv(ws);
      if (mounted && epoch == _workspaceEpoch && ws == _workspace) {
        setState(() {
          _entries = entries;
          _loading = false;
          _error = null;
        });
      }
    } catch (err) {
      if (mounted && epoch == _workspaceEpoch && ws == _workspace) {
        setState(() {
          _loading = false;
          _error = 'Failed to load workspace secrets: $err';
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (!widget.daemonRunning) {
      return const Center(child: Text('Service is not running.'));
    }
    final activeWorkspace = _workspaces
        .where((w) => w.workspace == _workspace)
        .firstOrNull;
    return PageBody(
      maxWidth: 880,
      children: [
        const SettingsPageHeader(
          title: 'Secrets Vault',
          subtitle:
              'Encrypted secrets and plain environment variables injected into Hub worker runs.',
        ),
        const SizedBox(height: 18),
        if (_workspaces.isNotEmpty) ...[
          SettingsGroup(
            title: 'Workspace',
            children: [
              SettingsRow(
                title: _workspaces.length > 1
                    ? 'Active workspace'
                    : (activeWorkspace?.name ?? _workspace ?? 'Workspace'),
                subtitle: _workspaces.length > 1
                    ? 'Choose which workspace vault to view and edit.'
                    : activeWorkspace?.workspace,
                trailing: _workspaces.length > 1
                    ? SizedBox(
                        width: 240,
                        child: Select<String>(
                          dropdownKey: const Key(
                            'hub-vault-workspace-dropdown',
                          ),
                          value: _workspace,
                          options: [
                            for (final w in _workspaces)
                              SelectOption(value: w.workspace, label: w.name),
                          ],
                          onChanged: (next) {
                            if (next == null) return;
                            setState(() {
                              _workspaceEpoch++;
                              _workspace = next;
                              _loading = true;
                            });
                            unawaited(_loadEntries());
                          },
                        ),
                      )
                    : const StatusBadge(
                        label: 'active',
                        tone: AppTone.success,
                      ),
              ),
            ],
          ),
          const SizedBox(height: 18),
        ],
        if (_loading)
          const Padding(
            padding: EdgeInsets.all(24),
            child: Center(child: CircularProgressIndicator()),
          )
        else if (_error != null)
          Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                _error!,
                style: TextStyle(color: colors.destructiveText),
              ),
              const SizedBox(height: AppSpacing.sm),
              OutlinedButton.icon(
                onPressed: _workspace == null ? _loadWorkspaces : _loadEntries,
                icon: const Icon(Icons.refresh, size: 15),
                label: const Text('Retry'),
              ),
            ],
          )
        else if (_workspace == null)
          Text(
            'No Hub workspace selected.',
            style: TextStyle(color: colors.mutedForeground),
          )
        else
          SettingsGroup(
            title: 'Variables & Secrets',
            children: [
              Padding(
                padding: const EdgeInsets.all(16),
                child: EnvVaultPanel(
                  showHeader: false,
                  entries: _entries,
                  onSet: ({
                    required key,
                    required value,
                    description,
                    required isSecret,
                  }) async {
                    final ws = _workspace;
                    if (ws == null) return;
                    await widget.client.setWorkspaceEnv(
                      workspace: ws,
                      key: key,
                      value: value,
                      description: description,
                      isSecret: isSecret,
                    );
                    await _loadEntries();
                  },
                  onDelete: (key) async {
                    await widget.client.deleteWorkspaceEnv(
                      workspace: _workspace!,
                      key: key,
                    );
                    await _loadEntries();
                  },
                ),
              ),
            ],
          ),
      ],
    );
  }
}

class _HubEnvVaultDialog extends StatelessWidget {
  const _HubEnvVaultDialog({required this.client, required this.daemonRunning});

  final HubApiClient client;
  final bool daemonRunning;

  @override
  Widget build(BuildContext context) {
    return DialogShell(
      title: 'Hub Secrets Vault',
      icon: Icons.vpn_key_outlined,
      maxWidth: 880,
      maxHeight: 640,
      child: _HubEnvVaultView(client: client, daemonRunning: daemonRunning),
    );
  }
}
