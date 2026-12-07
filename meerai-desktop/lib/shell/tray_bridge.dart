import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:tray_manager/tray_manager.dart';
import 'package:window_manager/window_manager.dart';

import '../daemon/daemon_controller.dart';
import '../plugins/plugin_manager.dart';

class TrayBridge with TrayListener, WindowListener {
  TrayBridge({
    required this.controller,
    required this.requestedTabIndex,
    this.pluginManager,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final DesktopPluginManager? pluginManager;

  DaemonStatus? _lastIconStatus;
  String? _lastMenuSignature;

  Future<void> initialize() async {
    trayManager.addListener(this);
    windowManager.addListener(this);
    await windowManager.setPreventClose(true);
    controller.addListener(_onControllerChanged);
    pluginManager?.addListener(_onControllerChanged);
    await _syncTray(force: true);
  }

  void _onControllerChanged() {
    unawaited(_syncTray());
  }

  Future<void> showSettingsWindow({int? tabIndex}) async {
    if (tabIndex != null) {
      requestedTabIndex.value = tabIndex;
    }
    final visible = await windowManager.isVisible();
    if (!visible) {
      await windowManager.show();
    }
    await windowManager.focus();
  }

  Future<void> _syncTray({bool force = false}) async {
    final status = controller.status;
    if (force || _lastIconStatus != status) {
      _lastIconStatus = status;
      await trayManager.setIcon(_iconAssetFor(status));
    }

    final pluginActions =
        pluginManager?.buildEnabledTrayActions() ?? const [];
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

    final tooltip = _tooltipFor();
    await trayManager.setToolTip(tooltip);
    if (Platform.isMacOS) {
      final badge = controller.pendingHubCount > 0
          ? ' ${controller.pendingHubCount}'
          : '';
      await trayManager.setTitle(badge);
    }
    await trayManager.setContextMenu(_buildMenu());
  }

  String _iconAssetFor(DaemonStatus status) {
    final ext = Platform.isWindows ? 'ico' : 'png';
    switch (status) {
      case DaemonStatus.stopped:
        return 'assets/tray/tray_stopped.$ext';
      case DaemonStatus.starting:
        return 'assets/tray/tray_starting.$ext';
      case DaemonStatus.running:
        return 'assets/tray/tray_running.$ext';
      case DaemonStatus.runningNeedsAttention:
        return 'assets/tray/tray_attention.$ext';
      case DaemonStatus.error:
        return 'assets/tray/tray_error.$ext';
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

  void _appendEnabledPluginMenuItems(List<MenuItem> items) {
    final actions = pluginManager?.buildEnabledTrayActions() ?? const [];
    if (actions.isEmpty) return;
    items.add(MenuItem.separator());
    for (final action in actions) {
      items.add(
        MenuItem(
          label: action.label,
          disabled: !action.enabled,
          onClick: action.onTriggered == null
              ? null
              : (_) => action.onTriggered!.call(),
        ),
      );
    }
  }

  Menu _buildMenu() {
    final items = <MenuItem>[];
    switch (controller.status) {
      case DaemonStatus.stopped:
        items.addAll([
          MenuItem(label: 'Server stopped', disabled: true),
          MenuItem.separator(),
          MenuItem(
            label: 'Start Server',
            onClick: (_) => unawaited(controller.startServer()),
          ),
        ]);
        _appendEnabledPluginMenuItems(items);
        items.addAll([
          MenuItem.separator(),
          MenuItem(
            label: 'Settings…',
            onClick: (_) => unawaited(showSettingsWindow(tabIndex: 0)),
          ),
          MenuItem(
            label: 'Open Logs Folder',
            onClick: (_) => unawaited(controller.openLogsFolder()),
          ),
          MenuItem.separator(),
          MenuItem(
            label: 'Quit',
            onClick: (_) => unawaited(_quit()),
          ),
        ]);

      case DaemonStatus.starting:
        items.add(MenuItem(label: 'Starting…', disabled: true));
        _appendEnabledPluginMenuItems(items);
        items.addAll([
          MenuItem.separator(),
          MenuItem(
            label: 'Settings…',
            onClick: (_) => unawaited(showSettingsWindow(tabIndex: 3)),
          ),
          MenuItem(
            label: 'Open Logs Folder',
            onClick: (_) => unawaited(controller.openLogsFolder()),
          ),
          MenuItem.separator(),
          MenuItem(
            label: 'Quit',
            onClick: (_) => unawaited(_quit()),
          ),
        ]);

      case DaemonStatus.running:
      case DaemonStatus.runningNeedsAttention:
        final port = controller.activePort;
        final pid = controller.activePid;
        final statusLabel = controller.ownership == DaemonOwnership.external
            ? 'Running on :$port (external PID ${pid ?? "?"})'
            : 'Running on :$port';
        items.add(MenuItem(label: statusLabel, disabled: true));
        items.add(MenuItem.separator());
        if (controller.pendingHubCount > 0) {
          items.add(
            MenuItem(
              label: 'Hub Inbox (${controller.pendingHubCount} pending)',
              onClick: (_) => unawaited(controller.openHubInbox()),
            ),
          );
        }
        items.addAll([
          MenuItem(
            label: 'Open Hub',
            onClick: (_) => unawaited(controller.openHub()),
          ),
          MenuItem(
            label: 'Open Agent',
            onClick: (_) => unawaited(controller.openAgent()),
          ),
        ]);
        if (controller.config.publicOrigins.isNotEmpty) {
          items.add(
            MenuItem(
              label: 'Open Public URL',
              onClick: (_) => unawaited(controller.openPublicUrl()),
            ),
          );
        }
        items.add(MenuItem.separator());
        if (controller.ownership == DaemonOwnership.managed) {
          items.addAll([
            MenuItem(
              label: 'Restart',
              onClick: (_) => unawaited(controller.restartServer()),
            ),
            MenuItem(
              label: 'Stop Server',
              onClick: (_) => unawaited(controller.stopServer()),
            ),
          ]);
        } else if (controller.ownership == DaemonOwnership.external) {
          items.add(
            MenuItem(
              label: 'Stop External Server',
              onClick: (_) => unawaited(controller.stopExternalServer()),
            ),
          );
        }
        _appendEnabledPluginMenuItems(items);
        items.addAll([
          MenuItem.separator(),
          MenuItem(
            label: 'Settings…',
            onClick: (_) => unawaited(showSettingsWindow(tabIndex: 0)),
          ),
          MenuItem(
            label: 'Open Logs Folder',
            onClick: (_) => unawaited(controller.openLogsFolder()),
          ),
          MenuItem.separator(),
          MenuItem(
            label: 'Quit',
            onClick: (_) => unawaited(_quit()),
          ),
        ]);

      case DaemonStatus.error:
        final shortReason = _truncate(
          controller.lastError ?? 'Startup failed',
          60,
        );
        items.addAll([
          MenuItem(label: 'Error: $shortReason', disabled: true),
          MenuItem.separator(),
          MenuItem(
            label: 'Open Settings…',
            onClick: (_) => unawaited(showSettingsWindow(tabIndex: 1)),
          ),
          MenuItem(
            label: 'View Logs',
            onClick: (_) => unawaited(showSettingsWindow(tabIndex: 3)),
          ),
          MenuItem(
            label: 'Retry Start',
            onClick: (_) => unawaited(controller.startServer()),
          ),
        ]);
        _appendEnabledPluginMenuItems(items);
        items.addAll([
          MenuItem.separator(),
          MenuItem(
            label: 'Quit',
            onClick: (_) => unawaited(_quit()),
          ),
        ]);
    }
    return Menu(items: items);
  }

  String _truncate(String value, int maxChars) {
    final singleLine = value.replaceAll(RegExp(r'\s+'), ' ').trim();
    if (singleLine.length <= maxChars) return singleLine;
    return '${singleLine.substring(0, maxChars)}…';
  }

  Future<void> _quit() async {
    await pluginManager?.handleAppQuit();
    await controller.handleAppQuit();
    await trayManager.destroy();
    await windowManager.setPreventClose(false);
    exit(0);
  }

  @override
  void onTrayIconMouseDown() {
    unawaited(trayManager.popUpContextMenu());
  }

  @override
  void onTrayIconRightMouseDown() {
    unawaited(trayManager.popUpContextMenu());
  }

  @override
  void onWindowClose() {
    unawaited(windowManager.hide());
  }

  Future<void> dispose() async {
    controller.removeListener(_onControllerChanged);
    pluginManager?.removeListener(_onControllerChanged);
    trayManager.removeListener(this);
    windowManager.removeListener(this);
  }
}
