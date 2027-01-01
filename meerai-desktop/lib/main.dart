import 'dart:async';
import 'dart:io';

import 'package:launch_at_startup/launch_at_startup.dart';
import 'package:material_ui/material_ui.dart';
import 'package:window_manager/window_manager.dart';

import 'bridge/rust_bridge.dart';
import 'config/desktop_config.dart';
import 'daemon/binary_locator.dart';
import 'daemon/daemon_controller.dart';
import 'daemon/secret_store.dart';
import 'plugins/cloudflared/cloudflared_plugin.dart';
import 'plugins/cloudflared/cloudflared_token_store.dart';
import 'plugins/plugin_manager.dart';
import 'shell/meerai_shell.dart';
import 'shell/notification_service.dart';
import 'shell/tray_bridge.dart';
import 'ui/settings_window.dart';
import 'ui/widgets/composer_draft_store.dart';

Future<void> _initializeDesktopServices(
  DaemonController controller,
  DesktopPluginManager pluginManager,
) async {
  await controller.initialize(autoStartLocal: true);
  await pluginManager.initialize();
}

Future<void> _saveDesktopConfig(
  DesktopConfigRepository repo,
  DesktopConfig Function(DesktopConfig current) mutate,
) async {
  try {
    await repo.update(mutate);
  } catch (_) {}
}

Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();

  LaunchAtLogin? launchAtLogin;
  if (LaunchAtLogin.isSupported()) {
    launchAtLogin = LaunchAtLogin.createWithIdAndDisplayName(
      'com.packvision.meerai',
      'Meerai',
    );
    launchAtLogin?.setProgram(Platform.resolvedExecutable, const []);
  }

  final controller = DaemonController(
    syncLaunchAtStartup: (enabled) async {
      final login = launchAtLogin;
      if (login == null) return;
      if (enabled) {
        login.enable();
      } else {
        login.disable();
      }
    },
  );
  final desktopConfigRepo = DesktopConfigRepository(
    controller.paths.desktopConfigPath,
  );
  final draftStore = ComposerDraftStore(
    storagePath: controller.paths.composerDraftsPath,
  );
  await draftStore.load();
  DesktopConfig initialDesktopConfig = const DesktopConfig();
  String? configLoadError;
  try {
    initialDesktopConfig =
        await desktopConfigRepo.load() ?? const DesktopConfig();
    configLoadError = desktopConfigRepo.lastLoadError;
  } catch (err) {
    configLoadError = 'Failed to load desktop.yml: $err';
  }
  if (configLoadError != null && configLoadError.isNotEmpty) {
    stderr.writeln('[desktop] $configLoadError');
  }
  MeeraiShell.startupWarning.value = configLoadError;
  final initialRemoteUrl = initialDesktopConfig.remoteServerUrl;
  controller.setRemoteTarget(url: initialRemoteUrl);
  if (initialRemoteUrl != null && initialRemoteUrl.trim().isNotEmpty) {
    try {
      final token = await CliSlotSecretStore(
        resolveBinary: MeeraiBinaryLocator.resolve,
        slot: remoteApiTokenSlot,
      ).readSecret();
      if (token != null &&
          token.isNotEmpty &&
          controller.remoteServerUrl == initialRemoteUrl) {
        controller.setRemoteTarget(url: initialRemoteUrl, bearerToken: token);
      }
    } catch (_) {}
  }

  const processStarter = SystemDaemonProcessStarter();
  final cloudflaredPlugin = CloudflaredPlugin(
    paths: controller.paths,
    processStarter: processStarter,
    tokenStore: CliSlotSecretStore(resolveBinary: MeeraiBinaryLocator.resolve),
  );
  final pluginManager = DesktopPluginManager(
    daemon: controller,
    configRepository: desktopConfigRepo,
    plugins: [cloudflaredPlugin],
  );
  final requestedTab = ValueNotifier<int>(0);
  final activeMode = ValueNotifier<DesktopAppMode>(DesktopAppMode.agent);
  final openSettingsSignal = ValueNotifier<int>(0);

  late final TrayBridge trayBridge;
  final attentionNotifier = AttentionNotifier(
    service: OsNotificationService(),
    onOpenMode: (mode) {
      unawaited(trayBridge.showAttention(mode));
    },
  );
  trayBridge = TrayBridge(
    controller: controller,
    requestedTabIndex: requestedTab,
    activeMode: activeMode,
    openSettingsSignal: openSettingsSignal,
    pluginManager: pluginManager,
    attentionNotifier: attentionNotifier,
    onRequestOpenAgentAttention: MeeraiShell.requestAgentAttention,
    onRequestOpenHubInbox: MeeraiShell.requestHubInbox,
    onRequestOpenStudioReview: MeeraiShell.requestStudioReview,
    onRequestStopServer: MeeraiShell.requestStopServer,
    onRequestStopExternal: MeeraiShell.requestStopExternal,
    onRequestQuit: MeeraiShell.requestQuitConfirm,
    onBoundsChanged: (width, height, x, y) {
      unawaited(
        _saveDesktopConfig(
          desktopConfigRepo,
          (cfg) => cfg.copyWith(
            windowWidth: width,
            windowHeight: height,
            windowX: x,
            windowY: y,
          ),
        ),
      );
    },
  );
  MeeraiShell.onWillExit = trayBridge.prepareForExit;

  final rawWidth = initialDesktopConfig.windowWidth;
  final rawHeight = initialDesktopConfig.windowHeight;
  final hasSavedSize =
      rawWidth != null &&
      rawHeight != null &&
      rawWidth.isFinite &&
      rawHeight.isFinite &&
      rawWidth >= 860 &&
      rawHeight >= 600;
  final windowSize = hasSavedSize
      ? Size(rawWidth.clamp(860.0, 3840.0), rawHeight.clamp(600.0, 2160.0))
      : const Size(1200, 780);
  final rawX = initialDesktopConfig.windowX;
  final rawY = initialDesktopConfig.windowY;
  final hasValidPos =
      rawX != null &&
      rawY != null &&
      rawX.isFinite &&
      rawY.isFinite &&
      rawX >= -100 &&
      rawX <= 3840 - 100 &&
      rawY >= -40 &&
      rawY <= 2160 - 100;

  final mainWindow = WindowManager.instance.getCurrent();
  if (mainWindow != null) {
    mainWindow.title = 'Meerai';
    mainWindow.setSize(windowSize.toNative(), false);
    mainWindow.minimumSize = const Size(860, 600).toNative();
    if (hasValidPos) {
      final maxX = (3840.0 - windowSize.width).clamp(0.0, 3840.0);
      final maxY = (2160.0 - windowSize.height).clamp(0.0, 2160.0);
      mainWindow.position = Offset(
        rawX.clamp(0.0, maxX),
        rawY.clamp(0.0, maxY),
      ).toNative();
    } else {
      mainWindow.center();
    }
    mainWindow.show();
    mainWindow.focus();
  }

  await trayBridge.initialize();
  unawaited(_initializeDesktopServices(controller, pluginManager));

  runApp(
    MeeraiDesktopApp(
      controller: controller,
      requestedTabIndex: requestedTab,
      activeMode: activeMode,
      openSettingsSignal: openSettingsSignal,
      pluginManager: pluginManager,
      bridge: MeeraiRustBridge.instance,
      attentionNotifier: attentionNotifier,
      initialDesktopConfig: initialDesktopConfig,
      desktopConfigRepository: desktopConfigRepo,
      draftStore: draftStore,
      onModeChanged: (mode) {
        unawaited(
          _saveDesktopConfig(
            desktopConfigRepo,
            (cfg) => cfg.copyWith(activeMode: mode),
          ),
        );
      },
      onRemoteServerUrlChanged: (url) {
        controller.setRemoteTarget(url: url);
        unawaited(
          _saveDesktopConfig(
            desktopConfigRepo,
            (cfg) => url == null
                ? cfg.copyWith(clearRemoteServerUrl: true)
                : cfg.copyWith(remoteServerUrl: url),
          ),
        );
      },
    ),
  );
}
