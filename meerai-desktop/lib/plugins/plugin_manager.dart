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
      _lastError = null;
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
    final next = _config.copyWith(themeMode: mode);
    _config = next;
    _notify();
    return updateConfig(next, fallback: previous);
  }

  Future<void> setPluginEnabled(DesktopPluginId id, bool enabled) {
    return updateConfig(_config.setPluginEnabled(id, enabled));
  }

  Future<void> updateConfig(
    DesktopConfig next, {
    DesktopConfig? fallback,
  }) async {
    try {
      await configRepository.save(next);
      _lastError = null;
    } catch (err) {
      if (fallback != null) {
        _config = fallback;
      }
      _lastError = 'Failed to save desktop.yml: $err';
      _notify();
      return;
    }

    _config = next;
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

  void _onDaemonChanged() {
    if (_disposed) return;
    final running = daemon.isRunning;
    if (running == _wasDaemonRunning) {
      _notify();
      return;
    }
    _wasDaemonRunning = running;
    unawaited(_dispatchDaemonTransition(running));
    _notify();
  }

  Future<void> _dispatchDaemonTransition(bool running) async {
    for (final plugin in _plugins) {
      if (!plugin.isEnabled) continue;
      if (running) {
        await plugin.onDaemonStarted(daemon);
      } else {
        await plugin.onDaemonStopped(daemon);
      }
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
