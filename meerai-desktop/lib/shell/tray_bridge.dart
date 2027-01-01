import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:tray_manager/tray_manager.dart';
import 'package:window_manager/window_manager.dart';

import '../config/desktop_config.dart';
import '../daemon/daemon_controller.dart';
import '../plugins/plugin_manager.dart';
import 'notification_service.dart';

class TrayBridge {
  TrayBridge({
    required this.controller,
    required this.requestedTabIndex,
    this.activeMode,
    this.openSettingsSignal,
    this.pluginManager,
    this.attentionNotifier,
    this.onBoundsChanged,
    this.onRequestOpenAgentAttention,
    this.onRequestOpenHubInbox,
    this.onRequestOpenStudioReview,
    this.onRequestStopServer,
    this.onRequestStopExternal,
    this.onRequestQuit,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final ValueNotifier<DesktopAppMode>? activeMode;
  final ValueNotifier<int>? openSettingsSignal;
  final DesktopPluginManager? pluginManager;
  final AttentionNotifier? attentionNotifier;
  final void Function(double width, double height, double x, double y)?
  onBoundsChanged;
  final bool Function()? onRequestOpenAgentAttention;
  final bool Function()? onRequestOpenHubInbox;
  final bool Function()? onRequestOpenStudioReview;
  final bool Function()? onRequestStopServer;
  final bool Function()? onRequestStopExternal;
  final bool Function(Future<void> Function() onConfirmed)? onRequestQuit;

  TrayIcon? _trayIcon;
  Window? _window;
  ListenerId? _trayListenerId;
  ListenerId? _windowListenerId;
  DaemonStatus? _lastIconStatus;
  String? _lastMenuSignature;
  bool _preventClose = true;
  bool _quitting = false;
  Timer? _boundsSaveTimer;
  double? _pendingWidth;
  double? _pendingHeight;
  double? _pendingX;
  double? _pendingY;

  Window? get window => _window ??= WindowManager.instance.getCurrent();

  Future<void> initialize() async {
    final win = window;
    if (win != null) {
      _windowListenerId = win.addListener(_onWindowEvent);
    }
    _trayIcon = TrayIcon.create();
    final tray = _trayIcon;
    if (tray != null) {
      tray.isIconTemplate = true;
      tray.setContextMenuTrigger(ContextMenuTrigger.rightClicked);
      _trayListenerId = tray.addListener(_onTrayEvent);
      tray.setVisible(true);
    }
    controller.addListener(_onControllerChanged);
    pluginManager?.addListener(_onControllerChanged);
    await _syncTray(force: true);
  }

  void _onTrayEvent(TrayIconEvent event) {
    switch (event) {
      case TrayIconClickedEvent():
        unawaited(showMainWindow());
      case TrayIconRightClickedEvent():
        _trayIcon?.openContextMenu();
      case TrayIconDoubleClickedEvent():
        unawaited(showMainWindow());
    }
  }

  void _onWindowEvent(WindowEvent event) {
    switch (event) {
      case WindowFocusedEvent():
        attentionNotifier?.setWindowFocused(true);
      case WindowBlurredEvent():
        attentionNotifier?.setWindowFocused(false);
      case WindowResizedEvent(:final newSize):
        final size = newSize.toSize();
        _reportBounds(size.width, size.height, null, null);
      case WindowMovedEvent(:final newPosition):
        final pos = newPosition.toOffset();
        _reportBounds(null, null, pos.dx, pos.dy);
      case WindowCloseRequestedEvent(:final request):
        attentionNotifier?.setWindowFocused(false);
        if (_preventClose) {
          request.cancel();
          window?.hide();
        }
      default:
        break;
    }
  }

  void _reportBounds(double? width, double? height, double? x, double? y) {
    if (onBoundsChanged == null) return;
    final win = window;
    if (win == null) return;
    final size = win.size.toSize();
    final pos = win.position.toOffset();
    _pendingWidth = width ?? _pendingWidth ?? size.width;
    _pendingHeight = height ?? _pendingHeight ?? size.height;
    _pendingX = x ?? _pendingX ?? pos.dx;
    _pendingY = y ?? _pendingY ?? pos.dy;
    _boundsSaveTimer?.cancel();
    _boundsSaveTimer = Timer(const Duration(milliseconds: 400), () {
      _flushPendingBounds();
    });
  }

  void _flushPendingBounds() {
    _boundsSaveTimer?.cancel();
    _boundsSaveTimer = null;
    final cb = onBoundsChanged;
    final w = _pendingWidth;
    final h = _pendingHeight;
    final x = _pendingX;
    final y = _pendingY;
    _pendingWidth = null;
    _pendingHeight = null;
    _pendingX = null;
    _pendingY = null;
    if (cb != null && w != null && h != null && x != null && y != null) {
      cb(w, h, x, y);
    }
  }

  void _onControllerChanged() {
    unawaited(_syncTray());
  }

  Future<void> showMainWindow({DesktopAppMode? mode}) async {
    if (mode != null && activeMode != null) {
      activeMode!.value = mode;
    }
    final win = window;
    if (win == null) return;
    if (!win.isVisible) {
      win.show();
    }
    win.focus();
    attentionNotifier?.setWindowFocused(true);
  }

  Future<void> showAttention(DesktopAppMode mode) async {
    await showMainWindow(mode: mode);
    switch (mode) {
      case DesktopAppMode.agent:
        onRequestOpenAgentAttention?.call();
      case DesktopAppMode.hub:
        onRequestOpenHubInbox?.call();
      case DesktopAppMode.studio:
        onRequestOpenStudioReview?.call();
    }
  }

  Future<void> showHubInbox() => showAttention(DesktopAppMode.hub);

  Future<void> showSettingsWindow({int? tabIndex}) async {
    if (tabIndex != null) {
      requestedTabIndex.value = tabIndex;
    }
    await showMainWindow();
    if (openSettingsSignal != null) {
      openSettingsSignal!.value = openSettingsSignal!.value + 1;
    }
  }

  Future<void> _syncTray({bool force = false}) async {
    final tray = _trayIcon;
    if (tray == null) return;
    final status = controller.status;
    if (force || _lastIconStatus != status) {
      _lastIconStatus = status;
      tray.icon = ImageAsset.fromAsset(iconAssetForStatus(status));
    }

    final pluginActions = pluginManager?.buildEnabledTrayActions() ?? const [];
    final signature = [
      status.name,
      controller.ownership.name,
      controller.activePort,
      controller.activePid ?? 0,
      controller.pendingHubCount,
      controller.config.publicOrigins.join(','),
      controller.lastError ?? '',
      pluginActions.map((a) => '${a.label}:${a.enabled}').join(';'),
    ].join('|');

    if (!force && signature == _lastMenuSignature) {
      return;
    }
    _lastMenuSignature = signature;

    tray.setTooltip(_tooltipFor());
    if (Platform.isMacOS) {
      final badge = controller.pendingHubCount > 0
          ? ' ${controller.pendingHubCount}'
          : '';
      tray.setTitle(badge);
    }
    tray.setContextMenu(_buildMenu());
  }

  @visibleForTesting
  static String iconAssetForStatus(DaemonStatus status) {
    switch (status) {
      case DaemonStatus.stopped:
        return 'assets/tray/tray_stopped.png';
      case DaemonStatus.starting:
        return 'assets/tray/tray_starting.png';
      case DaemonStatus.running:
        return 'assets/tray/tray_running.png';
      case DaemonStatus.runningNeedsAttention:
        return 'assets/tray/tray_attention.png';
      case DaemonStatus.error:
        return 'assets/tray/tray_error.png';
    }
  }

  String _tooltipFor() {
    switch (controller.status) {
      case DaemonStatus.stopped:
        return 'Meerai — Server stopped';
      case DaemonStatus.starting:
        return 'Meerai — Starting…';
      case DaemonStatus.running:
        return 'Meerai — Running on :${controller.activePort}';
      case DaemonStatus.runningNeedsAttention:
        return 'Meerai — ${controller.pendingHubCount} Hub items pending';
      case DaemonStatus.error:
        return 'Meerai — Error: ${controller.lastError ?? "Startup failed"}';
    }
  }

  MenuItem? _menuItem(
    String label, {
    bool enabled = true,
    VoidCallback? onClick,
  }) {
    final item = MenuItem.createWithLabelAndType(label, MenuItemType.normal);
    if (item == null) return null;
    item.isEnabled = enabled;
    if (onClick != null) {
      item.addListener((event) {
        if (event is MenuItemClickedEvent) onClick();
      });
    }
    return item;
  }

  void _appendEnabledPluginMenuItems(Menu menu) {
    final actions = pluginManager?.buildEnabledTrayActions() ?? const [];
    if (actions.isEmpty) return;
    menu.addSeparator();
    for (final action in actions) {
      final item = _menuItem(
        action.label,
        enabled: action.enabled,
        onClick: action.onTriggered == null
            ? null
            : () => action.onTriggered!.call(),
      );
      if (item != null) menu.addItem(item);
    }
  }

  Menu? _buildMenu() {
    final menu = Menu.create();
    if (menu == null) return null;
    void add(String label, {bool enabled = true, VoidCallback? onClick}) {
      final item = _menuItem(label, enabled: enabled, onClick: onClick);
      if (item != null) menu.addItem(item);
    }

    switch (controller.status) {
      case DaemonStatus.stopped:
        add('Server stopped', enabled: false);
        menu.addSeparator();
        add('Start Server', onClick: () => unawaited(controller.startServer()));
        _appendEnabledPluginMenuItems(menu);
        menu.addSeparator();
        add(
          'Settings…',
          onClick: () => unawaited(showSettingsWindow(tabIndex: 0)),
        );
        add(
          'Open Logs Folder',
          onClick: () => unawaited(controller.openLogsFolder()),
        );
        menu.addSeparator();
        add('Quit', onClick: () => unawaited(_requestQuit()));

      case DaemonStatus.starting:
        add('Starting…', enabled: false);
        menu.addSeparator();
        add('Open Meerai', onClick: () => unawaited(showMainWindow()));
        _appendEnabledPluginMenuItems(menu);
        menu.addSeparator();
        add(
          'Settings…',
          onClick: () => unawaited(showSettingsWindow(tabIndex: 3)),
        );
        add(
          'Open Logs Folder',
          onClick: () => unawaited(controller.openLogsFolder()),
        );
        menu.addSeparator();
        add('Quit', onClick: () => unawaited(_requestQuit()));

      case DaemonStatus.running:
      case DaemonStatus.runningNeedsAttention:
        final port = controller.activePort;
        final pid = controller.activePid;
        final statusLabel = controller.ownership == DaemonOwnership.external
            ? 'Running on :$port (external PID ${pid ?? "?"})'
            : 'Running on :$port';
        add(statusLabel, enabled: false);
        menu.addSeparator();
        if (controller.pendingHubCount > 0) {
          add(
            'Hub Inbox (${controller.pendingHubCount} pending)',
            onClick: () => unawaited(showHubInbox()),
          );
        }
        add(
          'Open Agent',
          onClick: () => unawaited(showMainWindow(mode: DesktopAppMode.agent)),
        );
        add(
          'Open Hub',
          onClick: () => unawaited(showMainWindow(mode: DesktopAppMode.hub)),
        );
        add(
          'Open Studio',
          onClick: () => unawaited(showMainWindow(mode: DesktopAppMode.studio)),
        );
        if (controller.config.publicOrigins.isNotEmpty) {
          add(
            'Open Public URL',
            onClick: () => unawaited(controller.openPublicUrl()),
          );
        }
        menu.addSeparator();
        if (controller.ownership == DaemonOwnership.managed) {
          add('Restart', onClick: () => unawaited(controller.restartServer()));
          add('Stop Server', onClick: () => unawaited(_requestStopServer()));
        } else if (controller.ownership == DaemonOwnership.external) {
          add(
            'Stop External Server',
            onClick: () => unawaited(_requestStopExternal()),
          );
        }
        _appendEnabledPluginMenuItems(menu);
        menu.addSeparator();
        add(
          'Settings…',
          onClick: () => unawaited(showSettingsWindow(tabIndex: 0)),
        );
        add(
          'Open Logs Folder',
          onClick: () => unawaited(controller.openLogsFolder()),
        );
        menu.addSeparator();
        add('Quit', onClick: () => unawaited(_requestQuit()));

      case DaemonStatus.error:
        final shortReason = _truncate(
          controller.lastError ?? 'Startup failed',
          60,
        );
        add('Error: $shortReason', enabled: false);
        menu.addSeparator();
        add('Open Meerai', onClick: () => unawaited(showMainWindow()));
        add(
          'Open Settings…',
          onClick: () => unawaited(showSettingsWindow(tabIndex: 1)),
        );
        add(
          'View Logs',
          onClick: () => unawaited(showSettingsWindow(tabIndex: 3)),
        );
        add('Retry Start', onClick: () => unawaited(controller.startServer()));
        _appendEnabledPluginMenuItems(menu);
        menu.addSeparator();
        add('Quit', onClick: () => unawaited(_requestQuit()));
    }
    return menu;
  }

  String _truncate(String value, int maxChars) {
    final singleLine = value.replaceAll(RegExp(r'\s+'), ' ').trim();
    if (singleLine.length <= maxChars) return singleLine;
    return '${singleLine.substring(0, maxChars)}…';
  }

  Future<void> _requestStopServer() async {
    final handler = onRequestStopServer;
    if (handler != null) {
      await showMainWindow();
      if (handler()) return;
    }
    await controller.stopServer();
  }

  Future<void> _requestStopExternal() async {
    final handler = onRequestStopExternal;
    if (handler != null) {
      await showMainWindow();
      if (handler()) return;
    }
    await controller.stopExternalServer();
  }

  Future<void> _requestQuit() async {
    final handler = onRequestQuit;
    if (controller.pendingHubCount > 0 && handler != null) {
      await showMainWindow();
      if (handler(quit)) return;
    }
    await quit();
  }

  void prepareForExit() {
    _flushPendingBounds();
    _preventClose = false;
    try {
      _trayIcon?.dispose();
    } catch (_) {}
    _trayIcon = null;
  }

  Future<void> quit() async {
    if (_quitting) return;
    _quitting = true;
    _flushPendingBounds();
    try {
      await pluginManager?.handleAppQuit();
    } catch (_) {}
    try {
      await controller.handleAppQuit();
    } catch (_) {}
    _preventClose = false;
    try {
      _trayIcon?.dispose();
    } catch (_) {}
    _trayIcon = null;
    try {
      window?.close();
    } catch (_) {}
    exit(0);
  }

  Future<void> dispose() async {
    _boundsSaveTimer?.cancel();
    _boundsSaveTimer = null;
    controller.removeListener(_onControllerChanged);
    pluginManager?.removeListener(_onControllerChanged);
    final tray = _trayIcon;
    final trayListener = _trayListenerId;
    if (tray != null && trayListener != null) {
      tray.removeListener(trayListener);
    }
    final win = _window;
    final windowListener = _windowListenerId;
    if (win != null && windowListener != null) {
      win.removeListener(windowListener);
    }
    tray?.dispose();
    _trayIcon = null;
  }
}
