import 'dart:async';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../api/agent_api_client.dart';
import '../api/client_factories.dart';
import '../api/hub_api_client.dart';
import '../api/protocol_models.dart';
import '../api/studio_api_client.dart';
import '../bridge/rust_bridge.dart';
import '../config/desktop_config.dart';
import '../config/server_config.dart';
import '../daemon/daemon_controller.dart';
import '../features/hub/hub_env_vault_dialog.dart';
import '../features/studio/studio_mcp_vault_panel.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import '../theme/app_theme.dart';
import '../ui/access_security_tab.dart';
import '../ui/general_tab.dart';
import '../ui/pick_directory.dart';
import '../ui/plugins_tab.dart';
import '../ui/settings_window.dart';
import '../ui/shared/agent_settings_panel.dart';
import '../ui/shared/hf_models_panel.dart';
import '../ui/shared/local_servers_panel.dart';
import '../ui/shared/profile_default_model_panel.dart';
import '../ui/shared/provider_vault_panel.dart';
import '../ui/status_logs_tab.dart';
import '../ui/widgets/confirm_dialog.dart';
import '../ui/widgets/copy_button.dart';
import '../ui/widgets/page_body.dart';
import '../ui/widgets/search_field.dart';
import '../ui/widgets/settings_group.dart';
import '../ui/widgets/shells.dart';
import 'shell_shortcuts.dart';

enum SettingsSection {
  general,
  shortcuts,
  agentPreferences,
  agentDefaults,
  agentProviders,
  hubDefaults,
  hubProviders,
  hubVault,
  studioDefaults,
  studioProviders,
  studioMcpVault,
  localServers,
  hfModels,
  access,
  plugins,
  logs,
}

class SettingsAndVaultDialog extends StatefulWidget {
  const SettingsAndVaultDialog({
    super.key,
    required this.controller,
    required this.requestedTabIndex,
    this.openSettingsSignal,
    required this.initialSection,
    this.hasActiveWork = false,
    this.pluginManager,
    this.bridge,
    this.hostInfo,
    this.pickDirectory,
    this.pickFile,
    this.themeMode = DesktopThemeMode.system,
    this.onThemeModeChanged,
    this.agentClientFactory,
    this.hubClientFactory,
    this.studioClientFactory,
    this.onAgentSettingsSaved,
    this.onRemoteServerUrlChanged,
    this.onOpenShortcuts,
  });

  final DaemonController controller;
  final ValueNotifier<int> requestedTabIndex;
  final ValueNotifier<int>? openSettingsSignal;
  final SettingsSection initialSection;
  final bool hasActiveWork;
  final DesktopPluginManager? pluginManager;
  final MeeraiRustBridge? bridge;
  final AgentHostInfo? hostInfo;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
  final DesktopThemeMode themeMode;
  final ValueChanged<DesktopThemeMode>? onThemeModeChanged;
  final AgentClientFactory? agentClientFactory;
  final HubClientFactory? hubClientFactory;
  final StudioClientFactory? studioClientFactory;
  final VoidCallback? onAgentSettingsSaved;
  final ValueChanged<String?>? onRemoteServerUrlChanged;
  final VoidCallback? onOpenShortcuts;

  @override
  State<SettingsAndVaultDialog> createState() => _SettingsAndVaultDialogState();
}

class _SettingsAndVaultDialogState extends State<SettingsAndVaultDialog> {
  late SettingsSection _section;
  late ServerConfig _draft;
  late String _remoteUrlDraft;
  String? _remoteUrlError;
  late DesktopThemeMode _themeMode;
  late final AgentApiClient _agentClient;
  late final HubApiClient _hubClient;
  late final StudioApiClient _studioClient;
  bool _dirty = false;
  bool _saving = false;
  bool _confirmingClose = false;
  int _lastOpenSignal = 0;
  String? _statusMessage;
  bool _statusIsError = false;

  bool get _remoteUrlDirty =>
      _remoteUrlDraft.trim() !=
      (widget.controller.remoteServerUrl ?? '').trim();

  bool get _hasUnsavedChanges => _dirty || _remoteUrlDirty;

  SettingsSection _sectionForTab(int idx) {
    return switch (idx) {
      0 => SettingsSection.general,
      1 => SettingsSection.access,
      2 => SettingsSection.plugins,
      _ => SettingsSection.logs,
    };
  }

  @override
  void initState() {
    super.initState();
    _section = widget.initialSection;
    _draft = widget.controller.config;
    _remoteUrlDraft = widget.controller.remoteServerUrl ?? '';
    _themeMode = widget.themeMode;
    _lastOpenSignal = widget.openSettingsSignal?.value ?? 0;
    final target =
        widget.controller.validServerTarget ??
        widget.controller.localServerTarget;
    _agentClient = widget.agentClientFactory != null
        ? widget.agentClientFactory!(target)
        : AgentApiClient(target: target, bridge: widget.bridge);
    _hubClient = widget.hubClientFactory != null
        ? widget.hubClientFactory!(target)
        : HubApiClient(target: target, bridge: widget.bridge);
    _studioClient = widget.studioClientFactory != null
        ? widget.studioClientFactory!(target)
        : StudioApiClient(target: target);
    widget.requestedTabIndex.addListener(_onRequestedTabChanged);
    widget.openSettingsSignal?.addListener(_onOpenSignalUpdated);
    widget.controller.addListener(_onControllerUpdated);
    widget.pluginManager?.addListener(_onPluginsUpdated);
  }

  @override
  void dispose() {
    widget.requestedTabIndex.removeListener(_onRequestedTabChanged);
    widget.openSettingsSignal?.removeListener(_onOpenSignalUpdated);
    widget.controller.removeListener(_onControllerUpdated);
    widget.pluginManager?.removeListener(_onPluginsUpdated);
    _agentClient.close();
    _hubClient.close();
    _studioClient.dispose();
    super.dispose();
  }

  void _onRequestedTabChanged() {
    if (!mounted) return;
    final next = _sectionForTab(widget.requestedTabIndex.value);
    if (next != _section) {
      setState(() => _section = next);
    }
  }

  void _onOpenSignalUpdated() {
    final current = widget.openSettingsSignal?.value ?? 0;
    if (current != _lastOpenSignal) {
      _lastOpenSignal = current;
      _onRequestedTabChanged();
    }
  }

  void _onControllerUpdated() {
    if (!mounted) return;
    final nextTarget = widget.controller.validServerTarget;
    if (nextTarget != null) {
      if (nextTarget != _agentClient.target) {
        _agentClient.updateTarget(nextTarget);
      }
      if (nextTarget != _hubClient.target) {
        _hubClient.updateTarget(nextTarget);
      }
      if (nextTarget != _studioClient.target) {
        _studioClient.updateTarget(nextTarget);
      }
    }
    setState(() {
      if (!_dirty) {
        _draft = widget.controller.config;
      }
      if (!_remoteUrlDirty) {
        _remoteUrlDraft = widget.controller.remoteServerUrl ?? '';
      }
    });
  }

  void _onPluginsUpdated() {
    if (!mounted) return;
    setState(() {
      if (widget.pluginManager != null) {
        _themeMode = widget.pluginManager!.themeMode;
      }
    });
  }

  void _updateDraft(ServerConfig next) {
    setState(() {
      _draft = next;
      _dirty = next != widget.controller.config;
      _statusMessage = null;
      _statusIsError = false;
    });
  }

  void _updateRemoteUrlDraft(String raw) {
    setState(() {
      _remoteUrlDraft = raw;
      _remoteUrlError = null;
      _statusMessage = null;
      _statusIsError = false;
    });
  }

  void _handleThemeModeChanged(DesktopThemeMode mode) {
    setState(() => _themeMode = mode);
    widget.onThemeModeChanged?.call(mode);
  }

  Future<String?> _defaultPickDirectory({String? initialDirectory}) {
    return getDirectoryPath(initialDirectory: initialDirectory);
  }

  String? _validateRemoteUrl(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return null;
    final uri = Uri.tryParse(trimmed);
    if (uri == null ||
        (uri.scheme != 'https' && uri.scheme != 'http') ||
        uri.host.isEmpty) {
      return 'Remote server URL must be a valid http:// or https:// URL.';
    }
    return null;
  }

  Future<void> _requestClose() async {
    if (_confirmingClose || !mounted) return;
    if (!_hasUnsavedChanges) {
      Navigator.of(context).pop();
      return;
    }
    _confirmingClose = true;
    final discard = await showConfirmDialog(
      context,
      title: 'Discard unsaved changes?',
      message:
          'You have unsaved settings changes. Close Settings and discard them?',
      confirmLabel: 'Discard',
      cancelLabel: 'Keep Editing',
    );
    _confirmingClose = false;
    if (discard && mounted) {
      Navigator.of(context).pop();
    }
  }

  Future<void> _save({bool restart = false}) async {
    if (_remoteUrlDirty) {
      final remoteErr = _validateRemoteUrl(_remoteUrlDraft);
      if (remoteErr != null) {
        setState(() {
          _section = SettingsSection.access;
          _remoteUrlError = remoteErr;
          _statusIsError = true;
          _statusMessage = remoteErr;
        });
        return;
      }
    }

    if (restart && widget.controller.isRunning) {
      final msg = widget.hasActiveWork
          ? 'Active Agent or Hub work is in progress. Save settings and restart the server now?'
          : 'Save settings and restart the running Meerai server?';
      final confirmed = await showConfirmDialog(
        context,
        title: 'Save & restart server?',
        message: msg,
        confirmLabel: 'Save & Restart',
      );
      if (!confirmed || !mounted) return;
    }

    setState(() {
      _saving = true;
      _statusMessage = null;
      _statusIsError = false;
      _remoteUrlError = null;
    });
    final errors = await widget.controller.saveConfig(
      _draft,
      restartIfRunning: restart,
    );
    if (!mounted) return;
    if (errors.isEmpty && _remoteUrlDirty) {
      final trimmedRemote = _remoteUrlDraft.trim();
      _remoteUrlDraft = trimmedRemote;
      widget.onRemoteServerUrlChanged?.call(
        trimmedRemote.isEmpty ? null : trimmedRemote,
      );
    }
    setState(() {
      _saving = false;
      if (errors.isEmpty) {
        _dirty = false;
        _statusIsError = false;
        _statusMessage = restart
            ? 'Configuration saved and server restarted.'
            : 'Configuration saved.';
      } else {
        _statusIsError = true;
        _statusMessage = errors.first;
      }
    });
  }

  void _navigateServerTab(int idx) {
    setState(() {
      _section = _sectionForTab(idx);
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final pickDir = widget.pickDirectory ?? _defaultPickDirectory;
    final showSaveFooter =
        _section == SettingsSection.general ||
        _section == SettingsSection.access;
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

    final navGroups = <ModalNavGroup<SettingsSection>>[
      ModalNavGroup(
        label: 'PREFERENCES',
        items: const [
          ModalNavEntry(
            itemKey: Key('settings-nav-general'),
            icon: Icons.tune_outlined,
            label: 'General',
            keywords: [
              'theme',
              'light',
              'dark',
              'system',
              'host',
              'port',
              'workspace',
              'quit',
              'login',
              'autostart',
              'appearance',
            ],
            value: SettingsSection.general,
          ),
          ModalNavEntry(
            itemKey: Key('settings-nav-shortcuts'),
            icon: Icons.keyboard_outlined,
            label: 'Keyboard Shortcuts',
            keywords: [
              'shortcuts',
              'hotkeys',
              'keybindings',
              'keyboard',
              'navigation',
              'composer',
            ],
            value: SettingsSection.shortcuts,
          ),
        ],
      ),
      ModalNavGroup(
        label: 'AGENT',
        items: const [
          ModalNavEntry(
            itemKey: Key('settings-nav-agent-preferences'),
            icon: Icons.smart_toy_outlined,
            label: 'Agent Preferences',
            keywords: [
              'agent',
              'preferences',
              'sandbox',
              'cache',
              'reasoning',
              'flex',
              'limits',
              'prune',
              'verbatim',
            ],
            value: SettingsSection.agentPreferences,
          ),
          ModalNavEntry(
            itemKey: Key('settings-nav-agent-defaults'),
            icon: Icons.tune_outlined,
            label: 'Agent Default Model',
            keywords: [
              'agent',
              'default',
              'model',
              'provider',
              'openrouter',
              'routing',
              'llm',
            ],
            value: SettingsSection.agentDefaults,
          ),
          ModalNavEntry(
            itemKey: Key('settings-nav-agent-providers'),
            icon: Icons.key_outlined,
            label: 'Agent Providers',
            keywords: [
              'agent',
              'providers',
              'api',
              'key',
              'model',
              'anthropic',
              'openai',
              'gemini',
            ],
            value: SettingsSection.agentProviders,
          ),
        ],
      ),
      ModalNavGroup(
        label: 'HUB',
        items: const [
          ModalNavEntry(
            itemKey: Key('settings-nav-hub-defaults'),
            icon: Icons.tune_outlined,
            label: 'Hub Default Model',
            keywords: ['hub', 'default', 'model', 'provider', 'llm', 'global'],
            value: SettingsSection.hubDefaults,
          ),
          ModalNavEntry(
            itemKey: Key('settings-nav-hub-providers'),
            icon: Icons.key_outlined,
            label: 'Hub Providers',
            keywords: [
              'hub',
              'providers',
              'api',
              'key',
              'model',
              'anthropic',
              'openai',
              'gemini',
            ],
            value: SettingsSection.hubProviders,
          ),
          ModalNavEntry(
            itemKey: Key('settings-nav-hub-vault'),
            icon: Icons.vpn_key_outlined,
            label: 'Secrets Vault',
            keywords: [
              'hub',
              'secrets',
              'env',
              'environment',
              'variables',
              'vault',
            ],
            value: SettingsSection.hubVault,
          ),
        ],
      ),
      ModalNavGroup(
        label: 'STUDIO',
        items: const [
          ModalNavEntry(
            itemKey: Key('settings-nav-studio-defaults'),
            icon: Icons.tune_outlined,
            label: 'Studio Default Model',
            keywords: [
              'studio',
              'default',
              'model',
              'provider',
              'llm',
              'global',
            ],
            value: SettingsSection.studioDefaults,
          ),
          ModalNavEntry(
            itemKey: Key('settings-nav-studio-providers'),
            icon: Icons.key_outlined,
            label: 'Studio Providers',
            keywords: [
              'studio',
              'providers',
              'api',
              'key',
              'model',
              'isolated',
              'vault',
            ],
            value: SettingsSection.studioProviders,
          ),
          ModalNavEntry(
            itemKey: Key('settings-nav-studio-mcp-vault'),
            icon: Icons.extension_outlined,
            label: 'Studio MCP Vault',
            keywords: [
              'studio',
              'mcp',
              'vault',
              'comfyui',
              'blender',
              'wan',
              'trellis',
              'kokoro',
            ],
            value: SettingsSection.studioMcpVault,
          ),
        ],
      ),
      ModalNavGroup(
        label: 'LOCAL MODELS',
        items: const [
          ModalNavEntry(
            itemKey: Key('settings-nav-local-servers'),
            icon: Icons.dns_outlined,
            label: 'Local Servers',
            keywords: [
              'local',
              'server',
              'llama',
              'llama-server',
              'llama.cpp',
              'mlx',
              'models.ini',
              'start',
              'stop',
              'logs',
              'cache',
            ],
            value: SettingsSection.localServers,
          ),
          ModalNavEntry(
            itemKey: Key('settings-nav-hf-models'),
            icon: Icons.downloading_outlined,
            label: 'Hugging Face',
            keywords: [
              'hugging',
              'face',
              'hf',
              'gguf',
              'local',
              'models',
              'download',
              'ollama',
              'llama',
              'shared',
            ],
            value: SettingsSection.hfModels,
          ),
        ],
      ),
      ModalNavGroup(
        label: 'SYSTEM',
        items: [
          const ModalNavEntry(
            itemKey: Key('settings-nav-access'),
            icon: Icons.shield_outlined,
            label: 'Access & Remote',
            keywords: [
              'remote',
              'network',
              'cloudflare',
              'token',
              'bind',
              'origins',
              'cors',
              'security',
            ],
            value: SettingsSection.access,
          ),
          ModalNavEntry(
            itemKey: const Key('settings-nav-plugins'),
            icon: Icons.extension_outlined,
            label: 'Plugins',
            keywords: const ['plugins', 'cloudflared', 'tunnel', 'extensions'],
            value: SettingsSection.plugins,
            badgeColor: hasPluginError ? colors.destructive : null,
          ),
          ModalNavEntry(
            itemKey: const Key('settings-nav-logs'),
            icon: Icons.article_outlined,
            label: 'Status & Logs',
            keywords: const [
              'status',
              'logs',
              'daemon',
              'server',
              'health',
              'diagnostics',
            ],
            value: SettingsSection.logs,
            badgeColor: hasAttention
                ? (controller.status == DaemonStatus.error
                      ? colors.destructive
                      : colors.warning)
                : null,
          ),
        ],
      ),
    ];

    final (
      Color daemonDotColor,
      String daemonLabel,
    ) = switch (controller.status) {
      DaemonStatus.running || DaemonStatus.runningNeedsAttention => (
        colors.success,
        controller.remoteServerUrl != null &&
                controller.remoteServerUrl!.isNotEmpty
            ? 'Remote'
            : 'Local :${controller.activePort}',
      ),
      DaemonStatus.starting => (colors.mutedForeground, 'Not connected'),
      DaemonStatus.error => (colors.destructive, 'Error'),
      DaemonStatus.stopped => (colors.mutedForeground, 'Stopped'),
    };
    final versionLabel = controller.statusInfo?.version;

    return PopScope(
      canPop: !_hasUnsavedChanges,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) {
          unawaited(_requestClose());
        }
      },
      child: SearchableSettingsModalShell<SettingsSection>(
        sidebarTitle: 'Settings',
        groups: navGroups,
        selected: _section,
        onSelect: (next) => setState(() => _section = next),
        searchKey: const Key('settings-search-input'),
        searchHint: 'Search settings',
        closeButtonKey: const Key('close-settings-button'),
        onClose: () => unawaited(_requestClose()),
        sidebarFooter: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
          child: Row(
            children: [
              PulsingDot(color: daemonDotColor, size: 6, pulse: false),
              const SizedBox(width: 8),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      'Meerai Daemon',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w500,
                        color: colors.foreground,
                      ),
                    ),
                    Text(
                      daemonLabel,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.monoStyle(
                        12.5,
                        color: colors.mutedForeground,
                        height: 1.2,
                      ),
                    ),
                  ],
                ),
              ),
              if (versionLabel != null && versionLabel.isNotEmpty)
                Text(
                  versionLabel,
                  style: AppTypography.monoStyle(
                    12.0,
                    color: colors.mutedForeground,
                    height: 1.2,
                  ),
                ),
            ],
          ),
        ),
        footer: showSaveFooter
            ? SettingsFooterBar(
                decorated: false,
                statusText:
                    _statusMessage ??
                    (_hasUnsavedChanges
                        ? 'Unsaved changes'
                        : 'All changes saved'),
                statusTone: _statusMessage != null
                    ? (_statusIsError ? AppTone.destructive : AppTone.success)
                    : null,
                actions: [
                  if (_hasUnsavedChanges)
                    TextButton(
                      onPressed: _saving
                          ? null
                          : () {
                              FocusScope.of(context).unfocus();
                              setState(() {
                                _draft = controller.config;
                                _remoteUrlDraft =
                                    controller.remoteServerUrl ?? '';
                                _remoteUrlError = null;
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
              )
            : null,
        body: switch (_section) {
          SettingsSection.general => GeneralTab(
            config: _draft,
            onChanged: _updateDraft,
            pickDirectory: pickDir,
            themeMode: _themeMode,
            onThemeModeChanged: _handleThemeModeChanged,
          ),
          SettingsSection.shortcuts => const ShortcutsSettingsSection(),
          SettingsSection.access => AccessSecurityTab(
            config: _draft,
            controller: controller,
            onChanged: _updateDraft,
            remoteServerUrl: controller.remoteServerUrl,
            remoteUrlDraft: _remoteUrlDraft,
            remoteUrlError: _remoteUrlError,
            onRemoteUrlDraftChanged: _updateRemoteUrlDraft,
            onRemoteServerUrlChanged: (url) {
              setState(() {
                _remoteUrlDraft = url ?? '';
                _remoteUrlError = null;
              });
              widget.onRemoteServerUrlChanged?.call(url);
            },
          ),
          SettingsSection.plugins => PluginsTab(
            controller: controller,
            pluginManager: widget.pluginManager,
            onNavigateTab: _navigateServerTab,
            pickFile: widget.pickFile,
          ),
          SettingsSection.logs => StatusLogsTab(
            controller: controller,
            pluginManager: widget.pluginManager,
          ),
          SettingsSection.agentPreferences => AgentSettingsPanel(
            client: _agentClient,
            hostInfo: widget.hostInfo,
            themeMode: _themeMode,
            onThemeModeChanged: _handleThemeModeChanged,
            daemonRunning: controller.isRunning,
            onSettingsSaved: widget.onAgentSettingsSaved,
          ),
          SettingsSection.agentDefaults => ProfileDefaultModelPanel(
            key: const ValueKey('agent-defaults-view'),
            title: 'Agent Default Model',
            description: 'Choose the default provider, model, max context window, reasoning effort, and temperature for new Agent sessions.',
            daemonRunning: controller.isRunning,
            fetchCatalog: _agentClient.fetchProvidersCatalog,
            saveDefaultModel: _agentClient.setDefaultModel,
            saveProviderExtension: _agentClient.setProviderExtension,
            probeProviderModels: _agentClient.probeProviderModels,
            setModelContextWindow: _agentClient.setModelContextWindow,
            providersButtonLabel: 'Agent Providers',
            onOpenProviders: () =>
                setState(() => _section = SettingsSection.agentProviders),
          ),
          SettingsSection.agentProviders => ProviderVaultPanel(
            key: const ValueKey('agent-providers-view'),
            adapter: ProviderVaultAdapter.agent(_agentClient),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
            onOpenLocalServers: () =>
                setState(() => _section = SettingsSection.localServers),
            onOpenHfModels: () =>
                setState(() => _section = SettingsSection.hfModels),
          ),
          SettingsSection.hubDefaults => ProfileDefaultModelPanel(
            key: const ValueKey('hub-defaults-view'),
            title: 'Hub Default Model',
            description: 'Choose the default provider, model, max context window, reasoning effort, and temperature for Hub workspaces that do not set an override.',
            daemonRunning: controller.isRunning,
            fetchCatalog: _hubClient.fetchProvidersCatalog,
            saveDefaultModel: _hubClient.setDefaultModel,
            saveProviderExtension: _hubClient.setProviderExtension,
            probeProviderModels: _hubClient.probeProviderModels,
            setModelContextWindow: _hubClient.setModelContextWindow,
            providersButtonLabel: 'Hub Providers',
            onOpenProviders: () =>
                setState(() => _section = SettingsSection.hubProviders),
          ),
          SettingsSection.hubProviders => ProviderVaultPanel(
            key: const ValueKey('hub-providers-view'),
            adapter: ProviderVaultAdapter.hub(_hubClient),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
            onOpenLocalServers: () =>
                setState(() => _section = SettingsSection.localServers),
            onOpenHfModels: () =>
                setState(() => _section = SettingsSection.hfModels),
          ),
          SettingsSection.localServers => LocalServersPanel.agent(
            _agentClient,
            key: const ValueKey('shared-local-servers-view'),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
            onOpenHfModels: () =>
                setState(() => _section = SettingsSection.hfModels),
          ),
          SettingsSection.hfModels => HfModelsPanel(
            key: const ValueKey('shared-hf-models-view'),
            adapter: HfModelsAdapter.shared(_agentClient),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
            onOpenLocalServers: () =>
                setState(() => _section = SettingsSection.localServers),
          ),
          SettingsSection.hubVault => HubEnvVaultView(
            client: _hubClient,
            daemonRunning: controller.isRunning,
          ),
          SettingsSection.studioDefaults => ProfileDefaultModelPanel(
            key: const ValueKey('studio-defaults-view'),
            title: 'Studio Default Model',
            description: 'Choose the default provider, model, max context window, reasoning effort, and temperature for Studio projects and workers that do not set an override.',
            daemonRunning: controller.isRunning,
            fetchCatalog: _studioClient.fetchProvidersCatalog,
            saveDefaultModel: _studioClient.setDefaultModel,
            saveProviderExtension: _studioClient.setProviderExtension,
            probeProviderModels: _studioClient.probeProviderModels,
            setModelContextWindow: _studioClient.setModelContextWindow,
            providersButtonLabel: 'Studio Providers',
            onOpenProviders: () =>
                setState(() => _section = SettingsSection.studioProviders),
          ),
          SettingsSection.studioProviders => ProviderVaultPanel(
            key: const ValueKey('studio-providers-view'),
            adapter: ProviderVaultAdapter.studio(_studioClient),
            daemonRunning: controller.isRunning,
            pickDirectory: pickDir,
            onOpenLocalServers: () =>
                setState(() => _section = SettingsSection.localServers),
            onOpenHfModels: () =>
                setState(() => _section = SettingsSection.hfModels),
          ),
          SettingsSection.studioMcpVault => StudioMcpVaultPanel(
            key: const ValueKey('studio-mcp-vault-view'),
            client: _studioClient,
            daemonRunning: controller.isRunning,
            subtitle: 'Global Studio MCP defaults and encrypted credentials. Override per project in Project Settings → MCPs & Tools.',
          ),
        },
      ),
    );
  }
}

class ShortcutsSettingsSection extends StatefulWidget {
  const ShortcutsSettingsSection({super.key});

  @override
  State<ShortcutsSettingsSection> createState() =>
      _ShortcutsSettingsSectionState();
}

class _ShortcutsSettingsSectionState extends State<ShortcutsSettingsSection> {
  final TextEditingController _searchCtrl = TextEditingController();

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final query = _searchCtrl.text.trim().toLowerCase();
    final filtered = [
      for (final group in shellShortcutGroups())
        (
          title: group.title,
          rows: [
            for (final entry in group.entries)
              if (query.isEmpty ||
                  entry.action.toLowerCase().contains(query) ||
                  entry.keys.toLowerCase().contains(query) ||
                  group.title.toLowerCase().contains(query))
                entry,
          ],
        ),
    ].where((g) => g.rows.isNotEmpty).toList(growable: false);

    return PageBody(
      maxWidth: AppLayout.settingsContentMaxWidth,
      children: [
        const SettingsPageHeader(
          title: 'Keyboard Shortcuts',
          subtitle: 'Keyboard shortcuts for quick navigation and control.',
        ),
        const SizedBox(height: AppSpacing.xl),
        SearchField(
          fieldKey: const Key('shortcuts-search-input'),
          controller: _searchCtrl,
          hintText: 'Filter shortcuts…',
          onChanged: (_) => setState(() {}),
        ),
        const SizedBox(height: AppSpacing.xl),
        if (filtered.isEmpty)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 16),
            child: Text(
              'No shortcuts match "$query".',
              style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
            ),
          )
        else
          for (var i = 0; i < filtered.length; i++) ...[
            if (i > 0) const SizedBox(height: AppSpacing.xl),
            SettingsGroup(
              title: filtered[i].title,
              children: [
                for (final row in filtered[i].rows)
                  SettingsRow(
                    title: row.action,
                    trailing: KeycapBadge(keys: row.keys),
                  ),
              ],
            ),
          ],
      ],
    );
  }
}
