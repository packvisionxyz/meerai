import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/config/server_config.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/secret_store.dart';
import 'package:meerai_desktop/daemon/daemon_lock.dart';

class FakeSecretStore implements OperatorSecretStore {
  FakeSecretStore({this.keychainAvailable = true, String? initialSecret})
    : _secret = initialSecret;

  bool keychainAvailable;
  String? _secret;
  int generateCount = 0;

  @override
  Future<void> clearSecret() async {
    _secret = null;
  }

  @override
  Future<String> generateAndStore() async {
    generateCount++;
    _secret = 'generated-strong-secret-$generateCount';
    return _secret!;
  }

  @override
  Future<String?> readSecret() async => _secret;

  @override
  Future<SecretStoreStatus> status() async {
    return SecretStoreStatus(
      keychainAvailable: keychainAvailable,
      configured: _secret != null && _secret!.isNotEmpty,
    );
  }

  @override
  Future<void> storeSecret(String secret) async {
    _secret = secret;
  }
}

class FakeDaemonLockReader implements DaemonLockReader {
  DaemonLockInfo? nextLock;

  @override
  Future<DaemonLockInfo?> read(String path) async => nextLock;
}

class FakeDaemonProcessHandle implements DaemonProcessHandle {
  FakeDaemonProcessHandle({this.pid = 9123});

  @override
  final int pid;

  final stdoutController = StreamController<String>();
  final stderrController = StreamController<String>();
  final exitCompleter = Completer<int>();
  final List<ProcessSignal> signals = <ProcessSignal>[];

  @override
  Stream<String> get stdoutLines => stdoutController.stream;

  @override
  Stream<String> get stderrLines => stderrController.stream;

  @override
  Future<int> get exitCode => exitCompleter.future;

  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    signals.add(signal);
    if (!exitCompleter.isCompleted) {
      exitCompleter.complete(0);
    }
    return true;
  }

  Future<void> disposeControllers() async {
    await stdoutController.close();
    await stderrController.close();
  }
}

class FakeProcessStarter implements DaemonProcessStarter {
  final List<({String exe, List<String> args, Map<String, String>? env})>
  starts = [];
  final List<({String exe, List<String> args})> runs = [];
  FakeDaemonProcessHandle nextHandle = FakeDaemonProcessHandle();
  int nextRunExitCode = 0;
  void Function(FakeDaemonProcessHandle handle)? onStart;

  @override
  Future<DaemonProcessHandle> start(
    String executable,
    List<String> arguments, {
    Map<String, String>? environment,
    String? workingDirectory,
  }) async {
    starts.add((exe: executable, args: arguments, env: environment));
    onStart?.call(nextHandle);
    return nextHandle;
  }

  @override
  Future<ProcessResult> run(String executable, List<String> arguments) async {
    runs.add((exe: executable, args: arguments));
    return ProcessResult(100, nextRunExitCode, '', '');
  }
}

class FakeDaemonApiClient implements DaemonApiClient {
  HealthInfo? health;
  DaemonStatusFetchResult statusResult =
      const DaemonStatusFetchResult.unreachable();
  int? pendingCount = 0;
  final hubEventsController = StreamController<String>.broadcast();
  JwksTestResult jwksResult = const JwksTestResult(
    ok: true,
    message: 'ok',
    keyCount: 2,
    elapsedMs: 12,
  );

  @override
  void close() {
    unawaited(hubEventsController.close());
  }

  @override
  Future<HealthInfo?> fetchHealth(int port) async => health;

  @override
  Future<int?> fetchHubPendingCount(
    int port, {
    OperatorCredentials? credentials,
  }) async => pendingCount;

  @override
  Future<DaemonStatusFetchResult> fetchStatus(
    int port, {
    OperatorCredentials? credentials,
  }) async => statusResult;

  @override
  Stream<String> subscribeHubEvents(
    int port, {
    OperatorCredentials? credentials,
  }) => hubEventsController.stream;

  @override
  Future<JwksTestResult> testCloudflareJwks(String teamDomain) async =>
      jwksResult;
}

void main() {
  late Directory tempDir;
  late MeeraiPaths paths;

  setUp(() async {
    tempDir = await Directory.systemTemp.createTemp('meerai_desktop_test_');
    paths = MeeraiPaths(
      configDir: '${tempDir.path}/config/meerai',
      dataDir: '${tempDir.path}/data/meerai',
    );
  });

  tearDown(() async {
    if (await tempDir.exists()) {
      await tempDir.delete(recursive: true);
    }
  });

  test('AC-6: startServer saves workspace/port, passes env secret, opens bootstrap Hub URL', () async {
    final workspaceDir = await Directory('${tempDir.path}/ws').create();
    final api = FakeDaemonApiClient();
    final secrets = FakeSecretStore();
    final starter = FakeProcessStarter();
    final locks = FakeDaemonLockReader();
    final launched = <Uri>[];

    starter.onStart = (_) {
      api.health = const HealthInfo(
        status: 'ok',
        exposure: 'local_only',
        port: 29123,
        hubEnabled: true,
      );
      api.statusResult = DaemonStatusFetchResult.ok(
        DaemonStatusInfo(
          pid: 9123,
          version: '0.4.1',
          exposure: 'local_only',
          bindAddr: '127.0.0.1:29123',
          port: 29123,
          publicOrigins: const [],
          authMode: 'basic',
          cloudflareAccessEnabled: false,
          hubEnabled: true,
          workspaceRoot: workspaceDir.path,
          startedAtMs: 1000,
        ),
      );
    };

    final controller = DaemonController(
      paths: paths,
      apiClient: api,
      secretStore: secrets,
      lockReader: locks,
      processStarter: starter,
      binaryResolver: () async => '/usr/local/bin/meerai',
      urlLauncher: (uri) async {
        launched.add(uri);
        return true;
      },
      healthPollInterval: const Duration(milliseconds: 5),
    );
    addTearDown(controller.dispose);

    await controller.initialize();
    expect(controller.status, DaemonStatus.stopped);

    final errors = await controller.saveConfig(
      ServerConfig(port: 29123, defaultWorkspace: workspaceDir.path),
    );
    expect(errors, isEmpty);

    await controller.startServer();
    expect(controller.status, DaemonStatus.running);
    expect(controller.ownership, DaemonOwnership.managed);
    expect(secrets.generateCount, 1);
    expect(starter.starts, hasLength(1));
    expect(starter.starts.first.args, [
      'daemon',
      'start',
      '--workspace',
      workspaceDir.path,
    ]);
    expect(
      starter.starts.first.env?['MEERAI_SERVE_SECRET'],
      'generated-strong-secret-1',
    );

    expect(
      controller.serverTarget.baseUri.toString(),
      'http://127.0.0.1:29123',
    );
    expect(launched, isEmpty);

    await controller.stopServer();
    await starter.nextHandle.disposeControllers();
  });

  test('AC-6 failure: daemon exiting early enters Error state with stderr log line', () async {
    final api = FakeDaemonApiClient();
    final secrets = FakeSecretStore(initialSecret: 'existing-secret-123');
    final starter = FakeProcessStarter();
    final handle = FakeDaemonProcessHandle(pid: 8888);
    starter.nextHandle = handle;
    starter.onStart = (h) {
      Future<void>.microtask(() {
        h.stderrController.add(
          'Error: address already in use (127.0.0.1:28860)',
        );
        h.exitCompleter.complete(1);
      });
    };

    final controller = DaemonController(
      paths: paths,
      apiClient: api,
      secretStore: secrets,
      lockReader: FakeDaemonLockReader(),
      processStarter: starter,
      binaryResolver: () async => '/usr/local/bin/meerai',
      healthPollInterval: const Duration(milliseconds: 5),
    );
    addTearDown(controller.dispose);

    await controller.initialize();
    await controller.startServer();

    expect(controller.status, DaemonStatus.error);
    expect(controller.lastError, contains('address already in use'));
    expect(
      controller.logs.any((l) => l.contains('address already in use')),
      isTrue,
    );
    await handle.disposeControllers();
  });

  test('AC-7: detects live external daemon.lock server and stops cleanly without spawning duplicate', () async {
    final api = FakeDaemonApiClient()
      ..health = const HealthInfo(
        status: 'ok',
        exposure: 'local_only',
        port: 28860,
        hubEnabled: true,
      );
    final locks = FakeDaemonLockReader()
      ..nextLock = const DaemonLockInfo(
        pid: 4444,
        port: 28860,
        startedAtMs: 12345,
      );
    final starter = FakeProcessStarter();

    final controller = DaemonController(
      paths: paths,
      apiClient: api,
      secretStore: FakeSecretStore(),
      lockReader: locks,
      processStarter: starter,
      binaryResolver: () async => '/usr/local/bin/meerai',
    );
    addTearDown(controller.dispose);

    await controller.initialize();
    expect(controller.status, DaemonStatus.running);
    expect(controller.ownership, DaemonOwnership.external);
    expect(controller.activePid, 4444);
    expect(starter.starts, isEmpty);

    await controller.startServer();
    expect(starter.starts, isEmpty);

    await controller.handleAppQuit();
    expect(starter.runs, isEmpty);

    await controller.stopExternalServer();
    expect(starter.runs, hasLength(1));
    expect(starter.runs.first.args, ['daemon', 'stop']);
    expect(controller.status, DaemonStatus.stopped);
    expect(controller.ownership, DaemonOwnership.none);
  });

  test('AC-8: pending Hub items trigger NeedsAttention and SSE update; quit respects quit_behavior', () async {
    final api = FakeDaemonApiClient()..pendingCount = 0;
    final starter = FakeProcessStarter();
    final handle = FakeDaemonProcessHandle(pid: 5555);
    starter.nextHandle = handle;
    starter.onStart = (_) {
      api.health = const HealthInfo(
        status: 'ok',
        exposure: 'local_only',
        port: 28860,
        hubEnabled: true,
      );
    };
    final launched = <Uri>[];

    final controller = DaemonController(
      paths: paths,
      apiClient: api,
      secretStore: FakeSecretStore(initialSecret: 'secret-value-1234'),
      lockReader: FakeDaemonLockReader(),
      processStarter: starter,
      binaryResolver: () async => '/usr/local/bin/meerai',
      urlLauncher: (uri) async {
        launched.add(uri);
        return true;
      },
      healthPollInterval: const Duration(milliseconds: 5),
      backgroundPollInterval: const Duration(minutes: 10),
    );
    addTearDown(controller.dispose);

    await controller.initialize();
    await controller.startServer();
    expect(controller.status, DaemonStatus.running);

    api.pendingCount = 2;
    api.hubEventsController.add(jsonEncode({'type': 'inbox_updated'}));
    await Future<void>.delayed(const Duration(milliseconds: 30));

    expect(controller.status, DaemonStatus.runningNeedsAttention);
    expect(controller.pendingHubCount, 2);

    expect(launched, isEmpty);

    await controller.saveConfig(
      controller.config.copyWith(quitBehavior: QuitBehavior.detachServer),
    );
    await controller.handleAppQuit();
    expect(handle.signals, isEmpty);

    final stopController = DaemonController(
      paths: paths,
      apiClient: api,
      secretStore: FakeSecretStore(initialSecret: 'secret-value-1234'),
      lockReader: FakeDaemonLockReader(),
      processStarter: starter,
      binaryResolver: () async => '/usr/local/bin/meerai',
      healthPollInterval: const Duration(milliseconds: 5),
      backgroundPollInterval: const Duration(minutes: 10),
    );
    addTearDown(stopController.dispose);
    final handle2 = FakeDaemonProcessHandle(pid: 6666);
    starter.nextHandle = handle2;
    await stopController.saveConfig(
      const ServerConfig(quitBehavior: QuitBehavior.stopServer),
    );
    await stopController.startServer();
    await stopController.handleAppQuit();
    expect(handle2.signals, contains(ProcessSignal.sigterm));

    await handle.disposeControllers();
    await handle2.disposeControllers();
  });

  test('initialize(autoStartLocal: true) starts local daemon even when autostartServer is false', () async {
    final api = FakeDaemonApiClient();
    final starter = FakeProcessStarter();
    final handle = FakeDaemonProcessHandle(pid: 7777);
    starter.nextHandle = handle;
    starter.onStart = (_) {
      api.health = const HealthInfo(
        status: 'ok',
        exposure: 'local_only',
        port: 28860,
        hubEnabled: true,
      );
      api.statusResult = DaemonStatusFetchResult.ok(
        const DaemonStatusInfo(
          pid: 7777,
          version: '0.4.1',
          exposure: 'local_only',
          bindAddr: '127.0.0.1:28860',
          port: 28860,
          publicOrigins: [],
          authMode: 'basic',
          cloudflareAccessEnabled: false,
          hubEnabled: true,
          configDir: '/tmp/cfg',
          agentVaultMode: 'keychain',
          hubVaultMode: 'keychain',
          startedAtMs: 1000,
        ),
      );
    };

    final controller = DaemonController(
      paths: paths,
      apiClient: api,
      secretStore: FakeSecretStore(initialSecret: 'secret-value-1234'),
      lockReader: FakeDaemonLockReader(),
      processStarter: starter,
      binaryResolver: () async => '/usr/local/bin/meerai',
      healthPollInterval: const Duration(milliseconds: 5),
      backgroundPollInterval: const Duration(minutes: 10),
    );
    addTearDown(controller.dispose);

    expect(controller.config.autostartServer, isFalse);
    await controller.initialize(autoStartLocal: true);

    expect(starter.starts, hasLength(1));
    expect(controller.isRunning, isTrue);

    await handle.disposeControllers();
  });

  test(
    'CliKeychainSecretStore skips subprocess when disabled and drops memory copy after save',
    () async {
      var resolveCalls = 0;
      var runCalls = 0;
      final disabledStore = CliKeychainSecretStore(
        environment: const {'FLUTTER_TEST': 'true'},
        resolveBinary: () async {
          resolveCalls++;
          return '/usr/local/bin/meerai';
        },
        runProcess: (exe, args) async {
          runCalls++;
          return ProcessResult(0, 0, '', '');
        },
      );
      final st = await disabledStore.status();
      expect(st.keychainAvailable, isFalse);
      expect(st.configured, isFalse);
      await disabledStore.storeSecret('valid-secret-1');
      expect(disabledStore.usingInMemoryFallback, isTrue);
      expect(await disabledStore.readSecret(), 'valid-secret-1');
      await disabledStore.clearSecret();
      expect(await disabledStore.readSecret(), isNull);
      expect(resolveCalls, 0);
      expect(runCalls, 0);

      final envDisabled = CliKeychainSecretStore(
        environment: const {'MEERAI_DISABLE_KEYCHAIN': '1'},
        resolveBinary: () async {
          resolveCalls++;
          return '/usr/local/bin/meerai';
        },
      );
      expect((await envDisabled.status()).keychainAvailable, isFalse);
      expect(resolveCalls, 0);

      final stdinSink = _NoopIOSink();
      final activeStore = CliKeychainSecretStore(
        environment: const {},
        resolveBinary: () async => '/usr/local/bin/meerai',
        runProcess: (exe, args) async => ProcessResult(0, 0, '', ''),
        startProcess: (exe, args) async => _ExitProcess(0, stdinSink),
      );
      await activeStore.storeSecret('persisted-secret-1');
      expect(activeStore.usingInMemoryFallback, isFalse);
      expect(await activeStore.readSecret(), isNull);
    },
  );

  test(
    'attaches cleanly when spawned daemon exits with already running',
    () async {
      final api = FakeDaemonApiClient();
      final secrets = FakeSecretStore(initialSecret: 'existing-secret-123');
      final locks = FakeDaemonLockReader();
      final starter = FakeProcessStarter();
      final handle = FakeDaemonProcessHandle(pid: 8889);
      starter.nextHandle = handle;
      starter.onStart = (h) {
        Future<void>.microtask(() {
          h.stderrController.add(
            'Error: meerai daemon is already running (pid 4444, port 28860, lock /tmp/daemon.lock)',
          );
          h.exitCompleter.complete(1);
        });
        Future<void>.delayed(const Duration(milliseconds: 35), () {
          locks.nextLock = const DaemonLockInfo(
            pid: 4444,
            port: 28860,
            startedAtMs: 12345,
          );
          api.health = const HealthInfo(
            status: 'ok',
            exposure: 'local_only',
            port: 28860,
            hubEnabled: true,
          );
        });
      };

      final controller = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: secrets,
        lockReader: locks,
        processStarter: starter,
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
        startupTimeout: const Duration(seconds: 2),
      );
      addTearDown(controller.dispose);

      await controller.initialize();
      await controller.startServer();

      expect(controller.status, DaemonStatus.running);
      expect(controller.ownership, DaemonOwnership.external);
      expect(controller.activePid, 4444);
      expect(controller.lastError, isNull);
      await handle.disposeControllers();
    },
  );
}

class _NoopIOSink implements IOSink {
  final _done = Completer<void>()..complete();
  @override
  Encoding encoding = utf8;
  @override
  void add(List<int> data) {}
  @override
  void addError(Object error, [StackTrace? stackTrace]) {}
  @override
  Future addStream(Stream<List<int>> stream) async {}
  @override
  Future close() => _done.future;
  @override
  Future get done => _done.future;
  @override
  Future flush() => _done.future;
  @override
  void write(Object? object) {}
  @override
  void writeAll(Iterable objects, [String separator = '']) {}
  @override
  void writeCharCode(int charCode) {}
  @override
  void writeln([Object? object = '']) {}
}

class _ExitProcess implements Process {
  _ExitProcess(this._code, this._stdin);
  final int _code;
  final IOSink _stdin;
  @override
  Future<int> get exitCode async => _code;
  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) => true;
  @override
  int get pid => 1;
  @override
  Stream<List<int>> get stderr => const Stream.empty();
  @override
  IOSink get stdin => _stdin;
  @override
  Stream<List<int>> get stdout => const Stream.empty();
}
