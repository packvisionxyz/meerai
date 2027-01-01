import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../config/desktop_config.dart';
import '../../config/meerai_paths.dart';
import '../../daemon/daemon_controller.dart';
import '../../daemon/secret_store.dart';
import '../desktop_plugin.dart';
import '../plugin_manager.dart';
import 'cloudflared_locator.dart';
import 'cloudflared_panel.dart';
import 'cloudflared_snippets.dart';
import 'cloudflared_token_store.dart';

class CloudflaredPlugin extends DesktopPlugin {
  CloudflaredPlugin({
    required this.paths,
    required DaemonProcessStarter processStarter,
    required this.tokenStore,
    CloudflaredLocator? binaryLocator,
  }) : _starter = processStarter,
       _binaryLocator =
           binaryLocator ??
           ((({String? configuredPath}) =>
               SystemCloudflaredLocator(processStarter: processStarter)
                   .call(configuredPath: configuredPath)));

  static const int _maxLogLines = 200;
  static const int _maxLogFileBytes = 2 * 1024 * 1024;

  final MeeraiPaths paths;
  final DaemonProcessStarter _starter;
  final PluginSecretStore tokenStore;
  final CloudflaredLocator _binaryLocator;

  CloudflaredPluginConfig _config = const CloudflaredPluginConfig();
  PluginRuntimeStatus _status = PluginRuntimeStatus.disabled;
  CloudflaredBinaryInfo? _binaryInfo;
  SecretStoreStatus _tokenStatus = const SecretStoreStatus(
    keychainAvailable: false,
    configured: false,
  );
  String? _lastError;
  String? _activeToken;
  final List<String> _logs = <String>[];

  DaemonProcessHandle? _managedProcess;
  StreamSubscription<String>? _stdoutSub;
  StreamSubscription<String>? _stderrSub;
  IOSink? _logSink;
  bool _stoppingManaged = false;
  bool _transitionInProgress = false;
  bool _disposed = false;

  @override
  DesktopPluginId get id => DesktopPluginId.cloudflared;

  @override
  String get displayName => 'Cloudflare Tunnel (cloudflared)';

  @override
  String get summary =>
      'Opt-in helper for user-installed cloudflared: binary detection, ingress snippets, and optional process supervision.';

  @override
  bool get isEnabled => _config.enabled;

  @override
  PluginRuntimeStatus get runtimeStatus => _status;

  @override
  String get statusLabel => _status.label;

  CloudflaredPluginConfig get pluginConfig => _config;
  CloudflaredBinaryInfo? get binaryInfo => _binaryInfo;
  SecretStoreStatus get tokenStatus => _tokenStatus;
  String? get lastError => _lastError;
  List<String> get logs => List.unmodifiable(_logs);
  int? get activePid => _managedProcess?.pid;
  bool get isRunning => _status == PluginRuntimeStatus.running;
  bool get isStarting => _status == PluginRuntimeStatus.starting;

  @override
  Future<void> initialize(DesktopConfig config, DaemonController daemon) async {
    _config = config.cloudflared;
    if (!_config.enabled) {
      _status = PluginRuntimeStatus.disabled;
      _notify();
      return;
    }
    _status = PluginRuntimeStatus.ready;
    await _refreshEnvironment();
    _notify();
  }

  @override
  Future<void> applyConfig(
    DesktopConfig config,
    DaemonController daemon,
  ) async {
    final prev = _config;
    _config = config.cloudflared;
    if (!_config.enabled) {
      await stopTunnel();
      _binaryInfo = null;
      _tokenStatus = const SecretStoreStatus(
        keychainAvailable: false,
        configured: false,
      );
      _lastError = null;
      _status = PluginRuntimeStatus.disabled;
      _notify();
      return;
    }

    if (_managedProcess == null) {
      _status = PluginRuntimeStatus.ready;
      _lastError = null;
    }
    if (!prev.enabled ||
        prev.binaryPath != _config.binaryPath ||
        _binaryInfo == null) {
      await _refreshEnvironment();
    } else {
      _tokenStatus = await tokenStore.status();
    }
    _notify();
  }

  @override
  Future<void> onDaemonStarted(DaemonController daemon) async {
    if (!isEnabled || !_config.autoStartWithDaemon) return;
    if (isRunning || isStarting) return;
    await startTunnel(daemon);
  }

  @override
  Future<void> onDaemonStopped(DaemonController daemon) async {
    if (!_config.autoStartWithDaemon) return;
    if (_managedProcess != null || isRunning || isStarting) {
      await stopTunnel();
    }
  }

  @override
  Future<void> onAppQuit(DaemonController daemon) async {
    if (_managedProcess != null || isRunning || isStarting) {
      await stopTunnel();
    }
    await _closeLogSink();
  }

  @override
  List<PluginTrayAction> buildTrayActions(DaemonController daemon) {
    if (!isEnabled) return const [];
    return [
      PluginTrayAction(
        label: 'Cloudflare Tunnel: $statusLabel',
        enabled: false,
      ),
      if (isRunning || isStarting)
        PluginTrayAction(
          label: 'Stop Cloudflare Tunnel',
          onTriggered: () => unawaited(stopTunnel()),
        )
      else
        PluginTrayAction(
          label: 'Start Cloudflare Tunnel',
          onTriggered: () => unawaited(startTunnel(daemon)),
        ),
    ];
  }

  @override
  List<String> buildDiagnostics() {
    if (!isEnabled) return const [];
    return [
      'plugin.cloudflared.enabled: true',
      'plugin.cloudflared.status: ${_status.name}',
      'plugin.cloudflared.run_mode: ${_config.runMode.wireName}',
      'plugin.cloudflared.pid: ${activePid ?? "n/a"}',
      'plugin.cloudflared.binary: ${_binaryInfo?.path ?? _config.binaryPath ?? "not detected"}',
      if (_binaryInfo?.version != null)
        'plugin.cloudflared.version: ${_binaryInfo!.version}',
      'plugin.cloudflared.token_configured: ${_tokenStatus.configured}',
      if (_lastError != null) 'plugin.cloudflared.last_error: $_lastError',
    ];
  }

  @override
  Widget buildSettingsPanel(
    BuildContext context, {
    required DaemonController daemon,
    required DesktopPluginManager manager,
    required ValueChanged<int> onNavigateTab,
    PickFileCallback? pickFile,
  }) {
    return CloudflaredPanel(
      plugin: this,
      daemon: daemon,
      manager: manager,
      onNavigateTab: onNavigateTab,
      pickFile: pickFile,
    );
  }

  Future<void> detectBinary() async {
    if (!isEnabled) return;
    await _refreshEnvironment();
    _notify();
  }

  Future<void> setToken(String token) async {
    await tokenStore.storeSecret(token);
    _tokenStatus = await tokenStore.status();
    if (_status == PluginRuntimeStatus.error && _managedProcess == null) {
      _status = PluginRuntimeStatus.ready;
      _lastError = null;
    }
    _notify();
  }

  Future<void> clearToken() async {
    await tokenStore.clearSecret();
    _activeToken = null;
    _tokenStatus = await tokenStore.status();
    _notify();
  }

  void clearLogs() {
    _logs.clear();
    _notify();
  }

  Future<void> startTunnel(DaemonController daemon) async {
    if (!isEnabled || _transitionInProgress || isRunning || isStarting) {
      return;
    }
    _transitionInProgress = true;
    try {
      final warnings = cloudflaredCompatibilityWarnings(daemon.config);
      if (warnings.isNotEmpty) {
        _setError(warnings.first);
        return;
      }

      _binaryInfo = await _binaryLocator(configuredPath: _config.binaryPath);
      final binaryPath = _binaryInfo?.path;
      if (binaryPath == null) {
        _setError(
          'cloudflared binary was not found. Install cloudflared or select its executable.',
        );
        return;
      }

      late final List<String> args;
      Map<String, String>? env;
      switch (_config.runMode) {
        case CloudflaredRunMode.managedToken:
          final token = await tokenStore.readSecret();
          if (token == null || token.trim().isEmpty) {
            _setError(
              'No Cloudflare Tunnel token stored. Set a token before starting.',
            );
            return;
          }
          _activeToken = token;
          args = const ['tunnel', '--no-autoupdate', 'run'];
          env = {'TUNNEL_TOKEN': token};
        case CloudflaredRunMode.configFile:
          final cfgPath = _config.configFilePath?.trim();
          if (cfgPath == null ||
              cfgPath.isEmpty ||
              !await File(cfgPath).exists()) {
            _setError('Selected cloudflared config.yml file does not exist.');
            return;
          }
          _activeToken = null;
          final tunnelName = _config.tunnelName?.trim();
          args = <String>[
            'tunnel',
            '--no-autoupdate',
            '--config',
            cfgPath,
            'run',
            if (tunnelName != null && tunnelName.isNotEmpty) tunnelName,
          ];
      }

      _lastError = null;
      _status = PluginRuntimeStatus.starting;
      _notify();

      await _ensureLogSink();
      _appendLog(
        '[cloudflared] Starting $binaryPath (${_config.runMode.wireName})',
      );

      final proc = await _starter.start(binaryPath, args, environment: env);
      _managedProcess = proc;
      _stoppingManaged = false;

      _stdoutSub = proc.stdoutLines.listen(
        (line) => _appendLog(line),
        onError: (_) {},
      );
      _stderrSub = proc.stderrLines.listen(
        (line) => _appendLog(line),
        onError: (_) {},
      );

      _status = PluginRuntimeStatus.running;
      _notify();

      unawaited(
        proc.exitCode.then((code) async {
          await Future<void>.delayed(const Duration(milliseconds: 20));
          _onManagedProcessExit(code);
        }),
      );
    } catch (err) {
      _setError('Failed to start cloudflared: $err');
    } finally {
      _transitionInProgress = false;
    }
  }

  Future<void> stopTunnel() async {
    final proc = _managedProcess;
    if (proc == null) {
      _status = isEnabled
          ? PluginRuntimeStatus.ready
          : PluginRuntimeStatus.disabled;
      _notify();
      return;
    }
    _stoppingManaged = true;
    proc.kill(ProcessSignal.sigterm);
    try {
      await proc.exitCode.timeout(const Duration(seconds: 5));
    } catch (_) {
      proc.kill(ProcessSignal.sigkill);
      try {
        await proc.exitCode.timeout(const Duration(seconds: 2));
      } catch (_) {}
    }
    _cleanupProcessHandles();
    _stoppingManaged = false;
    _activeToken = null;
    _status = isEnabled
        ? PluginRuntimeStatus.ready
        : PluginRuntimeStatus.disabled;
    _appendLog('[cloudflared] Stopped tunnel');
    _notify();
  }

  Future<void> _refreshEnvironment() async {
    _binaryInfo = await _binaryLocator(configuredPath: _config.binaryPath);
    _tokenStatus = await tokenStore.status();
  }

  void _onManagedProcessExit(int code) {
    if (_disposed) return;
    _cleanupProcessHandles();
    _activeToken = null;
    if (_stoppingManaged || !isEnabled) {
      _stoppingManaged = false;
      _status = isEnabled
          ? PluginRuntimeStatus.ready
          : PluginRuntimeStatus.disabled;
      _notify();
      return;
    }
    if (_status == PluginRuntimeStatus.starting ||
        _status == PluginRuntimeStatus.running) {
      _setError(
        _extractFailureReason(
          'cloudflared exited unexpectedly (exit code $code).',
        ),
      );
    }
  }

  void _cleanupProcessHandles() {
    _stdoutSub?.cancel();
    _stdoutSub = null;
    _stderrSub?.cancel();
    _stderrSub = null;
    _managedProcess = null;
  }

  void _setError(String message) {
    _cleanupProcessHandles();
    _activeToken = null;
    _status = PluginRuntimeStatus.error;
    _lastError = _scrubSecret(message);
    _appendLog('[error] $_lastError');
    _notify();
  }

  String _scrubSecret(String line) {
    final token = _activeToken;
    if (token == null || token.isEmpty) return line;
    return line.replaceAll(token, '[REDACTED]');
  }

  String _extractFailureReason(String fallback) {
    for (var i = _logs.length - 1; i >= 0; i--) {
      final line = _logs[i].trim();
      if (line.isEmpty || line.startsWith('[cloudflared]')) continue;
      return line.length > 140 ? '${line.substring(0, 140)}…' : line;
    }
    return fallback;
  }

  void _appendLog(String line) {
    if (_disposed) return;
    final clean = _scrubSecret(line);
    _logs.add(clean);
    if (_logs.length > _maxLogLines) {
      _logs.removeRange(0, _logs.length - _maxLogLines);
    }
    _logSink?.writeln(clean);
    _notify();
  }

  Future<void> _ensureLogSink() async {
    if (_logSink != null) return;
    final dir = Directory(paths.logsDir);
    await dir.create(recursive: true);
    final logFile = File(paths.cloudflaredLogPath);
    if (await logFile.exists()) {
      final stat = await logFile.stat();
      if (stat.size > _maxLogFileBytes) {
        final prev = File(p.join(paths.logsDir, 'cloudflared.log.1'));
        if (await prev.exists()) {
          await prev.delete();
        }
        await logFile.rename(prev.path);
      }
    }
    _logSink = logFile.openWrite(mode: FileMode.append);
  }

  Future<void> _closeLogSink() async {
    final sink = _logSink;
    _logSink = null;
    if (sink != null) {
      try {
        await sink.flush();
      } catch (_) {}
      try {
        await sink.close();
      } catch (_) {}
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
    _cleanupProcessHandles();
    unawaited(_closeLogSink());
    super.dispose();
  }
}
