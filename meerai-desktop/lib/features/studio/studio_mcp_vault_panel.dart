import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/mcp_dialogs.dart';
import '../../ui/shared/oauth_completion_card.dart';
import '../../ui/widgets/app_banner.dart';
import '../../ui/widgets/app_spinner.dart';
import '../../ui/widgets/app_toast.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/page_body.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/settings_group.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';

const String _globalScopeValue = '__global__';

class StudioMcpVaultPanel extends StatefulWidget {
  const StudioMcpVaultPanel({
    super.key,
    required this.client,
    this.projectId,
    this.daemonRunning = true,
    this.embedded = false,
    this.showScopePicker = true,
    this.subtitle,
  });

  final StudioApiClient client;
  final String? projectId;
  final bool daemonRunning;
  final bool embedded;
  final bool showScopePicker;
  final String? subtitle;

  @override
  State<StudioMcpVaultPanel> createState() => _StudioMcpVaultPanelState();
}

class _StudioMcpVaultPanelState extends State<StudioMcpVaultPanel> {
  final TextEditingController _searchCtrl = TextEditingController();
  List<StudioProjectInfo> _projects = const [];
  List<StudioMcpPresetInfo> _presets = const [];
  String? _selectedProjectId;
  bool _loading = false;
  late bool _showPresets = !widget.embedded;
  String? _error;
  final Map<String, String> _authorizeUrls = <String, String>{};
  final Set<String> _oauthBusy = <String>{};

  @override
  void initState() {
    super.initState();
    _selectedProjectId = widget.projectId;
    if (widget.daemonRunning) {
      unawaited(_loadInitial());
    }
  }

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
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
    if (widget.showScopePicker) {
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
    }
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
    });
    try {
      await fn();
      if (!mounted) return;
      AppToast.success(context, notice);
      await _reload();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  Future<void> _testOrReconnect(StudioMcpPresetInfo preset) async {
    setState(() => _error = null);
    try {
      await widget.client.reconnectMcpServer(
        preset.id,
        projectId: _activeProjectId,
      );
      if (!mounted) return;
      await _reload();
      if (!mounted) return;
      final refreshed = _presets.where((p) => p.id == preset.id).firstOrNull;
      if (refreshed != null && isMcpUnauthorizedStatus(refreshed.status)) {
        AppToast.warning(
          context,
          title: 'MCP authorization required',
          refreshed.detail ??
              'MCP "${preset.name}" returned 401 Unauthorized. Saved credentials were cleared.',
          actionLabel: 'Reauthorize',
          onAction: () => unawaited(_startOAuth(refreshed)),
          dedupeKey: 'studio-mcp-unauth:${preset.id}',
          duration: const Duration(seconds: 10),
        );
      } else {
        AppToast.success(context, 'Tested ${preset.name}.');
      }
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  Future<void> _startOAuth(StudioMcpPresetInfo preset) async {
    if (_oauthBusy.contains(preset.id)) return;
    setState(() {
      _oauthBusy.add(preset.id);
      _error = null;
    });
    try {
      final url = await widget.client.startMcpOAuth(
        preset.id,
        projectId: _activeProjectId,
      );
      if (!mounted) return;
      setState(() => _authorizeUrls[preset.id] = url);
      final uri = Uri.tryParse(url);
      if (uri != null) {
        unawaited(launchUrl(uri, mode: LaunchMode.externalApplication));
      }
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _oauthBusy.remove(preset.id));
    }
  }

  Future<void> _completeOAuth(
    StudioMcpPresetInfo preset,
    String callbackInput,
  ) async {
    final trimmed = callbackInput.trim();
    if (trimmed.isEmpty || _oauthBusy.contains(preset.id)) return;
    setState(() {
      _oauthBusy.add(preset.id);
      _error = null;
    });
    try {
      await widget.client.completeMcpOAuth(
        preset.id,
        trimmed,
        projectId: _activeProjectId,
      );
      if (!mounted) return;
      setState(() => _authorizeUrls.remove(preset.id));
      AppToast.success(context, 'Authorized ${preset.name}.');
      await _reload();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _oauthBusy.remove(preset.id));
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
    final initialTransport =
        preset != null &&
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
      () =>
          widget.client.deleteMcpConfig(preset.id, projectId: _activeProjectId),
      'Removed ${preset.id}.',
    );
  }

  Widget _buildServerRow(BuildContext context, StudioMcpPresetInfo preset) {
    final colors = AppColors.of(context);
    final unauthorized = isMcpUnauthorizedStatus(preset.status);
    final isHttp = preset.transports.contains('http');
    final authUrl = _authorizeUrls[preset.id];
    final detail = preset.detail?.trim() ?? '';
    return Padding(
      key: Key('studio-mcp-row-${preset.id}'),
      padding: AppInsets.settingsRow,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: 6,
            runSpacing: 4,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(
                preset.name,
                style: AppTypography.rowTitle(colors.foreground),
              ),
              if (preset.isOpenWeights)
                const StatusBadge(label: 'Open-Weights'),
              if (preset.requiresExplicitApproval)
                const StatusBadge(label: 'Editor · Ask'),
              StatusBadge(
                label: mcpStatusLabel(preset.status),
                tone: mcpStatusTone(preset.status),
              ),
              if (preset.configured && !preset.trusted)
                const StatusBadge(label: 'Needs Trust', tone: AppTone.warning),
            ],
          ),
          if (detail.isNotEmpty) ...[
            const SizedBox(height: 4),
            Text(
              detail,
              style: TextStyle(
                fontSize: 12.5,
                color: unauthorized
                    ? colors.toneTextColor(AppTone.warning)
                    : preset.status.toLowerCase() == 'failed'
                    ? colors.toneTextColor(AppTone.destructive)
                    : colors.mutedForeground,
              ),
            ),
          ],
          const SizedBox(height: 8),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              if (preset.configured && isHttp && unauthorized)
                FilledButton(
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: _oauthBusy.contains(preset.id)
                      ? null
                      : () => unawaited(_startOAuth(preset)),
                  child: Text(
                    detail.toLowerCase().contains('401')
                        ? 'Reauthorize'
                        : 'Authorize',
                  ),
                ),
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => unawaited(_configureServer(preset: preset)),
                child: const Text('Configure'),
              ),
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => unawaited(_storeBearer(preset)),
                child: Text(preset.hasCredentials ? 'Update Key' : 'Set Key'),
              ),
              if (preset.configured && isHttp && !unauthorized)
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: _oauthBusy.contains(preset.id)
                      ? null
                      : () => unawaited(_startOAuth(preset)),
                  child: const Text('Authorize OAuth'),
                ),
              if (preset.configured)
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => unawaited(_testOrReconnect(preset)),
                  child: const Text('Test / Reconnect'),
                ),
              if (preset.hasCredentials)
                TextButton(
                  style: AppButtonStyles.compactText(context),
                  onPressed: () => unawaited(
                    _runAction(
                      () => widget.client.clearMcpCredentials(
                        preset.id,
                        projectId: _activeProjectId,
                      ),
                      'Cleared credentials for ${preset.name}.',
                    ),
                  ),
                  child: const Text('Clear'),
                ),
              if (preset.configured)
                OutlinedButton(
                  style: AppButtonStyles.compactDestructive(context),
                  onPressed: () => unawaited(_removeServer(preset)),
                  child: const Text('Remove'),
                ),
            ],
          ),
          if (authUrl != null) ...[
            const SizedBox(height: 8),
            OAuthCompletionCard(
              authorizeUrl: authUrl,
              busy: _oauthBusy.contains(preset.id),
              hintText: 'Paste OAuth callback URL…',
              onComplete: (val) => _completeOAuth(preset, val),
              onCancel: () => setState(() => _authorizeUrls.remove(preset.id)),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildTrustButtons(BuildContext context) {
    return Wrap(
      spacing: AppSpacing.sm,
      runSpacing: AppSpacing.xs,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        OutlinedButton.icon(
          key: const Key('studio-mcp-trust-btn'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: () => unawaited(
            _runAction(
              () => widget.client.trustProjectMcp(_activeProjectId!),
              'Trusted project .meerai/mcp.json.',
            ),
          ),
          icon: const Icon(Icons.verified_user_outlined, size: 14),
          label: const Text('Trust Project MCP'),
        ),
        OutlinedButton(
          key: const Key('studio-mcp-revoke-btn'),
          style: AppButtonStyles.compactDestructive(context),
          onPressed: () => unawaited(
            _runAction(
              () => widget.client.revokeProjectMcp(_activeProjectId!),
              'Revoked project MCP trust.',
            ),
          ),
          child: const Text('Revoke Trust'),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final groups = <(String, String)>[
      ('custom', 'Custom'),
      ('design_2d', '2D & Design'),
      ('spatial_3d', '3D & Spatial'),
      ('aec_cad', 'Architecture & Civil'),
      ('eda_hardware', 'EDA, PCB & IC'),
      ('video_stt', 'Video & STT'),
      ('audio_voice', 'Audio & Voice'),
      ('dev_web', 'Dev & Web'),
    ];
    final scopeValue = _activeProjectId ?? _globalScopeValue;
    final scopeItems = <SelectOption<String>>[
      const SelectOption<String>(
        value: _globalScopeValue,
        label: 'Global (Studio)',
      ),
      for (final p in _projects)
        SelectOption<String>(value: p.id, label: p.name),
    ];

    final query = _searchCtrl.text.trim().toLowerCase();
    bool matchesQuery(StudioMcpPresetInfo p) {
      if (query.isEmpty) return true;
      return p.name.toLowerCase().contains(query) ||
          p.id.toLowerCase().contains(query) ||
          p.category.toLowerCase().contains(query);
    }

    final configuredItems = _presets
        .where((p) => (p.configured || p.hasCredentials) && matchesQuery(p))
        .toList(growable: false);
    final availablePresets = _presets
        .where((p) => !(p.configured || p.hasCredentials) && matchesQuery(p))
        .toList(growable: false);
    final availableGroups = [
      for (final (catId, label) in groups)
        (
          label: label,
          items: availablePresets
              .where((p) => p.category == catId)
              .toList(growable: false),
        ),
    ].where((g) => g.items.isNotEmpty).toList(growable: false);
    final totalUnconfigured = _presets
        .where((p) => !(p.configured || p.hasCredentials))
        .length;
    final hasUntrusted = configuredItems.any((p) => p.configured && !p.trusted);
    final showPresetsNow = _showPresets || query.isNotEmpty;

    final actionButtons = Wrap(
      spacing: AppSpacing.sm,
      runSpacing: AppSpacing.xs,
      children: [
        OutlinedButton.icon(
          style: widget.embedded
              ? AppButtonStyles.compactOutlined(context)
              : null,
          onPressed: _loading || !widget.daemonRunning
              ? null
              : () => unawaited(_reload()),
          icon: const Icon(Icons.refresh, size: 14),
          label: const Text('Refresh'),
        ),
        FilledButton.icon(
          key: const Key('studio-mcp-add-btn'),
          style: widget.embedded
              ? AppButtonStyles.compactFilled(context)
              : null,
          onPressed: widget.daemonRunning
              ? () => unawaited(_configureServer())
              : null,
          icon: const Icon(Icons.add, size: 14),
          label: const Text('Add Server'),
        ),
      ],
    );

    final mcpSections = <Widget>[
      if (_error != null) ...[
        AppBanner(
          tone: AppTone.destructive,
          message: _error!,
          selectable: true,
        ),
        const SizedBox(height: AppSpacing.md),
      ],
      if (_loading && _presets.isEmpty)
        const Padding(
          padding: EdgeInsets.symmetric(vertical: 24),
          child: AppSpinner.centered(),
        )
      else ...[
        SettingsGroup(
          title: 'MCP Servers (${configuredItems.length})',
          subtitle: _activeProjectId != null
              ? 'Active servers and saved credentials for this project. Presets start disabled.'
              : 'Global Studio MCP servers. Credentials stay encrypted inside Studio\'s isolated vault.',
          trailing: widget.embedded ? actionButtons : null,
          children: [
            if (widget.embedded && _activeProjectId != null && hasUntrusted)
              Padding(
                padding: AppInsets.settingsRow,
                child: Row(
                  children: [
                    const Expanded(
                      child: Text(
                        'One or more project MCP servers require trust before connecting.',
                      ),
                    ),
                    const SizedBox(width: AppSpacing.sm),
                    _buildTrustButtons(context),
                  ],
                ),
              ),
            if (configuredItems.isEmpty)
              Padding(
                padding: AppInsets.card,
                child: Text(
                  query.isNotEmpty
                      ? 'No configured MCP servers match "$query".'
                      : 'No MCP servers configured yet. Add a custom server or browse presets below.',
                  style: AppTypography.bodySecondary(colors.mutedForeground),
                ),
              )
            else
              for (final preset in configuredItems)
                _buildServerRow(context, preset),
          ],
        ),
        if (widget.embedded && _activeProjectId != null && !hasUntrusted) ...[
          const SizedBox(height: AppSpacing.sm),
          Align(
            alignment: Alignment.centerLeft,
            child: _buildTrustButtons(context),
          ),
        ],
        if (totalUnconfigured > 0) ...[
          const SizedBox(height: AppSpacing.lg),
          Row(
            children: [
              TapSurface(
                key: const Key('studio-mcp-toggle-presets'),
                borderRadius: AppRadii.radiusSm,
                onTap: () => setState(() => _showPresets = !_showPresets),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 4,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        showPresetsNow
                            ? Icons.expand_more
                            : Icons.chevron_right,
                        size: 16,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 4),
                      Text(
                        'Available Presets ($totalUnconfigured)',
                        style: AppTypography.controlLabel(
                          colors.foreground,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(width: AppSpacing.md),
              if (showPresetsNow)
                Expanded(
                  child: SearchField(
                    fieldKey: const Key('studio-mcp-search'),
                    controller: _searchCtrl,
                    hintText: 'Filter presets…',
                    onChanged: (_) => setState(() {}),
                  ),
                ),
            ],
          ),
          if (showPresetsNow) ...[
            const SizedBox(height: AppSpacing.md),
            if (availableGroups.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 12),
                child: Text(
                  'No presets match "$query".',
                  style: AppTypography.bodySecondary(colors.mutedForeground),
                ),
              )
            else
              for (var g = 0; g < availableGroups.length; g++) ...[
                if (g > 0) const SizedBox(height: AppSpacing.lg),
                SettingsGroup(
                  title: availableGroups[g].label,
                  children: [
                    for (final preset in availableGroups[g].items)
                      _buildServerRow(context, preset),
                  ],
                ),
              ],
          ],
        ],
      ],
    ];

    if (widget.embedded) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: mcpSections,
      );
    }

    final header = SettingsPageHeader(
      title: 'Studio MCP Vault',
      subtitle: widget.subtitle ?? "Presets start disabled. Credentials stay encrypted inside Studio's isolated vault.",
      trailing: actionButtons,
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

    return PageFrame(
      maxWidth: AppLayout.settingsContentMaxWidth,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          header,
          if (widget.showScopePicker) ...[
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
                            });
                            if (widget.daemonRunning) unawaited(_reload());
                          },
                        ),
                      ),
                      if (_activeProjectId != null) _buildTrustButtons(context),
                    ],
                  ),
                ),
              ],
            ),
          ],
          const SizedBox(height: AppSpacing.xl),
          Expanded(
            child: ListView(
              children: mcpSections,
            ),
          ),
        ],
      ),
    );
  }
}
