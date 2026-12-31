import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/provider_model_controls.dart';
import '../../../ui/widgets/app_card.dart';
import '../../../ui/widgets/app_divider.dart';
import '../../../ui/widgets/app_icons.dart';
import '../../../ui/widgets/copy_button.dart';
import '../../../ui/widgets/key_value_row.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../../../ui/widgets/timeline_grouper.dart';
import '../agent_controller.dart';

class AgentRunsTab extends StatefulWidget {
  const AgentRunsTab({super.key, required this.controller});

  final AgentController controller;

  @override
  State<AgentRunsTab> createState() => _RunsTabState();
}

class _RunsTabState extends State<AgentRunsTab> {
  final Set<String> _expandedSubagents = <String>{};

  String _humanApprovalMode(String? mode) {
    return switch (mode) {
      'auto' => 'Auto-approve',
      'plan' => 'Plan first',
      _ => 'Ask before tools',
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final summary = widget.controller.activeSession?.summary;
    final host = widget.controller.hostInfo;
    final entries =
        widget.controller.activeSession?.entries ??
        const <AgentTranscriptEntry>[];
    final subagents = entries
        .where((e) => e.type == 'subagent')
        .toList(growable: false);
    final statusLower = (summary?.status ?? 'idle').toLowerCase();
    final statusTone = statusLower == 'running'
        ? AppTone.info
        : statusLower == 'error' || statusLower == 'failed'
        ? AppTone.destructive
        : AppTone.neutral;
    final statusLabel = statusLower == 'running'
        ? 'Running'
        : statusLower == 'error' || statusLower == 'failed'
        ? 'Error'
        : 'Idle';

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        AppCard(
          title: 'Current session',
          trailing: StatusBadge(
            label: statusLabel,
            tone: statusTone,
            pulse: statusLower == 'running',
          ),
          padding: const EdgeInsets.symmetric(
            horizontal: AppSpacing.md,
            vertical: 6,
          ),
          child: Column(
            children: [
              KeyValueRow(
                label: 'Model',
                value: () {
                  final cat = widget.controller.providersCatalog;
                  final activeModel = summary?.model?.trim() ?? '';
                  if (activeModel.isNotEmpty) {
                    final provName = providerDisplayName(
                      cat,
                      summary?.provider,
                    );
                    return provName != null && provName.isNotEmpty
                        ? '$provName / $activeModel'
                        : activeModel;
                  }
                  final defModel = cat?.defaultModel?.trim() ?? '';
                  if (defModel.isNotEmpty) {
                    final defProv = providerDisplayName(
                      cat,
                      cat?.defaultProvider,
                    );
                    final target = defProv != null && defProv.isNotEmpty
                        ? '$defProv / $defModel'
                        : defModel;
                    return 'Default · $target';
                  }
                  return 'Default (not set)';
                }(),
                labelWidth: 112,
                showDivider: true,
              ),
              KeyValueRow(
                label: 'Approval mode',
                value: _humanApprovalMode(summary?.approvalMode),
                labelWidth: 112,
                showDivider: summary?.activeTool?.isNotEmpty == true,
              ),
              if (summary?.activeTool?.isNotEmpty == true)
                KeyValueRow(
                  label: 'Active tool',
                  value: humanizeToolName(summary!.activeTool!),
                  labelWidth: 112,
                ),
            ],
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        AppCard(
          title: 'Subagents (${subagents.length})',
          child: subagents.isEmpty
              ? Text(
                  'No subagents used in this session.',
                  style: Theme.of(context).textTheme.bodySmall,
                )
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (var i = 0; i < subagents.length; i++) ...[
                      if (i > 0) const AppDivider(),
                      Builder(
                        builder: (context) {
                          final sub = subagents[i];
                          final id = sub.id.isNotEmpty ? sub.id : 'sub-$i';
                          final expanded = _expandedSubagents.contains(id);
                          final detail = (sub.report?.trim().isNotEmpty == true)
                              ? sub.report!.trim()
                              : (sub.output?.trim() ?? '');
                          final subStatus = (sub.status ?? '').toLowerCase();
                          final dotColor =
                              subStatus == 'running' ||
                                  subStatus == 'in_progress'
                              ? colors.info
                              : subStatus == 'failed' || subStatus == 'error'
                              ? colors.destructive
                              : colors.success;
                          final label = sub.agent?.trim().isNotEmpty == true
                              ? sub.agent!.trim()
                              : (sub.name?.trim().isNotEmpty == true
                                    ? sub.name!.trim()
                                    : 'Subagent');
                          return Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              TapSurface(
                                borderRadius: AppRadii.radiusSm,
                                onTap: detail.isNotEmpty
                                    ? () => setState(() {
                                        if (expanded) {
                                          _expandedSubagents.remove(id);
                                        } else {
                                          _expandedSubagents.add(id);
                                        }
                                      })
                                    : null,
                                child: Padding(
                                  padding: const EdgeInsets.symmetric(
                                    vertical: 6,
                                    horizontal: 2,
                                  ),
                                  child: Row(
                                    children: [
                                      Container(
                                        width: 6,
                                        height: 6,
                                        decoration: BoxDecoration(
                                          color: dotColor,
                                          shape: BoxShape.circle,
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      Expanded(
                                        child: Text(
                                          label,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 13.5,
                                            fontWeight: FontWeight.w500,
                                            color: colors.foreground,
                                          ),
                                        ),
                                      ),
                                      if (sub.stepsUsed != null)
                                        Text(
                                          '${sub.stepsUsed} steps',
                                          style: TextStyle(
                                            fontSize: 12.5,
                                            color: colors.mutedForeground,
                                          ),
                                        ),
                                      if (detail.isNotEmpty) ...[
                                        const SizedBox(width: 4),
                                        ChevronIcon.disclosure(
                                          expanded: expanded,
                                          size: 14,
                                          color: colors.mutedForeground,
                                        ),
                                      ],
                                    ],
                                  ),
                                ),
                              ),
                              if (expanded && detail.isNotEmpty)
                                Padding(
                                  padding: const EdgeInsets.fromLTRB(
                                    14,
                                    0,
                                    4,
                                    8,
                                  ),
                                  child: Text(
                                    detail,
                                    maxLines: 8,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 13.0,
                                      height: 1.45,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                ),
                            ],
                          );
                        },
                      ),
                    ],
                  ],
                ),
        ),
        if (host != null &&
            (host.agents.isNotEmpty ||
                host.skills.isNotEmpty ||
                host.mcpServers.isNotEmpty)) ...[
          const SizedBox(height: AppSpacing.md),
          AppCard(
            title: 'Capabilities',
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (host.agents.isNotEmpty) ...[
                  Text(
                    'Agents',
                    style: AppTypography.sectionLabelStyle(
                      colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      for (final a in host.agents)
                        StatusBadge(label: a.id, tone: AppTone.neutral),
                    ],
                  ),
                ],
                if (host.skills.isNotEmpty) ...[
                  if (host.agents.isNotEmpty)
                    const SizedBox(height: AppSpacing.sm),
                  Text(
                    'Skills',
                    style: AppTypography.sectionLabelStyle(
                      colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      for (final s in host.skills)
                        StatusBadge(label: s.id, tone: AppTone.primary),
                    ],
                  ),
                ],
                if (host.mcpServers.isNotEmpty) ...[
                  if (host.agents.isNotEmpty || host.skills.isNotEmpty)
                    const SizedBox(height: AppSpacing.sm),
                  Text(
                    'MCP Servers',
                    style: AppTypography.sectionLabelStyle(
                      colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      for (final m in host.mcpServers)
                        StatusBadge(label: m.name, tone: AppTone.neutral),
                    ],
                  ),
                ],
              ],
            ),
          ),
        ],
        if (summary?.id.isNotEmpty == true) ...[
          const SizedBox(height: AppSpacing.md),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    'Session ${summary!.id}',
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.mutedForeground.withValues(alpha: 0.72),
                    ),
                  ),
                ),
                CopyButton(
                  text: summary.id,
                  tooltip: 'Copy session ID',
                  iconSize: 12.5,
                ),
              ],
            ),
          ),
        ],
      ],
    );
  }
}
