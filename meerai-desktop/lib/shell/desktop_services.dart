import 'package:material_ui/material_ui.dart';

import '../bridge/rust_bridge.dart';
import '../daemon/daemon_controller.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import '../ui/pick_directory.dart';
import '../ui/widgets/composer_draft_store.dart';
import 'ide_launcher.dart';

class DesktopShellServices {
  const DesktopShellServices({
    required this.daemonController,
    required this.bridge,
    this.ideLauncher,
    this.draftStore,
    this.pickDirectory,
    this.pickFile,
    this.pluginManager,
  });

  final DaemonController daemonController;
  final MeeraiRustBridge bridge;
  final IdeLauncher? ideLauncher;
  final ComposerDraftStore? draftStore;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
  final DesktopPluginManager? pluginManager;
}

class DesktopServicesScope extends InheritedWidget {
  const DesktopServicesScope({
    super.key,
    required this.services,
    required super.child,
  });

  final DesktopShellServices services;

  static DesktopShellServices? maybeOf(BuildContext context) {
    return context
        .dependOnInheritedWidgetOfExactType<DesktopServicesScope>()
        ?.services;
  }

  static DesktopShellServices of(BuildContext context) {
    final services = maybeOf(context);
    assert(services != null, 'DesktopServicesScope not found in widget tree');
    return services!;
  }

  @override
  bool updateShouldNotify(DesktopServicesScope oldWidget) =>
      !identical(oldWidget.services, services);
}
