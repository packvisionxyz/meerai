import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../api/protocol_models.dart';
import '../bridge/rust_bridge.dart';
import '../config/desktop_config.dart';
import '../config/pane_size_store.dart';
import '../config/server_config.dart';
import '../daemon/daemon_controller.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import '../shell/meerai_shell.dart';
import '../shell/notification_service.dart';
import '../theme/app_theme.dart';
import 'access_security_tab.dart';
import 'general_tab.dart';
import 'plugins_tab.dart';
import 'status_logs_tab.dart';
import 'widgets/app_toast.dart';
import 'widgets/brand_mark.dart';
import 'widgets/composer_draft_store.dart';
import 'pick_directory.dart' show PickDirectoryCallback;
import 'widgets/settings_group.dart';
import 'widgets/resizable_pane.dart';
import 'widgets/shells.dart';
import 'widgets/status_badge.dart';
import 'widgets/tap_surface.dart';

export 'pick_directory.dart' show PickDirectoryCallback;

class MeeraiDesktopApp extends StatefulWidget {
  const MeeraiDesktopApp({
    super.key,
    required this.controller,
    required this.requestedTabIndex,
    this.activeMode,
    this.openSettingsSignal,
    this.pluginManager,
    this.bridge,
    this.attentionNotifier,
    this.pickDirectory,
    this.pickFile,
    this.onModeChanged,
    this.onRemoteServerUrlChanged,
    this.agentClientFactory,
    this.hubClientFactory,
    this.initialDesktopConfig,
    this.desktopConfigRepository,
    this.draftStore,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final ValueNotifier<DesktopAppMode>? activeMode;
  final ValueNotifier<int>? openSettingsSignal;
  final DesktopPluginManager? pluginManager;
  final MeeraiRustBridge? bridge;
  final AttentionNotifier? attentionNotifier;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
  final ValueChanged<DesktopAppMode>? onModeChanged;
  final ValueChanged<String?>? onRemoteServerUrlChanged;
  final AgentClientFactory? agentClientFactory;
  final HubClientFactory? hubClientFactory;
  final DesktopConfig? initialDesktopConfig;
  final DesktopConfigRepository? desktopConfigRepository;
  final ComposerDraftStore? draftStore;

  @override
  State<MeeraiDesktopApp> createState() => _MeeraiDesktopAppState();
}

class _MeeraiDesktopAppState extends State<MeeraiDesktopApp> {
  DesktopThemeMode _fallbackThemeMode = DesktopThemeMode.system;
  ThemeTokens? _hostThemeTokens;
  late final PaneSizeStore _paneSizes;
  late final AppToastController _toasts = AppToastController();

  @override
  void initState() {
    super.initState();
    _paneSizes = PaneSizeStore(
      initialWidths: widget.initialDesktopConfig?.paneWidths ?? const {},
      repository:
          widget.desktopConfigRepository ??
          widget.pluginManager?.configRepository,
    );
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
    _toasts.dispose();
    _paneSizes.dispose();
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
      DesktopThemeMode.host =>
        _hostThemeTokens != null &&
                !_hostThemeTokens!.isDefault &&
                isLightThemeColor(
                  parseCssColor(_hostThemeTokens!.background) ??
                      AppColors.dark.background,
                )
            ? ThemeMode.light
            : ThemeMode.dark,
      DesktopThemeMode.system => ThemeMode.system,
      DesktopThemeMode.light => ThemeMode.light,
      DesktopThemeMode.dark => ThemeMode.dark,
    };
  }

  @override
  Widget build(BuildContext context) {
    final hostTheme =
        (_desktopThemeMode == DesktopThemeMode.host && _hostThemeTokens != null)
        ? buildAppThemeFromHostTokens(_hostThemeTokens!)
        : null;
    final lightTheme = hostTheme?.brightness == Brightness.light
        ? hostTheme!
        : buildAppTheme(Brightness.light);
    final darkTheme = hostTheme?.brightness == Brightness.dark
        ? hostTheme!
        : buildAppTheme(Brightness.dark);

    return PaneSizeScope(
      store: _paneSizes,
      child: MaterialApp(
        title: 'Meerai',
        debugShowCheckedModeBanner: false,
        themeMode: _flutterThemeMode,
        theme: lightTheme,
        darkTheme: darkTheme,
        builder: (context, child) => AppToastHost(
          controller: _toasts,
          child: child ?? const SizedBox.shrink(),
        ),
        home: MeeraiShell(
          controller: widget.controller,
          requestedTabIndex: widget.requestedTabIndex,
          activeMode: widget.activeMode,
          openSettingsSignal: widget.openSettingsSignal,
          pluginManager: widget.pluginManager,
          bridge: widget.bridge,
          attentionNotifier: widget.attentionNotifier,
          pickDirectory: widget.pickDirectory,
          pickFile: widget.pickFile,
          themeMode: _desktopThemeMode,
          onThemeModeChanged: _setThemeMode,
          onHostThemeChanged: (tokens) {
            if (_hostThemeTokens != tokens && mounted) {
              setState(() => _hostThemeTokens = tokens);
            }
          },
          onModeChanged: widget.onModeChanged,
          onRemoteServerUrlChanged: widget.onRemoteServerUrlChanged,
          agentClientFactory: widget.agentClientFactory,
          hubClientFactory: widget.hubClientFactory,
          paneSizeStore: _paneSizes,
          draftStore: widget.draftStore,
        ),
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
    this.embedded = false,
    this.onSwitchMode,
    this.onRemoteServerUrlChanged,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final DesktopPluginManager? pluginManager;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
  final DesktopThemeMode themeMode;
  final ValueChanged<DesktopThemeMode>? onThemeModeChanged;
  final bool embedded;
  final ValueChanged<DesktopAppMode>? onSwitchMode;
  final ValueChanged<String?>? onRemoteServerUrlChanged;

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
    final colors = AppColors.of(context);
    final pickDir = widget.pickDirectory ?? _defaultPickDirectory;
    final hasPluginError =
        widget.pluginManager?.plugins.any(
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
          if (!widget.embedded)
            Container(
              height: 48,
              padding: const EdgeInsets.symmetric(horizontal: AppSpacing.md),
              decoration: BoxDecoration(
                color: colors.sidebar,
                border: Border(bottom: BorderSide(color: colors.hairline)),
              ),
              child: Row(
                children: [
                  const BrandMark(size: 26),
                  const SizedBox(width: AppSpacing.sm),
                  Text(
                    'Meerai Server',
                    style: TextStyle(
                      fontSize: 14,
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
                  const SizedBox(width: AppSpacing.sm),
                  if (controller.isRunning) ...[
                    OutlinedButton.icon(
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: widget.onSwitchMode == null
                          ? null
                          : () => widget.onSwitchMode!(DesktopAppMode.agent),
                      icon: const Icon(Icons.terminal, size: 13.5),
                      label: const Text('Open Agent'),
                    ),
                    const SizedBox(width: 6),
                    FilledButton.icon(
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: widget.onSwitchMode == null
                          ? null
                          : () => widget.onSwitchMode!(DesktopAppMode.hub),
                      icon: const Icon(Icons.hub_outlined, size: 13.5),
                      label: const Text('Open Hub'),
                    ),
                    const SizedBox(width: 6),
                    OutlinedButton.icon(
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: widget.onSwitchMode == null
                          ? null
                          : () => widget.onSwitchMode!(DesktopAppMode.studio),
                      icon: const Icon(
                        Icons.auto_awesome_mosaic_outlined,
                        size: 13.5,
                      ),
                      label: const Text('Open Studio'),
                    ),
                    const SizedBox(width: 6),
                    if (controller.ownership == DaemonOwnership.managed)
                      OutlinedButton(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: controller.stopServer,
                        child: const Text('Stop Server'),
                      )
                    else
                      OutlinedButton(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: controller.stopExternalServer,
                        child: const Text('Stop External'),
                      ),
                  ] else if (controller.status == DaemonStatus.starting)
                    SizedBox(
                      width: 16,
                      height: 16,
                      child: CircularProgressIndicator(
                        strokeWidth: 2,
                        color: colors.foreground,
                      ),
                    )
                  else
                    FilledButton.icon(
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: controller.startServer,
                      icon: const Icon(Icons.play_arrow, size: 14),
                      label: const Text('Start Server'),
                    ),
                ],
              ),
            ),
          Expanded(
            child: LayoutBuilder(
              builder: (context, constraints) {
                final sidebarWidth =
                    widget.embedded || constraints.maxWidth < 960
                    ? 164.0
                    : 184.0;
                return Row(
                  children: [
                    Container(
                      width: sidebarWidth,
                      decoration: BoxDecoration(
                        color: colors.sidebar,
                        border: Border(
                          right: BorderSide(color: colors.hairline),
                        ),
                      ),
                      padding: const EdgeInsets.all(10),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          const ModalNavGroupLabel(
                            label: 'SERVER',
                            first: true,
                          ),
                          ModalNavItem(
                            icon: Icons.tune_outlined,
                            selectedIcon: Icons.tune,
                            label: 'General',
                            selected: _selectedTab == 0,
                            onTap: () => setState(() => _selectedTab = 0),
                          ),
                          ModalNavItem(
                            icon: Icons.shield_outlined,
                            selectedIcon: Icons.shield,
                            label: 'Access',
                            selected: _selectedTab == 1,
                            onTap: () => setState(() => _selectedTab = 1),
                          ),
                          ModalNavItem(
                            icon: Icons.extension_outlined,
                            selectedIcon: Icons.extension,
                            label: 'Plugins',
                            selected: _selectedTab == 2,
                            badgeColor: hasPluginError
                                ? colors.destructive
                                : null,
                            onTap: () => setState(() => _selectedTab = 2),
                          ),
                          ModalNavItem(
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
                          TickerMode(
                            enabled: _selectedTab == 0,
                            child: GeneralTab(
                              config: _draft,
                              onChanged: _updateDraft,
                              pickDirectory: pickDir,
                              themeMode: widget.themeMode,
                              onThemeModeChanged: widget.onThemeModeChanged,
                            ),
                          ),
                          TickerMode(
                            enabled: _selectedTab == 1,
                            child: AccessSecurityTab(
                              config: _draft,
                              controller: controller,
                              onChanged: _updateDraft,
                              remoteServerUrl: controller.remoteServerUrl,
                              onRemoteServerUrlChanged:
                                  widget.onRemoteServerUrlChanged,
                            ),
                          ),
                          TickerMode(
                            enabled: _selectedTab == 2,
                            child: PluginsTab(
                              controller: controller,
                              pluginManager: widget.pluginManager,
                              onNavigateTab: (idx) {
                                setState(() => _selectedTab = idx.clamp(0, 3));
                              },
                              pickFile: widget.pickFile,
                            ),
                          ),
                          TickerMode(
                            enabled: _selectedTab == 3,
                            child: StatusLogsTab(
                              controller: controller,
                              pluginManager: widget.pluginManager,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                );
              },
            ),
          ),
          if (_selectedTab < 2)
            SettingsFooterBar(
              statusText:
                  _statusMessage ??
                  (_dirty
                      ? 'Unsaved changes.'
                      : 'Saved in ${controller.paths.serverConfigPath}'),
              statusTone: _statusMessage != null
                  ? (_statusIsError ? AppTone.destructive : AppTone.success)
                  : null,
              actions: [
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
                if (controller.isRunning) ...[
                  OutlinedButton(
                    onPressed: _saving ? null : () => _save(restart: false),
                    child: const Text('Save'),
                  ),
                  FilledButton(
                    onPressed: _saving ? null : () => _save(restart: true),
                    child: const Text('Save & Restart'),
                  ),
                ] else ...[
                  FilledButton(
                    onPressed: _saving ? null : () => _save(restart: false),
                    child: const Text('Save'),
                  ),
                  const OutlinedButton(
                    onPressed: null,
                    child: Text('Save & Restart'),
                  ),
                ],
              ],
            ),
        ],
      ),
    );
  }
}

class _ThemeModeSwitcher extends StatelessWidget {
  const _ThemeModeSwitcher({required this.value, this.onChanged});

  final DesktopThemeMode value;
  final ValueChanged<DesktopThemeMode>? onChanged;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);

    return Container(
      height: 28,
      padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(
        color: colors.surfaceInput,
        borderRadius: AppRadii.radiusMd,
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
    final colors = AppColors.of(context);

    return TapSurface(
      key: buttonKey,
      borderRadius: AppRadii.radiusSm,
      selected: selected,
      selectedColor: colors.surfaceElevated,
      tooltip: tooltip,
      onTap: onTap,
      child: SizedBox(
        width: 24,
        height: 22,
        child: Icon(
          icon,
          size: 13.5,
          color: selected ? colors.foreground : colors.mutedForeground,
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
    final (AppTone tone, String text, bool pulse) = switch (controller.status) {
      DaemonStatus.stopped => (AppTone.neutral, 'Stopped', false),
      DaemonStatus.starting => (AppTone.info, 'Starting…', true),
      DaemonStatus.running => (
        AppTone.success,
        'Running on :${controller.activePort}',
        true,
      ),
      DaemonStatus.runningNeedsAttention => (
        AppTone.warning,
        'Running (${controller.pendingHubCount} pending)',
        true,
      ),
      DaemonStatus.error => (AppTone.destructive, 'Error', false),
    };

    return StatusBadge(label: text, tone: tone, pulse: pulse);
  }
}
