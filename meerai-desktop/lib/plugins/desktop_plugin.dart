import 'package:material_ui/material_ui.dart';

import '../config/desktop_config.dart';
import '../daemon/daemon_controller.dart';
import 'plugin_manager.dart';

typedef PickFileCallback = Future<String?> Function({
  String? initialDirectory,
  List<String> allowedExtensions,
});

enum PluginRuntimeStatus {
  disabled('Disabled'),
  ready('Ready'),
  starting('Starting…'),
  running('Running'),
  error('Error');

  const PluginRuntimeStatus(this.label);
  final String label;
}

class PluginTrayAction {
  const PluginTrayAction({
    required this.label,
    this.enabled = true,
    this.onTriggered,
  });

  final String label;
  final bool enabled;
  final VoidCallback? onTriggered;
}

abstract class DesktopPlugin extends ChangeNotifier {
  DesktopPluginId get id;
  String get displayName;
  String get summary;
  bool get enabledByDefault => false;
  bool get isEnabled;
  PluginRuntimeStatus get runtimeStatus;
  String get statusLabel;

  Future<void> initialize(DesktopConfig config, DaemonController daemon);
  Future<void> applyConfig(DesktopConfig config, DaemonController daemon);
  Future<void> onDaemonStarted(DaemonController daemon);
  Future<void> onDaemonStopped(DaemonController daemon);
  Future<void> onAppQuit(DaemonController daemon);
  List<PluginTrayAction> buildTrayActions(DaemonController daemon);
  List<String> buildDiagnostics();
  Widget buildSettingsPanel(
    BuildContext context, {
    required DaemonController daemon,
    required DesktopPluginManager manager,
    required ValueChanged<int> onNavigateTab,
    PickFileCallback? pickFile,
  });
}
