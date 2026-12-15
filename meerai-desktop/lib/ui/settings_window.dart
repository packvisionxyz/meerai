import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../config/desktop_config.dart';
import '../config/server_config.dart';
import '../daemon/daemon_controller.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import '../theme/meerai_theme.dart';
import 'access_security_tab.dart';
import 'general_tab.dart';
import 'plugins_tab.dart';
import 'status_logs_tab.dart';
import 'widgets/meerai_brand_mark.dart';
import 'widgets/meerai_status_badge.dart';

typedef PickDirectoryCallback = Future<String?> Function({
  String? initialDirectory,
});

class MeeraiDesktopApp extends StatefulWidget {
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
  State<MeeraiDesktopApp> createState() => _MeeraiDesktopAppState();
}

class _MeeraiDesktopAppState extends State<MeeraiDesktopApp> {
  DesktopThemeMode _fallbackThemeMode = DesktopThemeMode.system;

  @override
  void initState() {
    super.initState();
    widget.pluginManager?.addListener(_onManagerUpdated);
  }

  @override
  void didUpdateWidget(covariant MeeraiDesktopApp oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.pluginManager != widget.pluginManager) {
      oldWidget.pluginManager?.removeListener(_onManagerUpdated);
      widget.pluginManager?.addListener(_onManagerUpdated);
    }
  }

  @override
  void dispose() {
    widget.pluginManager?.removeListener(_onManagerUpdated);
    super.dispose();
  }

  void _onManagerUpdated() {
    if (!mounted) return;
    setState(() {});
  }

  DesktopThemeMode get _desktopThemeMode =>
      widget.pluginManager?.themeMode ?? _fallbackThemeMode;

  Future<void> _setThemeMode(DesktopThemeMode mode) async {
    if (widget.pluginManager != null) {
      await widget.pluginManager!.setThemeMode(mode);
    } else {
      setState(() => _fallbackThemeMode = mode);
    }
  }

  ThemeMode get _flutterThemeMode {
    return switch (_desktopThemeMode) {
      DesktopThemeMode.system => ThemeMode.system,
      DesktopThemeMode.light => ThemeMode.light,
      DesktopThemeMode.dark => ThemeMode.dark,
    };
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Meerai',
      debugShowCheckedModeBanner: false,
      themeMode: _flutterThemeMode,
      theme: buildMeeraiTheme(Brightness.light),
      darkTheme: buildMeeraiTheme(Brightness.dark),
      home: SettingsWindow(
        controller: widget.controller,
        requestedTabIndex: widget.requestedTabIndex,
        pluginManager: widget.pluginManager,
        pickDirectory: widget.pickDirectory,
        pickFile: widget.pickFile,
        themeMode: _desktopThemeMode,
        onThemeModeChanged: _setThemeMode,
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
    this.themeMode = DesktopThemeMode.system,
    this.onThemeModeChanged,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final DesktopPluginManager? pluginManager;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
  final DesktopThemeMode themeMode;
  final ValueChanged<DesktopThemeMode>? onThemeModeChanged;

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
    final colors = MeeraiColors.of(context);
    final pickDir = widget.pickDirectory ?? _defaultPickDirectory;
    final hasPluginError = widget.pluginManager?.plugins.any(
          (plugin) =>
              plugin.isEnabled &&
              plugin.runtimeStatus == PluginRuntimeStatus.error,
        ) ==
        true;
    final hasAttention =
        controller.status == DaemonStatus.error ||
        controller.pendingHubCount > 0;

    return Scaffold(
      body: Column(
        children: [
          Container(
            height: 44,
            padding: const EdgeInsets.symmetric(horizontal: MeeraiSpacing.md),
            decoration: BoxDecoration(
              color: colors.background,
              border: Border(bottom: BorderSide(color: colors.border)),
            ),
            child: Row(
              children: [
                const MeeraiBrandMark(size: 26),
                const SizedBox(width: MeeraiSpacing.sm),
                Text(
                  'Meerai Server',
                  style: TextStyle(
                    fontSize: 13,
                    fontWeight: FontWeight.w600,
                    color: colors.foreground,
                  ),
                ),
                const SizedBox(width: 10),
                _DaemonStatusBadge(controller: controller),
                const Spacer(),
                _ThemeModeSwitcher(
                  value: widget.themeMode,
                  onChanged: widget.onThemeModeChanged,
                ),
                const SizedBox(width: MeeraiSpacing.sm),
                if (controller.isRunning) ...[
                  OutlinedButton.icon(
                    style: MeeraiButtonStyles.compactOutlined(context),
                    onPressed: controller.openAgent,
                    icon: const Icon(Icons.terminal, size: 13.5),
                    label: const Text('Open Agent'),
                  ),
                  const SizedBox(width: 6),
                  FilledButton.icon(
                    style: MeeraiButtonStyles.compactFilled(context),
                    onPressed: controller.openHub,
                    icon: const Icon(Icons.hub_outlined, size: 13.5),
                    label: const Text('Open Hub'),
                  ),
                  const SizedBox(width: 6),
                  if (controller.ownership == DaemonOwnership.managed)
                    OutlinedButton(
                      style: MeeraiButtonStyles.compactOutlined(context),
                      onPressed: controller.stopServer,
                      child: const Text('Stop Server'),
                    )
                  else
                    OutlinedButton(
                      style: MeeraiButtonStyles.compactOutlined(context),
                      onPressed: controller.stopExternalServer,
                      child: const Text('Stop External'),
                    ),
                ] else if (controller.status == DaemonStatus.starting)
                  SizedBox(
                    width: 16,
                    height: 16,
                    child: CircularProgressIndicator(
                      strokeWidth: 2,
                      color: colors.primary,
                    ),
                  )
                else
                  FilledButton.icon(
                    style: MeeraiButtonStyles.compactFilled(context),
                    onPressed: controller.startServer,
                    icon: const Icon(Icons.play_arrow, size: 14),
                    label: const Text('Start Server'),
                  ),
              ],
            ),
          ),
          Expanded(
            child: Row(
              children: [
                Container(
                  width: 184,
                  decoration: BoxDecoration(
                    color: colors.sidebar,
                    border: Border(
                      right: BorderSide(color: colors.sidebarBorder),
                    ),
                  ),
                  padding: const EdgeInsets.all(10),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Padding(
                        padding: const EdgeInsets.fromLTRB(10, 2, 10, 8),
                        child: Text(
                          'SERVER',
                          style: TextStyle(
                            fontSize: 10.5,
                            fontWeight: FontWeight.w500,
                            letterSpacing: 0.7,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      _SidebarNavItem(
                        icon: Icons.tune_outlined,
                        selectedIcon: Icons.tune,
                        label: 'General',
                        selected: _selectedTab == 0,
                        onTap: () => setState(() => _selectedTab = 0),
                      ),
                      const SizedBox(height: MeeraiSpacing.xs),
                      _SidebarNavItem(
                        icon: Icons.shield_outlined,
                        selectedIcon: Icons.shield,
                        label: 'Access',
                        selected: _selectedTab == 1,
                        onTap: () => setState(() => _selectedTab = 1),
                      ),
                      const SizedBox(height: MeeraiSpacing.xs),
                      _SidebarNavItem(
                        icon: Icons.extension_outlined,
                        selectedIcon: Icons.extension,
                        label: 'Plugins',
                        selected: _selectedTab == 2,
                        badgeColor: hasPluginError ? colors.destructive : null,
                        onTap: () => setState(() => _selectedTab = 2),
                      ),
                      const SizedBox(height: MeeraiSpacing.xs),
                      _SidebarNavItem(
                        icon: Icons.article_outlined,
                        selectedIcon: Icons.article,
                        label: 'Status & Logs',
                        selected: _selectedTab == 3,
                        badgeColor: hasAttention
                            ? (controller.status == DaemonStatus.error
                                ? colors.destructive
                                : colors.warning)
                            : null,
                        onTap: () => setState(() => _selectedTab = 3),
                      ),
                    ],
                  ),
                ),
                Expanded(
                  child: IndexedStack(
                    index: _selectedTab,
                    children: [
                      GeneralTab(
                        config: _draft,
                        onChanged: _updateDraft,
                        pickDirectory: pickDir,
                        themeMode: widget.themeMode,
                        onThemeModeChanged: widget.onThemeModeChanged,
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
              height: 48,
              padding: const EdgeInsets.symmetric(horizontal: MeeraiSpacing.lg),
              decoration: BoxDecoration(
                color: colors.sidebar,
                border: Border(top: BorderSide(color: colors.border)),
              ),
              child: Row(
                children: [
                  Expanded(
                    child: _statusMessage != null
                        ? Text(
                            _statusMessage!,
                            style: TextStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w500,
                              color: _statusIsError
                                  ? colors.destructive
                                  : colors.success,
                            ),
                            overflow: TextOverflow.ellipsis,
                          )
                        : Text(
                            _dirty
                                ? 'Unsaved changes.'
                                : 'Saved in ${controller.paths.serverConfigPath}',
                            style: TextStyle(
                              fontSize: 12,
                              color: colors.mutedForeground,
                            ),
                            overflow: TextOverflow.ellipsis,
                          ),
                  ),
                  const SizedBox(width: MeeraiSpacing.md),
                  if (_dirty) ...[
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
                    const SizedBox(width: MeeraiSpacing.sm),
                  ],
                  OutlinedButton(
                    onPressed: _saving ? null : () => _save(restart: false),
                    child: const Text('Save'),
                  ),
                  const SizedBox(width: MeeraiSpacing.sm),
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

class _SidebarNavItem extends StatelessWidget {
  const _SidebarNavItem({
    required this.icon,
    required this.selectedIcon,
    required this.label,
    required this.selected,
    required this.onTap,
    this.badgeColor,
  });

  final IconData icon;
  final IconData selectedIcon;
  final String label;
  final bool selected;
  final VoidCallback onTap;
  final Color? badgeColor;

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);

    return Material(
      color: selected ? colors.sidebarAccent : Colors.transparent,
      borderRadius: MeeraiRadii.radiusMd,
      child: InkWell(
        onTap: onTap,
        borderRadius: MeeraiRadii.radiusMd,
        child: Container(
          height: 32,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          child: Row(
            children: [
              Icon(
                selected ? selectedIcon : icon,
                size: 15,
                color: selected ? colors.primary : colors.mutedForeground,
              ),
              const SizedBox(width: 9),
              Expanded(
                child: Text(
                  label,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: selected ? FontWeight.w500 : FontWeight.w400,
                    color: selected
                        ? colors.sidebarAccentForeground
                        : colors.sidebarForeground,
                  ),
                ),
              ),
              if (badgeColor != null)
                Container(
                  width: 6,
                  height: 6,
                  decoration: BoxDecoration(
                    color: badgeColor,
                    shape: BoxShape.circle,
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _ThemeModeSwitcher extends StatelessWidget {
  const _ThemeModeSwitcher({
    required this.value,
    this.onChanged,
  });

  final DesktopThemeMode value;
  final ValueChanged<DesktopThemeMode>? onChanged;

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);

    return Container(
      height: 28,
      padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(
        color: colors.muted.withValues(alpha: 0.65),
        borderRadius: MeeraiRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          _ThemeIconButton(
            buttonKey: const Key('theme-mode-system'),
            tooltip: 'System theme',
            icon: Icons.brightness_auto_outlined,
            selected: value == DesktopThemeMode.system,
            onTap: onChanged == null
                ? null
                : () => onChanged!(DesktopThemeMode.system),
          ),
          _ThemeIconButton(
            buttonKey: const Key('theme-mode-light'),
            tooltip: 'Light theme',
            icon: Icons.light_mode_outlined,
            selected: value == DesktopThemeMode.light,
            onTap: onChanged == null
                ? null
                : () => onChanged!(DesktopThemeMode.light),
          ),
          _ThemeIconButton(
            buttonKey: const Key('theme-mode-dark'),
            tooltip: 'Dark theme',
            icon: Icons.dark_mode_outlined,
            selected: value == DesktopThemeMode.dark,
            onTap: onChanged == null
                ? null
                : () => onChanged!(DesktopThemeMode.dark),
          ),
        ],
      ),
    );
  }
}

class _ThemeIconButton extends StatelessWidget {
  const _ThemeIconButton({
    required this.buttonKey,
    required this.tooltip,
    required this.icon,
    required this.selected,
    this.onTap,
  });

  final Key buttonKey;
  final String tooltip;
  final IconData icon;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);

    return Tooltip(
      message: tooltip,
      child: Material(
        color: selected ? colors.card : Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: MeeraiRadii.radiusSm,
          side: selected
              ? BorderSide(color: colors.border)
              : BorderSide.none,
        ),
        child: InkWell(
          key: buttonKey,
          onTap: onTap,
          borderRadius: MeeraiRadii.radiusSm,
          child: SizedBox(
            width: 24,
            height: 22,
            child: Icon(
              icon,
              size: 13.5,
              color: selected ? colors.primary : colors.mutedForeground,
            ),
          ),
        ),
      ),
    );
  }
}

class _DaemonStatusBadge extends StatelessWidget {
  const _DaemonStatusBadge({required this.controller});

  final DaemonController controller;

  @override
  Widget build(BuildContext context) {
    final (MeeraiTone tone, String text, bool pulse) =
        switch (controller.status) {
      DaemonStatus.stopped => (MeeraiTone.neutral, 'Stopped', false),
      DaemonStatus.starting => (MeeraiTone.info, 'Starting…', true),
      DaemonStatus.running => (
          MeeraiTone.success,
          'Running on :${controller.activePort}',
          true,
        ),
      DaemonStatus.runningNeedsAttention => (
          MeeraiTone.warning,
          'Running (${controller.pendingHubCount} pending)',
          true,
        ),
      DaemonStatus.error => (MeeraiTone.destructive, 'Error', false),
    };

    return MeeraiStatusBadge(
      label: text,
      tone: tone,
      pulse: pulse,
    );
  }
}
