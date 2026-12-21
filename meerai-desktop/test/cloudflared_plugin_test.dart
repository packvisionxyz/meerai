import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/config/server_config.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/secret_store.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_locator.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_plugin.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_snippets.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_token_store.dart';
import 'package:meerai_desktop/plugins/desktop_plugin.dart';
import 'package:meerai_desktop/plugins/plugin_manager.dart';

import 'daemon_controller_test.dart';

class _FakePluginTokenStore implements PluginSecretStore {
  _FakePluginTokenStore();

  final bool keychainAvailable = true;
  String? _token;
  int statusCalls = 0;
  int readCalls = 0;

  @override
  Future<void> clearSecret() async {
    _token = null;
  }

  @override
  Future<String?> readSecret() async {
    readCalls++;
    return _token;
  }

  @override
  Future<SecretStoreStatus> status() async {
    statusCalls++;
    return SecretStoreStatus(
      keychainAvailable: keychainAvailable,
      configured: _token != null && _token!.isNotEmpty,
    );
  }

  @override
  Future<void> storeSecret(String secret) async {
    final err = validateCloudflaredToken(secret);
    if (err != null) throw FormatException(err);
    _token = secret;
  }
}

Future<({
  Directory tempDir,
  DaemonController daemon,
  FakeDaemonApiClient api,
  FakeProcessStarter daemonStarter,
  FakeProcessStarter pluginStarter,
  _FakePluginTokenStore tokenStore,
  CloudflaredPlugin plugin,
  DesktopPluginManager manager,
  int Function() getLocatorCalls,
  void Function(CloudflaredBinaryInfo?) setNextBinary,
})> _createHarness() async {
  final tempDir =
      await Directory.systemTemp.createTemp('meerai_cloudflared_plugin_');
  final paths = MeeraiPaths(
    configDir: '${tempDir.path}/config/meerai',
    dataDir: '${tempDir.path}/data/meerai',
  );
  final api = FakeDaemonApiClient();
  final daemonStarter = FakeProcessStarter();
  final daemon = DaemonController(
    paths: paths,
    apiClient: api,
    secretStore: FakeSecretStore(),
    lockReader: FakeDaemonLockReader(),
    processStarter: daemonStarter,
    binaryResolver: () async => '/usr/local/bin/meerai',
    healthPollInterval: const Duration(milliseconds: 5),
  );
  await daemon.initialize();

  final pluginStarter = FakeProcessStarter();
  final tokenStore = _FakePluginTokenStore();
  var locatorCalls = 0;
  CloudflaredBinaryInfo? nextBinary = const CloudflaredBinaryInfo(
    path: '/opt/homebrew/bin/cloudflared',
    version: 'cloudflared version 2026.1.0',
  );

  final plugin = CloudflaredPlugin(
    paths: paths,
    processStarter: pluginStarter,
    tokenStore: tokenStore,
    binaryLocator: ({String? configuredPath}) async {
      locatorCalls++;
      return nextBinary;
    },
  );
  final manager = DesktopPluginManager(
    daemon: daemon,
    configRepository: DesktopConfigRepository(paths.desktopConfigPath),
    plugins: [plugin],
  );

  return (
    tempDir: tempDir,
    daemon: daemon,
    api: api,
    daemonStarter: daemonStarter,
    pluginStarter: pluginStarter,
    tokenStore: tokenStore,
    plugin: plugin,
    manager: manager,
    getLocatorCalls: () => locatorCalls,
    setNextBinary: (CloudflaredBinaryInfo? info) => nextBinary = info,
  );
}

void main() {
  test('disabled plugin performs zero probes, tray actions, or diagnostics',
      () async {
    final h = await _createHarness();
    addTearDown(() async {
      h.manager.dispose();
      h.daemon.dispose();
      if (await h.tempDir.exists()) {
        await h.tempDir.delete(recursive: true);
      }
    });

    await h.manager.initialize();

    expect(h.plugin.isEnabled, isFalse);
    expect(h.plugin.runtimeStatus, PluginRuntimeStatus.disabled);
    expect(h.getLocatorCalls(), 0);
    expect(h.tokenStore.statusCalls, 0);
    expect(h.tokenStore.readCalls, 0);
    expect(h.manager.buildEnabledTrayActions(), isEmpty);
    expect(h.manager.buildEnabledDiagnostics(), isEmpty);
  });

  test('enabling plugin probes binary, injects TUNNEL_TOKEN env only, and scrubs logs',
      () async {
    final h = await _createHarness();
    addTearDown(() async {
      await h.manager.handleAppQuit();
      h.manager.dispose();
      h.daemon.dispose();
      if (await h.tempDir.exists()) {
        await h.tempDir.delete(recursive: true);
      }
    });

    await h.manager.initialize();
    await h.manager.setPluginEnabled(DesktopPluginId.cloudflared, true);

    expect(h.plugin.isEnabled, isTrue);
    expect(h.plugin.runtimeStatus, PluginRuntimeStatus.ready);
    expect(h.getLocatorCalls(), 1);
    expect(h.tokenStore.statusCalls, 1);
    expect(h.manager.buildEnabledTrayActions().length, 2);
    expect(
      h.manager.buildEnabledDiagnostics(),
      contains('plugin.cloudflared.enabled: true'),
    );

    await h.plugin.startTunnel(h.daemon);
    expect(h.plugin.runtimeStatus, PluginRuntimeStatus.error);
    expect(h.plugin.lastError, contains('Local only'));

    await h.daemon.generateOperatorSecret();
    await h.daemon.saveConfig(
      const ServerConfig(
        port: 29400,
        exposure: ExposureMode.localTunnel,
        publicOrigins: ['https://hub.example.com'],
      ),
    );

    await h.plugin.startTunnel(h.daemon);
    expect(h.plugin.runtimeStatus, PluginRuntimeStatus.error);
    expect(h.plugin.lastError, contains('No Cloudflare Tunnel token stored'));

    const secretToken = 'eyJhIjoiU0VDUkVUX1RPS0VOIn0=';
    await h.plugin.setToken(secretToken);

    final tunnelProc = FakeDaemonProcessHandle(pid: 8888);
    h.pluginStarter.nextHandle = tunnelProc;
    await h.plugin.startTunnel(h.daemon);

    expect(h.plugin.isRunning, isTrue);
    expect(h.pluginStarter.starts.length, 1);
    final call = h.pluginStarter.starts.single;
    expect(call.exe, '/opt/homebrew/bin/cloudflared');
    expect(call.args, ['tunnel', '--no-autoupdate', 'run']);
    expect(call.args.join(' ').contains(secretToken), isFalse);
    expect(call.env?['TUNNEL_TOKEN'], secretToken);

    tunnelProc.stderrController
        .add('INF Connected with token=$secretToken to edge');
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(h.plugin.logs.any((l) => l.contains(secretToken)), isFalse);
    expect(h.plugin.logs.any((l) => l.contains('[REDACTED]')), isTrue);

    await h.manager.setPluginEnabled(DesktopPluginId.cloudflared, false);
    expect(h.plugin.isEnabled, isFalse);
    expect(h.plugin.isRunning, isFalse);
    expect(h.plugin.runtimeStatus, PluginRuntimeStatus.disabled);
    expect(h.manager.buildEnabledTrayActions(), isEmpty);
    await tunnelProc.disposeControllers();
  });

  test('autoStartWithDaemon follows daemon transitions and configFile passes args',
      () async {
    final h = await _createHarness();
    addTearDown(() async {
      await h.manager.handleAppQuit();
      h.manager.dispose();
      h.daemon.dispose();
      if (await h.tempDir.exists()) {
        await h.tempDir.delete(recursive: true);
      }
    });

    final cfConfigFile = File('${h.tempDir.path}/cf-config.yml');
    await cfConfigFile.writeAsString('tunnel: my-tunnel\n');

    await h.manager.initialize();
    await h.daemon.generateOperatorSecret();
    await h.daemon.saveConfig(
      const ServerConfig(
        port: 28860,
        exposure: ExposureMode.localTunnel,
        publicOrigins: ['https://hub.example.com'],
      ),
    );

    await h.manager.updateConfig(
      DesktopConfig(
        cloudflared: CloudflaredPluginConfig(
          enabled: true,
          runMode: CloudflaredRunMode.configFile,
          configFilePath: cfConfigFile.path,
          tunnelName: 'my-tunnel',
          autoStartWithDaemon: true,
        ),
      ),
    );

    final daemonProc = FakeDaemonProcessHandle(pid: 4444);
    h.daemonStarter.nextHandle = daemonProc;
    final tunnelProc = FakeDaemonProcessHandle(pid: 5555);
    h.pluginStarter.nextHandle = tunnelProc;
    h.api.health = const HealthInfo(
      status: 'ok',
      exposure: 'local_tunnel',
      port: 28860,
      hubEnabled: true,
    );

    await h.daemon.startServer();
    await Future<void>.delayed(const Duration(milliseconds: 25));

    expect(h.plugin.isRunning, isTrue);
    final call = h.pluginStarter.starts.single;
    expect(call.args, [
      'tunnel',
      '--no-autoupdate',
      '--config',
      cfConfigFile.path,
      'run',
      'my-tunnel',
    ]);
    expect(call.env, isNull);

    await h.daemon.stopServer();
    await Future<void>.delayed(const Duration(milliseconds: 25));
    expect(h.plugin.isRunning, isFalse);
    expect(tunnelProc.signals, contains(ProcessSignal.sigterm));

    await daemonProc.disposeControllers();
    await tunnelProc.disposeControllers();
  });

  test('renders ingress YAML and webhook bypass note from ServerConfig', () {
    const serverCfg = ServerConfig(
      port: 29444,
      exposure: ExposureMode.localTunnel,
      publicOrigins: ['https://hub.example.com'],
    );
    expect(cloudflaredCompatibilityWarnings(serverCfg), isEmpty);

    final ingress = buildCloudflaredIngressYaml(serverCfg);
    expect(ingress, contains('hostname: hub.example.com'));
    expect(ingress, contains('service: http://127.0.0.1:29444'));
    expect(ingress, contains('service: http_status:404'));

    final bypass = buildCloudflareWebhookBypassNote(serverCfg);
    expect(bypass, contains('https://hub.example.com/api/hub/hooks/*'));
  });
}
