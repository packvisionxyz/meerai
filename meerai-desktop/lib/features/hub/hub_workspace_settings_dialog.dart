import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../api/api_errors.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/env_vault_panel.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/app_switch.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/page_body.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/settings_group.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/switch_row.dart';
import '../../ui/widgets/workbench_header.dart';
import 'hub_controller.dart';
import 'hub_dialogs.dart';
import 'hub_settings_sections.dart';
import 'hub_tabs.dart';

enum HubWorkspaceSection {
  general,
  team,
  tasks,
  automations,
  knowledge,
  safety,
}

class HubWorkspaceSettingsDialog extends StatefulWidget {
  const HubWorkspaceSettingsDialog({
    super.key,
    required this.controller,
    this.initialSection = HubWorkspaceSection.general,
  });

  final HubController controller;
  final HubWorkspaceSection initialSection;

  @override
  State<HubWorkspaceSettingsDialog> createState() =>
      _HubWorkspaceSettingsDialogState();
}

class _HubWorkspaceSettingsDialogState
    extends State<HubWorkspaceSettingsDialog> {
  late HubWorkspaceSection _section;
  String _knowledgeScope = 'workspace';
  bool _loading = true;
  String? _loadError;

  @override
  void initState() {
    super.initState();
    _section = widget.initialSection;
    unawaited(_load());
  }

  Future<void> _load() async {
    if (mounted) {
      setState(() {
        _loading = true;
        _loadError = null;
      });
    }
    try {
      await widget.controller.loadWorkspaceSettings();
      unawaited(widget.controller.loadWorkspaceLinks());
    } catch (err) {
      if (mounted) {
        setState(() => _loadError = formatApiError(err));
      }
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final wsName = widget.controller.currentWorkspace?.name ?? 'Workspace';

    return SplitModalShell(
      sidebarTitle: wsName,
      sidebarWidth: 236,
      maxWidth: 1120,
      maxHeight: 760,
      closeButtonKey: const Key('close-workspace-settings-button'),
      sidebar: ListView(
        children: [
          const ModalNavGroupLabel(label: 'WORKSPACE', first: true),
          ModalNavItem(
            itemKey: const Key('ws-nav-general'),
            icon: Icons.tune_outlined,
            label: 'General',
            selected: _section == HubWorkspaceSection.general,
            onTap: () =>
                setState(() => _section = HubWorkspaceSection.general),
          ),
          ModalNavItem(
            itemKey: const Key('ws-nav-team'),
            icon: Icons.group_outlined,
            label: 'Team & Helpers',
            selected: _section == HubWorkspaceSection.team,
            onTap: () => setState(() => _section = HubWorkspaceSection.team),
          ),
          ModalNavItem(
            itemKey: const Key('ws-nav-tasks'),
            icon: Icons.task_alt_outlined,
            label: 'Tasks & Activity',
            selected: _section == HubWorkspaceSection.tasks,
            onTap: () => setState(() => _section = HubWorkspaceSection.tasks),
          ),
          const ModalNavGroupLabel(label: 'CONFIGURATION'),
          ModalNavItem(
            itemKey: const Key('ws-nav-automations'),
            icon: Icons.schedule_outlined,
            label: 'Automations',
            selected: _section == HubWorkspaceSection.automations,
            onTap: () =>
                setState(() => _section = HubWorkspaceSection.automations),
          ),
          ModalNavItem(
            itemKey: const Key('ws-nav-knowledge'),
            icon: Icons.psychology_outlined,
            label: 'Knowledge',
            selected: _section == HubWorkspaceSection.knowledge,
            onTap: () {
              setState(() {
                _knowledgeScope = 'workspace';
                _section = HubWorkspaceSection.knowledge;
              });
              widget.controller.loadMemories(scope: 'workspace');
            },
          ),
          ModalNavItem(
            itemKey: const Key('ws-nav-safety'),
            icon: Icons.verified_user_outlined,
            label: 'Safety & Integrations',
            selected: _section == HubWorkspaceSection.safety,
            onTap: () => setState(() => _section = HubWorkspaceSection.safety),
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _loadError != null
          ? Center(
              child: Padding(
                padding: const EdgeInsets.all(AppSpacing.xl),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      Icons.error_outline,
                      size: 32,
                      color: AppColors.of(context).destructive,
                    ),
                    const SizedBox(height: AppSpacing.sm),
                    Text(
                      'Could not load workspace settings.',
                      style: Theme.of(context).textTheme.titleSmall,
                    ),
                    const SizedBox(height: 6),
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 420),
                      child: Text(
                        _loadError!,
                        textAlign: TextAlign.center,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ),
                    const SizedBox(height: AppSpacing.md),
                    FilledButton.icon(
                      onPressed: () => unawaited(_load()),
                      icon: const Icon(Icons.refresh, size: 16),
                      label: const Text('Retry'),
                    ),
                  ],
                ),
              ),
            )
          : ListenableBuilder(
              listenable: widget.controller,
              builder: (context, _) {
                final content = switch (_section) {
                  HubWorkspaceSection.general => _GeneralSection(
                    controller: widget.controller,
                    onWorkspaceDeleted: () {
                      if (mounted) {
                        Navigator.of(context).pop();
                      }
                    },
                  ),
                  HubWorkspaceSection.team => HubTeamTab(
                    controller: widget.controller,
                    embedded: true,
                    onOpenChat: (agentId) {
                      Navigator.of(context).pop();
                      unawaited(widget.controller.selectChatAgent(agentId));
                    },
                    onOpenKnowledgeScope: (scope) {
                      setState(() {
                        _knowledgeScope = scope;
                        _section = HubWorkspaceSection.knowledge;
                      });
                      unawaited(widget.controller.loadMemories(scope: scope));
                    },
                  ),
                  HubWorkspaceSection.tasks => HubWorkTab(
                    controller: widget.controller,
                    embedded: true,
                  ),
                  HubWorkspaceSection.automations => PageBody(
                    maxWidth: 880,
                    children: [
                      const SettingsPageHeader(
                        title: 'Automations',
                        subtitle:
                            'Run recurring tasks automatically on a schedule.',
                      ),
                      const SizedBox(height: 20),
                      HubSchedulesSection(controller: widget.controller),
                    ],
                  ),
                  HubWorkspaceSection.knowledge => PageBody(
                    maxWidth: 880,
                    children: [
                      const SettingsPageHeader(
                        title: 'Knowledge',
                        subtitle:
                            'Notes and facts remembered for this workspace.',
                      ),
                      const SizedBox(height: 20),
                      HubBrainSection(
                        controller: widget.controller,
                        initialScope: _knowledgeScope,
                        showHeader: false,
                        scopeDropdownKey: const Key(
                          'hub-memory-scope-dropdown',
                        ),
                      ),
                    ],
                  ),
                  HubWorkspaceSection.safety => _IntegrationsTrustTab(
                    controller: widget.controller,
                  ),
                };
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (widget.controller.error != null)
                      NoticeBanner(
                        message: widget.controller.error!,
                        tone: AppTone.destructive,
                        onDismiss: widget.controller.dismissError,
                      ),
                    if (widget.controller.notice != null)
                      NoticeBanner(
                        message: widget.controller.notice!,
                        tone: AppTone.success,
                        onDismiss: widget.controller.dismissNotice,
                      ),
                    Expanded(child: content),
                  ],
                );
              },
            ),
    );
  }
}

class _GeneralSection extends StatelessWidget {
  const _GeneralSection({
    required this.controller,
    required this.onWorkspaceDeleted,
  });

  final HubController controller;
  final VoidCallback onWorkspaceDeleted;

  @override
  Widget build(BuildContext context) {
    final ws = controller.currentWorkspace;
    final orch = controller.orchestrator;
    final isActive = orch?.state == 'active';
    final held = controller.catalog?.dispatchHeld == true;

    return PageBody(
      maxWidth: 880,
      children: [
        const SettingsPageHeader(
          title: 'General',
          subtitle:
              'Manage workspace status, default model, and spending limits.',
        ),
        const SizedBox(height: 22),
        SettingsGroup(
          title: 'Status',
          children: [
            if (ws != null)
              SwitchRow(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 13,
                ),
                title: 'Workspace active',
                subtitle: isActive
                    ? 'Ready to accept messages and run tasks.'
                    : 'Paused. Automated tasks will wait.',
                value: isActive,
                onChanged: (enabled) async {
                  if (enabled) {
                    await controller.startWorkspace(ws.workspace);
                  } else {
                    final ok = await showConfirmDialog(
                      context,
                      title: 'Pause workspace?',
                      message:
                          'Stop the active Assistant and pause automated runs for "${ws.name}"?',
                      confirmLabel: 'Pause',
                    );
                    if (ok) {
                      await controller.stopWorkspace(ws.workspace);
                    }
                  }
                },
              ),
            SwitchRow(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 13),
              title: 'Accepting new tasks',
              subtitle: held
                  ? 'Dispatch is paused. Queued work waits until resumed.'
                  : 'Your Assistant can assign new tasks to helpers.',
              value: !held,
              onChanged: (active) => controller.updateWorkspaceHold(!active),
            ),
          ],
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Default Model',
          children: [
            Padding(
              padding: const EdgeInsets.all(16),
              child: HubModelDefaultsSection(controller: controller),
            ),
          ],
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Spending Limit',
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 13),
              child: HubBudgetHoldSection(
                controller: controller,
                showHoldToggle: false,
              ),
            ),
          ],
        ),
        const SizedBox(height: 20),
        _WorkspaceDirsSection(controller: controller),
        const SizedBox(height: 20),
        _InstructionsAndBlueprintSection(controller: controller),
        const SizedBox(height: 18),
        const AppDivider(),
        const SizedBox(height: 14),
        HubDangerZoneSection(
          controller: controller,
          onWorkspaceDeleted: onWorkspaceDeleted,
        ),
      ],
    );
  }
}

class _WorkspaceDirsSection extends StatefulWidget {
  const _WorkspaceDirsSection({required this.controller});

  final HubController controller;

  @override
  State<_WorkspaceDirsSection> createState() => _WorkspaceDirsSectionState();
}

class _WorkspaceDirsSectionState extends State<_WorkspaceDirsSection> {
  final _pathCtrl = TextEditingController();
  String _perm = 'read';
  bool _busy = false;

  @override
  void dispose() {
    _pathCtrl.dispose();
    super.dispose();
  }

  Future<void> _saveDirs(List<Map<String, String>> next) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await widget.controller.updateWorkspaceDirs(next);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final dirs = widget.controller.catalog?.dirEntries ?? const [];
    return SettingsGroup(
      title: 'Working Folders (${dirs.length})',
      children: [
        Padding(
          padding: const EdgeInsets.all(14),
          child: Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _pathCtrl,
                  decoration: const InputDecoration(
                    hintText: '/path/to/extra/folder',
                  ),
                ),
              ),
              const SizedBox(width: 8),
              SizedBox(
                width: 96,
                child: Select<String>(
                  value: _perm,
                  options: const [
                    SelectOption(value: 'read', label: 'Read'),
                    SelectOption(value: 'edit', label: 'Edit'),
                  ],
                  onChanged: (v) {
                    if (v != null) setState(() => _perm = v);
                  },
                ),
              ),
              const SizedBox(width: 8),
              OutlinedButton(
                style: AppButtonStyles.fieldOutlined(context),
                onPressed: _busy
                    ? null
                    : () async {
                        final path = _pathCtrl.text.trim();
                        if (path.isEmpty) return;
                        final next = [
                          for (final d in dirs)
                            {'path': d.path, 'permission': d.permission},
                          {'path': path, 'permission': _perm},
                        ];
                        await _saveDirs(next);
                        if (mounted) _pathCtrl.clear();
                      },
                child: const Text('Add'),
              ),
            ],
          ),
        ),
        for (final dir in dirs)
          SettingsRow(
            title: dir.path,
            trailing: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                StatusBadge(label: dir.permission, tone: AppTone.neutral),
                IconButton(
                  tooltip: 'Remove folder',
                  onPressed: _busy
                      ? null
                      : () async {
                          final ok = await showConfirmDialog(
                            context,
                            title: 'Remove folder?',
                            message: 'Remove "${dir.path}" from this workspace?',
                            confirmLabel: 'Remove',
                          );
                          if (!ok) return;
                          final next = [
                            for (final d in dirs)
                              if (d.path != dir.path)
                                {'path': d.path, 'permission': d.permission},
                          ];
                          await _saveDirs(next);
                        },
                  icon: const Icon(Icons.delete_outline, size: 15),
                ),
              ],
            ),
          ),
      ],
    );
  }
}

class _InstructionsAndBlueprintSection extends StatefulWidget {
  const _InstructionsAndBlueprintSection({required this.controller});

  final HubController controller;

  @override
  State<_InstructionsAndBlueprintSection> createState() =>
      _InstructionsAndBlueprintSectionState();
}

class _InstructionsAndBlueprintSectionState
    extends State<_InstructionsAndBlueprintSection> {
  bool _busy = false;

  Future<void> _generateInstructions() async {
    if (_busy) return;
    final promptCtrl = TextEditingController();
    final run = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => AlertDialog(
        title: const Text('Generate instructions'),
        content: TextField(
          controller: promptCtrl,
          minLines: 3,
          maxLines: 6,
          decoration: const InputDecoration(
            hintText: 'Optional focus or constraints for AGENTS.md…',
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogCtx).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogCtx).pop(true),
            child: const Text('Generate'),
          ),
        ],
      ),
    );
    final focus = promptCtrl.text.trim();
    promptCtrl.dispose();
    if (run != true || !mounted) return;
    setState(() => _busy = true);
    try {
      final res = await widget.controller.generateWorkspaceInstructions(
        prompt: focus.isEmpty ? null : focus,
      );
      final generated = res?['instructions']?.toString().trim() ?? '';
      if (generated.isNotEmpty && mounted) {
        await showWorkerTypeBehaviorDialog(
          context,
          controller: widget.controller,
          workerType: 'orchestrator',
          title: 'Assistant',
          initialInstructions: generated,
          isBuiltin: true,
        );
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _exportBlueprint() async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      final preview = await widget.controller.fetchBlueprint();
      if (preview == null || !mounted) return;
      final ok = await showConfirmDialog(
        context,
        title: 'Export blueprint?',
        message: 'Write hub.yml into this workspace directory?',
        confirmLabel: 'Export',
      );
      if (!ok || !mounted) return;
      await widget.controller.exportBlueprint(
        baseSha256: preview.existingSha256,
      );
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _importBlueprint() async {
    if (_busy) return;
    final ok = await showConfirmDialog(
      context,
      title: 'Import blueprint?',
      message: 'Apply hub.yml settings into this workspace?',
      confirmLabel: 'Import',
    );
    if (!ok || !mounted) return;
    setState(() => _busy = true);
    try {
      await widget.controller.importBlueprint();
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return SettingsGroup(
      title: 'Instructions & Blueprint',
      children: [
        Padding(
          padding: const EdgeInsets.all(14),
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              OutlinedButton.icon(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _busy ? null : _generateInstructions,
                icon: const Icon(Icons.auto_fix_high_outlined, size: 15),
                label: const Text('Generate instructions'),
              ),
              OutlinedButton.icon(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _busy ? null : _importBlueprint,
                icon: const Icon(Icons.file_download_outlined, size: 15),
                label: const Text('Import hub.yml'),
              ),
              OutlinedButton.icon(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _busy ? null : _exportBlueprint,
                icon: const Icon(Icons.file_upload_outlined, size: 15),
                label: const Text('Export hub.yml'),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _IntegrationsTrustTab extends StatelessWidget {
  const _IntegrationsTrustTab({required this.controller});

  final HubController controller;

  Future<void> _openMcpDialog(
    BuildContext context, [
    Map<String, dynamic>? existing,
  ]) async {
    final nameCtrl = TextEditingController(
      text: existing?['name']?.toString() ?? '',
    );
    final urlCtrl = TextEditingController(
      text: existing?['url']?.toString() ?? '',
    );
    final cmdCtrl = TextEditingController(
      text: existing?['command']?.toString() ?? '',
    );
    final argsCtrl = TextEditingController(
      text: (existing?['args'] is List)
          ? (existing!['args'] as List).join(' ')
          : '',
    );
    String transport = existing?['transport']?.toString() ??
        (existing?['url'] != null ? 'http' : 'stdio');
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => StatefulBuilder(
        builder: (ctx, setLocal) => AlertDialog(
          title: Text(existing == null ? 'Add MCP server' : 'Edit MCP server'),
          content: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(
                controller: nameCtrl,
                readOnly: existing != null,
                decoration: const InputDecoration(labelText: 'Name'),
              ),
              const SizedBox(height: 8),
              Select<String>(
                value: transport,
                options: const [
                  SelectOption(value: 'http', label: 'HTTP / SSE'),
                  SelectOption(value: 'stdio', label: 'Stdio command'),
                ],
                onChanged: (v) {
                  if (v != null) setLocal(() => transport = v);
                },
              ),
              const SizedBox(height: 8),
              if (transport == 'http')
                TextField(
                  controller: urlCtrl,
                  decoration: const InputDecoration(labelText: 'Server URL'),
                )
              else ...[
                TextField(
                  controller: cmdCtrl,
                  decoration: const InputDecoration(labelText: 'Command'),
                ),
                const SizedBox(height: 8),
                TextField(
                  controller: argsCtrl,
                  decoration: const InputDecoration(
                    labelText: 'Arguments (space-separated)',
                  ),
                ),
              ],
            ],
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(dialogCtx).pop(false),
              child: const Text('Cancel'),
            ),
            FilledButton(
              onPressed: () => Navigator.of(dialogCtx).pop(true),
              child: const Text('Save'),
            ),
          ],
        ),
      ),
    );
    final name = nameCtrl.text.trim();
    final url = urlCtrl.text.trim();
    final cmd = cmdCtrl.text.trim();
    final args = argsCtrl.text
        .trim()
        .split(RegExp(r'\s+'))
        .where((s) => s.isNotEmpty)
        .toList(growable: false);
    nameCtrl.dispose();
    urlCtrl.dispose();
    cmdCtrl.dispose();
    argsCtrl.dispose();
    if (saved != true || name.isEmpty) return;
    await controller.upsertMcp({
      'name': name,
      'transport': transport,
      if (transport == 'http') 'url': url,
      if (transport == 'stdio') 'command': cmd,
      if (transport == 'stdio' && args.isNotEmpty) 'args': args,
      'enabled': existing?['enabled'] != false,
    });
  }

  Future<void> _openToolDialog(
    BuildContext context, [
    Map<String, dynamic>? existing,
  ]) async {
    final idCtrl = TextEditingController(
      text: existing?['id']?.toString() ?? '',
    );
    final descCtrl = TextEditingController(
      text: existing?['description']?.toString() ?? '',
    );
    final cmdCtrl = TextEditingController(
      text: existing?['command']?.toString() ?? '',
    );
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => AlertDialog(
        title: Text(existing == null ? 'Add custom tool' : 'Edit custom tool'),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextField(
              controller: idCtrl,
              readOnly: existing != null,
              decoration: const InputDecoration(labelText: 'Tool ID'),
            ),
            const SizedBox(height: 8),
            TextField(
              controller: descCtrl,
              decoration: const InputDecoration(labelText: 'Description'),
            ),
            const SizedBox(height: 8),
            TextField(
              controller: cmdCtrl,
              decoration: const InputDecoration(labelText: 'Command'),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogCtx).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogCtx).pop(true),
            child: const Text('Save'),
          ),
        ],
      ),
    );
    final id = idCtrl.text.trim();
    final desc = descCtrl.text.trim();
    final cmd = cmdCtrl.text.trim();
    idCtrl.dispose();
    descCtrl.dispose();
    cmdCtrl.dispose();
    if (saved != true || id.isEmpty || cmd.isEmpty) return;
    await controller.upsertWorkspaceTool({
      'id': id,
      'description': desc,
      'command': cmd,
      'enabled': existing?['enabled'] != false,
    });
  }

  Future<void> _openMcpCredsDialog(BuildContext context, String name) async {
    final bearerCtrl = TextEditingController();
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => AlertDialog(
        title: Text('Credentials for $name'),
        content: TextField(
          controller: bearerCtrl,
          obscureText: true,
          decoration: const InputDecoration(labelText: 'Bearer token'),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogCtx).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogCtx).pop(true),
            child: const Text('Save'),
          ),
        ],
      ),
    );
    final token = bearerCtrl.text.trim();
    bearerCtrl.dispose();
    if (saved != true || token.isEmpty) return;
    await controller.saveMcpCredentials(name, bearerToken: token);
  }

  Future<void> _openConnectorEditDialog(
    BuildContext context,
    Map<String, dynamic> raw,
  ) async {
    final id = raw['id']?.toString() ?? raw['name']?.toString() ?? '';
    final jsonCtrl = TextEditingController(
      text: const JsonEncoder.withIndent('  ').convert(raw),
    );
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => AlertDialog(
        title: Text('Configure $id'),
        content: SizedBox(
          width: 460,
          child: TextField(
            controller: jsonCtrl,
            minLines: 10,
            maxLines: 18,
            style: AppTypography.monoStyle(12),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogCtx).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogCtx).pop(true),
            child: const Text('Save'),
          ),
        ],
      ),
    );
    final text = jsonCtrl.text;
    jsonCtrl.dispose();
    if (saved != true) return;
    try {
      final parsed = jsonDecode(text);
      if (parsed is Map) {
        final map = Map<String, dynamic>.from(parsed);
        final config = map['config'] is Map
            ? Map<String, dynamic>.from(map['config'] as Map)
            : const <String, dynamic>{};
        await controller.saveConnector(
          id: id,
          enabled: map['enabled'] is bool ? map['enabled'] as bool : null,
          config: config,
        );
      }
    } catch (err) {
      controller.showError('Invalid JSON: $err');
    }
  }

  Future<void> _openAddLinkDialog(BuildContext context) async {
    final fromWs = controller.selectedWorkspace;
    if (fromWs == null) return;
    final candidates = controller.workspaces
        .where((w) => w.workspace != fromWs)
        .toList(growable: false);
    if (candidates.isEmpty) {
      controller.showNotice('Create another workspace to link.');
      return;
    }
    String target = candidates.first.workspace;
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => StatefulBuilder(
        builder: (ctx, setLocal) => AlertDialog(
          title: const Text('Link workspace'),
          content: Select<String>(
            value: target,
            options: [
              for (final w in candidates)
                SelectOption(value: w.workspace, label: w.name),
            ],
            onChanged: (v) {
              if (v != null) setLocal(() => target = v);
            },
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(dialogCtx).pop(false),
              child: const Text('Cancel'),
            ),
            FilledButton(
              onPressed: () => Navigator.of(dialogCtx).pop(true),
              child: const Text('Link'),
            ),
          ],
        ),
      ),
    );
    if (saved == true) {
      await controller.createWorkspaceLink(
        fromWorkspace: fromWs,
        toWorkspace: target,
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final catalog = controller.catalog;
    final rawMcps = catalog?.rawMcpServers ?? const [];
    final rawTools = catalog?.rawTools ?? const [];
    final rawConnectors = catalog?.rawConnectors ?? const [];
    final rawPacks = catalog?.rawConnectorPacks ?? const [];
    final links = controller.workspaceLinks;

    return PageBody(
      maxWidth: 880,
      children: [
        const SettingsPageHeader(
          title: 'Safety & Integrations',
          subtitle:
              'Review safety approvals, internet access, secrets, and connected tools.',
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Safety Approvals',
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 6),
              child: HubTrustSection(controller: controller),
            ),
          ],
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Internet Access',
          children: [
            Padding(
              padding: const EdgeInsets.all(16),
              child: HubNetworkPolicySection(controller: controller),
            ),
          ],
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Secrets & Variables',
          children: [
            Padding(
              padding: const EdgeInsets.all(16),
              child: EnvVaultPanel(
                showHeader: false,
                entries: controller.workspaceEnv,
                onSet: ({
                  required key,
                  required value,
                  description,
                  required isSecret,
                }) => controller.setWorkspaceEnv(
                  key: key,
                  value: value,
                  description: description,
                  isSecret: isSecret,
                ),
                onDelete: controller.deleteWorkspaceEnv,
              ),
            ),
          ],
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Connected Tools / MCP (${rawMcps.length})',
          children: [
            Padding(
              padding: const EdgeInsets.all(12),
              child: Align(
                alignment: Alignment.centerRight,
                child: OutlinedButton.icon(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => _openMcpDialog(context),
                  icon: const Icon(Icons.add, size: 14),
                  label: const Text('Add MCP server'),
                ),
              ),
            ),
            if (rawMcps.isEmpty)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
                child: Text(
                  'No external tool servers configured.',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              )
            else
              for (final srv in rawMcps)
                Builder(
                  builder: (context) {
                    final name = srv['name']?.toString() ?? 'mcp';
                    final enabled = srv['enabled'] != false;
                    return SettingsRow(
                      title: name,
                      subtitle: srv['url']?.toString() ??
                          srv['command']?.toString(),
                      trailing: Wrap(
                        spacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          IconButton(
                            tooltip: 'Set bearer token',
                            onPressed: () => _openMcpCredsDialog(context, name),
                            icon: const Icon(Icons.key_outlined, size: 15),
                          ),
                          IconButton(
                            tooltip: 'Clear auth',
                            onPressed: () async {
                              final ok = await showConfirmDialog(
                                context,
                                title: 'Clear MCP auth?',
                                message: 'Clear saved auth for "$name"?',
                                confirmLabel: 'Clear',
                              );
                              if (ok) await controller.clearMcpAuth(name);
                            },
                            icon: const Icon(Icons.link_off_outlined, size: 15),
                          ),
                          IconButton(
                            tooltip: 'Edit MCP server',
                            onPressed: () => _openMcpDialog(context, srv),
                            icon: const Icon(Icons.edit_outlined, size: 15),
                          ),
                          AppSwitch(
                            value: enabled,
                            onChanged: (v) => controller.toggleMcp(name, v),
                          ),
                          IconButton(
                            tooltip: 'Delete MCP server',
                            onPressed: () async {
                              final ok = await showConfirmDialog(
                                context,
                                title: 'Delete MCP server?',
                                message: 'Delete "$name"?',
                                confirmLabel: 'Delete',
                              );
                              if (ok) await controller.deleteMcp(name);
                            },
                            icon: const Icon(Icons.delete_outline, size: 15),
                          ),
                        ],
                      ),
                    );
                  },
                ),
          ],
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Custom Tools (${rawTools.length})',
          children: [
            Padding(
              padding: const EdgeInsets.all(12),
              child: Align(
                alignment: Alignment.centerRight,
                child: OutlinedButton.icon(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => _openToolDialog(context),
                  icon: const Icon(Icons.add, size: 14),
                  label: const Text('Add custom tool'),
                ),
              ),
            ),
            if (rawTools.isEmpty)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
                child: Text(
                  'No custom tools configured.',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              )
            else
              for (final tool in rawTools)
                Builder(
                  builder: (context) {
                    final id = tool['id']?.toString() ?? 'tool';
                    return SettingsRow(
                      title: id,
                      subtitle: tool['description']?.toString() ??
                          tool['command']?.toString(),
                      trailing: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          IconButton(
                            tooltip: 'Edit tool',
                            onPressed: () => _openToolDialog(context, tool),
                            icon: const Icon(Icons.edit_outlined, size: 15),
                          ),
                          AppSwitch(
                            value: tool['enabled'] != false,
                            onChanged: (v) =>
                                controller.toggleWorkspaceTool(id, v),
                          ),
                          IconButton(
                            tooltip: 'Delete tool',
                            onPressed: () async {
                              final ok = await showConfirmDialog(
                                context,
                                title: 'Delete custom tool?',
                                message: 'Delete "$id"?',
                                confirmLabel: 'Delete',
                              );
                              if (ok) {
                                await controller.deleteWorkspaceTool(id);
                              }
                            },
                            icon: const Icon(Icons.delete_outline, size: 15),
                          ),
                        ],
                      ),
                    );
                  },
                ),
          ],
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Connectors (${rawConnectors.length})',
          children: [
            if (rawPacks.isNotEmpty)
              Padding(
                padding: const EdgeInsets.all(12),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 6,
                  children: [
                    for (final pack in rawPacks)
                      ActionChip(
                        label: Text(
                          'Install ${pack['name'] ?? pack['id']}',
                        ),
                        onPressed: () => controller.installConnectorPack(
                          pack['id']?.toString() ?? '',
                        ),
                      ),
                  ],
                ),
              ),
            if (rawConnectors.isEmpty)
              Padding(
                padding: const EdgeInsets.all(16),
                child: Text(
                  'No connectors configured.',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              )
            else
              for (final conn in rawConnectors)
                Builder(
                  builder: (context) {
                    final id =
                        conn['id']?.toString() ?? conn['name']?.toString() ?? '';
                    final trust = conn['trust_state']?.toString();
                    return SettingsRow(
                      title: conn['name']?.toString() ?? id,
                      subtitle: trust == 'needs_trust'
                          ? 'Needs trust review before running'
                          : conn['kind']?.toString(),
                      trailing: Wrap(
                        spacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          if (trust == 'needs_trust')
                            FilledButton(
                              style: AppButtonStyles.compactFilled(context),
                              onPressed: () async {
                                final ok = await showConfirmDialog(
                                  context,
                                  title: 'Trust connector?',
                                  message: 'Allow connector "$id" to run?',
                                  confirmLabel: 'Trust',
                                );
                                if (ok) await controller.trustConnector(id);
                              },
                              child: const Text('Trust'),
                            ),
                          OutlinedButton(
                            style: AppButtonStyles.compactOutlined(context),
                            onPressed: () async {
                              final res = await controller.testConnector(id);
                              if (res != null) {
                                controller.showNotice(
                                  res['ok'] == true
                                      ? 'Connector "$id" check passed.'
                                      : (res['error']?.toString() ??
                                            'Connector check finished.'),
                                );
                              }
                            },
                            child: const Text('Test'),
                          ),
                          IconButton(
                            tooltip: 'Configure connector',
                            onPressed: () =>
                                _openConnectorEditDialog(context, conn),
                            icon: const Icon(Icons.edit_outlined, size: 15),
                          ),
                          AppSwitch(
                            value: conn['enabled'] != false,
                            onChanged: (v) =>
                                controller.saveConnector(id: id, enabled: v),
                          ),
                          IconButton(
                            tooltip: 'Delete connector',
                            onPressed: () async {
                              final ok = await showConfirmDialog(
                                context,
                                title: 'Delete connector?',
                                message: 'Delete connector "$id"?',
                                confirmLabel: 'Delete',
                              );
                              if (ok) await controller.deleteConnector(id);
                            },
                            icon: const Icon(Icons.delete_outline, size: 15),
                          ),
                        ],
                      ),
                    );
                  },
                ),
          ],
        ),
        const SizedBox(height: 20),
        SettingsGroup(
          title: 'Workspace Links (${links.length})',
          children: [
            Padding(
              padding: const EdgeInsets.all(12),
              child: Align(
                alignment: Alignment.centerRight,
                child: OutlinedButton.icon(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => _openAddLinkDialog(context),
                  icon: const Icon(Icons.add_link, size: 15),
                  label: const Text('Link workspace'),
                ),
              ),
            ),
            if (links.isEmpty)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
                child: Text(
                  'No cross-workspace links configured.',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              )
            else
              for (final link in links)
                SettingsRow(
                  title: '${link.fromWorkspace} → ${link.toWorkspace}',
                  trailing: IconButton(
                    tooltip: 'Remove link',
                    onPressed: () async {
                      final ok = await showConfirmDialog(
                        context,
                        title: 'Remove workspace link?',
                        message:
                            'Remove link from "${link.fromWorkspace}" to "${link.toWorkspace}"?',
                        confirmLabel: 'Remove',
                      );
                      if (ok) {
                        await controller.deleteWorkspaceLink(
                          fromWorkspace: link.fromWorkspace,
                          toWorkspace: link.toWorkspace,
                        );
                      }
                    },
                    icon: const Icon(Icons.delete_outline, size: 15),
                  ),
                ),
          ],
        ),
      ],
    );
  }
}
