import 'dart:async';
import 'dart:io';

import 'package:launch_at_startup/launch_at_startup.dart';
import 'package:material_ui/material_ui.dart';
import 'package:window_manager/window_manager.dart';

import 'config/desktop_config.dart';
import 'daemon/binary_locator.dart';
import 'daemon/daemon_controller.dart';
import 'plugins/cloudflared/cloudflared_plugin.dart';
import 'plugins/cloudflared/cloudflared_token_store.dart';
import 'plugins/plugin_manager.dart';
import 'shell/tray_bridge.dart';
import 'ui/settings_window.dart';

Future<void> _initializeDesktopServices(
  DaemonController controller,
  DesktopPluginManager pluginManager,
) async {
  await controller.initialize();
  await pluginManager.initialize();
}

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await windowManager.ensureInitialized();

  launchAtStartup.setup(
    appName: 'Meerai',
    appPath: Platform.resolvedExecutable,
  );

  final controller = DaemonController(
    syncLaunchAtStartup: (enabled) async {
      if (enabled) {
        await launchAtStartup.enable();
      } else {
        await launchAtStartup.disable();
      }
    },
  );
  const processStarter = SystemDaemonProcessStarter();
  final cloudflaredPlugin = CloudflaredPlugin(
    paths: controller.paths,
    processStarter: processStarter,
    tokenStore: CliSlotSecretStore(
      resolveBinary: MeeraiBinaryLocator.resolve,
    ),
  );
  final pluginManager = DesktopPluginManager(
    daemon: controller,
    configRepository: DesktopConfigRepository(
      controller.paths.desktopConfigPath,
    ),
    plugins: [cloudflaredPlugin],
  );
  final requestedTab = ValueNotifier<int>(0);
  final trayBridge = TrayBridge(
    controller: controller,
    requestedTabIndex: requestedTab,
    pluginManager: pluginManager,
  );

  const windowOptions = WindowOptions(
    size: Size(920, 680),
    minimumSize: Size(820, 600),
    center: true,
    title: 'Meerai',
    skipTaskbar: false,
  );

  await windowManager.waitUntilReadyToShow(windowOptions, () async {
    await windowManager.hide();
  });

  await trayBridge.initialize();
  unawaited(_initializeDesktopServices(controller, pluginManager));

  runApp(
    MeeraiDesktopApp(
      controller: controller,
      requestedTabIndex: requestedTab,
      pluginManager: pluginManager,
    ),
  );
}
