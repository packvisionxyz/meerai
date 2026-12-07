import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path/path.dart' as p;
import 'package:url_launcher/url_launcher.dart';

import '../config/meerai_paths.dart';
import '../config/server_config.dart';
import 'binary_locator.dart';
import 'daemon_client.dart';
import 'secret_store.dart';
import 'web_lock.dart';

enum DaemonStatus {
  stopped,
  starting,
  running,
  runningNeedsAttention,
  error,
}

enum DaemonOwnership {
  none,
  managed,
  external,
}

abstract class DaemonProcessHandle {
  int get pid;
  Stream<String> get stdoutLines;
  Stream<String> get stderrLines;
  Future<int> get exitCode;
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]);
}

class SystemDaemonProcessHandle implements DaemonProcessHandle {
  SystemDaemonProcessHandle(this._process)
      : stdoutLines = _process.stdout
            .transform(utf8.decoder)
            .transform(const LineSplitter()),
        stderrLines = _process.stderr
            .transform(utf8.decoder)
            .transform(const LineSplitter());

  final Process _process;

  @override
  int get pid => _process.pid;

  @override
  final Stream<String> stdoutLines;

  @override
  final Stream<String> stderrLines;

  @override
  Future<int> get exitCode => _process.exitCode;

  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    return _process.kill(signal);
  }
}

abstract class DaemonProcessStarter {
  Future<DaemonProcessHandle> start(
    String executable,
    List<String> arguments, {
    Map<String, String>? environment,
    String? workingDirectory,
  });

  Future<ProcessResult> run(String executable, List<String> arguments);
}

class SystemDaemonProcessStarter implements DaemonProcessStarter {
  const SystemDaemonProcessStarter();

  @override
  Future<DaemonProcessHandle> start(
    String executable,
    List<String> arguments, {
    Map<String, String>? environment,
    String? workingDirectory,
  }) {
    return Process.start(
      executable,
      arguments,
      environment: environment,
      workingDirectory: workingDirectory,
    ).then(SystemDaemonProcessHandle.new);
  }

  @override
  Future<ProcessResult> run(String executable, List<String> arguments) {
    return Process.run(executable, arguments);
  }
}

typedef UrlLauncherCallback = Future<bool> Function(Uri url);
typedef OpenDirectoryCallback = Future<void> Function(String dirPath);
typedef LaunchAtStartupSync = Future<void> Function(bool enabled);

class DaemonController extends ChangeNotifier {
  DaemonController({
    MeeraiPaths? paths,
    ServerConfigRepository? configRepository,
    DaemonApiClient? apiClient,
    OperatorSecretStore? secretStore,
    WebLockReader? lockReader,
    DaemonProcessStarter? processStarter,
    Future<String?> Function()? binaryResolver,
    UrlLauncherCallback? urlLauncher,
    OpenDirectoryCallback? openDirectory,
    LaunchAtStartupSync? syncLaunchAtStartup,
    this.startupTimeout = const Duration(seconds: 15),
    this.healthPollInterval = const Duration(milliseconds: 150),
    this.backgroundPollInterval = const Duration(seconds: 10),
  })  : _paths = paths ?? MeeraiPaths.resolve(),
        _api = apiClient ?? HttpDaemonApiClient(),
        _lockReader = lockReader ?? const FileWebLockReader(),
        _starter = processStarter ?? const SystemDaemonProcessStarter(),
        _binaryResolver = binaryResolver ?? MeeraiBinaryLocator.resolve,
        _urlLauncher = urlLauncher ?? _defaultLaunchUrl,
        _openDirectory = openDirectory ?? _defaultOpenDirectory,
        _onSyncLaunchAtStartup = syncLaunchAtStartup {
    _configRepo =
        configRepository ?? ServerConfigRepository(_paths.serverConfigPath);
    _secretStore = secretStore ??
        CliKeychainSecretStore(resolveBinary: _resolveBinaryCached);
  }

  static const int _maxLogLines = 500;
  static const int _maxLogFileBytes = 5 * 1024 * 1024;

  final MeeraiPaths _paths;
  late final ServerConfigRepository _configRepo;
  final DaemonApiClient _api;
  late final OperatorSecretStore _secretStore;
  final WebLockReader _lockReader;
  final DaemonProcessStarter _starter;
  final Future<String?> Function() _binaryResolver;
  final UrlLauncherCallback _urlLauncher;
  final OpenDirectoryCallback _openDirectory;
  final LaunchAtStartupSync? _onSyncLaunchAtStartup;
  final Duration startupTimeout;
  final Duration healthPollInterval;
  final Duration backgroundPollInterval;

  ServerConfig _config = const ServerConfig();
  DaemonStatus _status = DaemonStatus.stopped;
  DaemonOwnership _ownership = DaemonOwnership.none;
  DaemonStatusInfo? _statusInfo;
  WebLockInfo? _externalLock;
  SecretStoreStatus _secretStatus =
      const SecretStoreStatus(keychainAvailable: false, configured: false);
  String? _sessionSecret;
  String? _lastError;
  String? _binaryPath;
  int _pendingHubCount = 0;
  final List<String> _logs = <String>[];

  DaemonProcessHandle? _managedProcess;
  StreamSubscription<String>? _stdoutSub;
  StreamSubscription<String>? _stderrSub;
  StreamSubscription<String>? _hubEventsSub;
  Timer? _pollTimer;
  Timer? _sseReconnectTimer;
  IOSink? _logSink;
  bool _disposed = false;
  bool _stoppingManaged = false;
  bool _transitionInProgress = false;

  MeeraiPaths get paths => _paths;
  ServerConfig get config => _config;
  DaemonStatus get status => _status;
  DaemonOwnership get ownership => _ownership;
  DaemonStatusInfo? get statusInfo => _statusInfo;
  WebLockInfo? get externalLock => _externalLock;
  SecretStoreStatus get secretStatus => _secretStatus;
  String? get lastError => _lastError;
  String? get binaryPath => _binaryPath;
  int get pendingHubCount => _pendingHubCount;
  List<String> get logs => List.unmodifiable(_logs);

  int get activePort {
    if (_statusInfo != null && _statusInfo!.port > 0) {
      return _statusInfo!.port;
    }
    if (_externalLock != null && _externalLock!.port > 0) {
      return _externalLock!.port;
    }
    return _config.port;
  }

  int? get activePid => _statusInfo?.pid ?? _managedProcess?.pid ?? _externalLock?.pid;

  bool get isRunning =>
      _status == DaemonStatus.running ||
      _status == DaemonStatus.runningNeedsAttention;

  OperatorCredentials? get _credentials {
    final secret = _sessionSecret;
    if (secret == null || secret.isEmpty) return null;
    return OperatorCredentials(
      username: _config.effectiveUsername,
      secret: secret,
    );
  }

  Future<String?> _resolveBinaryCached() async {
    _binaryPath ??= await _binaryResolver();
    return _binaryPath;
  }

  static Future<bool> _defaultLaunchUrl(Uri url) {
    return launchUrl(url, mode: LaunchMode.externalApplication);
  }

  static Future<void> _defaultOpenDirectory(String dirPath) async {
    if (Platform.isMacOS) {
      await Process.run('open', [dirPath]);
    } else if (Platform.isWindows) {
      await Process.run('explorer', [dirPath]);
    } else {
      await Process.run('xdg-open', [dirPath]);
    }
  }

  Future<void> initialize() async {
    await _resolveBinaryCached();
    try {
      final loaded = await _configRepo.load();
      if (loaded != null) {
        _config = loaded;
      }
    } catch (err) {
      _lastError = 'Failed to load server.yml: $err';
      _appendLog('[desktop] $_lastError');
    }

    await _syncOsLaunch(_config.launchAtLogin);
    _secretStatus = await _secretStore.status();
    _sessionSecret = await _secretStore.readSecret();

    final attached = await _detectAndAttachExternal();
    if (!attached && _config.autostartServer) {
      await startServer();
    } else {
      _notify();
    }
  }

  Future<bool> _detectAndAttachExternal() async {
    final lock = await _lockReader.read(_paths.webLockPath);
    if (lock == null || lock.port <= 0) {
      return false;
    }
    final health = await _api.fetchHealth(lock.port);
    if (health == null || !health.isHealthy) {
      return false;
    }
    _externalLock = lock;
    _ownership = DaemonOwnership.external;
    _lastError = null;
    _status = DaemonStatus.running;
    await _refreshRuntimeStatus();
    _startBackgroundWatchers();
    _appendLog(
      '[desktop] Attached to running meerai server (PID ${lock.pid}, port ${lock.port})',
    );
    return true;
  }

  Future<void> startServer() async {
    if (_transitionInProgress ||
        _status == DaemonStatus.starting ||
        isRunning) {
      return;
    }
    _transitionInProgress = true;
    try {
      if (await _detectAndAttachExternal()) {
        _notify();
        return;
      }

      final errors = _config.validate();
      if (errors.isNotEmpty) {
        _setError(errors.first);
        return;
      }

      final bin = await _resolveBinaryCached();
      if (bin == null) {
        _setError(
          'meerai executable not found. Install meerai or set MEERAI_BIN.',
        );
        return;
      }

      final credError = await _prepareSecretForStart();
      if (credError != null) {
        _setError(credError);
        return;
      }

      _lastError = null;
      _externalLock = null;
      _statusInfo = null;
      _pendingHubCount = 0;
      _status = DaemonStatus.starting;
      _ownership = DaemonOwnership.managed;
      _notify();

      await _ensureLogSink();
      await _configRepo.save(_config);

      final args = <String>[
        'daemon',
        'start',
        if (_config.defaultWorkspace != null &&
            _config.defaultWorkspace!.trim().isNotEmpty) ...[
          '--workspace',
          _config.defaultWorkspace!.trim(),
        ],
      ];

      final env = <String, String>{
        'MEERAI_SERVE_USER': _config.effectiveUsername,
        if (_sessionSecret != null && _sessionSecret!.isNotEmpty)
          'MEERAI_SERVE_SECRET': _sessionSecret!,
      };

      _appendLog('[desktop] Starting meerai daemon on port ${_config.port}');
      final proc = await _starter.start(
        bin,
        args,
        environment: env,
        workingDirectory: _validWorkspaceOrNull(_config.defaultWorkspace),
      );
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

      var exitedEarly = false;
      var earlyExitCode = 0;
      unawaited(
        proc.exitCode.then((code) async {
          await Future<void>.delayed(const Duration(milliseconds: 20));
          exitedEarly = true;
          earlyExitCode = code;
          _onManagedProcessExit(code);
        }),
      );

      final deadline = DateTime.now().add(startupTimeout);
      while (DateTime.now().isBefore(deadline)) {
        if (exitedEarly) {
          if (_status != DaemonStatus.error) {
            _setError(_extractFailureReason(
              'meerai daemon exited with status $earlyExitCode',
            ));
          }
          return;
        }
        final health = await _api.fetchHealth(_config.port);
        if (health != null && health.isHealthy) {
          _status = DaemonStatus.running;
          _lastError = null;
          await _refreshRuntimeStatus();
          _startBackgroundWatchers();
          _notify();
          return;
        }
        await Future<void>.delayed(healthPollInterval);
      }

      await _killManagedProcess();
      _setError(
        _extractFailureReason(
          'Timed out waiting for meerai daemon on port ${_config.port}.',
        ),
      );
    } catch (err) {
      _setError('Failed to start meerai daemon: $err');
    } finally {
      _transitionInProgress = false;
    }
  }

  Future<String?> _prepareSecretForStart() async {
    _secretStatus = await _secretStore.status();
    _sessionSecret = await _secretStore.readSecret();

    final hasSecret = _sessionSecret != null && _sessionSecret!.isNotEmpty;
    if (_config.exposure == ExposureMode.localOnly) {
      if (!hasSecret) {
        if (_secretStatus.keychainAvailable) {
          _sessionSecret = await _secretStore.generateAndStore();
          _secretStatus = const SecretStoreStatus(
            keychainAvailable: true,
            configured: true,
          );
        } else {
          _sessionSecret = generateHighEntropySecret();
        }
      }
      return null;
    }

    if (!hasSecret && _config.auth.cloudflareAccess == null) {
      return 'Remote or tunnel exposure requires an operator password or Cloudflare Access.';
    }
    return null;
  }

  String? _validWorkspaceOrNull(String? raw) {
    if (raw == null || raw.trim().isEmpty) return null;
    final dir = Directory(raw.trim());
    return dir.existsSync() ? dir.path : null;
  }

  void _onManagedProcessExit(int code) {
    if (_disposed) return;
    _cleanupProcessHandles();
    if (_stoppingManaged) {
      _stoppingManaged = false;
      _status = DaemonStatus.stopped;
      _ownership = DaemonOwnership.none;
      _statusInfo = null;
      _pendingHubCount = 0;
      _notify();
      return;
    }
    if (_status == DaemonStatus.starting || isRunning) {
      _setError(
        _extractFailureReason(
          'meerai daemon stopped unexpectedly (exit code $code).',
        ),
      );
    }
  }

  Future<void> stopServer() async {
    if (_ownership != DaemonOwnership.managed || _managedProcess == null) {
      return;
    }
    _stopBackgroundWatchers();
    _stoppingManaged = true;
    await _killManagedProcess();
    _cleanupProcessHandles();
    _stoppingManaged = false;
    _status = DaemonStatus.stopped;
    _ownership = DaemonOwnership.none;
    _statusInfo = null;
    _pendingHubCount = 0;
    _appendLog('[desktop] Stopped meerai daemon');
    _notify();
  }

  Future<void> _killManagedProcess() async {
    final proc = _managedProcess;
    if (proc == null) return;
    proc.kill(ProcessSignal.sigterm);
    try {
      await proc.exitCode.timeout(const Duration(seconds: 5));
    } catch (_) {
      proc.kill(ProcessSignal.sigkill);
      try {
        await proc.exitCode.timeout(const Duration(seconds: 2));
      } catch (_) {}
    }
  }

  Future<void> stopExternalServer() async {
    if (_ownership != DaemonOwnership.external) return;
    final bin = await _resolveBinaryCached();
    if (bin == null) {
      _setError('Cannot stop external server: meerai binary not found.');
      return;
    }
    _stopBackgroundWatchers();
    final res = await _starter.run(bin, ['daemon', 'stop']);
    if (res.exitCode != 0) {
      final errText = res.stderr.toString().trim();
      _setError(
        errText.isNotEmpty
            ? errText
            : 'Failed to stop external meerai server (exit ${res.exitCode}).',
      );
      return;
    }
    _externalLock = null;
    _statusInfo = null;
    _pendingHubCount = 0;
    _ownership = DaemonOwnership.none;
    _status = DaemonStatus.stopped;
    _lastError = null;
    _appendLog('[desktop] Stopped external meerai server');
    _notify();
  }

  Future<void> restartServer() async {
    if (_ownership == DaemonOwnership.external) {
      await stopExternalServer();
    } else if (_ownership == DaemonOwnership.managed) {
      await stopServer();
    }
    await startServer();
  }

  Future<void> refreshStatus() async {
    if (_status == DaemonStatus.stopped || _status == DaemonStatus.error) {
      if (await _detectAndAttachExternal()) {
        _notify();
      }
      return;
    }
    await _refreshRuntimeStatus();
    _notify();
  }

  Future<void> _refreshRuntimeStatus() async {
    final port = activePort;
    final health = await _api.fetchHealth(port);
    if (health == null || !health.isHealthy) {
      if (_ownership == DaemonOwnership.external) {
        _stopBackgroundWatchers();
        _externalLock = null;
        _statusInfo = null;
        _pendingHubCount = 0;
        _ownership = DaemonOwnership.none;
        _status = DaemonStatus.stopped;
      }
      return;
    }

    final statusResult = await _api.fetchStatus(port, credentials: _credentials);
    if (statusResult.kind == DaemonStatusFetchKind.ok) {
      _statusInfo = statusResult.status;
    }

    final pending =
        await _api.fetchHubPendingCount(port, credentials: _credentials);
    if (pending != null) {
      _pendingHubCount = pending;
      _status = _pendingHubCount > 0
          ? DaemonStatus.runningNeedsAttention
          : DaemonStatus.running;
    } else if (_status == DaemonStatus.runningNeedsAttention &&
        _pendingHubCount == 0) {
      _status = DaemonStatus.running;
    }
  }

  void _startBackgroundWatchers() {
    _stopBackgroundWatchers();
    _pollTimer = Timer.periodic(backgroundPollInterval, (_) {
      unawaited(refreshStatus());
    });
    _connectHubSse();
  }

  void _connectHubSse() {
    _hubEventsSub?.cancel();
    _sseReconnectTimer?.cancel();
    if (!isRunning) return;

    _hubEventsSub = _api
        .subscribeHubEvents(activePort, credentials: _credentials)
        .listen(
      (payload) {
        if (payload.contains('inbox_updated') ||
            payload.contains('run_updated') ||
            payload.contains('permission_request_updated') ||
            payload.contains('env_request_updated')) {
          unawaited(refreshStatus());
        }
      },
      onError: (_) => _scheduleSseReconnect(),
      onDone: _scheduleSseReconnect,
    );
  }

  void _scheduleSseReconnect() {
    if (_disposed || !isRunning) return;
    _sseReconnectTimer?.cancel();
    _sseReconnectTimer = Timer(const Duration(seconds: 3), _connectHubSse);
  }

  void _stopBackgroundWatchers() {
    _pollTimer?.cancel();
    _pollTimer = null;
    _sseReconnectTimer?.cancel();
    _sseReconnectTimer = null;
    _hubEventsSub?.cancel();
    _hubEventsSub = null;
  }

  Future<bool> openAgent() => _openLocalRoute('/');
  Future<bool> openHub() => _openLocalRoute('/#/hub');
  Future<bool> openHubInbox() => _openLocalRoute('/#/hub/ops');

  Future<bool> openPublicUrl() async {
    final origins = _statusInfo?.publicOrigins.isNotEmpty == true
        ? _statusInfo!.publicOrigins
        : _config.publicOrigins;
    if (origins.isEmpty) return false;
    final uri = Uri.tryParse(origins.first);
    if (uri == null) return false;
    return _urlLauncher(uri);
  }

  Future<bool> _openLocalRoute(String nextPath) async {
    final port = activePort;
    final creds = _credentials;
    if (creds != null) {
      final token = await _api.issueBootstrapToken(port, credentials: creds);
      if (token != null && token.isNotEmpty) {
        final uri = Uri(
          scheme: 'http',
          host: '127.0.0.1',
          port: port,
          path: '/api/auth/bootstrap',
          queryParameters: {'token': token, 'next': nextPath},
        );
        return _urlLauncher(uri);
      }
    }
    final fallback = Uri.parse('http://127.0.0.1:$port$nextPath');
    return _urlLauncher(fallback);
  }

  Future<void> openLogsFolder() async {
    await Directory(_paths.logsDir).create(recursive: true);
    await _openDirectory(_paths.logsDir);
  }

  Future<List<String>> saveConfig(
    ServerConfig updated, {
    bool restartIfRunning = false,
  }) async {
    final errors = updated.validate();
    if (errors.isNotEmpty) return errors;

    final previousLaunch = _config.launchAtLogin;
    await _configRepo.save(updated);
    _config = updated;
    if (previousLaunch != updated.launchAtLogin) {
      await _syncOsLaunch(updated.launchAtLogin);
    }
    _notify();

    if (restartIfRunning && isRunning) {
      await restartServer();
    }
    return const [];
  }

  Future<String> generateOperatorSecret() async {
    final secret = await _secretStore.generateAndStore();
    _sessionSecret = secret;
    _secretStatus = await _secretStore.status();
    _notify();
    return secret;
  }

  Future<void> setOperatorSecret(String secret) async {
    await _secretStore.storeSecret(secret);
    _sessionSecret = secret;
    _secretStatus = await _secretStore.status();
    _notify();
  }

  Future<void> clearOperatorSecret() async {
    await _secretStore.clearSecret();
    _sessionSecret = null;
    _secretStatus = await _secretStore.status();
    _notify();
  }

  Future<String?> revealOperatorSecret() async {
    final value = await _secretStore.readSecret();
    if (value != null && value.isNotEmpty) {
      _sessionSecret = value;
    }
    return value;
  }

  Future<JwksTestResult> testCloudflareJwks(String teamDomain) {
    return _api.testCloudflareJwks(teamDomain);
  }

  void clearLogsView() {
    _logs.clear();
    _notify();
  }

  String buildDiagnosticsText() {
    final lines = <String>[
      'status: ${_status.name}',
      'ownership: ${_ownership.name}',
      'pid: ${activePid ?? "n/a"}',
      'version: ${_statusInfo?.version ?? "n/a"}',
      'port: $activePort',
      'exposure: ${_statusInfo?.exposure ?? _config.exposure.wireName}',
      'auth_mode: ${_statusInfo?.authMode ?? _config.auth.mode.wireName}',
      'workspace: ${_statusInfo?.workspaceRoot ?? _config.defaultWorkspace ?? "n/a"}',
      'config_dir: ${_statusInfo?.configDir ?? _paths.configDir}',
      'agent_data_dir: ${_statusInfo?.agentDataDir ?? _paths.dataDir}',
      'hub_data_dir: ${_statusInfo?.hubDataDir ?? _paths.hubDataDir}',
      'agent_vault: ${_statusInfo?.agentVaultMode ?? "n/a"}',
      'hub_vault: ${_statusInfo?.hubVaultMode ?? "n/a"}',
      'logs_dir: ${_paths.logsDir}',
      if (_lastError != null) 'last_error: $_lastError',
    ];
    return lines.join('\n');
  }

  Future<void> handleAppQuit() async {
    _stopBackgroundWatchers();
    if (_ownership == DaemonOwnership.managed &&
        _config.quitBehavior == QuitBehavior.stopServer) {
      await stopServer();
    } else {
      _cleanupProcessHandles();
    }
    await _closeLogSink();
  }

  Future<void> _syncOsLaunch(bool enabled) async {
    final fn = _onSyncLaunchAtStartup;
    if (fn == null) return;
    try {
      await fn(enabled);
    } catch (err) {
      _appendLog('[desktop] Launch-at-login update skipped: $err');
    }
  }

  void _setError(String message) {
    _stopBackgroundWatchers();
    _cleanupProcessHandles();
    _ownership = DaemonOwnership.none;
    _status = DaemonStatus.error;
    _lastError = message;
    _appendLog('[error] $message');
    _notify();
  }

  String _extractFailureReason(String fallback) {
    for (var i = _logs.length - 1; i >= 0; i--) {
      final line = _logs[i].trim();
      if (line.isEmpty || line.startsWith('[desktop]')) continue;
      final cleaned = line.replaceFirst(RegExp(r'^Error:\s*'), '').trim();
      if (cleaned.isNotEmpty) {
        return cleaned.length > 140 ? '${cleaned.substring(0, 140)}…' : cleaned;
      }
    }
    return fallback;
  }

  void _appendLog(String line) {
    if (_disposed) return;
    _logs.add(line);
    if (_logs.length > _maxLogLines) {
      _logs.removeRange(0, _logs.length - _maxLogLines);
    }
    _logSink?.writeln(line);
    _notify();
  }

  Future<void> _ensureLogSink() async {
    if (_logSink != null) return;
    final dir = Directory(_paths.logsDir);
    await dir.create(recursive: true);
    final logFile = File(_paths.daemonLogPath);
    if (await logFile.exists()) {
      final stat = await logFile.stat();
      if (stat.size > _maxLogFileBytes) {
        final prev = File(p.join(_paths.logsDir, 'daemon.log.1'));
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
      await sink.flush();
      await sink.close();
    }
  }

  void _cleanupProcessHandles() {
    unawaited(_stdoutSub?.cancel());
    unawaited(_stderrSub?.cancel());
    _stdoutSub = null;
    _stderrSub = null;
    _managedProcess = null;
  }

  void _notify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _stopBackgroundWatchers();
    _cleanupProcessHandles();
    unawaited(_closeLogSink());
    _api.close();
    super.dispose();
  }
}
