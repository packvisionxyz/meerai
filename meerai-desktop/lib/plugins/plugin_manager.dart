import 'dart:async';

import 'package:flutter/foundation.dart';

import '../config/desktop_config.dart';
import '../daemon/daemon_controller.dart';
import 'desktop_plugin.dart';

class DesktopPluginManager extends ChangeNotifier {
  DesktopPluginManager({
    required this.daemon,
    required this.configRepository,
    required List<DesktopPlugin> plugins,
  }) : _plugins = List.unmodifiable(plugins) {
    _wasDaemonRunning = daemon.isRunning;
    daemon.addListener(_onDaemonChanged);
    for (final plugin in _plugins) {
      plugin.addListener(_onPluginChanged);
    }
  }

  final DaemonController daemon;
  final DesktopConfigRepository configRepository;
  final List<DesktopPlugin> _plugins;

  DesktopConfig _config = const DesktopConfig();
  String? _lastError;
  bool _wasDaemonRunning = false;
  bool _disposed = false;

  DesktopConfig get config => _config;
  DesktopThemeMode get themeMode => _config.themeMode;
  Map<String, List<String>> get sessionOrder => _config.sessionOrder;
  List<String> get hiddenWorkspaces => _config.hiddenWorkspaces;
  List<DesktopPlugin> get plugins => _plugins;
  String? get lastError => _lastError;

  DesktopPlugin? pluginById(DesktopPluginId id) {
    for (final plugin in _plugins) {
      if (plugin.id == id) return plugin;
    }
    return null;
  }

  Future<void> initialize() async {
    try {
      final loaded = await configRepository.load();
      if (loaded != null) {
        _config = loaded;
      }
      _lastError = configRepository.lastLoadError;
    } catch (err) {
      _config = const DesktopConfig();
      _lastError = 'Failed to load desktop.yml: $err';
    }

    for (final plugin in _plugins) {
      await plugin.initialize(_config, daemon);
    }
    if (_wasDaemonRunning) {
      for (final plugin in _plugins) {
        if (plugin.isEnabled) {
          await plugin.onDaemonStarted(daemon);
        }
      }
    }
    _notify();
  }

  Future<void> setThemeMode(DesktopThemeMode mode) {
    final previous = _config;
    _config = _config.copyWith(themeMode: mode);
    _notify();
    return _updateMerged(
      (latest) => latest.copyWith(themeMode: mode),
      fallback: previous,
    );
  }

  Future<void> setSessionOrder(String groupKey, List<String> orderedIds) {
    final previous = _config;
    final cleanIds = List<String>.unmodifiable(
      orderedIds.where((id) => id.trim().isNotEmpty).toList(growable: false),
    );
    Map<String, List<String>> applyTo(Map<String, List<String>> current) {
      final next = Map<String, List<String>>.from(current);
      if (cleanIds.isEmpty) {
        next.remove(groupKey);
      } else {
        next[groupKey] = cleanIds;
      }
      return Map<String, List<String>>.unmodifiable(next);
    }

    _config = _config.copyWith(sessionOrder: applyTo(_config.sessionOrder));
    _notify();
    return _updateMerged(
      (latest) => latest.copyWith(sessionOrder: applyTo(latest.sessionOrder)),
      fallback: previous,
    );
  }

  Future<void> setWorkspaceHidden(String path, bool hidden) {
    var normalized = path.trim();
    while (normalized.length > 1 &&
        (normalized.endsWith('/') || normalized.endsWith('\\'))) {
      normalized = normalized.substring(0, normalized.length - 1);
    }
    if (normalized.isEmpty) return Future<void>.value();
    final previous = _config;
    List<String> applyTo(List<String> current) {
      final next = current.toList();
      if (hidden) {
        if (!next.contains(normalized)) next.add(normalized);
      } else {
        next.remove(normalized);
      }
      next.sort();
      return List<String>.unmodifiable(next);
    }

    _config = _config.copyWith(
      hiddenWorkspaces: applyTo(_config.hiddenWorkspaces),
    );
    _notify();
    return _updateMerged(
      (latest) =>
          latest.copyWith(hiddenWorkspaces: applyTo(latest.hiddenWorkspaces)),
      fallback: previous,
    );
  }

  Future<void> setPluginEnabled(DesktopPluginId id, bool enabled) {
    return _updateMerged((latest) => latest.setPluginEnabled(id, enabled));
  }

  Future<void> updateConfig(DesktopConfig next, {DesktopConfig? fallback}) {
    final previous = _config;
    final themeChanged = next.themeMode != previous.themeMode;
    final cloudflaredChanged = next.cloudflared != previous.cloudflared;
    final activeModeChanged = next.activeMode != previous.activeMode;
    final remoteChanged = next.remoteServerUrl != previous.remoteServerUrl;
    final windowChanged =
        next.windowWidth != previous.windowWidth ||
        next.windowHeight != previous.windowHeight ||
        next.windowX != previous.windowX ||
        next.windowY != previous.windowY;

    return _updateMerged(
      (latest) => latest.copyWith(
        themeMode: themeChanged ? next.themeMode : latest.themeMode,
        activeMode: activeModeChanged ? next.activeMode : latest.activeMode,
        windowWidth: windowChanged ? next.windowWidth : latest.windowWidth,
        windowHeight: windowChanged ? next.windowHeight : latest.windowHeight,
        windowX: windowChanged ? next.windowX : latest.windowX,
        windowY: windowChanged ? next.windowY : latest.windowY,
        clearWindowBounds:
            windowChanged &&
            next.windowWidth == null &&
            next.windowHeight == null &&
            next.windowX == null &&
            next.windowY == null,
        remoteServerUrl: remoteChanged
            ? next.remoteServerUrl
            : latest.remoteServerUrl,
        clearRemoteServerUrl: remoteChanged && next.remoteServerUrl == null,
        cloudflared: cloudflaredChanged ? next.cloudflared : latest.cloudflared,
      ),
      fallback: fallback,
    );
  }

  Future<void> _updateMerged(
    DesktopConfig Function(DesktopConfig latest) mutate, {
    DesktopConfig? fallback,
  }) async {
    final DesktopConfig saved;
    try {
      saved = await configRepository.update(mutate);
      _lastError = null;
    } catch (err) {
      if (fallback != null) {
        _config = fallback;
      }
      _lastError = 'Failed to save desktop.yml: $err';
      _notify();
      return;
    }

    _config = saved;
    for (final plugin in _plugins) {
      await plugin.applyConfig(_config, daemon);
    }
    _notify();
  }

  List<PluginTrayAction> buildEnabledTrayActions() {
    final actions = <PluginTrayAction>[];
    for (final plugin in _plugins) {
      if (!plugin.isEnabled) continue;
      actions.addAll(plugin.buildTrayActions(daemon));
    }
    return actions;
  }

  List<String> buildEnabledDiagnostics() {
    final lines = <String>[];
    for (final plugin in _plugins) {
      if (!plugin.isEnabled) continue;
      lines.addAll(plugin.buildDiagnostics());
    }
    return lines;
  }

  Future<void> handleAppQuit() async {
    for (final plugin in _plugins) {
      await plugin.onAppQuit(daemon);
    }
  }

  Future<void> _transitionChain = Future<void>.value();

  void _onDaemonChanged() {
    if (_disposed) return;
    final running = daemon.isRunning;
    if (running == _wasDaemonRunning) {
      _notify();
      return;
    }
    _wasDaemonRunning = running;
    _transitionChain = _transitionChain.then(
      (_) => _dispatchDaemonTransition(running),
    );
    _notify();
  }

  Future<void> _dispatchDaemonTransition(bool running) async {
    if (_disposed) return;
    for (final plugin in _plugins) {
      if (!plugin.isEnabled) continue;
      try {
        if (running) {
          await plugin.onDaemonStarted(daemon);
        } else {
          await plugin.onDaemonStopped(daemon);
        }
      } catch (_) {}
    }
  }

  void _onPluginChanged() {
    _notify();
  }

  void _notify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    daemon.removeListener(_onDaemonChanged);
    for (final plugin in _plugins) {
      plugin.removeListener(_onPluginChanged);
      plugin.dispose();
    }
    super.dispose();
  }
}
