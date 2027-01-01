import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../api/api_errors.dart';
import '../../shell/desktop_services.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/shared/env_vault_panel.dart';
import '../../ui/shared/oauth_completion_card.dart';
import '../../ui/shared/prompt_diff_apply_dialog.dart';
import '../../ui/shared/workspace_changes_panel.dart';
import '../../ui/shared/workspace_checkpoints_panel.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/app_switch.dart';
import '../../ui/widgets/app_toast.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/copy_button.dart';
import '../../ui/widgets/field.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/page_body.dart';
import '../../ui/widgets/segmented_control.dart';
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
  checkpoints,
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
  static const List<ModalNavGroup<HubWorkspaceSection>> _navGroups = [
    ModalNavGroup(
      label: 'WORKSPACE',
      items: [
        ModalNavEntry(
          itemKey: Key('ws-nav-general'),
          icon: Icons.tune_outlined,
          label: 'General & Model',
          keywords: [
            'status',
            'model',
            'budget',
            'spend',
            'folders',
            'instructions',
            'blueprint',
            'danger',
            'delete',
            'reset',
          ],
          value: HubWorkspaceSection.general,
        ),
        ModalNavEntry(
          itemKey: Key('ws-nav-team'),
          icon: Icons.group_outlined,
          label: 'Team & Roles',
          keywords: [
            'team',
            'assistant',
            'helpers',
            'roles',
            'subagents',
            'workers',
          ],
          value: HubWorkspaceSection.team,
        ),
        ModalNavEntry(
          itemKey: Key('ws-nav-tasks'),
          icon: Icons.task_alt_outlined,
          label: 'Tasks & Activity',
          keywords: [
            'tasks',
            'activity',
            'runs',
            'audit',
            'cleanup',
            'history',
          ],
          value: HubWorkspaceSection.tasks,
        ),
        ModalNavEntry(
          itemKey: Key('ws-nav-checkpoints'),
          icon: Icons.history_outlined,
          label: 'Checkpoints',
          keywords: [
            'checkpoints',
            'snapshots',
            'git',
            'changes',
            'worktree',
            'diff',
          ],
          value: HubWorkspaceSection.checkpoints,
        ),
      ],
    ),
    ModalNavGroup(
      label: 'CAPABILITIES & SAFETY',
      items: [
        ModalNavEntry(
          itemKey: Key('ws-nav-automations'),
          icon: Icons.schedule_outlined,
          label: 'Automations',
          keywords: ['automations', 'schedules', 'cron', 'webhook', 'triggers'],
          value: HubWorkspaceSection.automations,
        ),
        ModalNavEntry(
          itemKey: Key('ws-nav-knowledge'),
          icon: Icons.psychology_outlined,
          label: 'Knowledge',
          keywords: ['knowledge', 'memory', 'notes', 'facts', 'brain'],
          value: HubWorkspaceSection.knowledge,
        ),
        ModalNavEntry(
          itemKey: Key('ws-nav-safety'),
          icon: Icons.verified_user_outlined,
          label: 'Safety & Integrations',
          keywords: [
            'safety',
            'trust',
            'approval',
            'internet',
            'network',
            'binaries',
            'bun',
            'uv',
            'rg',
            'just',
            'secrets',
            'env',
            'mcp',
            'tools',
            'connectors',
            'links',
          ],
          value: HubWorkspaceSection.safety,
        ),
      ],
    ),
  ];

  late HubWorkspaceSection _section;
  String _knowledgeScope = 'workspace';
  int _checkpointsTab = 0;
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
    final colors = AppColors.of(context);
    final wsName = widget.controller.currentWorkspace?.name ?? 'Workspace';
    return SearchableSettingsModalShell<HubWorkspaceSection>(
      sidebarTitle: wsName,
      groups: _navGroups,
      selected: _section,
      searchKey: const Key('ws-settings-search'),
      searchHint: 'Search workspace settings',
      closeButtonKey: const Key('close-workspace-settings-button'),
      onSelect: (next) {
        setState(() {
          if (next == HubWorkspaceSection.knowledge) {
            _knowledgeScope = 'workspace';
          }
          _section = next;
        });
        if (next == HubWorkspaceSection.knowledge) {
          widget.controller.loadMemories(scope: 'workspace');
        }
      },
      sidebarFooter: ListenableBuilder(
        listenable: widget.controller,
        builder: (context, _) {
          final isActive = widget.controller.orchestrator?.state == 'active';
          final held = widget.controller.catalog?.dispatchHeld == true;
          final (dotColor, statusText) = !isActive
              ? (colors.mutedForeground, 'Paused')
              : held
              ? (colors.warning, 'Dispatch held')
              : (colors.success, 'Active');
          return Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
            child: Row(
              children: [
                PulsingDot(color: dotColor, size: 6, pulse: false),
                const SizedBox(width: 8),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        'Hub Workspace',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w500,
                          color: colors.foreground,
                        ),
                      ),
                      Text(
                        statusText,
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
              ],
            ),
          );
        },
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
                  HubWorkspaceSection.checkpoints => PageBody(
                    maxWidth: AppLayout.settingsContentMaxWidth,
                    children: [
                      const SettingsPageHeader(
                        title: 'Checkpoints',
                        subtitle: 'Inspect shadow-git snapshots and working tree changes.',
                      ),
                      const SizedBox(height: AppSpacing.xl),
                      if (widget.controller.currentWorkspace == null)
                        const Center(child: Text('No workspace selected.'))
                      else ...[
                        Align(
                          alignment: Alignment.centerLeft,
                          child: SegmentedControl<int>(
                            value: _checkpointsTab,
                            onChanged: (next) =>
                                setState(() => _checkpointsTab = next),
                            options: const [
                              SegmentOption(
                                value: 0,
                                label: 'Checkpoints',
                                optionKey: Key('hub-checkpoints-tab-history'),
                              ),
                              SegmentOption(
                                value: 1,
                                label: 'Working Changes',
                                optionKey: Key('hub-checkpoints-tab-changes'),
                              ),
                            ],
                          ),
                        ),
                        const SizedBox(height: AppSpacing.lg),
                        if (_checkpointsTab == 0)
                          WorkspaceCheckpointsPanel(
                            adapter: WorkspaceCheckpointsAdapter.hub(
                              widget.controller.client,
                              widget.controller.currentWorkspace!.workspace,
                            ),
                            embedded: true,
                          )
                        else
                          WorkspaceChangesPanel(
                            adapter: widget.controller.client.toChangesAdapter(
                              widget.controller.currentWorkspace!.workspace,
                            ),
                            workspaceRoot:
                                widget.controller.currentWorkspace!.workspace,
                            bridge: DesktopServicesScope.maybeOf(
                              context,
                            )?.bridge,
                            ideLauncher: DesktopServicesScope.maybeOf(
                              context,
                            )?.ideLauncher,
                            keyPrefix: 'hub',
                            embedded: true,
                          ),
                      ],
                    ],
                  ),
                  HubWorkspaceSection.automations => PageBody(
                    maxWidth: AppLayout.settingsContentMaxWidth,
                    children: [
                      const SettingsPageHeader(
                        title: 'Automations',
                        subtitle:
                            'Run recurring tasks automatically on a schedule.',
                      ),
                      const SizedBox(height: AppSpacing.xl),
                      HubSchedulesSection(controller: widget.controller),
                    ],
                  ),
                  HubWorkspaceSection.knowledge => PageBody(
                    maxWidth: AppLayout.settingsContentMaxWidth,
                    children: [
                      const SettingsPageHeader(
                        title: 'Knowledge',
                        subtitle:
                            'Notes and facts remembered for this workspace.',
                      ),
                      const SizedBox(height: AppSpacing.xl),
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
      maxWidth: AppLayout.settingsContentMaxWidth,
      children: [
        const SettingsPageHeader(
          title: 'General',
          subtitle:
              'Manage workspace status, default model, and spending limits.',
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Status',
          children: [
            if (ws != null)
              SwitchRow(
                padding: AppInsets.settingsRow,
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
              padding: AppInsets.settingsRow,
              title: 'Accepting new tasks',
              subtitle: held
                  ? 'Dispatch is paused. Queued work waits until resumed.'
                  : 'Your Assistant can assign new tasks to helpers.',
              value: !held,
              onChanged: (active) => controller.updateWorkspaceHold(!active),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Default Model',
          children: [
            Padding(
              padding: AppInsets.card,
              child: HubModelDefaultsSection(controller: controller),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Spending Limit',
          children: [
            Padding(
              padding: AppInsets.settingsRow,
              child: HubBudgetHoldSection(
                controller: controller,
                showHoldToggle: false,
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        _WorkspaceDirsSection(controller: controller),
        const SizedBox(height: AppSpacing.xl),
        _InstructionsAndBlueprintSection(controller: controller),
        const SizedBox(height: AppSpacing.xl),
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
              OutlinedButton.icon(
                key: const Key('hub-working-folder-browse'),
                style: AppButtonStyles.fieldOutlined(context),
                onPressed: _busy
                    ? null
                    : () async {
                        final current = _pathCtrl.text.trim();
                        final picked = await defaultPickDirectory(
                          initialDirectory: current.isEmpty ? null : current,
                        );
                        if (picked != null && picked.isNotEmpty && mounted) {
                          setState(() => _pathCtrl.text = picked);
                        }
                      },
                icon: const Icon(Icons.folder_open_outlined, size: 15),
                label: const Text('Browse'),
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
              FilledButton(
                style: AppButtonStyles.fieldFilled(context),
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
                            message:
                                'Remove "${dir.path}" from this workspace?',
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
      builder: (dialogCtx) => FormDialog(
        title: 'Generate instructions',
        icon: Icons.auto_fix_high_outlined,
        maxWidth: 460,
        body: Field(
          label: 'Focus or constraints (optional)',
          child: TextField(
            controller: promptCtrl,
            autofocus: true,
            minLines: 3,
            maxLines: 6,
            decoration: const InputDecoration(
              hintText: 'Optional focus or constraints for AGENTS.md…',
            ),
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

  Future<void> _proposeInstructions() async {
    final workspace = widget.controller.currentWorkspace?.workspace;
    if (_busy || workspace == null) return;
    final saved = await PromptDiffApplyDialog.show(
      context,
      adapter: widget.controller.client.toDocProposalAdapter(workspace),
      title: 'Update Workspace Instructions',
      inputLabel: 'Rule or instruction to add',
      inputHint: 'Describe the change to apply to AGENTS.md…',
      keyPrefix: 'hub-instructions',
    );
    if (saved != null && mounted) {
      AppToast.success(
        context,
        saved.checkpointId == null
            ? 'Workspace instructions updated.'
            : 'Workspace instructions updated (checkpoint ${saved.checkpointId}).',
      );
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
                key: const Key('hub-instructions-propose-btn'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _busy ? null : _proposeInstructions,
                icon: const Icon(Icons.difference_outlined, size: 15),
                label: const Text('Update with Prompt'),
              ),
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
      builder: (dialogCtx) => FormDialog(
        title: existing == null ? 'Add custom tool' : 'Edit custom tool',
        icon: Icons.build_outlined,
        maxWidth: 440,
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Field(
              label: 'Tool ID',
              child: TextField(
                controller: idCtrl,
                readOnly: existing != null,
                decoration: const InputDecoration(hintText: 'e.g. lint-docs'),
              ),
            ),
            const SizedBox(height: AppSpacing.md),
            Field(
              label: 'Description',
              child: TextField(
                controller: descCtrl,
                decoration: const InputDecoration(
                  hintText: 'What does this tool do?',
                ),
              ),
            ),
            const SizedBox(height: AppSpacing.md),
            Field(
              label: 'Command',
              child: TextField(
                controller: cmdCtrl,
                style: AppTypography.monoStyle(13.5),
                decoration: const InputDecoration(
                  hintText: 'e.g. ./scripts/lint.sh',
                ),
              ),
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
      builder: (dialogCtx) => FormDialog(
        title: 'Configure $id',
        icon: Icons.cable_outlined,
        maxWidth: 500,
        body: Field(
          label: 'Connector JSON',
          child: TextField(
            controller: jsonCtrl,
            minLines: 10,
            maxLines: 18,
            style: AppTypography.monoStyle(13.0),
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
        builder: (ctx, setLocal) => FormDialog(
          title: 'Link workspace',
          icon: Icons.add_link_outlined,
          maxWidth: 420,
          body: Field(
            label: 'Target workspace',
            child: Select<String>(
              value: target,
              options: [
                for (final w in candidates)
                  SelectOption(value: w.workspace, label: w.name),
              ],
              onChanged: (v) {
                if (v != null) setLocal(() => target = v);
              },
            ),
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
    final customTools = rawTools
        .where(
          (t) => t['category']?.toString() == 'custom' || t['editable'] == true,
        )
        .toList(growable: false);
    final builtinTools = rawTools
        .where(
          (t) => t['category']?.toString() != 'custom' && t['editable'] != true,
        )
        .toList(growable: false);
    final rawConnectors = catalog?.rawConnectors ?? const [];
    final rawPacks = catalog?.rawConnectorPacks ?? const [];
    final links = controller.workspaceLinks;

    return PageBody(
      maxWidth: AppLayout.settingsContentMaxWidth,
      children: [
        const SettingsPageHeader(
          title: 'Safety & Integrations',
          subtitle: 'Review safety approvals, internet access, secrets, and connected tools.',
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Safety Approvals',
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 6),
              child: HubTrustSection(controller: controller),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Outbound Network Policy',
          children: [
            Padding(
              padding: const EdgeInsets.all(14),
              child: HubNetworkPolicySection(controller: controller),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Standalone Binaries (.meerai/bin/)',
          children: [HubBinariesSection(controller: controller)],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Secrets & Variables',
          children: [
            Padding(
              padding: AppInsets.card,
              child: EnvVaultPanel(
                showHeader: false,
                entries: controller.workspaceEnv,
                onSet:
                    ({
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
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Connected Tools / MCP (${rawMcps.length})',
          children: [HubMcpSection(controller: controller)],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Custom Tools (${customTools.length})',
          trailing: FilledButton.icon(
            style: AppButtonStyles.compactFilled(context),
            onPressed: () => _openToolDialog(context),
            icon: const Icon(Icons.add, size: 14),
            label: const Text('Add custom tool'),
          ),
          children: [
            if (customTools.isEmpty)
              Padding(
                padding: AppInsets.card,
                child: Text(
                  'No custom tools configured.',
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              )
            else
              for (final tool in customTools)
                Builder(
                  builder: (context) {
                    final id = tool['id']?.toString() ?? 'tool';
                    final toggleName = tool['name']?.toString() ?? 'custom-$id';
                    return SettingsRow(
                      title: id,
                      subtitle:
                          tool['description']?.toString() ??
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
                                controller.toggleWorkspaceTool(toggleName, v),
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
        if (builtinTools.isNotEmpty) ...[
          const SizedBox(height: 20),
          SettingsGroup(
            title: 'Built-in Tools (${builtinTools.length})',
            children: [
              for (final tool in builtinTools)
                Builder(
                  builder: (context) {
                    final id = tool['id']?.toString() ?? 'tool';
                    final toggleName = tool['name']?.toString() ?? id;
                    return SettingsRow(
                      title: id,
                      subtitle: tool['description']?.toString(),
                      trailing: AppSwitch(
                        value: tool['enabled'] != false,
                        onChanged: (v) =>
                            controller.toggleWorkspaceTool(toggleName, v),
                      ),
                    );
                  },
                ),
            ],
          ),
        ],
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
                        label: Text('Install ${pack['name'] ?? pack['id']}'),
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
                        conn['id']?.toString() ??
                        conn['name']?.toString() ??
                        '';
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
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Workspace Links (${links.length})',
          trailing: OutlinedButton.icon(
            style: AppButtonStyles.compactOutlined(context),
            onPressed: () => _openAddLinkDialog(context),
            icon: const Icon(Icons.add_link, size: 15),
            label: const Text('Link workspace'),
          ),
          children: [
            if (links.isEmpty)
              Padding(
                padding: AppInsets.card,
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

class HubMcpSection extends StatefulWidget {
  const HubMcpSection({super.key, required this.controller});

  final HubController controller;

  @override
  State<HubMcpSection> createState() => _HubMcpSectionState();
}

class _PendingMcpOAuth {
  const _PendingMcpOAuth({
    required this.data,
    required this.initialResolvedSeq,
    required this.wasAuthenticated,
  });

  final Map<String, dynamic> data;
  final int initialResolvedSeq;
  final bool wasAuthenticated;
}

class _HubMcpSectionState extends State<HubMcpSection> {
  final Set<String> _expandedServers = {};
  final Map<String, String> _toolFilters = {};
  final Map<String, _PendingMcpOAuth> _pendingOAuth = {};
  final Set<String> _reconnectingServers = {};
  final Set<String> _busyOAuth = {};
  Timer? _oauthPollTimer;
  bool _pollingCatalog = false;
  bool _reconnectingAll = false;
  bool _approvingTrust = false;

  @override
  void initState() {
    super.initState();
    widget.controller.addListener(_syncPendingOAuth);
  }

  @override
  void didUpdateWidget(covariant HubMcpSection oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.removeListener(_syncPendingOAuth);
      widget.controller.addListener(_syncPendingOAuth);
      _syncPendingOAuth();
    }
  }

  @override
  void dispose() {
    widget.controller.removeListener(_syncPendingOAuth);
    _oauthPollTimer?.cancel();
    super.dispose();
  }

  void _ensureOAuthPollTimer() {
    if (_pendingOAuth.isEmpty || _oauthPollTimer != null) return;
    _oauthPollTimer = Timer.periodic(
      const Duration(seconds: 2),
      _pollCatalogForOAuth,
    );
  }

  void _stopOAuthPollTimerIfIdle() {
    if (_pendingOAuth.isEmpty) {
      _oauthPollTimer?.cancel();
      _oauthPollTimer = null;
    }
  }

  Future<void> _pollCatalogForOAuth(Timer timer) async {
    if (!mounted || _pendingOAuth.isEmpty) {
      timer.cancel();
      _oauthPollTimer = null;
      return;
    }
    if (_pollingCatalog) return;
    _pollingCatalog = true;
    try {
      await widget.controller.refreshCatalog();
    } finally {
      _pollingCatalog = false;
    }
  }

  String? _serverAuthStatus(String name) {
    final rawMcps = widget.controller.catalog?.rawMcpServers ?? const [];
    for (final srv in rawMcps) {
      if (srv['name']?.toString() == name) {
        return srv['auth_status']?.toString();
      }
    }
    return null;
  }

  void _syncPendingOAuth() {
    if (_pendingOAuth.isEmpty) {
      _stopOAuthPollTimerIfIdle();
      return;
    }
    final resolved = <String>[];
    for (final entry in _pendingOAuth.entries) {
      final name = entry.key;
      final pending = entry.value;
      final seq = widget.controller.mcpOAuthResolutionSeq(name);
      final status = widget.controller.mcpOAuthResolutionStatus(name);
      final authStatus = _serverAuthStatus(name);
      final resolvedViaEvent =
          seq > pending.initialResolvedSeq && status != 'failed';
      final resolvedViaStatus =
          !pending.wasAuthenticated &&
          (authStatus == 'authenticated' || authStatus == 'ready');
      if (resolvedViaEvent || resolvedViaStatus) {
        resolved.add(name);
      }
    }
    if (resolved.isEmpty) return;
    for (final name in resolved) {
      _pendingOAuth.remove(name);
    }
    _stopOAuthPollTimerIfIdle();
    if (mounted) setState(() {});
  }

  void _dismissPendingOAuth(String name) {
    _pendingOAuth.remove(name);
    _stopOAuthPollTimerIfIdle();
    if (mounted) setState(() {});
  }

  Future<void> _approveMcpTrust() async {
    if (_approvingTrust) return;
    setState(() => _approvingTrust = true);
    try {
      await widget.controller.trustWorkspace('mcp');
    } finally {
      if (mounted) setState(() => _approvingTrust = false);
    }
  }

  Future<void> _reconnectAll() async {
    if (_reconnectingAll) return;
    setState(() => _reconnectingAll = true);
    try {
      await widget.controller.reconnectMcp();
      if (!mounted) return;
      final rawMcps = widget.controller.catalog?.rawMcpServers ?? const [];
      for (final srv in rawMcps) {
        final authStatus = srv['auth_status']?.toString() ?? '';
        final name = srv['name']?.toString() ?? '';
        if (authStatus == 'needs_auth' && name.isNotEmpty) {
          AppToast.warning(
            context,
            title: 'MCP authorization required',
            'MCP "$name" is unauthorized. Saved credentials were cleared — reauthorize to reconnect.',
            dedupeKey: 'hub-mcp-unauth:$name',
          );
        }
      }
    } finally {
      if (mounted) setState(() => _reconnectingAll = false);
    }
  }

  Future<void> _reconnectOne(String name) async {
    if (_reconnectingServers.contains(name)) return;
    setState(() => _reconnectingServers.add(name));
    try {
      await widget.controller.reconnectMcp(name: name);
      if (!mounted) return;
      if (_serverAuthStatus(name) == 'needs_auth') {
        AppToast.warning(
          context,
          title: 'MCP authorization required',
          'MCP "$name" is unauthorized. Saved credentials were cleared — reauthorize to reconnect.',
          dedupeKey: 'hub-mcp-unauth:$name',
        );
      } else if (_serverAuthStatus(name) == 'authenticated' ||
          _serverAuthStatus(name) == 'ready') {
        AppToast.success(context, 'Connected MCP server "$name".');
      }
    } finally {
      if (mounted) setState(() => _reconnectingServers.remove(name));
    }
  }

  Future<void> _startOAuth(String name) async {
    if (_busyOAuth.contains(name)) return;
    setState(() => _busyOAuth.add(name));
    try {
      final result = await widget.controller.startMcpOAuth(name);
      if (!mounted || result == null) return;
      final currentAuthStatus = _serverAuthStatus(name);
      setState(() {
        _expandedServers.add(name);
        _pendingOAuth[name] = _PendingMcpOAuth(
          data: result,
          initialResolvedSeq: widget.controller.mcpOAuthResolutionSeq(name),
          wasAuthenticated: currentAuthStatus == 'authenticated',
        );
      });
      _ensureOAuthPollTimer();
      final authUrl = result['authorize_url']?.toString();
      if (authUrl != null && authUrl.isNotEmpty) {
        final uri = Uri.tryParse(authUrl);
        if (uri != null) {
          unawaited(
            launchUrl(
              uri,
              mode: LaunchMode.externalApplication,
            ).catchError((_) => false),
          );
        }
      }
    } finally {
      if (mounted) setState(() => _busyOAuth.remove(name));
    }
  }

  Future<void> _completeOAuth(String name, String rawInput) async {
    final input = rawInput.trim();
    if (input.isEmpty || _busyOAuth.contains(name)) return;
    setState(() => _busyOAuth.add(name));
    try {
      final ok = await widget.controller.completeMcpOAuth(name, input);
      if (!mounted) return;
      if (ok) {
        _dismissPendingOAuth(name);
      }
    } finally {
      if (mounted) setState(() => _busyOAuth.remove(name));
    }
  }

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
    final authHeaderCtrl = TextEditingController(
      text: existing?['auth_header']?.toString() ?? '',
    );
    final authEnvKeysCtrl = TextEditingController(
      text: (existing?['auth_env_keys'] is List)
          ? (existing!['auth_env_keys'] as List).join(', ')
          : '',
    );
    final timeoutCtrl = TextEditingController(
      text: (existing?['timeout_ms'] ?? 30000).toString(),
    );
    String transport =
        existing?['transport']?.toString() ??
        (existing?['url'] != null ? 'http' : 'stdio');
    String authKind = existing?['auth_kind']?.toString() ?? 'none';
    bool readOnly = existing?['read_only'] == true;

    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => StatefulBuilder(
        builder: (ctx, setLocal) => FormDialog(
          title: existing == null ? 'Add MCP server' : 'Edit MCP server',
          icon: Icons.electrical_services_outlined,
          maxWidth: 460,
          body: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Field(
                label: 'Name',
                child: TextField(
                  controller: nameCtrl,
                  readOnly: existing != null,
                  decoration: const InputDecoration(hintText: 'e.g. linear'),
                ),
              ),
              const SizedBox(height: AppSpacing.md),
              Field(
                label: 'Transport',
                child: Select<String>(
                  value: transport,
                  options: const [
                    SelectOption(value: 'http', label: 'HTTP / SSE'),
                    SelectOption(value: 'stdio', label: 'Stdio command'),
                  ],
                  onChanged: (v) {
                    if (v != null) setLocal(() => transport = v);
                  },
                ),
              ),
              const SizedBox(height: AppSpacing.md),
              if (transport == 'http')
                Field(
                  label: 'Server URL',
                  child: TextField(
                    controller: urlCtrl,
                    decoration: const InputDecoration(
                      hintText: 'https://example.com/mcp',
                    ),
                  ),
                )
              else ...[
                Field(
                  label: 'Command',
                  child: TextField(
                    controller: cmdCtrl,
                    decoration: const InputDecoration(hintText: 'npx'),
                  ),
                ),
                const SizedBox(height: AppSpacing.md),
                Field(
                  label: 'Arguments (space-separated)',
                  child: TextField(
                    controller: argsCtrl,
                    decoration: const InputDecoration(
                      hintText: '-y @modelcontextprotocol/server-filesystem .',
                    ),
                  ),
                ),
              ],
              const SizedBox(height: AppSpacing.md),
              Field(
                label: 'Authentication',
                child: Select<String>(
                  value: authKind,
                  options: const [
                    SelectOption(value: 'none', label: 'None'),
                    SelectOption(value: 'bearer', label: 'Bearer token'),
                    SelectOption(value: 'env', label: 'Environment vars'),
                    SelectOption(value: 'oauth', label: 'OAuth'),
                  ],
                  onChanged: (v) {
                    if (v != null) setLocal(() => authKind = v);
                  },
                ),
              ),
              if (authKind == 'bearer') ...[
                const SizedBox(height: AppSpacing.md),
                Field(
                  label: 'Auth header (optional)',
                  child: TextField(
                    controller: authHeaderCtrl,
                    decoration: const InputDecoration(
                      hintText: 'Authorization',
                    ),
                  ),
                ),
              ],
              if (authKind == 'env') ...[
                const SizedBox(height: AppSpacing.md),
                Field(
                  label: 'Auth env keys (comma-separated)',
                  child: TextField(
                    controller: authEnvKeysCtrl,
                    decoration: const InputDecoration(
                      hintText: 'API_KEY, API_SECRET',
                    ),
                  ),
                ),
              ],
              const SizedBox(height: AppSpacing.md),
              Field(
                label: 'Timeout (ms)',
                child: TextField(
                  controller: timeoutCtrl,
                  keyboardType: TextInputType.number,
                  style: AppTypography.monoStyle(13.5),
                  decoration: const InputDecoration(hintText: '30000'),
                ),
              ),
              const SizedBox(height: AppSpacing.sm),
              SwitchRow(
                title: 'Read-only server',
                value: readOnly,
                onChanged: (v) => setLocal(() => readOnly = v),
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
    final authHeader = authHeaderCtrl.text.trim();
    final authEnvKeys = authEnvKeysCtrl.text
        .split(',')
        .map((s) => s.trim())
        .where((s) => s.isNotEmpty)
        .toList(growable: false);
    final timeoutMs = int.tryParse(timeoutCtrl.text.trim()) ?? 30000;
    nameCtrl.dispose();
    urlCtrl.dispose();
    cmdCtrl.dispose();
    argsCtrl.dispose();
    authHeaderCtrl.dispose();
    authEnvKeysCtrl.dispose();
    timeoutCtrl.dispose();
    if (saved != true || name.isEmpty) return;

    final payload = <String, dynamic>{
      'name': name,
      'transport': transport,
      if (transport == 'http') 'url': url,
      if (transport == 'stdio') 'command': cmd,
      if (transport == 'stdio' && args.isNotEmpty) 'args': args,
      if (existing?['cwd'] != null) 'cwd': existing!['cwd'],
      if (existing?['headers'] is Map) 'headers': existing!['headers'],
      if (existing?['env'] is Map) 'env': existing!['env'],
      'enabled': existing?['enabled'] != false,
      'read_only': readOnly,
      'timeout_ms': timeoutMs,
      'auth_kind': authKind,
      if (authKind == 'bearer' && authHeader.isNotEmpty)
        'auth_header': authHeader,
      if (authKind == 'env' && authEnvKeys.isNotEmpty)
        'auth_env_keys': authEnvKeys,
      if (existing?['oauth_client_id'] != null)
        'oauth_client_id': existing!['oauth_client_id'],
      if (existing?['oauth_redirect_uri'] != null)
        'oauth_redirect_uri': existing!['oauth_redirect_uri'],
      if (existing?['oauth_scopes'] is List)
        'oauth_scopes': existing!['oauth_scopes'],
      if (existing?['oauth_authorization_url'] != null)
        'oauth_authorization_url': existing!['oauth_authorization_url'],
      if (existing?['oauth_token_url'] != null)
        'oauth_token_url': existing!['oauth_token_url'],
    };
    await widget.controller.upsertMcp(payload);
  }

  Future<void> _openMcpCredsDialog(
    BuildContext context,
    Map<String, dynamic> srv,
  ) async {
    final name = srv['name']?.toString() ?? 'mcp';
    final rawKeys = srv['auth_env_keys'] is List
        ? (srv['auth_env_keys'] as List)
              .map((e) => e.toString())
              .where((e) => e.isNotEmpty)
              .toList(growable: false)
        : const <String>[];
    final bearerCtrl = TextEditingController();
    final envLinesCtrl = TextEditingController(
      text: rawKeys.map((k) => '$k=').join('\n'),
    );
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => FormDialog(
        title: 'Credentials for $name',
        icon: Icons.key_outlined,
        maxWidth: 440,
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Field(
              label: 'Bearer token (optional)',
              child: TextField(
                controller: bearerCtrl,
                obscureText: true,
                decoration: const InputDecoration(
                  hintText: 'Paste bearer token',
                ),
              ),
            ),
            const SizedBox(height: AppSpacing.md),
            Field(
              label: 'Environment variables (KEY=VALUE per line)',
              child: TextField(
                controller: envLinesCtrl,
                minLines: 3,
                maxLines: 6,
                style: AppTypography.monoStyle(13.0),
                decoration: const InputDecoration(hintText: 'API_KEY=value'),
              ),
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
    final token = bearerCtrl.text.trim();
    final envValues = <String, String>{};
    for (final line in envLinesCtrl.text.split('\n')) {
      final trimmed = line.trim();
      if (trimmed.isEmpty) continue;
      final idx = trimmed.indexOf('=');
      if (idx <= 0) continue;
      final key = trimmed.substring(0, idx).trim();
      final val = trimmed.substring(idx + 1).trim();
      if (key.isNotEmpty && val.isNotEmpty) {
        envValues[key] = val;
      }
    }
    bearerCtrl.dispose();
    envLinesCtrl.dispose();
    if (saved != true || (token.isEmpty && envValues.isEmpty)) return;
    await widget.controller.saveMcpCredentials(
      name,
      bearerToken: token.isEmpty ? null : token,
      envValues: envValues,
    );
  }

  AppTone _statusTone(String status) {
    return switch (status) {
      'authenticated' || 'ready' => AppTone.success,
      'needs_auth' => AppTone.warning,
      'failed' => AppTone.destructive,
      _ => AppTone.neutral,
    };
  }

  String _statusLabel(String status) {
    return switch (status) {
      'authenticated' => 'Authenticated',
      'ready' => 'Ready',
      'needs_auth' => 'Unauthorized',
      'failed' => 'Failed',
      'disabled' => 'Disabled',
      _ => status,
    };
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.controller,
      builder: (context, _) {
        final colors = AppColors.of(context);
        final rawMcps = widget.controller.catalog?.rawMcpServers ?? const [];
        final mcpTrust =
            widget.controller.currentWorkspace?.discovery?.mcpTrust;
        final untrusted = mcpTrust == 'needs_trust';

        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (untrusted)
              Container(
                margin: const EdgeInsets.fromLTRB(12, 12, 12, 0),
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: colors.tintFill(colors.warning),
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(
                    color: colors.warning.withValues(alpha: 0.4),
                  ),
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.shield_outlined,
                      size: 16,
                      color: colors.warning,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        'MCP configuration needs approval before servers can be probed, authenticated, or reconnected.',
                        style: TextStyle(
                          fontSize: 13.0,
                          color: colors.foreground,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    FilledButton(
                      key: const Key('hub-mcp-approve-trust'),
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: _approvingTrust ? null : _approveMcpTrust,
                      child: const Text('Approve MCP trust'),
                    ),
                  ],
                ),
              ),
            Padding(
              padding: const EdgeInsets.all(12),
              child: Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  OutlinedButton.icon(
                    key: const Key('hub-mcp-reconnect-all'),
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: untrusted || _reconnectingAll || rawMcps.isEmpty
                        ? null
                        : _reconnectAll,
                    icon: _reconnectingAll
                        ? const SizedBox(
                            width: 12,
                            height: 12,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.refresh, size: 14),
                    label: const Text('Reconnect all'),
                  ),
                  const SizedBox(width: 8),
                  FilledButton.icon(
                    style: AppButtonStyles.compactFilled(context),
                    onPressed: () => _openMcpDialog(context),
                    icon: const Icon(Icons.add, size: 14),
                    label: const Text('Add MCP server'),
                  ),
                ],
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
                _buildServerCard(context, srv, untrusted),
          ],
        );
      },
    );
  }

  Widget _buildServerCard(
    BuildContext context,
    Map<String, dynamic> srv,
    bool untrusted,
  ) {
    final colors = AppColors.of(context);
    final name = srv['name']?.toString() ?? 'mcp';
    final enabled = srv['enabled'] != false;
    final transport = srv['transport']?.toString() ?? 'stdio';
    final args = srv['args'] is List ? (srv['args'] as List).join(' ') : '';
    final target = transport == 'http'
        ? (srv['url']?.toString() ?? '')
        : [
            srv['command']?.toString() ?? '',
            args,
          ].where((s) => s.isNotEmpty).join(' ');
    final authStatus =
        srv['auth_status']?.toString() ?? (enabled ? 'ready' : 'disabled');
    final authKind = srv['auth_kind']?.toString() ?? 'none';
    final authDetail = srv['auth_detail']?.toString().trim() ?? '';
    final tools = srv['tools'] is List
        ? (srv['tools'] as List)
              .map((e) => e.toString())
              .toList(growable: false)
        : const <String>[];
    final expanded = _expandedServers.contains(name);
    final pendingOAuth = _pendingOAuth[name];
    final reconnecting = _reconnectingServers.contains(name);
    final oauthBusy = _busyOAuth.contains(name);
    final showOAuthButton = transport == 'http' || authKind == 'oauth';
    final canClearAuth =
        authKind != 'none' ||
        authStatus == 'authenticated' ||
        authStatus == 'failed' ||
        authStatus == 'needs_auth';
    final filter = (_toolFilters[name] ?? '').trim().toLowerCase();
    final filteredTools = filter.isEmpty
        ? tools
        : tools
              .where((t) => t.toLowerCase().contains(filter))
              .toList(growable: false);

    return Container(
      margin: const EdgeInsets.fromLTRB(12, 0, 12, 10),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.hairline),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Wrap(
                      spacing: 6,
                      runSpacing: 4,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Text(
                          name,
                          style: const TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        StatusBadge(
                          label: _statusLabel(authStatus),
                          tone: _statusTone(authStatus),
                        ),
                        StatusBadge(label: authKind),
                        StatusBadge(label: '${tools.length} tools'),
                      ],
                    ),
                    if (target.isNotEmpty) ...[
                      const SizedBox(height: 3),
                      Text(
                        target,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ],
                  ],
                ),
              ),
              AppSwitch(
                value: enabled,
                onChanged: (v) => widget.controller.toggleMcp(name, v),
              ),
              IconButton(
                tooltip: expanded ? 'Collapse' : 'Show tools',
                onPressed: () {
                  setState(() {
                    if (expanded) {
                      _expandedServers.remove(name);
                    } else {
                      _expandedServers.add(name);
                    }
                  });
                },
                icon: Icon(
                  expanded ? Icons.expand_less : Icons.expand_more,
                  size: 18,
                ),
              ),
            ],
          ),
          if (authDetail.isNotEmpty) ...[
            const SizedBox(height: 6),
            SelectableText(
              authDetail,
              style: TextStyle(
                fontSize: 12.5,
                color: authStatus == 'failed'
                    ? colors.destructive
                    : colors.warning,
              ),
            ),
          ],
          const SizedBox(height: 8),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              OutlinedButton.icon(
                key: Key('hub-mcp-reconnect-$name'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: untrusted || reconnecting
                    ? null
                    : () => _reconnectOne(name),
                icon: reconnecting
                    ? const SizedBox(
                        width: 12,
                        height: 12,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      )
                    : const Icon(Icons.refresh, size: 13),
                label: const Text('Reconnect'),
              ),
              if (showOAuthButton)
                OutlinedButton.icon(
                  key: Key('hub-mcp-oauth-$name'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: untrusted || oauthBusy
                      ? null
                      : () => _startOAuth(name),
                  icon: oauthBusy
                      ? const SizedBox(
                          width: 12,
                          height: 12,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(Icons.login, size: 13),
                  label: Text(
                    authStatus == 'authenticated'
                        ? 'Re-authorize'
                        : 'Sign in (OAuth)',
                  ),
                ),
              OutlinedButton.icon(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => _openMcpCredsDialog(context, srv),
                icon: const Icon(Icons.key_outlined, size: 13),
                label: const Text('Credentials'),
              ),
              OutlinedButton.icon(
                key: Key('hub-mcp-clear-auth-$name'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: !canClearAuth
                    ? null
                    : () async {
                        final ok = await showConfirmDialog(
                          context,
                          title: 'Clear MCP auth?',
                          message:
                              'Clear saved auth and cached tools for "$name"?',
                          confirmLabel: 'Clear',
                          destructive: true,
                        );
                        if (ok) await widget.controller.clearMcpAuth(name);
                      },
                icon: const Icon(Icons.link_off_outlined, size: 13),
                label: const Text('Clear auth'),
              ),
              IconButton(
                tooltip: 'Edit MCP server',
                onPressed: () => _openMcpDialog(context, srv),
                icon: const Icon(Icons.edit_outlined, size: 15),
              ),
              IconButton(
                tooltip: 'Delete MCP server',
                onPressed: () async {
                  final ok = await showConfirmDialog(
                    context,
                    title: 'Delete MCP server?',
                    message: 'Delete "$name"?',
                    confirmLabel: 'Delete',
                    destructive: true,
                  );
                  if (ok) await widget.controller.deleteMcp(name);
                },
                icon: const Icon(Icons.delete_outline, size: 15),
              ),
            ],
          ),
          if (pendingOAuth != null) ...[
            const SizedBox(height: 10),
            OAuthCompletionCard(
              authorizeUrl:
                  pendingOAuth.data['authorize_url']?.toString() ?? '',
              callbackUrl: pendingOAuth.data['callback_url']?.toString(),
              title: 'Complete OAuth sign-in',
              hintText: 'Paste callback URL or authorization code',
              submitLabel: 'Complete sign-in',
              cancelLabel: 'Cancel',
              busy: oauthBusy,
              inputKey: Key('hub-mcp-oauth-input-$name'),
              submitKey: Key('hub-mcp-oauth-complete-$name'),
              cancelKey: Key('hub-mcp-oauth-cancel-$name'),
              onComplete: (val) => _completeOAuth(name, val),
              onCancel: () => _dismissPendingOAuth(name),
            ),
          ],
          if (expanded) ...[
            const SizedBox(height: 10),
            const AppDivider(),
            const SizedBox(height: 8),
            if (tools.length > 8) ...[
              TextField(
                key: Key('hub-mcp-tools-filter-$name'),
                decoration: const InputDecoration(
                  isDense: true,
                  prefixIcon: Icon(Icons.search, size: 14),
                  hintText: 'Filter tools…',
                ),
                onChanged: (v) => setState(() => _toolFilters[name] = v),
              ),
              const SizedBox(height: 8),
            ],
            if (tools.isEmpty)
              Text(
                'No tools discovered — reconnect or authenticate',
                style: Theme.of(context).textTheme.bodySmall,
              )
            else if (filteredTools.isEmpty)
              Text(
                'No tools match "$filter".',
                style: Theme.of(context).textTheme.bodySmall,
              )
            else
              Wrap(
                spacing: 6,
                runSpacing: 6,
                children: [
                  for (final tool in filteredTools)
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 3,
                      ),
                      decoration: BoxDecoration(
                        color: colors.muted.withValues(alpha: 0.45),
                        borderRadius: AppRadii.radiusSm,
                        border: Border.all(color: colors.hairline),
                      ),
                      child: SelectableText(
                        tool,
                        style: AppTypography.monoStyle(12.0),
                      ),
                    ),
                ],
              ),
          ],
        ],
      ),
    );
  }
}
