import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../config/server_config.dart';
import '../daemon/daemon_controller.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import 'access_security_tab.dart';
import 'general_tab.dart';
import 'plugins_tab.dart';
import 'status_logs_tab.dart';

typedef PickDirectoryCallback = Future<String?> Function({
  String? initialDirectory,
});

class MeeraiDesktopApp extends StatelessWidget {
  const MeeraiDesktopApp({
    super.key,
    required this.controller,
    required this.requestedTabIndex,
    this.pluginManager,
    this.pickDirectory,
    this.pickFile,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final DesktopPluginManager? pluginManager;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;

  @override
  Widget build(BuildContext context) {
    const seedColor = Color(0xFF6E8F76);
    final lightScheme = ColorScheme.fromSeed(
      seedColor: seedColor,
      brightness: Brightness.light,
    );
    final darkScheme = ColorScheme.fromSeed(
      seedColor: seedColor,
      brightness: Brightness.dark,
    );

    return MaterialApp(
      title: 'Meerai',
      debugShowCheckedModeBanner: false,
      themeMode: ThemeMode.system,
      theme: ThemeData(
        colorScheme: lightScheme,
        useMaterial3: true,
      ),
      darkTheme: ThemeData(
        colorScheme: darkScheme,
        useMaterial3: true,
      ),
      home: SettingsWindow(
        controller: controller,
        requestedTabIndex: requestedTabIndex,
        pluginManager: pluginManager,
        pickDirectory: pickDirectory,
        pickFile: pickFile,
      ),
    );
  }
}

class SettingsWindow extends StatefulWidget {
  const SettingsWindow({
    super.key,
    required this.controller,
    required this.requestedTabIndex,
    this.pluginManager,
    this.pickDirectory,
    this.pickFile,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final DesktopPluginManager? pluginManager;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;

  @override
  State<SettingsWindow> createState() => _SettingsWindowState();
}

class _SettingsWindowState extends State<SettingsWindow> {
  late int _selectedTab;
  late ServerConfig _draft;
  bool _dirty = false;
  bool _saving = false;
  String? _statusMessage;
  bool _statusIsError = false;

  @override
  void initState() {
    super.initState();
    _selectedTab = widget.requestedTabIndex.value.clamp(0, 3);
    _draft = widget.controller.config;
    widget.requestedTabIndex.addListener(_onTabRequested);
    widget.controller.addListener(_onControllerUpdated);
    widget.pluginManager?.addListener(_onPluginsUpdated);
  }

  @override
  void dispose() {
    widget.requestedTabIndex.removeListener(_onTabRequested);
    widget.controller.removeListener(_onControllerUpdated);
    widget.pluginManager?.removeListener(_onPluginsUpdated);
    super.dispose();
  }

  void _onTabRequested() {
    final idx = widget.requestedTabIndex.value.clamp(0, 3);
    if (idx != _selectedTab) {
      setState(() => _selectedTab = idx);
    }
  }

  void _onControllerUpdated() {
    if (!mounted) return;
    setState(() {
      if (!_dirty) {
        _draft = widget.controller.config;
      }
    });
  }

  void _onPluginsUpdated() {
    if (!mounted) return;
    setState(() {});
  }

  void _updateDraft(ServerConfig next) {
    setState(() {
      _draft = next;
      _dirty = next != widget.controller.config;
      _statusMessage = null;
      _statusIsError = false;
    });
  }

  Future<String?> _defaultPickDirectory({String? initialDirectory}) {
    return getDirectoryPath(initialDirectory: initialDirectory);
  }

  Future<void> _save({bool restart = false}) async {
    setState(() {
      _saving = true;
      _statusMessage = null;
      _statusIsError = false;
    });
    final errors = await widget.controller.saveConfig(
      _draft,
      restartIfRunning: restart,
    );
    if (!mounted) return;
    setState(() {
      _saving = false;
      if (errors.isEmpty) {
        _dirty = false;
        _statusIsError = false;
        _statusMessage = restart
            ? 'Configuration saved and server restarted.'
            : 'Configuration saved to server.yml.';
      } else {
        _statusIsError = true;
        _statusMessage = errors.first;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final theme = Theme.of(context);
    final colorScheme = theme.colorScheme;
    final pickDir = widget.pickDirectory ?? _defaultPickDirectory;

    return Scaffold(
      body: Column(
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 14),
            decoration: BoxDecoration(
              border: Border(
                bottom: BorderSide(color: theme.dividerColor),
              ),
            ),
            child: Row(
              children: [
                Text(
                  'Meerai Server',
                  style: theme.textTheme.titleMedium?.copyWith(
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const SizedBox(width: 12),
                _StatusChip(controller: controller),
                const Spacer(),
                if (controller.isRunning) ...[
                  OutlinedButton.icon(
                    onPressed: controller.openAgent,
                    icon: const Icon(Icons.terminal, size: 16),
                    label: const Text('Open Agent'),
                  ),
                  const SizedBox(width: 8),
                  FilledButton.tonalIcon(
                    onPressed: controller.openHub,
                    icon: const Icon(Icons.hub_outlined, size: 16),
                    label: const Text('Open Hub'),
                  ),
                  const SizedBox(width: 8),
                  if (controller.ownership == DaemonOwnership.managed)
                    OutlinedButton(
                      onPressed: controller.stopServer,
                      child: const Text('Stop Server'),
                    )
                  else
                    OutlinedButton(
                      onPressed: controller.stopExternalServer,
                      child: const Text('Stop External'),
                    ),
                ] else if (controller.status == DaemonStatus.starting)
                  const SizedBox(
                    width: 20,
                    height: 20,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  )
                else
                  FilledButton.icon(
                    onPressed: controller.startServer,
                    icon: const Icon(Icons.play_arrow, size: 18),
                    label: const Text('Start Server'),
                  ),
              ],
            ),
          ),
          Expanded(
            child: Row(
              children: [
                NavigationRail(
                  selectedIndex: _selectedTab,
                  onDestinationSelected: (idx) {
                    setState(() => _selectedTab = idx);
                  },
                  labelType: NavigationRailLabelType.all,
                  destinations: [
                    const NavigationRailDestination(
                      icon: Icon(Icons.tune_outlined),
                      selectedIcon: Icon(Icons.tune),
                      label: Text('General'),
                    ),
                    const NavigationRailDestination(
                      icon: Icon(Icons.shield_outlined),
                      selectedIcon: Icon(Icons.shield),
                      label: Text('Access'),
                    ),
                    NavigationRailDestination(
                      icon: Badge(
                        isLabelVisible: widget.pluginManager?.plugins.any(
                              (plugin) =>
                                  plugin.isEnabled &&
                                  plugin.runtimeStatus ==
                                      PluginRuntimeStatus.error,
                            ) ==
                            true,
                        child: const Icon(Icons.extension_outlined),
                      ),
                      selectedIcon: const Icon(Icons.extension),
                      label: const Text('Plugins'),
                    ),
                    NavigationRailDestination(
                      icon: Badge(
                        isLabelVisible:
                            controller.status == DaemonStatus.error ||
                                controller.pendingHubCount > 0,
                        child: const Icon(Icons.article_outlined),
                      ),
                      selectedIcon: const Icon(Icons.article),
                      label: const Text('Status & Logs'),
                    ),
                  ],
                ),
                VerticalDivider(width: 1, color: theme.dividerColor),
                Expanded(
                  child: IndexedStack(
                    index: _selectedTab,
                    children: [
                      GeneralTab(
                        config: _draft,
                        onChanged: _updateDraft,
                        pickDirectory: pickDir,
                      ),
                      AccessSecurityTab(
                        config: _draft,
                        controller: controller,
                        onChanged: _updateDraft,
                      ),
                      PluginsTab(
                        controller: controller,
                        pluginManager: widget.pluginManager,
                        onNavigateTab: (idx) {
                          setState(() => _selectedTab = idx.clamp(0, 3));
                        },
                        pickFile: widget.pickFile,
                      ),
                      StatusLogsTab(
                        controller: controller,
                        pluginManager: widget.pluginManager,
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
          if (_selectedTab < 2)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
              decoration: BoxDecoration(
                color: colorScheme.surfaceContainerLow,
                border: Border(top: BorderSide(color: theme.dividerColor)),
              ),
              child: Row(
                children: [
                  Expanded(
                    child: _statusMessage != null
                        ? Text(
                            _statusMessage!,
                            style: theme.textTheme.bodySmall?.copyWith(
                              color: _statusIsError
                                  ? colorScheme.error
                                  : colorScheme.primary,
                            ),
                          )
                        : Text(
                            _dirty
                                ? 'Unsaved changes.'
                                : 'Saved in ${controller.paths.serverConfigPath}',
                            style: theme.textTheme.bodySmall?.copyWith(
                              color: colorScheme.onSurfaceVariant,
                            ),
                            overflow: TextOverflow.ellipsis,
                          ),
                  ),
                  const SizedBox(width: 12),
                  if (_dirty)
                    TextButton(
                      onPressed: _saving
                          ? null
                          : () {
                              setState(() {
                                _draft = controller.config;
                                _dirty = false;
                                _statusMessage = null;
                              });
                            },
                      child: const Text('Revert'),
                    ),
                  const SizedBox(width: 8),
                  OutlinedButton(
                    onPressed: _saving ? null : () => _save(restart: false),
                    child: const Text('Save'),
                  ),
                  const SizedBox(width: 8),
                  FilledButton(
                    onPressed: (_saving || !controller.isRunning)
                        ? null
                        : () => _save(restart: true),
                    child: const Text('Save & Restart'),
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class _StatusChip extends StatelessWidget {
  const _StatusChip({required this.controller});

  final DaemonController controller;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final (Color bg, Color fg, String text) = switch (controller.status) {
      DaemonStatus.stopped => (
          scheme.surfaceContainerHighest,
          scheme.onSurfaceVariant,
          'Stopped',
        ),
      DaemonStatus.starting => (
          scheme.tertiaryContainer,
          scheme.onTertiaryContainer,
          'Starting…',
        ),
      DaemonStatus.running => (
          scheme.primaryContainer,
          scheme.onPrimaryContainer,
          'Running on :${controller.activePort}',
        ),
      DaemonStatus.runningNeedsAttention => (
          scheme.tertiaryContainer,
          scheme.onTertiaryContainer,
          'Running (${controller.pendingHubCount} pending)',
        ),
      DaemonStatus.error => (
          scheme.errorContainer,
          scheme.onErrorContainer,
          'Error',
        ),
    };

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(999),
      ),
      child: Text(
        text,
        style: Theme.of(context).textTheme.labelMedium?.copyWith(color: fg),
      ),
    );
  }
}
