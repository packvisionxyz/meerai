import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/mcp_dialogs.dart';
import '../../ui/widgets/app_banner.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/page_body.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/settings_group.dart';
import '../../ui/widgets/status_badge.dart';

const String _globalScopeValue = '__global__';

class StudioMcpVaultPanel extends StatefulWidget {
  const StudioMcpVaultPanel({
    super.key,
    required this.client,
    this.projectId,
    this.daemonRunning = true,
  });

  final StudioApiClient client;
  final String? projectId;
  final bool daemonRunning;

  @override
  State<StudioMcpVaultPanel> createState() => _StudioMcpVaultPanelState();
}

class _StudioMcpVaultPanelState extends State<StudioMcpVaultPanel> {
  List<StudioProjectInfo> _projects = const [];
  List<StudioMcpPresetInfo> _presets = const [];
  String? _selectedProjectId;
  bool _loading = false;
  String? _error;
  String? _notice;

  @override
  void initState() {
    super.initState();
    _selectedProjectId = widget.projectId;
    if (widget.daemonRunning) {
      unawaited(_loadInitial());
    }
  }

  @override
  void didUpdateWidget(covariant StudioMcpVaultPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId) {
      _selectedProjectId = widget.projectId;
      if (widget.daemonRunning) {
        unawaited(_reload());
      }
    }
  }

  String? get _activeProjectId {
    final pid = _selectedProjectId;
    if (pid == null || pid.isEmpty || pid == _globalScopeValue) return null;
    return pid;
  }

  Future<void> _loadInitial() async {
    try {
      final projects = await widget.client.listProjects();
      if (!mounted) return;
      setState(() {
        _projects = projects;
        if (_selectedProjectId == null && projects.isNotEmpty) {
          _selectedProjectId = projects.first.id;
        }
      });
    } catch (_) {}
    await _reload();
  }

  Future<void> _reload() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final pid = _activeProjectId;
      final list = await widget.client.fetchMcpCatalog(
        projectId: pid,
        scope: pid == null ? 'global' : 'project',
      );
      if (!mounted) return;
      setState(() => _presets = list);
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _runAction(Future<void> Function() fn, String notice) async {
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      await fn();
      if (!mounted) return;
      setState(() => _notice = notice);
      await _reload();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  Future<void> _storeBearer(StudioMcpPresetInfo preset) async {
    final token = await showMcpBearerTokenDialog(
      context,
      serverId: preset.name,
      title: 'Store token for ${preset.name}',
      hintText: 'Paste bearer token',
    );
    if (token == null || token.trim().isEmpty || !mounted) return;
    await _runAction(
      () => widget.client.storeMcpCredentials(
        preset.id,
        projectId: _activeProjectId,
        bearerToken: token.trim(),
      ),
      'Saved credentials for ${preset.name}.',
    );
  }

  Future<void> _configureServer({StudioMcpPresetInfo? preset}) async {
    final initialTransport = preset != null &&
            preset.transports.contains('http') &&
            !preset.transports.contains('stdio')
        ? 'http'
        : 'stdio';
    final result = await showMcpServerFormDialog(
      context,
      title: preset == null
          ? 'Add custom MCP server'
          : 'Configure ${preset.name}',
      confirmLabel: 'Save',
      initialId: preset?.id ?? '',
      initialTransport: initialTransport,
      initialEnabled: preset?.enabled ?? true,
      idReadOnly: preset != null,
      idKey: const Key('studio-mcp-config-id'),
      commandKey: const Key('studio-mcp-config-command'),
      urlKey: const Key('studio-mcp-config-url'),
      saveKey: const Key('studio-mcp-config-save'),
    );
    if (result == null || !mounted) return;
    await _runAction(
      () => widget.client.updateMcpConfig(
        result.serverId,
        projectId: _activeProjectId,
        enabled: result.enabled,
        transport: result.transport,
        command: result.transport == 'stdio' ? (result.command ?? '') : null,
        args: result.transport == 'stdio' ? result.args : const [],
        url: result.transport == 'http' ? (result.url ?? '') : null,
      ),
      'Saved MCP server ${result.serverId}.',
    );
  }

  Future<void> _removeServer(StudioMcpPresetInfo preset) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove ${preset.name}?',
      message: 'Remove ${preset.id} from the active MCP configuration file?',
      confirmLabel: 'Remove',
    );
    if (!confirmed || !mounted) return;
    await _runAction(
      () => widget.client.deleteMcpConfig(
        preset.id,
        projectId: _activeProjectId,
      ),
      'Removed ${preset.id}.',
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final groups = <(String, String)>[
      ('custom', 'Custom'),
      ('design_2d', '2D & Design'),
      ('spatial_3d', '3D & Spatial'),
      ('video_stt', 'Video & STT'),
      ('audio_voice', 'Audio & Voice'),
      ('dev_web', 'Dev & Web'),
    ];
    String normalizeCat(String raw) => raw == 'ai_dev_web' ? 'dev_web' : raw;
    final scopeValue = _activeProjectId ?? _globalScopeValue;
    final scopeItems = <SelectOption<String>>[
      const SelectOption<String>(
        value: _globalScopeValue,
        label: 'Global (Studio)',
      ),
      for (final p in _projects)
        SelectOption<String>(
          value: p.id,
          label: p.name,
        ),
    ];

    final header = SettingsPageHeader(
      title: 'Studio MCP Vault',
      subtitle:
          "Presets start disabled. Credentials stay encrypted inside Studio's isolated vault.",
      trailing: Wrap(
        spacing: AppSpacing.sm,
        runSpacing: AppSpacing.xs,
        children: [
          OutlinedButton.icon(
            onPressed: _loading || !widget.daemonRunning
                ? null
                : () => unawaited(_reload()),
            icon: const Icon(Icons.refresh, size: 14),
            label: const Text('Refresh'),
          ),
          FilledButton.icon(
            key: const Key('studio-mcp-add-btn'),
            onPressed: widget.daemonRunning
                ? () => unawaited(_configureServer())
                : null,
            icon: const Icon(Icons.add, size: 14),
            label: const Text('Add Server'),
          ),
        ],
      ),
    );

    if (!widget.daemonRunning) {
      return PageFrame(
        maxWidth: AppLayout.settingsContentMaxWidth,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            header,
            const Expanded(
              child: SettingsOfflineState(
                message: 'Start the local daemon to manage Studio MCP servers.',
              ),
            ),
          ],
        ),
      );
    }

    final visibleGroups = [
      for (final (catId, label) in groups)
        (
          label: label,
          items: _presets
              .where((p) => normalizeCat(p.category) == catId)
              .toList(growable: false),
        ),
    ].where((g) => g.items.isNotEmpty).toList(growable: false);

    return PageFrame(
      maxWidth: AppLayout.settingsContentMaxWidth,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          header,
          const SizedBox(height: AppSpacing.xl),
          SettingsGroup(
            title: 'Scope & Trust',
            children: [
              Padding(
                padding: AppInsets.settingsRow,
                child: Wrap(
                  spacing: AppSpacing.sm,
                  runSpacing: AppSpacing.xs,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    SizedBox(
                      width: 240,
                      child: Select<String>(
                        key: const Key('studio-mcp-scope-select'),
                        value: scopeValue,
                        options: scopeItems,
                        onChanged: (next) {
                          setState(() {
                            _selectedProjectId = next == _globalScopeValue
                                ? null
                                : next;
                            _notice = null;
                          });
                          if (widget.daemonRunning) unawaited(_reload());
                        },
                      ),
                    ),
                    if (_activeProjectId != null) ...[
                      OutlinedButton.icon(
                        key: const Key('studio-mcp-trust-btn'),
                        style: AppButtonStyles.fieldOutlined(context),
                        onPressed: () => unawaited(
                          _runAction(
                            () => widget.client.trustProjectMcp(
                              _activeProjectId!,
                            ),
                            'Trusted project .meerai/mcp.json.',
                          ),
                        ),
                        icon: const Icon(
                          Icons.verified_user_outlined,
                          size: 14,
                        ),
                        label: const Text('Trust Project MCP'),
                      ),
                      OutlinedButton(
                        key: const Key('studio-mcp-revoke-btn'),
                        style: AppButtonStyles.fieldDestructive(context),
                        onPressed: () => unawaited(
                          _runAction(
                            () => widget.client.revokeProjectMcp(
                              _activeProjectId!,
                            ),
                            'Revoked project MCP trust.',
                          ),
                        ),
                        child: const Text('Revoke Trust'),
                      ),
                    ],
                  ],
                ),
              ),
            ],
          ),
          if (_notice != null) ...[
            const SizedBox(height: AppSpacing.md),
            AppBanner(tone: AppTone.success, message: _notice!),
          ],
          if (_error != null) ...[
            const SizedBox(height: AppSpacing.md),
            AppBanner(
              tone: AppTone.destructive,
              message: _error!,
              selectable: true,
            ),
          ],
          const SizedBox(height: AppSpacing.xl),
          Expanded(
            child: _loading && _presets.isEmpty
                ? const Center(child: CircularProgressIndicator())
                : visibleGroups.isEmpty
                ? Center(
                    child: Text(
                      'No MCP presets available for this scope.',
                      style: AppTypography.bodySecondary(
                        colors.mutedForeground,
                      ),
                    ),
                  )
                : ListView(
                    children: [
                      for (var g = 0; g < visibleGroups.length; g++) ...[
                        if (g > 0) const SizedBox(height: AppSpacing.xl),
                        SettingsGroup(
                          title: visibleGroups[g].label,
                          children: [
                            for (final preset in visibleGroups[g].items)
                              Padding(
                                key: Key('studio-mcp-row-${preset.id}'),
                                padding: AppInsets.settingsRow,
                                child: Column(
                                  crossAxisAlignment:
                                      CrossAxisAlignment.stretch,
                                  children: [
                                    Wrap(
                                      spacing: 6,
                                      runSpacing: 4,
                                      crossAxisAlignment:
                                          WrapCrossAlignment.center,
                                      children: [
                                        Text(
                                          preset.name,
                                          style: AppTypography.rowTitle(
                                            colors.foreground,
                                          ),
                                        ),
                                        if (preset.isOpenWeights)
                                          const StatusBadge(
                                            label: 'Open-Weights',
                                          ),
                                        if (preset.requiresExplicitApproval)
                                          const StatusBadge(
                                            label: 'Editor · Ask',
                                          ),
                                        StatusBadge(
                                          label: preset.status,
                                          tone: mcpStatusTone(preset.status),
                                        ),
                                        if (preset.configured &&
                                            !preset.trusted)
                                          const StatusBadge(
                                            label: 'Needs Trust',
                                            tone: AppTone.warning,
                                          ),
                                      ],
                                    ),
                                    const SizedBox(height: 8),
                                    Wrap(
                                      spacing: 6,
                                      runSpacing: 6,
                                      children: [
                                        OutlinedButton(
                                          style:
                                              AppButtonStyles.compactOutlined(
                                                context,
                                              ),
                                          onPressed: () => unawaited(
                                            _configureServer(preset: preset),
                                          ),
                                          child: const Text('Configure'),
                                        ),
                                        OutlinedButton(
                                          style:
                                              AppButtonStyles.compactOutlined(
                                                context,
                                              ),
                                          onPressed: () =>
                                              unawaited(_storeBearer(preset)),
                                          child: Text(
                                            preset.hasCredentials
                                                ? 'Update Key'
                                                : 'Set Key',
                                          ),
                                        ),
                                        if (preset.configured)
                                          OutlinedButton(
                                            style:
                                                AppButtonStyles.compactOutlined(
                                                  context,
                                                ),
                                            onPressed: () => unawaited(
                                              _runAction(
                                                () => widget.client
                                                    .reconnectMcpServer(
                                                      preset.id,
                                                      projectId:
                                                          _activeProjectId,
                                                    ),
                                                'Tested ${preset.name}.',
                                              ),
                                            ),
                                            child: const Text(
                                              'Test / Reconnect',
                                            ),
                                          ),
                                        if (preset.hasCredentials)
                                          TextButton(
                                            style: AppButtonStyles.compactText(
                                              context,
                                            ),
                                            onPressed: () => unawaited(
                                              _runAction(
                                                () => widget.client
                                                    .clearMcpCredentials(
                                                      preset.id,
                                                      projectId:
                                                          _activeProjectId,
                                                    ),
                                                'Cleared credentials for ${preset.name}.',
                                              ),
                                            ),
                                            child: const Text('Clear'),
                                          ),
                                        if (preset.configured)
                                          OutlinedButton(
                                            style:
                                                AppButtonStyles.compactDestructive(
                                                  context,
                                                ),
                                            onPressed: () => unawaited(
                                              _removeServer(preset),
                                            ),
                                            child: const Text('Remove'),
                                          ),
                                      ],
                                    ),
                                  ],
                                ),
                              ),
                          ],
                        ),
                      ],
                    ],
                  ),
          ),
        ],
      ),
    );
  }
}
