import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/brain_panel.dart';
import '../../ui/shared/provider_model_controls.dart';
import '../../ui/widgets/app_card.dart';
import '../../ui/widgets/app_switch.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/field.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/list_row.dart';
import '../../ui/widgets/page_body.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/settings_group.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/stat_strip.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';
import 'hub_controller.dart';
import 'hub_dialogs.dart';
import 'hub_inline_cards.dart';

class HubTeamTab extends StatefulWidget {
  const HubTeamTab({
    super.key,
    required this.controller,
    required this.onOpenChat,
    this.onOpenKnowledgeScope,
    this.embedded = false,
  });

  final HubController controller;
  final ValueChanged<String> onOpenChat;
  final ValueChanged<String>? onOpenKnowledgeScope;
  final bool embedded;

  @override
  State<HubTeamTab> createState() => _HubTeamTabState();
}

class _HubTeamTabState extends State<HubTeamTab> {
  bool _showStoppedWorkers = false;
  bool _clearingStopped = false;

  String _shortId(String id) {
    final cleaned = id.trim();
    if (cleaned.length <= 6) return cleaned;
    return cleaned.substring(cleaned.length - 6);
  }

  Future<void> _clearAllStopped(List<HubAgent> stoppedWorkers) async {
    if (_clearingStopped || stoppedWorkers.isEmpty) return;
    final ok = await showConfirmDialog(
      context,
      title: 'Clear all stopped workers?',
      message:
          'Delete ${stoppedWorkers.length} stopped ${stoppedWorkers.length == 1 ? "worker" : "workers"} and their saved sessions?',
      confirmLabel: 'Clear all',
    );
    if (!ok || !mounted) return;
    setState(() => _clearingStopped = true);
    try {
      for (final w in stoppedWorkers) {
        await widget.controller.deleteAgent(w.id);
      }
      if (mounted) {
        setState(() => _showStoppedWorkers = false);
      }
    } finally {
      if (mounted) setState(() => _clearingStopped = false);
    }
  }

  Widget _buildWorkerRow(
    BuildContext context,
    AppColors colors,
    List<HubAgent> group,
    HubAgent w,
  ) {
    final controller = widget.controller;
    final (statusLabel, tone, pulse) = friendlyWorkerStatus(
      w.isTerminated ? 'terminated' : w.state,
    );
    final hasParked = group.any(
      (item) => !item.isTerminated && item.state.toLowerCase() == 'parked',
    );
    final hasActive = group.any((item) => !item.isTerminated);
    final badgeWidth = hasParked ? 124.0 : 92.0;
    final actionsWidth = hasActive ? 198.0 : 136.0;
    final infoColumn = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Wrap(
          spacing: 6,
          runSpacing: 4,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(
              w.name,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(
                fontSize: 13.5,
                fontWeight: FontWeight.w500,
              ),
            ),
            Text(
              '#${_shortId(w.id)}',
              style: AppTypography.monoStyle(
                11.5,
                color: colors.mutedForeground,
              ),
            ),
            StatusBadge(
              label: friendlyWorkerRole(w.workerType),
              tone: AppTone.neutral,
            ),
          ],
        ),
        const SizedBox(height: 2),
        Text(
          '${w.provider ?? "default"} / ${w.model ?? "default"}',
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Theme.of(context).textTheme.bodySmall,
        ),
      ],
    );
    final actionButtons = w.isTerminated
        ? <Widget>[
            OutlinedButton(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => widget.onOpenChat(w.id),
              child: const Text('History'),
            ),
            const SizedBox(width: 6),
            OutlinedButton(
              style: AppButtonStyles.compactDestructive(context),
              onPressed: () async {
                final ok = await showConfirmDialog(
                  context,
                  title: 'Delete stopped worker?',
                  message: 'Delete "${w.name}" and its saved sessions?',
                  confirmLabel: 'Delete',
                );
                if (ok) {
                  await controller.deleteAgent(w.id);
                }
              },
              child: const Text('Delete'),
            ),
          ]
        : <Widget>[
            OutlinedButton(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => widget.onOpenChat(w.id),
              child: const Text('Chat'),
            ),
            const SizedBox(width: 6),
            if (w.state == 'paused')
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => controller.resumeAgent(w.id),
                child: const Text('Resume'),
              )
            else
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => controller.pauseAgent(w.id),
                child: const Text('Pause'),
              ),
            const SizedBox(width: 6),
            OutlinedButton(
              style: AppButtonStyles.compactDestructive(context),
              onPressed: () async {
                final ok = await showConfirmDialog(
                  context,
                  title: 'Stop worker?',
                  message: 'Stop "${w.name}" and end active tasks?',
                  confirmLabel: 'Stop',
                );
                if (ok) {
                  await controller.terminateWorker(w.id);
                }
              },
              child: const Text('Stop'),
            ),
          ];
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      child: LayoutBuilder(
        builder: (context, constraints) {
          if (constraints.maxWidth < 560) {
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                infoColumn,
                const SizedBox(height: AppSpacing.sm),
                Row(
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    StatusBadge(label: statusLabel, tone: tone, pulse: pulse),
                    const Spacer(),
                    Flexible(
                      child: SingleChildScrollView(
                        scrollDirection: Axis.horizontal,
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: actionButtons,
                        ),
                      ),
                    ),
                  ],
                ),
              ],
            );
          }
          return Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              Expanded(child: infoColumn),
              const SizedBox(width: AppSpacing.md),
              SizedBox(
                width: badgeWidth,
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: StatusBadge(
                    label: statusLabel,
                    tone: tone,
                    pulse: pulse,
                  ),
                ),
              ),
              const SizedBox(width: AppSpacing.sm),
              SizedBox(
                width: actionsWidth,
                child: Align(
                  alignment: Alignment.centerRight,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: actionButtons,
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final onOpenChat = widget.onOpenChat;
    final onOpenKnowledgeScope = widget.onOpenKnowledgeScope;
    final embedded = widget.embedded;
    final orch = controller.orchestrator;
    final workerTypes = controller.workerTypes;
    final workers = controller.workers;
    final liveWorkers = workers
        .where((w) => !w.isTerminated)
        .toList(growable: false);
    final stoppedWorkers = workers
        .where((w) => w.isTerminated)
        .toList(growable: false);

    final activeWorkers = controller.activeWorkers.length;

    final sections = <Widget>[
      if (embedded) ...[
        SettingsPageHeader(
          title: 'Team & Roles',
          subtitle:
              '${liveWorkers.length} live · $activeWorkers working · ${stoppedWorkers.length} stopped · ${workerTypes.length} roles',
        ),
        const SizedBox(height: 20),
      ] else ...[
        StatStrip(
          items: [
            StatItem(label: 'Live workers', value: '${liveWorkers.length}'),
            StatItem(
              label: 'Working',
              value: '$activeWorkers',
              tone: activeWorkers > 0 ? AppTone.info : AppTone.neutral,
              pulse: activeWorkers > 0,
            ),
            StatItem(label: 'Roles', value: '${workerTypes.length}'),
          ],
        ),
        const SizedBox(height: AppSpacing.lg),
      ],
      SettingsGroup(
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 13),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      const Text(
                        'Assistant',
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        orch == null
                            ? 'No assistant active for this workspace.'
                            : '${orch.provider ?? "default"} / ${orch.model ?? "default"}',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ],
                  ),
                ),
                if (orch == null)
                  FilledButton(
                    style: AppButtonStyles.compactFilled(context),
                    onPressed: () => unawaited(controller.ensureOrchestrator()),
                    child: const Text('Create Assistant'),
                  )
                else ...[
                  const SizedBox(width: AppSpacing.md),
                  StatusBadge(
                    label: orch.state == 'active' ? 'Active' : 'Paused',
                    tone: orch.state == 'active'
                        ? AppTone.success
                        : AppTone.warning,
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton(
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: () => onOpenChat(orch.id),
                    child: const Text('Open chat'),
                  ),
                  const SizedBox(width: 6),
                  if (orch.state == 'paused')
                    FilledButton(
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: () => controller.resumeAgent(orch.id),
                      child: const Text('Resume'),
                    )
                  else
                    OutlinedButton(
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: () => controller.pauseAgent(orch.id),
                      child: const Text('Pause'),
                    ),
                ],
              ],
            ),
          ),
        ],
      ),
      const SizedBox(height: 20),
      if (liveWorkers.isEmpty)
        SettingsGroup(
          title: 'Active Workers (0)',
          children: [
            Padding(
              padding: const EdgeInsets.all(16),
              child: Text(
                'No active workers running. Assistant spawns workers from Worker Roles as needed.',
                style: Theme.of(context).textTheme.bodySmall,
              ),
            ),
          ],
        )
      else
        SettingsGroup(
          title: 'Active Workers (${liveWorkers.length})',
          children: [
            for (final w in liveWorkers)
              _buildWorkerRow(context, colors, liveWorkers, w),
          ],
        ),
      if (stoppedWorkers.isNotEmpty) ...[
        const SizedBox(height: 16),
        Container(
          clipBehavior: Clip.antiAlias,
          decoration: BoxDecoration(
            color: colors.card,
            borderRadius: AppRadii.radiusMd,
            border: Border.all(color: colors.hairline),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TapSurface(
                key: const Key('hub-stopped-workers-toggle'),
                borderRadius: _showStoppedWorkers
                    ? const BorderRadius.vertical(top: Radius.circular(8))
                    : AppRadii.radiusMd,
                onTap: () =>
                    setState(() => _showStoppedWorkers = !_showStoppedWorkers),
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(14, 9, 12, 9),
                  child: Row(
                    children: [
                      Icon(
                        _showStoppedWorkers
                            ? Icons.expand_more
                            : Icons.chevron_right,
                        size: 16,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(
                          'Stopped Workers (${stoppedWorkers.length})',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                      ),
                      const SizedBox(width: 10),
                      OutlinedButton.icon(
                        key: const Key('hub-clear-stopped-workers-btn'),
                        style: AppButtonStyles.compactDestructive(context),
                        onPressed: _clearingStopped
                            ? null
                            : () => unawaited(_clearAllStopped(stoppedWorkers)),
                        icon: const Icon(Icons.delete_sweep_outlined, size: 14),
                        label: Text(
                          _clearingStopped ? 'Clearing…' : 'Clear all',
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (_showStoppedWorkers) ...[
                Divider(height: 1, color: colors.hairline),
                for (var i = 0; i < stoppedWorkers.length; i++) ...[
                  if (i > 0) Divider(height: 1, color: colors.hairline),
                  _buildWorkerRow(
                    context,
                    colors,
                    stoppedWorkers,
                    stoppedWorkers[i],
                  ),
                ],
              ],
            ],
          ),
        ),
      ],
      const SizedBox(height: 22),
      Text(
        'Worker Roles (${workerTypes.length})',
        style: AppTypography.settingsHeadingStyle(colors.foreground),
      ),
      const SizedBox(height: 4),
      Text(
        'Reusable specialist blueprints your Assistant delegates to automatically. Configure access, approval mode, model, and instructions per role.',
        style: AppTypography.bodySecondary(colors.mutedForeground),
      ),
      const SizedBox(height: 12),
      if (workerTypes.isEmpty)
        Text(
          'No worker roles available.',
          style: Theme.of(context).textTheme.bodySmall,
        )
      else
        LayoutBuilder(
          builder: (context, constraints) {
            const gap = 12.0;
            final twoCol = constraints.maxWidth >= 600;
            final cardWidth = twoCol
                ? (constraints.maxWidth - gap) / 2
                : constraints.maxWidth;
            IconData iconForRole(String id) => switch (id) {
              'explorer' => Icons.search_outlined,
              'planner' => Icons.architecture_outlined,
              'implementer' => Icons.build_outlined,
              'reviewer' => Icons.verified_outlined,
              'integrator' => Icons.extension_outlined,
              'support' => Icons.support_agent_outlined,
              'content' => Icons.edit_note_outlined,
              _ => Icons.smart_toy_outlined,
            };
            String accessLabel(String profile) => switch (profile) {
              'readonly' => 'Read-only',
              'support' => 'Support',
              'content' => 'Content',
              _ => 'Full access',
            };
            String approvalLabel(String mode) => switch (mode) {
              'auto' => 'Auto',
              'plan' => 'Plan',
              _ => 'Ask',
            };
            Widget metaPill(IconData icon, String label) => Container(
              padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2.5),
              decoration: BoxDecoration(
                color: colors.secondary,
                borderRadius: AppRadii.radiusFull,
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(icon, size: 12, color: colors.mutedForeground),
                  const SizedBox(width: 4),
                  Text(
                    label,
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.foreground,
                    ),
                  ),
                ],
              ),
            );
            return Wrap(
              spacing: gap,
              runSpacing: gap,
              children: [
                for (final wt in workerTypes)
                  Container(
                    width: cardWidth,
                    padding: const EdgeInsets.all(14),
                    decoration: BoxDecoration(
                      color: colors.card,
                      borderRadius: AppRadii.radiusLg,
                      border: Border.all(color: colors.hairline),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            Container(
                              width: 30,
                              height: 30,
                              alignment: Alignment.center,
                              decoration: BoxDecoration(
                                color: colors.secondary,
                                borderRadius: AppRadii.radiusMd,
                              ),
                              child: Icon(
                                iconForRole(wt.id),
                                size: 16,
                                color: colors.foreground,
                              ),
                            ),
                            const SizedBox(width: 10),
                            Expanded(
                              child: Text(
                                wt.title,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                  fontSize: 14.0,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ),
                            const SizedBox(width: 6),
                            StatusBadge(
                              label: wt.activeWorkers > 0
                                  ? '${wt.activeWorkers} active'
                                  : (wt.builtin ? 'Built-in' : 'Custom'),
                              tone: wt.activeWorkers > 0
                                  ? AppTone.info
                                  : AppTone.neutral,
                            ),
                          ],
                        ),
                        const SizedBox(height: 8),
                        Text(
                          wt.summary,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.bodySecondary(
                            colors.mutedForeground,
                          ),
                        ),
                        const SizedBox(height: 10),
                        Wrap(
                          spacing: 6,
                          runSpacing: 5,
                          children: [
                            metaPill(
                              Icons.security_outlined,
                              accessLabel(wt.toolProfile),
                            ),
                            metaPill(
                              Icons.verified_user_outlined,
                              approvalLabel(wt.approvalMode),
                            ),
                            metaPill(
                              Icons.memory_outlined,
                              () {
                                final cat = widget.controller.providersCatalog;
                                final ws = widget.controller.currentWorkspace;
                                if (wt.model != null && wt.model!.isNotEmpty) {
                                  final prov = providerDisplayName(
                                    cat,
                                    wt.provider,
                                  );
                                  return prov != null && prov.isNotEmpty
                                      ? '$prov / ${wt.model!}'
                                      : wt.model!;
                                }
                                final inheritedModel =
                                    ws?.defaultModel ?? cat?.defaultModel;
                                final inheritedProv = providerDisplayName(
                                  cat,
                                  ws?.defaultProvider ?? cat?.defaultProvider,
                                );
                                if (inheritedModel != null &&
                                    inheritedModel.isNotEmpty) {
                                  final target =
                                      inheritedProv != null &&
                                          inheritedProv.isNotEmpty
                                      ? '$inheritedProv / $inheritedModel'
                                      : inheritedModel;
                                  return 'Default · $target';
                                }
                                return 'Default (not set)';
                              }(),
                            ),
                            if (wt.effort != null && wt.effort!.isNotEmpty)
                              metaPill(Icons.psychology_outlined, wt.effort!),
                            if (wt.temperature != null)
                              metaPill(
                                Icons.thermostat_outlined,
                                't=${wt.temperature!.toStringAsFixed(1)}',
                              ),
                          ],
                        ),
                        const SizedBox(height: 12),
                        Wrap(
                          spacing: 6,
                          runSpacing: 6,
                          children: [
                            OutlinedButton.icon(
                              style: AppButtonStyles.compactOutlined(context),
                              onPressed: () => showWorkerTypeBehaviorDialog(
                                context,
                                controller: controller,
                                workerType: wt.id,
                                title: wt.title,
                                initialInstructions: wt.instructions,
                                isBuiltin: wt.builtin,
                                role: wt,
                              ),
                              icon: const Icon(Icons.tune_outlined, size: 13.5),
                              label: const Text('Configure'),
                            ),
                            OutlinedButton.icon(
                              style: AppButtonStyles.compactOutlined(context),
                              onPressed: () async {
                                final spawned = await controller
                                    .spawnAndSelectWorker(wt.id);
                                if (spawned != null) onOpenChat(spawned.id);
                              },
                              icon: const Icon(
                                Icons.chat_bubble_outline,
                                size: 13.5,
                              ),
                              label: const Text('Chat'),
                            ),
                            if (onOpenKnowledgeScope != null)
                              OutlinedButton.icon(
                                style: AppButtonStyles.compactOutlined(context),
                                onPressed: () => onOpenKnowledgeScope(
                                  'worker_type:${wt.id}',
                                ),
                                icon: const Icon(
                                  Icons.psychology_outlined,
                                  size: 13.5,
                                ),
                                label: Text('Memory (${wt.memoryCount})'),
                              ),
                          ],
                        ),
                      ],
                    ),
                  ),
              ],
            );
          },
        ),
      const SizedBox(height: 22),
      _CustomSubagentsSection(controller: controller),
    ];

    if (embedded) {
      return PageBody(
        maxWidth: AppLayout.settingsContentMaxWidth,
        children: sections,
      );
    }

    return PageScaffold(
      title: 'Team & Roles',
      description: 'Your Assistant, worker roles, and active workers.',
      icon: Icons.group_outlined,
      children: sections,
    );
  }
}

class _CustomSubagentsSection extends StatelessWidget {
  const _CustomSubagentsSection({required this.controller});

  final HubController controller;

  Future<void> _showDialog(
    BuildContext context, [
    Map<String, dynamic>? existing,
  ]) async {
    final idCtrl = TextEditingController(
      text: existing?['id']?.toString() ?? '',
    );
    final descCtrl = TextEditingController(
      text: existing?['description']?.toString() ?? '',
    );
    final promptCtrl = TextEditingController(
      text: existing?['prompt']?.toString() ?? '',
    );
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => FormDialog(
        title: existing == null ? 'Add custom subagent' : 'Edit subagent',
        icon: Icons.smart_toy_outlined,
        maxWidth: 460,
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Field(
              label: 'ID',
              child: TextField(
                controller: idCtrl,
                readOnly: existing != null,
                decoration: const InputDecoration(hintText: 'e.g. reviewer'),
              ),
            ),
            const SizedBox(height: AppSpacing.md),
            Field(
              label: 'Description',
              child: TextField(
                controller: descCtrl,
                decoration: const InputDecoration(
                  hintText: 'What does this subagent do?',
                ),
              ),
            ),
            const SizedBox(height: AppSpacing.md),
            Field(
              label: 'Instructions',
              child: TextField(
                controller: promptCtrl,
                minLines: 4,
                maxLines: 8,
                decoration: const InputDecoration(
                  hintText: 'System instructions for this subagent…',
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
    final prompt = promptCtrl.text.trim();
    idCtrl.dispose();
    descCtrl.dispose();
    promptCtrl.dispose();
    if (saved != true || id.isEmpty) return;
    await controller.upsertWorkspaceSubagent({
      'id': id,
      'description': desc,
      'prompt': prompt,
      'enabled': existing?['enabled'] != false,
    });
  }

  @override
  Widget build(BuildContext context) {
    final raw = controller.catalog?.rawSubagents ?? const [];
    return SettingsGroup(
      title: 'Custom Subagents (${raw.length})',
      trailing: FilledButton.icon(
        style: AppButtonStyles.compactFilled(context),
        onPressed: () => _showDialog(context),
        icon: const Icon(Icons.add, size: 14),
        label: const Text('Add subagent'),
      ),
      children: [
        for (final item in raw)
          Builder(
            builder: (context) {
              final isBuiltin =
                  item['builtin'] == true || item['editable'] == false;
              return SettingsRow(
                title: item['id']?.toString() ?? 'subagent',
                subtitle: item['description']?.toString(),
                trailing: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (isBuiltin) ...[
                      const StatusBadge(label: 'Built-in'),
                      const SizedBox(width: 8),
                    ],
                    AppSwitch(
                      value: item['enabled'] != false,
                      onChanged: (v) => controller.toggleWorkspaceSubagent(
                        item['id']?.toString() ?? '',
                        v,
                      ),
                    ),
                    if (!isBuiltin) ...[
                      IconButton(
                        tooltip: 'Edit subagent',
                        onPressed: () => _showDialog(context, item),
                        icon: const Icon(Icons.edit_outlined, size: 15),
                      ),
                      IconButton(
                        tooltip: 'Delete subagent',
                        onPressed: () async {
                          final id = item['id']?.toString() ?? '';
                          final ok = await showConfirmDialog(
                            context,
                            title: 'Delete subagent?',
                            message: 'Delete subagent "$id"?',
                            confirmLabel: 'Delete',
                            destructive: true,
                          );
                          if (ok) await controller.deleteWorkspaceSubagent(id);
                        },
                        icon: const Icon(Icons.delete_outline, size: 15),
                      ),
                    ],
                  ],
                ),
              );
            },
          ),
      ],
    );
  }
}

class HubWorkTab extends StatefulWidget {
  const HubWorkTab({
    super.key,
    required this.controller,
    this.embedded = false,
  });

  final HubController controller;
  final bool embedded;

  @override
  State<HubWorkTab> createState() => _HubWorkTabState();
}

class _HubWorkTabState extends State<HubWorkTab> {
  final _titleCtrl = TextEditingController();
  final _goalCtrl = TextEditingController();
  bool _auditExpanded = false;
  List<HubAuditEntry> _auditEntries = const [];
  bool _loadingAudit = false;

  @override
  void dispose() {
    _titleCtrl.dispose();
    _goalCtrl.dispose();
    super.dispose();
  }

  Future<void> _addTask() async {
    final title = _titleCtrl.text.trim();
    if (title.isEmpty) return;
    final ok = await widget.controller.upsertTask(
      title: title,
      goal: _goalCtrl.text.trim(),
    );
    if (ok && mounted) {
      _titleCtrl.clear();
      _goalCtrl.clear();
    }
  }

  Future<void> _editTask(HubTask task) async {
    final titleCtrl = TextEditingController(text: task.title);
    final goalCtrl = TextEditingController(text: task.goal);
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => FormDialog(
        title: 'Edit task',
        icon: Icons.task_alt_outlined,
        maxWidth: 440,
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Field(
              label: 'Title',
              child: TextField(
                controller: titleCtrl,
                decoration: const InputDecoration(hintText: 'Task name'),
              ),
            ),
            const SizedBox(height: AppSpacing.md),
            Field(
              label: 'Details',
              child: TextField(
                controller: goalCtrl,
                minLines: 2,
                maxLines: 5,
                decoration: const InputDecoration(
                  hintText: 'Goal or details (optional)',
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
    final nextTitle = titleCtrl.text.trim();
    final nextGoal = goalCtrl.text.trim();
    titleCtrl.dispose();
    goalCtrl.dispose();
    if (saved != true || nextTitle.isEmpty) return;
    await widget.controller.upsertTask(
      id: task.id,
      title: nextTitle,
      goal: nextGoal,
      status: task.status,
    );
  }

  Future<void> _confirmCleanup(String scope) async {
    final label = scope == 'idle_sessions'
        ? 'Clean up idle sessions?'
        : 'Clear finished runs?';
    final msg = scope == 'idle_sessions'
        ? 'Close idle worker sessions in this workspace?'
        : 'Remove completed and dismissed run records?';
    final ok = await showConfirmDialog(
      context,
      title: label,
      message: msg,
      confirmLabel: 'Confirm',
    );
    if (ok && mounted) {
      await widget.controller.cleanupWorkspace(scope);
    }
  }

  Future<void> _toggleAudit() async {
    final next = !_auditExpanded;
    setState(() => _auditExpanded = next);
    if (next) {
      setState(() => _loadingAudit = true);
      final entries = await widget.controller.fetchAuditLog(limit: 50);
      if (mounted) {
        setState(() {
          _auditEntries = entries;
          _loadingAudit = false;
        });
      }
    }
  }

  String _agentName(String agentId) {
    for (final a in widget.controller.agents) {
      if (a.id == agentId) return a.name;
    }
    return agentId;
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final tasks = widget.controller.tasks;
    final runs = widget.controller.runs;
    final doneCount = tasks.where((t) => t.status == 'done').length;
    final activeRuns = runs.where((r) => r.isActive).length;

    final sections = <Widget>[
      if (widget.embedded) ...[
        SettingsPageHeader(
          title: 'Tasks (${tasks.length})',
          subtitle:
              '${tasks.length} tasks · $doneCount done · $activeRuns running',
        ),
        const SizedBox(height: 20),
      ] else ...[
        StatStrip(
          items: [
            StatItem(label: 'Tasks', value: '${tasks.length}'),
            StatItem(
              label: 'Done',
              value: '$doneCount',
              tone: doneCount > 0 ? AppTone.success : AppTone.neutral,
            ),
            StatItem(
              label: 'Running',
              value: '$activeRuns',
              tone: activeRuns > 0 ? AppTone.info : AppTone.neutral,
              pulse: activeRuns > 0,
            ),
            StatItem(label: 'Activity', value: '${runs.length}'),
          ],
        ),
        const SizedBox(height: AppSpacing.lg),
      ],
      if (widget.embedded) ...[
        ..._buildTasksContent(context, tasks, flat: true),
        const SizedBox(height: 24),
        Row(
          children: [
            Expanded(
              child: Text(
                'Recent Activity (${runs.length})',
                style: AppTypography.settingsHeadingStyle(colors.foreground),
              ),
            ),
            OutlinedButton(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => _confirmCleanup('idle_sessions'),
              child: const Text('Clean up idle'),
            ),
            const SizedBox(width: 6),
            OutlinedButton(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => _confirmCleanup('finished_runs'),
              child: const Text('Clear finished'),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.sm),
        _buildRunsContent(context, runs),
        const SizedBox(height: 24),
        _buildAuditSection(context),
      ] else ...[
        AppCard(
          title: 'Tasks (${tasks.length})',
          subtitle: 'Track goals your Assistant coordinates for you.',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: _buildTasksContent(context, tasks),
          ),
        ),
        const SizedBox(height: AppSpacing.lg),
        AppCard(
          title: 'Recent Activity (${runs.length})',
          trailing: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => _confirmCleanup('idle_sessions'),
                child: const Text('Clean up idle'),
              ),
              const SizedBox(width: 6),
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => _confirmCleanup('finished_runs'),
                child: const Text('Clear finished'),
              ),
            ],
          ),
          child: _buildRunsContent(context, runs),
        ),
      ],
    ];

    if (widget.embedded) {
      return PageBody(
        maxWidth: AppLayout.settingsContentMaxWidth,
        children: sections,
      );
    }

    return PageScaffold(
      title: 'Tasks & Activity',
      description: 'Tasks and recent activity for this workspace.',
      icon: Icons.task_alt_outlined,
      children: sections,
    );
  }

  List<Widget> _buildTasksContent(
    BuildContext context,
    List<HubTask> tasks, {
    bool flat = false,
  }) {
    final colors = AppColors.of(context);
    return [
      LayoutBuilder(
        builder: (context, constraints) {
          final stacked = constraints.maxWidth < 520;
          final titleField = TextField(
            key: const Key('hub-task-title-input'),
            controller: _titleCtrl,
            decoration: const InputDecoration(hintText: 'Task name'),
            onSubmitted: (_) => _addTask(),
          );
          final goalField = TextField(
            key: const Key('hub-task-goal-input'),
            controller: _goalCtrl,
            decoration: const InputDecoration(hintText: 'Details (optional)'),
            onSubmitted: (_) => _addTask(),
          );
          final addBtn = FilledButton(
            key: const Key('hub-task-add-button'),
            style: AppButtonStyles.fieldFilled(context),
            onPressed: _addTask,
            child: const Text('Add'),
          );

          if (stacked) {
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                titleField,
                const SizedBox(height: AppSpacing.sm),
                Row(
                  children: [
                    Expanded(child: goalField),
                    const SizedBox(width: AppSpacing.sm),
                    addBtn,
                  ],
                ),
              ],
            );
          }
          return Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              SizedBox(width: 190, child: titleField),
              const SizedBox(width: AppSpacing.sm),
              Expanded(child: goalField),
              const SizedBox(width: AppSpacing.sm),
              addBtn,
            ],
          );
        },
      ),
      const SizedBox(height: AppSpacing.md),
      if (tasks.isEmpty)
        Text(
          'No tasks tracked yet.',
          style: Theme.of(context).textTheme.bodySmall,
        )
      else
        for (var i = 0; i < tasks.length; i++) ...[
          if (flat && i > 0) const AppDivider(),
          Builder(
            builder: (context) {
              final task = tasks[i];
              final statusControl = Row(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  SizedBox(
                    width: 118,
                    child: Select<String>(
                      dense: true,
                      value:
                          const [
                            'open',
                            'in_progress',
                            'blocked',
                            'done',
                            'cancelled',
                          ].contains(task.status)
                          ? task.status
                          : 'open',
                      options: const [
                        SelectOption(value: 'open', label: 'To do'),
                        SelectOption(
                          value: 'in_progress',
                          label: 'In progress',
                        ),
                        SelectOption(value: 'blocked', label: 'Blocked'),
                        SelectOption(value: 'done', label: 'Done'),
                        SelectOption(value: 'cancelled', label: 'Cancelled'),
                      ],
                      onChanged: (next) {
                        if (next != null) {
                          widget.controller.upsertTask(
                            id: task.id,
                            title: task.title,
                            goal: task.goal,
                            status: next,
                          );
                        }
                      },
                    ),
                  ),
                  const SizedBox(width: 4),
                  IconButton(
                    tooltip: 'Edit task',
                    constraints: const BoxConstraints.tightFor(
                      width: 28,
                      height: 28,
                    ),
                    padding: EdgeInsets.zero,
                    onPressed: () => _editTask(task),
                    icon: const Icon(Icons.edit_outlined, size: 14),
                  ),
                  IconButton(
                    tooltip: 'Delete task',
                    constraints: const BoxConstraints.tightFor(
                      width: 28,
                      height: 28,
                    ),
                    padding: EdgeInsets.zero,
                    onPressed: () async {
                      final ok = await showConfirmDialog(
                        context,
                        title: 'Delete task?',
                        message: 'Delete "${task.title}"?',
                        confirmLabel: 'Delete',
                      );
                      if (ok) {
                        await widget.controller.deleteTask(task.id);
                      }
                    },
                    icon: const Icon(Icons.delete_outline, size: 15),
                  ),
                ],
              );

              if (flat) {
                return Padding(
                  padding: const EdgeInsets.symmetric(vertical: 11),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              task.title,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 13.5,
                                fontWeight: FontWeight.w500,
                                color: colors.foreground,
                              ),
                            ),
                            if (task.goal.isNotEmpty) ...[
                              const SizedBox(height: 3),
                              Text(
                                task.goal,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                                style: Theme.of(context).textTheme.bodySmall,
                              ),
                            ],
                          ],
                        ),
                      ),
                      const SizedBox(width: AppSpacing.md),
                      statusControl,
                    ],
                  ),
                );
              }
              return ListRow(
                title: task.title,
                subtitle: task.goal.isEmpty ? null : task.goal,
                trailing: statusControl,
              );
            },
          ),
          if (!flat) const SizedBox(height: AppSpacing.sm),
        ],
    ];
  }

  HubAgent? _agentForRun(HubRun run) {
    for (final a in widget.controller.agents) {
      if (a.id == run.agentId) return a;
    }
    return null;
  }

  bool _canContinueRun(HubRun run) {
    if (run.isActive) return false;
    if (run.state != 'failed' &&
        run.state != 'cancelled' &&
        run.state != 'interrupted') {
      return false;
    }
    final agent = _agentForRun(run);
    if (agent != null && agent.isPaused) return false;
    if (agent != null && agent.isOrchestrator && agent.isTerminated) {
      return false;
    }
    return true;
  }

  Widget _buildRunsContent(BuildContext context, List<HubRun> runs) {
    if (runs.isEmpty) {
      return Text(
        'No activity recorded yet.',
        style: Theme.of(context).textTheme.bodySmall,
      );
    }
    final hasParked = runs.any((r) => r.state.toLowerCase() == 'parked');
    final hasContinue = runs.any(_canContinueRun);
    final badgeWidth = hasParked ? 124.0 : 92.0;
    final trailingWidth = hasContinue ? 168.0 : 76.0;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final run in runs) ...[
          Builder(
            builder: (context) {
              final (label, tone, pulse) = friendlyWorkerStatus(run.state);
              final err = run.error?.trim() ?? '';
              return ListRow(
                title: run.prompt,
                subtitle: err.isNotEmpty ? err : null,
                meta:
                    '${_agentName(run.agentId)} · ${run.origin}'
                    '${run.estCostUsd != null ? " · \$${run.estCostUsd!.toStringAsFixed(4)}" : ""}',
                badge: ListRowBadge(
                  label: label,
                  tone: tone,
                  pulse: pulse,
                  width: badgeWidth,
                ),
                trailingWidth: trailingWidth,
                trailing: Wrap(
                  spacing: 6,
                  runSpacing: 4,
                  alignment: WrapAlignment.end,
                  children: [
                    if (run.isActive)
                      OutlinedButton(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () async {
                          final ok = await showConfirmDialog(
                            context,
                            title: 'Stop active run?',
                            message: 'Stop this running task?',
                            confirmLabel: 'Stop',
                          );
                          if (ok && mounted) {
                            await widget.controller.stopRun(run.id);
                          }
                        },
                        child: const Text('Stop'),
                      )
                    else ...[
                      if (_canContinueRun(run))
                        OutlinedButton(
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: () =>
                              widget.controller.continueRun(run.id),
                          child: const Text('Continue'),
                        ),
                      OutlinedButton(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () async {
                          final ok = await showConfirmDialog(
                            context,
                            title: 'Dismiss run?',
                            message: 'Hide this run from Recent Activity?',
                            confirmLabel: 'Dismiss',
                          );
                          if (ok && mounted) {
                            await widget.controller.dismissRun(run.id);
                          }
                        },
                        child: const Text('Dismiss'),
                      ),
                    ],
                  ],
                ),
              );
            },
          ),
          const SizedBox(height: AppSpacing.sm),
        ],
      ],
    );
  }

  Widget _buildAuditSection(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                'Audit Log',
                style: AppTypography.settingsHeadingStyle(colors.foreground),
              ),
            ),
            OutlinedButton(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: _toggleAudit,
              child: Text(_auditExpanded ? 'Hide' : 'Show'),
            ),
          ],
        ),
        if (_auditExpanded) ...[
          const SizedBox(height: AppSpacing.sm),
          if (_loadingAudit)
            const Padding(
              padding: EdgeInsets.all(16),
              child: Center(child: CircularProgressIndicator()),
            )
          else if (_auditEntries.isEmpty)
            Text(
              'No audit entries yet.',
              style: Theme.of(context).textTheme.bodySmall,
            )
          else
            for (final entry in _auditEntries)
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: ListRow(
                  title: entry.action,
                  subtitle: entry.detail,
                  meta:
                      '${entry.actorKind}${entry.targetKind != null ? " · ${entry.targetKind}" : ""}',
                  badge: ListRowBadge(
                    label: entry.outcome,
                    tone: entry.outcome == 'ok' || entry.outcome == 'allowed'
                        ? AppTone.success
                        : AppTone.warning,
                  ),
                ),
              ),
        ],
      ],
    );
  }
}

class HubBrainSection extends StatefulWidget {
  const HubBrainSection({
    super.key,
    required this.controller,
    this.initialScope = 'workspace',
    this.scopeDropdownKey,
    this.showHeader = true,
  });

  final HubController controller;
  final String initialScope;
  final Key? scopeDropdownKey;
  final bool showHeader;

  @override
  State<HubBrainSection> createState() => HubBrainSectionState();
}

class HubBrainSectionState extends State<HubBrainSection> {
  late String _scope = widget.initialScope;
  String _kind = 'fact';
  final _titleCtrl = TextEditingController();
  final _bodyCtrl = TextEditingController();
  final _searchCtrl = TextEditingController();
  bool _saving = false;
  bool _compacting = false;

  @override
  void didUpdateWidget(covariant HubBrainSection oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.initialScope != widget.initialScope &&
        widget.initialScope != _scope) {
      _scope = widget.initialScope;
      widget.controller.loadMemories(scope: _scope);
    }
  }

  @override
  void dispose() {
    _titleCtrl.dispose();
    _bodyCtrl.dispose();
    _searchCtrl.dispose();
    super.dispose();
  }

  Future<void> _confirmDelete(HubMemory memory) async {
    final ok = await showConfirmDialog(
      context,
      title: 'Delete note?',
      message: 'Delete "${memory.title}"?',
      confirmLabel: 'Delete',
    );
    if (ok && mounted) await widget.controller.deleteMemory(memory);
  }

  Future<void> _compact() async {
    if (_compacting) return;
    final ok = await showConfirmDialog(
      context,
      title: 'Summarize notes?',
      message: 'Condense unpinned notes in ${_scopeLabel(_scope)}?',
      confirmLabel: 'Summarize',
    );
    if (!ok || !mounted) return;
    setState(() => _compacting = true);
    try {
      await widget.controller.compactMemories(_scope);
    } finally {
      if (mounted) setState(() => _compacting = false);
    }
  }

  Future<void> _addMemory() async {
    if (_saving) return;
    final title = _titleCtrl.text.trim();
    final body = _bodyCtrl.text.trim();
    if (title.isEmpty || body.isEmpty) return;
    setState(() => _saving = true);
    try {
      final ok = await widget.controller.saveMemory(
        scope: _scope,
        kind: _kind,
        title: title,
        body: body,
      );
      if (ok && mounted) {
        _titleCtrl.clear();
        _bodyCtrl.clear();
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  String _scopeLabel(String scope) {
    if (scope == 'workspace') return 'Hub Brain (Workspace)';
    if (scope.startsWith('worker_type:')) {
      return '${friendlyWorkerRole(scope.substring('worker_type:'.length))} memory';
    }
    return scope;
  }

  @override
  Widget build(BuildContext context) {
    final scopes = <String>[
      'workspace',
      for (final wt in widget.controller.workerTypes) 'worker_type:${wt.id}',
    ];
    if (!scopes.contains(_scope)) _scope = 'workspace';
    final q = _searchCtrl.text.trim().toLowerCase();
    final allMemories = widget.controller.memoriesForScope(_scope);
    final memories = q.isEmpty
        ? allMemories
        : allMemories
              .where(
                (m) =>
                    m.title.toLowerCase().contains(q) ||
                    m.body.toLowerCase().contains(q) ||
                    m.kind.toLowerCase().contains(q),
              )
              .toList(growable: false);
    final byId = {for (final m in memories) m.id: m};

    return BrainPanel(
      showHeader: widget.showHeader,
      title: 'Knowledge',
      description:
          'Notes and facts remembered by your Assistant and worker roles.',
      entries: [for (final m in memories) BrainMemoryEntry.fromHub(m)],
      emptyMessage: 'No notes saved for ${_scopeLabel(_scope)}.',
      onPin: (entry) {
        final memory = byId[entry.id];
        if (memory != null) {
          widget.controller.pinMemory(memory, !memory.pinned);
        }
      },
      onEdit: (entry) {
        final memory = byId[entry.id];
        if (memory != null) {
          showEditHubMemoryDialog(
            context,
            controller: widget.controller,
            memory: memory,
          );
        }
      },
      onDelete: (entry) {
        final memory = byId[entry.id];
        if (memory != null) _confirmDelete(memory);
      },
      footer: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              Expanded(
                child: Select<String>(
                  key:
                      widget.scopeDropdownKey ??
                      const Key('hub-workspace-brain-scope-dropdown'),
                  value: _scope,
                  options: [
                    for (final s in scopes)
                      SelectOption(value: s, label: _scopeLabel(s)),
                  ],
                  onChanged: (next) {
                    if (next == null) return;
                    setState(() => _scope = next);
                    widget.controller.loadMemories(scope: next);
                  },
                ),
              ),
              const SizedBox(width: AppSpacing.sm),
              OutlinedButton(
                style: AppButtonStyles.fieldOutlined(context),
                onPressed: _compacting ? null : _compact,
                child: Text(_compacting ? 'Summarizing…' : 'Summarize'),
              ),
            ],
          ),
          const SizedBox(height: AppSpacing.sm),
          TextField(
            controller: _searchCtrl,
            onChanged: (_) => setState(() {}),
            decoration: const InputDecoration(
              hintText: 'Filter notes…',
              prefixIcon: Icon(Icons.search, size: 15),
            ),
          ),
          const SizedBox(height: AppSpacing.sm),
          LayoutBuilder(
            builder: (context, constraints) {
              final stacked = constraints.maxWidth < 520;
              final kindField = Select<String>(
                value: _kind,
                options: [
                  for (final k in brainMemoryKinds)
                    SelectOption(value: k, label: k),
                ],
                onChanged: (next) {
                  if (next != null) setState(() => _kind = next);
                },
              );
              final titleField = TextField(
                controller: _titleCtrl,
                decoration: const InputDecoration(hintText: 'Title'),
              );
              final bodyField = TextField(
                controller: _bodyCtrl,
                decoration: const InputDecoration(hintText: 'Note'),
                onSubmitted: (_) => _addMemory(),
              );
              final addBtn = FilledButton(
                style: AppButtonStyles.fieldFilled(context),
                onPressed: _saving ? null : _addMemory,
                child: Text(_saving ? 'Adding…' : 'Add'),
              );

              if (stacked) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        SizedBox(width: 120, child: kindField),
                        const SizedBox(width: AppSpacing.sm),
                        Expanded(child: titleField),
                      ],
                    ),
                    const SizedBox(height: AppSpacing.sm),
                    Row(
                      children: [
                        Expanded(child: bodyField),
                        const SizedBox(width: AppSpacing.sm),
                        addBtn,
                      ],
                    ),
                  ],
                );
              }
              return Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  SizedBox(width: 120, child: kindField),
                  const SizedBox(width: AppSpacing.sm),
                  SizedBox(width: 150, child: titleField),
                  const SizedBox(width: AppSpacing.sm),
                  Expanded(child: bodyField),
                  const SizedBox(width: AppSpacing.sm),
                  addBtn,
                ],
              );
            },
          ),
        ],
      ),
    );
  }
}
