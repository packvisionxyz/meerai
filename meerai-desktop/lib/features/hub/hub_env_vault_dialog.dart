import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/hub_api_client.dart';
import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/env_vault_panel.dart';
import '../../ui/widgets/app_banner.dart';
import '../../ui/widgets/page_body.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/settings_group.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/status_badge.dart';

class HubEnvVaultView extends StatefulWidget {
  const HubEnvVaultView({
    super.key,
    required this.client,
    required this.daemonRunning,
    this.showHeader = true,
  });

  final HubApiClient client;
  final bool daemonRunning;
  final bool showHeader;

  @override
  State<HubEnvVaultView> createState() => _HubEnvVaultViewState();
}

class _HubEnvVaultViewState extends State<HubEnvVaultView> {
  List<HubWorkspace> _workspaces = const [];
  String? _workspace;
  int _workspaceEpoch = 0;
  List<WorkspaceEnvEntry> _entries = const [];
  bool _loading = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    if (widget.daemonRunning) {
      unawaited(_loadWorkspaces());
    }
  }

  @override
  void didUpdateWidget(covariant HubEnvVaultView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!oldWidget.daemonRunning && widget.daemonRunning) {
      unawaited(_loadWorkspaces());
    }
  }

  Future<void> _loadWorkspaces() async {
    final epoch = ++_workspaceEpoch;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final list = await widget.client.listWorkspaces();
      if (!mounted || epoch != _workspaceEpoch) return;
      setState(() {
        _workspaces = list;
        _workspace = list.isNotEmpty ? list.first.workspace : null;
      });
      await _loadEntries();
    } catch (err) {
      if (mounted && epoch == _workspaceEpoch) {
        setState(() {
          _loading = false;
          _error = 'Failed to load Hub workspaces: $err';
        });
      }
    }
  }

  Future<void> _loadEntries() async {
    final ws = _workspace;
    final epoch = _workspaceEpoch;
    if (ws == null) {
      if (mounted) setState(() => _loading = false);
      return;
    }
    try {
      final entries = await widget.client.listWorkspaceEnv(ws);
      if (mounted && epoch == _workspaceEpoch && ws == _workspace) {
        setState(() {
          _entries = entries;
          _loading = false;
          _error = null;
        });
      }
    } catch (err) {
      if (mounted && epoch == _workspaceEpoch && ws == _workspace) {
        setState(() {
          _loading = false;
          _error = 'Failed to load workspace secrets: $err';
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (!widget.daemonRunning) {
      return const SettingsOfflineState(
        message: 'Start the local daemon to view or update Hub secrets.',
      );
    }
    final activeWorkspace = _workspaces
        .where((w) => w.workspace == _workspace)
        .firstOrNull;
    return PageBody(
      maxWidth: AppLayout.settingsContentMaxWidth,
      children: [
        if (widget.showHeader) ...[
          const SettingsPageHeader(
            title: 'Secrets Vault',
            subtitle:
                'Encrypted secrets and plain environment variables injected into Hub worker runs.',
          ),
          const SizedBox(height: AppSpacing.xl),
        ],
        if (_workspaces.isNotEmpty) ...[
          SettingsGroup(
            title: 'Workspace',
            children: [
              SettingsRow(
                title: _workspaces.length > 1
                    ? 'Active workspace'
                    : (activeWorkspace?.name ?? _workspace ?? 'Workspace'),
                subtitle: _workspaces.length > 1
                    ? 'Choose which workspace vault to view and edit.'
                    : activeWorkspace?.workspace,
                trailing: _workspaces.length > 1
                    ? SizedBox(
                        width: 240,
                        child: Select<String>(
                          dropdownKey: const Key(
                            'hub-vault-workspace-dropdown',
                          ),
                          value: _workspace,
                          options: [
                            for (final w in _workspaces)
                              SelectOption(value: w.workspace, label: w.name),
                          ],
                          onChanged: (next) {
                            if (next == null) return;
                            setState(() {
                              _workspaceEpoch++;
                              _workspace = next;
                              _loading = true;
                            });
                            unawaited(_loadEntries());
                          },
                        ),
                      )
                    : const StatusBadge(
                        label: 'active',
                        tone: AppTone.success,
                      ),
              ),
            ],
          ),
          const SizedBox(height: AppSpacing.xl),
        ],
        if (_loading)
          const Padding(
            padding: EdgeInsets.all(24),
            child: Center(child: CircularProgressIndicator()),
          )
        else if (_error != null)
          AppBanner(
            tone: AppTone.destructive,
            message: _error!,
            selectable: true,
            trailing: OutlinedButton.icon(
              onPressed: _workspace == null ? _loadWorkspaces : _loadEntries,
              icon: const Icon(Icons.refresh, size: 15),
              label: const Text('Retry'),
            ),
          )
        else if (_workspace == null)
          Text(
            'No Hub workspace selected.',
            style: TextStyle(color: colors.mutedForeground),
          )
        else
          SettingsGroup(
            title: 'Variables & Secrets',
            children: [
              Padding(
                padding: const EdgeInsets.all(16),
                child: EnvVaultPanel(
                  showHeader: false,
                  entries: _entries,
                  onSet: ({
                    required key,
                    required value,
                    description,
                    required isSecret,
                  }) async {
                    final ws = _workspace;
                    if (ws == null) return;
                    await widget.client.setWorkspaceEnv(
                      workspace: ws,
                      key: key,
                      value: value,
                      description: description,
                      isSecret: isSecret,
                    );
                    await _loadEntries();
                  },
                  onDelete: (key) async {
                    await widget.client.deleteWorkspaceEnv(
                      workspace: _workspace!,
                      key: key,
                    );
                    await _loadEntries();
                  },
                ),
              ),
            ],
          ),
      ],
    );
  }
}

class HubEnvVaultDialog extends StatelessWidget {
  const HubEnvVaultDialog({
    super.key,
    required this.client,
    required this.daemonRunning,
  });

  final HubApiClient client;
  final bool daemonRunning;

  @override
  Widget build(BuildContext context) {
    return DialogShell(
      title: 'Hub Secrets Vault',
      icon: Icons.vpn_key_outlined,
      maxWidth: 880,
      maxHeight: 640,
      child: HubEnvVaultView(
        client: client,
        daemonRunning: daemonRunning,
        showHeader: false,
      ),
    );
  }
}
