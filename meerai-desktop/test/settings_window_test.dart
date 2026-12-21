import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_locator.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_plugin.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_token_store.dart';
import 'package:meerai_desktop/plugins/plugin_manager.dart';
import 'package:meerai_desktop/daemon/secret_store.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/settings_window.dart';

import 'daemon_controller_test.dart';

class _TestTokenStore implements PluginSecretStore {
  @override
  Future<void> clearSecret() async {}

  @override
  Future<String?> readSecret() async => null;

  @override
  Future<SecretStoreStatus> status() async =>
      const SecretStoreStatus(keychainAvailable: true, configured: false);

  @override
  Future<void> storeSecret(String secret) async {}
}

void main() {
  testWidgets(
      'renders 4 tabs, picks workspace folder, validates tunnel config, toggles opt-in plugins, and displays logs',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(1024, 760));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    late Directory tempDir;
    late DaemonController controller;
    late DesktopPluginManager pluginManager;
    late FakeDaemonProcessHandle handle;

    await tester.runAsync(() async {
      tempDir = await Directory.systemTemp.createTemp('meerai_widget_test_');
      final paths = MeeraiPaths(
        configDir: '${tempDir.path}/config/meerai',
        dataDir: '${tempDir.path}/data/meerai',
      );
      final api = FakeDaemonApiClient();
      final starter = FakeProcessStarter();
      handle = FakeDaemonProcessHandle(pid: 7777);
      starter.nextHandle = handle;
      starter.onStart = (h) {
        Future<void>.microtask(() {
          h.stderrController.add('Error: bind failed on port 28860');
          h.exitCompleter.complete(1);
        });
      };

      controller = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: FakeSecretStore(),
        lockReader: FakeDaemonLockReader(),
        processStarter: starter,
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await controller.initialize();

      final cloudflaredPlugin = CloudflaredPlugin(
        paths: paths,
        processStarter: FakeProcessStarter(),
        tokenStore: _TestTokenStore(),
        binaryLocator: ({String? configuredPath}) async =>
            const CloudflaredBinaryInfo(
          path: '/opt/homebrew/bin/cloudflared',
          version: 'cloudflared version 2026.1.0',
        ),
      );
      pluginManager = DesktopPluginManager(
        daemon: controller,
        configRepository: DesktopConfigRepository(paths.desktopConfigPath),
        plugins: [cloudflaredPlugin],
      );
      await pluginManager.initialize();
    });

    final requestedTab = ValueNotifier<int>(0);
    addTearDown(() async {
      requestedTab.dispose();
      await tester.runAsync(() async {
        await pluginManager.handleAppQuit();
        pluginManager.dispose();
        controller.dispose();
        await handle.disposeControllers();
        if (await tempDir.exists()) {
          await tempDir.delete(recursive: true);
        }
      });
    });

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.light),
        home: SettingsWindow(
          controller: controller,
          requestedTabIndex: requestedTab,
          pluginManager: pluginManager,
          pickDirectory: ({initialDirectory}) async =>
              '/Users/alice/workspace-a',
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('General'), findsAtLeastNWidgets(1));
    expect(find.text('Access'), findsOneWidget);
    expect(find.text('Plugins'), findsOneWidget);
    expect(find.text('Status & Logs'), findsAtLeastNWidgets(1));

    await tester.tap(find.text('Browse…'));
    await tester.pumpAndSettle();
    expect(find.text('/Users/alice/workspace-a'), findsOneWidget);

    await tester.runAsync(() async {
      await controller.saveConfig(
        controller.config.copyWith(defaultWorkspace: '/Users/alice/workspace-a'),
      );
    });
    await tester.pumpAndSettle();
    expect(controller.config.defaultWorkspace, '/Users/alice/workspace-a');

    await tester.tap(find.text('Plugins'));
    await tester.pumpAndSettle();
    expect(find.text('Cloudflare Tunnel (cloudflared)'), findsOneWidget);
    expect(find.text('Disabled'), findsOneWidget);

    await tester.runAsync(() async {
      await pluginManager.setPluginEnabled(DesktopPluginId.cloudflared, true);
    });
    await tester.pumpAndSettle();
    expect(
      find.text('Detected: /opt/homebrew/bin/cloudflared'),
      findsOneWidget,
    );
    expect(find.text('Open Access'), findsOneWidget);

    await tester.tap(find.text('Open Access'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Behind tunnel / reverse proxy'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('Save'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(
      find.text('Tunnel exposure requires at least one https:// public origin.'),
      findsOneWidget,
    );

    await tester.runAsync(() async {
      await controller.startServer();
    });
    requestedTab.value = 3;
    await tester.pumpAndSettle();
    expect(
      find.textContaining('bind failed on port 28860'),
      findsAtLeastNWidgets(1),
    );
    expect(find.text('Retry Start'), findsOneWidget);
  });

  testWidgets(
      'Status & Logs toolbar controls are fully visible without clipping at 760 and 600 height',
      (tester) async {
    late Directory tempDir;
    late DaemonController controller;

    await tester.runAsync(() async {
      tempDir = await Directory.systemTemp.createTemp('meerai_logs_clip_test_');
      final paths = MeeraiPaths(
        configDir: '${tempDir.path}/config/meerai',
        dataDir: '${tempDir.path}/data/meerai',
      );
      controller = DaemonController(
        paths: paths,
        apiClient: FakeDaemonApiClient(),
        secretStore: FakeSecretStore(),
        lockReader: FakeDaemonLockReader(),
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await controller.initialize();
    });

    final requestedTab = ValueNotifier<int>(3);
    addTearDown(() async {
      requestedTab.dispose();
      await tester.runAsync(() async {
        controller.dispose();
        if (await tempDir.exists()) {
          await tempDir.delete(recursive: true);
        }
      });
    });

    for (final height in [760.0, 600.0]) {
      await tester.binding.setSurfaceSize(Size(1024, height));
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: SettingsWindow(
            controller: controller,
            requestedTabIndex: requestedTab,
          ),
        ),
      );
      await tester.pumpAndSettle();

      final openLogsBtn = find.text('Open Logs Folder');
      final filterField = find.byKey(const Key('status-logs-filter-input'));
      expect(openLogsBtn, findsOneWidget);
      expect(filterField, findsOneWidget);
      expect(tester.takeException(), isNull);
    }

    addTearDown(() => tester.binding.setSurfaceSize(null));
  });
}
