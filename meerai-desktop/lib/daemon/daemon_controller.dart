import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path/path.dart' as p;
import 'package:url_launcher/url_launcher.dart';

import '../api/server_target.dart';
import '../config/meerai_paths.dart';
import '../config/server_config.dart';
import '../utils/coalesced_refresh.dart';
import 'binary_locator.dart';
import 'daemon_client.dart';
import 'secret_store.dart';
import 'daemon_lock.dart';

enum DaemonStatus { stopped, starting, running, runningNeedsAttention, error }

enum DaemonOwnership { none, managed, external }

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
    DaemonLockReader? lockReader,
    DaemonProcessStarter? processStarter,
    Future<String?> Function()? binaryResolver,
    UrlLauncherCallback? urlLauncher,
    OpenDirectoryCallback? openDirectory,
    LaunchAtStartupSync? syncLaunchAtStartup,
    this.startupTimeout = const Duration(seconds: 30),
    this.healthPollInterval = const Duration(milliseconds: 150),
    this.backgroundPollInterval = const Duration(seconds: 10),
  }) : _paths = paths ?? MeeraiPaths.resolve(),
       _api = apiClient ?? HttpDaemonApiClient(),
       _lockReader = lockReader ?? const FileDaemonLockReader(),
       _starter = processStarter ?? const SystemDaemonProcessStarter(),
       _binaryResolver = binaryResolver ?? MeeraiBinaryLocator.resolve,
       _urlLauncher = urlLauncher ?? _defaultLaunchUrl,
       _openDirectory = openDirectory ?? _defaultOpenDirectory,
       _onSyncLaunchAtStartup = syncLaunchAtStartup {
    _configRepo =
        configRepository ?? ServerConfigRepository(_paths.serverConfigPath);
    _secretStore =
        secretStore ??
        createDefaultOperatorSecretStore(resolveBinary: _resolveBinaryCached);
  }

  static const int _maxLogLines = 500;
  static const int _maxLogFileBytes = 5 * 1024 * 1024;

  final MeeraiPaths _paths;
  late final ServerConfigRepository _configRepo;
  final DaemonApiClient _api;
  late final OperatorSecretStore _secretStore;
  final DaemonLockReader _lockReader;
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
  DaemonLockInfo? _externalLock;
  SecretStoreStatus _secretStatus = const SecretStoreStatus(
    keychainAvailable: false,
    configured: false,
  );
  String? _sessionSecret;
  String? _lastError;
  String? _configLoadError;
  String? _authError;
  String? _remoteTargetError;
  String? _remoteSecurityWarning;
  String? _binaryPath;
  int _pendingHubCount = 0;
  int _hubPendingEpoch = 0;
  final List<String> _logs = <String>[];
  final List<String> _launchLogs = <String>[];

  DaemonProcessHandle? _managedProcess;
  StreamSubscription<String>? _stdoutSub;
  StreamSubscription<String>? _stderrSub;
  StreamSubscription<String>? _hubEventsSub;
  Timer? _pollTimer;
  Timer? _sseReconnectTimer;
  final CoalescedRefresh _sseRefresh = CoalescedRefresh();
  IOSink? _logSink;
  bool _disposed = false;
  bool _initializing = false;
  bool _configLoadFailed = false;
  bool _stoppingManaged = false;
  bool _transitionInProgress = false;

  MeeraiPaths get paths => _paths;
  ServerConfig get config => _config;
  DaemonStatus get status => _status;
  DaemonOwnership get ownership => _ownership;
  DaemonStatusInfo? get statusInfo => _statusInfo;
  DaemonLockInfo? get externalLock => _externalLock;
  SecretStoreStatus get secretStatus => _secretStatus;
  String? get lastError => _lastError;
  String? get configLoadError => _configLoadError;
  String? get authError => _authError;
  bool get isConfigLoadFailed => _configLoadFailed;
  String? get remoteTargetError => _remoteTargetError;
  String? get remoteSecurityWarning => _remoteSecurityWarning;
  String? get binaryPath => _binaryPath;
  int get pendingHubCount => _pendingHubCount;

  void syncHubPendingCount(int count) {
    if (!isRunning) return;
    _hubPendingEpoch++;
    final nextStatus = count > 0
        ? DaemonStatus.runningNeedsAttention
        : DaemonStatus.running;
    if (_pendingHubCount == count && _status == nextStatus) return;
    _pendingHubCount = count;
    _status = nextStatus;
    _notify();
  }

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

  int? get activePid =>
      _statusInfo?.pid ?? _managedProcess?.pid ?? _externalLock?.pid;

  bool get isInitializing => _initializing;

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

  ServerTarget get localServerTarget => ServerTarget.local(
    port: activePort,
    username: _config.effectiveUsername,
    secret: _sessionSecret,
  );

  String? _remoteServerUrl;
  String? _remoteBearerToken;

  String? get remoteServerUrl => _remoteServerUrl;
  bool get hasRemoteTarget =>
      _remoteServerUrl != null && _remoteServerUrl!.trim().isNotEmpty;

  void setRemoteTarget({String? url, String? bearerToken}) {
    final normalizedUrl = url?.trim().isEmpty ?? true ? null : url!.trim();
    final normalizedToken = bearerToken?.trim().isEmpty ?? true
        ? null
        : bearerToken!.trim();
    _remoteServerUrl = normalizedUrl;
    _remoteBearerToken = normalizedToken;
    _remoteTargetError = null;
    _remoteSecurityWarning = null;
    if (normalizedUrl != null) {
      try {
        final target = ServerTarget.remote(
          url: normalizedUrl,
          bearerToken: normalizedToken,
        );
        _remoteSecurityWarning = target.securityWarning;
        if (_remoteSecurityWarning != null) {
          _appendLog('[desktop] $_remoteSecurityWarning');
        }
      } catch (err) {
        _remoteTargetError = 'Invalid remote server URL: $err';
        _lastError = _remoteTargetError;
        _appendLog('[error] $_remoteTargetError');
      }
    }
    _notify();
  }

  ServerTarget? get validServerTarget {
    if (!hasRemoteTarget) return localServerTarget;
    try {
      return ServerTarget.remote(
        url: _remoteServerUrl!,
        bearerToken: _remoteBearerToken,
      );
    } catch (_) {
      return null;
    }
  }

  ServerTarget get serverTarget {
    if (!hasRemoteTarget) return localServerTarget;
    return ServerTarget.remote(
      url: _remoteServerUrl!,
      bearerToken: _remoteBearerToken,
    );
  }

  ({String? hostHeader, String? connectHost}) _probeTargetForConfig(
    ServerConfig cfg,
  ) {
    if (cfg.exposure != ExposureMode.remoteServer) {
      return (hostHeader: null, connectHost: null);
    }
    final rawBind = cfg.bindAddr?.trim();
    final connectHost =
        (rawBind == null ||
            rawBind.isEmpty ||
            rawBind == '0.0.0.0' ||
            rawBind == '::' ||
            rawBind == '[::]')
        ? '127.0.0.1'
        : rawBind;
    String? hostHeader;
    for (final origin in cfg.publicOrigins) {
      final uri = Uri.tryParse(origin.trim());
      if (uri == null || uri.host.isEmpty) continue;
      final hasExplicitPort =
          uri.hasPort &&
          ((uri.scheme == 'http' && uri.port != 80) ||
              (uri.scheme == 'https' && uri.port != 443));
      final formattedHost = uri.host.contains(':') && !uri.host.startsWith('[')
          ? '[${uri.host}]'
          : uri.host;
      hostHeader = hasExplicitPort
          ? '$formattedHost:${uri.port}'
          : formattedHost;
      break;
    }
    return (hostHeader: hostHeader, connectHost: connectHost);
  }

  Future<DaemonHealthFetchResult> _probeHealth(int port) async {
    final api = _api;
    if (api is HttpDaemonApiClient) {
      final probe = _probeTargetForConfig(_config);
      return api.fetchHealthResult(
        port,
        hostHeader: probe.hostHeader,
        connectHost: probe.connectHost,
      );
    }
    final health = await api.fetchHealth(port);
    if (health == null) {
      return const DaemonHealthFetchResult.unreachable();
    }
    return DaemonHealthFetchResult.ok(health);
  }

  Future<DaemonStatusFetchResult> _probeStatus(int port) {
    final api = _api;
    if (api is HttpDaemonApiClient) {
      final probe = _probeTargetForConfig(_config);
      return api.fetchStatus(
        port,
        credentials: _credentials,
        hostHeader: probe.hostHeader,
        connectHost: probe.connectHost,
      );
    }
    return api.fetchStatus(port, credentials: _credentials);
  }

  Future<int?> _probeHubPendingCount(int port) {
    final api = _api;
    if (api is HttpDaemonApiClient) {
      final probe = _probeTargetForConfig(_config);
      return api.fetchHubPendingCount(
        port,
        credentials: _credentials,
        hostHeader: probe.hostHeader,
        connectHost: probe.connectHost,
      );
    }
    return api.fetchHubPendingCount(port, credentials: _credentials);
  }

  Stream<String> _openHubEvents(int port) {
    final api = _api;
    if (api is HttpDaemonApiClient) {
      final probe = _probeTargetForConfig(_config);
      return api.subscribeHubEvents(
        port,
        credentials: _credentials,
        hostHeader: probe.hostHeader,
        connectHost: probe.connectHost,
      );
    }
    return api.subscribeHubEvents(port, credentials: _credentials);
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

  Future<void> initialize({bool autoStartLocal = false}) async {
    _initializing = true;
    try {
      await _resolveBinaryCached();
      try {
        final loaded = await _configRepo.load();
        if (loaded != null) {
          _config = loaded;
        }
        _configLoadFailed = false;
        _configLoadError = null;
      } catch (err) {
        _configLoadFailed = true;
        _configLoadError = 'Failed to load server.yml: $err';
        _lastError = _configLoadError;
        _status = DaemonStatus.error;
        _appendLog('[desktop] $_configLoadError');
      }

      await _syncOsLaunch(_config.launchAtLogin);
      _secretStatus = await _secretStore.status();
      _sessionSecret = await _secretStore.readSecret();

      if (_configLoadFailed) {
        return;
      }

      if (hasRemoteTarget) {
        await refreshStatus();
        return;
      }

      final attached = await _detectAndAttachExternal();
      final shouldStart =
          autoStartLocal && _config.exposure != ExposureMode.remoteServer ||
          _config.autostartServer;
      if (!attached && shouldStart) {
        await startServer();
      }
    } finally {
      _initializing = false;
      _notify();
    }
  }

  Future<bool> _detectAndAttachExternal() async {
    final lock = await _lockReader.read(_paths.daemonLockPath);
    if (lock == null || lock.port <= 0) {
      return false;
    }
    final healthResult = await _probeHealth(lock.port);
    if (healthResult.kind == DaemonHealthFetchKind.unauthorized) {
      _externalLock = lock;
      _ownership = DaemonOwnership.external;
      _authError = 'Daemon rejected authentication (HTTP 401). Check operator credentials.';
      _lastError = _authError;
      _status = DaemonStatus.error;
      _appendLog('[error] $_authError');
      return true;
    }
    final health = healthResult.health;
    if (health == null || !health.isHealthy) {
      return false;
    }
    _externalLock = lock;
    _ownership = DaemonOwnership.external;
    _authError = null;
    _lastError = null;
    _status = DaemonStatus.running;
    await _refreshRuntimeStatus();
    if (_authError == null) {
      _startBackgroundWatchers();
    }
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
      if (_configLoadFailed) {
        _setError(
          _configLoadError ?? 'server.yml failed to parse. Fix or replace server.yml before starting.',
        );
        return;
      }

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
          'meerai executable not found. Reinstall Meerai or verify that the bundled meerai executable is present.',
        );
        return;
      }

      final credError = await _prepareSecretForStart();
      if (credError != null) {
        _setError(credError);
        return;
      }

      _lastError = null;
      _authError = null;
      _externalLock = null;
      _statusInfo = null;
      _pendingHubCount = 0;
      _launchLogs.clear();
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
        if (Platform.isLinux &&
            Platform.environment.containsKey('MEERAI_ORIG_LD_LIBRARY_PATH'))
          'LD_LIBRARY_PATH':
              Platform.environment['MEERAI_ORIG_LD_LIBRARY_PATH'] ?? '',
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
        (line) => _appendLog(line, fromLaunch: true),
        onError: (_) {},
      );
      _stderrSub = proc.stderrLines.listen(
        (line) => _appendLog(line, fromLaunch: true),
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
          final reason = _extractFailureReason(
            'meerai daemon exited with status $earlyExitCode',
          );
          _cleanupProcessHandles();
          if (reason.contains('meerai daemon is already running')) {
            while (DateTime.now().isBefore(deadline)) {
              if (await _detectAndAttachExternal()) {
                _notify();
                return;
              }
              await Future<void>.delayed(healthPollInterval);
            }
          }
          _setError(reason);
          return;
        }
        final healthResult = await _probeHealth(_config.port);
        if (healthResult.kind == DaemonHealthFetchKind.unauthorized) {
          _authError = 'Daemon rejected authentication (HTTP 401). Check operator credentials.';
          _lastError = _authError;
          _status = DaemonStatus.error;
          _appendLog('[error] $_authError');
          if (_ownership == DaemonOwnership.managed) {
            await _killManagedProcess();
          }
          _notify();
          return;
        }
        final health = healthResult.health;
        if (health != null && health.isHealthy) {
          _status = DaemonStatus.running;
          _authError = null;
          _lastError = null;
          await _refreshRuntimeStatus();
          if (_authError == null) {
            _startBackgroundWatchers();
          }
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
    if (_transitionInProgress && _status == DaemonStatus.starting) {
      return;
    }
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
    _hubPendingEpoch++;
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
    final signaled = proc.kill(ProcessSignal.sigterm);
    if (Platform.isWindows) {
      if (signaled) {
        try {
          await proc.exitCode.timeout(const Duration(seconds: 5));
          return;
        } catch (_) {}
      }
      try {
        await _starter.run('taskkill', ['/F', '/T', '/PID', '${proc.pid}']);
      } catch (_) {}
      try {
        await proc.exitCode.timeout(const Duration(seconds: 2));
      } catch (_) {}
      return;
    }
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
    final pendingEpoch = _hubPendingEpoch;
    final healthResult = await _probeHealth(port);
    if (healthResult.kind == DaemonHealthFetchKind.unauthorized) {
      _stopBackgroundWatchers();
      _authError = 'Daemon rejected authentication (HTTP 401). Check operator credentials.';
      _lastError = _authError;
      _status = DaemonStatus.error;
      _appendLog('[error] $_authError');
      return;
    }
    final health = healthResult.health;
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

    final statusResult = await _probeStatus(port);
    if (statusResult.kind == DaemonStatusFetchKind.unauthorized) {
      _stopBackgroundWatchers();
      _authError = 'Authentication failed (HTTP 401). Check your operator password or token.';
      _lastError = _authError;
      _status = DaemonStatus.error;
      _appendLog('[error] $_authError');
      return;
    }
    if (statusResult.kind == DaemonStatusFetchKind.ok) {
      _statusInfo = statusResult.status;
      if (_authError != null) {
        if (_lastError == _authError) {
          _lastError = null;
        }
        _authError = null;
      }
    }

    final pending = await _probeHubPendingCount(port);
    if (_disposed || !isRunning || pendingEpoch != _hubPendingEpoch) {
      return;
    }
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
    if (_disposed) return;
    _stopBackgroundWatchers();
    _pollTimer = Timer.periodic(backgroundPollInterval, (_) {
      unawaited(refreshStatus());
    });
    _connectHubSse();
  }

  void _connectHubSse() {
    _hubEventsSub?.cancel();
    _sseReconnectTimer?.cancel();
    if (_disposed || !isRunning) return;

    _hubEventsSub = _openHubEvents(activePort).listen(
      (payload) {
        if (payload.contains('inbox_updated') ||
            payload.contains('run_updated') ||
            payload.contains('resync_required') ||
            payload.contains('workspace_removed') ||
            payload.contains('notification_added')) {
          unawaited(_scheduleSseRefresh());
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

  Future<void> _scheduleSseRefresh() {
    return _sseRefresh.trigger(
      () async {
        if (_disposed || !isRunning) return;
        await refreshStatus();
      },
      shouldContinue: () => !_disposed && isRunning,
    );
  }

  void _stopBackgroundWatchers() {
    _pollTimer?.cancel();
    _pollTimer = null;
    _sseReconnectTimer?.cancel();
    _sseReconnectTimer = null;
    _sseRefresh.reset();
    _hubEventsSub?.cancel();
    _hubEventsSub = null;
  }

  Future<bool> openPublicUrl() async {
    final origins = _statusInfo?.publicOrigins.isNotEmpty == true
        ? _statusInfo!.publicOrigins
        : _config.publicOrigins;
    if (origins.isEmpty) return false;
    final uri = Uri.tryParse(origins.first);
    if (uri == null) return false;
    return _urlLauncher(uri);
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
    _configLoadFailed = false;
    _configLoadError = null;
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
    for (var i = _launchLogs.length - 1; i >= 0; i--) {
      final line = _launchLogs[i].trim();
      if (line.isEmpty || line.startsWith('[desktop]')) continue;
      final cleaned = line.replaceFirst(RegExp(r'^Error:\s*'), '').trim();
      if (cleaned.isNotEmpty) {
        return cleaned.length > 140 ? '${cleaned.substring(0, 140)}…' : cleaned;
      }
    }
    return fallback;
  }

  void _appendLog(String line, {bool fromLaunch = false}) {
    if (_disposed) return;
    _logs.add(line);
    if (_logs.length > _maxLogLines) {
      _logs.removeRange(0, _logs.length - _maxLogLines);
    }
    if (fromLaunch) {
      _launchLogs.add(line);
      if (_launchLogs.length > _maxLogLines) {
        _launchLogs.removeRange(0, _launchLogs.length - _maxLogLines);
      }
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
      try {
        await sink.flush();
      } catch (_) {}
      try {
        await sink.close();
      } catch (_) {}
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
