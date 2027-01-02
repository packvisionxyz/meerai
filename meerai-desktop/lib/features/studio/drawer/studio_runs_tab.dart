import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/app_divider.dart';
import '../../../ui/widgets/copy_button.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/markdown_view.dart';
import '../../../ui/widgets/search_field.dart';
import '../../../ui/widgets/segmented_control.dart';
import '../../../ui/widgets/shells.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../../../ui/widgets/transcript.dart' show LiveActivityLine;

final RegExp _crHeaderPattern = RegExp(
  r'^\[Change Request:\s*([^\|\]]+?)\s*\|\s*Subtask:\s*([^\]]+?)\]\s*',
);

final RegExp _changeRequestLinePattern = RegExp(
  r'^Change Request:\s*(.+)$',
  caseSensitive: false,
);

final RegExp _trailingCrIdPattern = RegExp(r'\s*\(id:\s*[^)]+\)\s*$');

final RegExp _issueKeyPrefixPattern = RegExp(
  r'^([A-Z][A-Z0-9]+-\d+)\s*[—–\-:]\s*(.+)$',
);

final RegExp _markdownLeadPattern = RegExp(r'^[#>*`\-\s]+');

const Map<String, String> _kRoleAcronyms = {
  'mcp': 'MCP',
  'qa': 'QA',
  'ui': 'UI',
  'ux': 'UX',
  'ai': 'AI',
  '3d': '3D',
  '2d': '2D',
  'vfx': 'VFX',
  'sfx': 'SFX',
  'api': 'API',
  'cr': 'CR',
  'pm': 'PM',
  'devops': 'DevOps',
};

String humanizeStudioWorkerRole(
  String roleId,
  Map<String, StudioWorkerInfo> workersByRole,
) {
  final known = workersByRole[roleId]?.label.trim();
  if (known != null && known.isNotEmpty) return known;
  final parts = roleId
      .trim()
      .split(RegExp(r'[-_\s]+'))
      .where((p) => p.isNotEmpty)
      .toList(growable: false);
  if (parts.isEmpty) return 'Worker';
  return parts
      .map((part) {
        final lower = part.toLowerCase();
        final acronym = _kRoleAcronyms[lower];
        if (acronym != null) return acronym;
        return '${part[0].toUpperCase()}${part.substring(1)}';
      })
      .join(' ');
}

String _titleCase(String raw) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty) return '';
  return trimmed
      .split(RegExp(r'[_\-\s]+'))
      .where((p) => p.isNotEmpty)
      .map((p) => '${p[0].toUpperCase()}${p.substring(1)}')
      .join(' ');
}

String _stripInjectedPromptBlocks(String raw) {
  var text = raw.replaceFirst(_crHeaderPattern, '').trim();
  const markers = [
    '\n\nKeep deliverables in visible project directories',
    '\n\nDo not run mutating git commands',
  ];
  for (final marker in markers) {
    final idx = text.indexOf(marker);
    if (idx >= 0) {
      text = text.substring(0, idx).trimRight();
    }
  }
  return text.trim();
}

String? _formatDuration(int createdAtMs, int? completedAtMs) {
  if (completedAtMs == null ||
      createdAtMs <= 0 ||
      completedAtMs < createdAtMs) {
    return null;
  }
  final totalSeconds = ((completedAtMs - createdAtMs) / 1000).round();
  if (totalSeconds < 1) return '<1s';
  if (totalSeconds < 60) return '${totalSeconds}s';
  final minutes = totalSeconds ~/ 60;
  final seconds = totalSeconds % 60;
  if (minutes < 60) {
    return seconds > 0 ? '${minutes}m ${seconds}s' : '${minutes}m';
  }
  final hours = minutes ~/ 60;
  final remMinutes = minutes % 60;
  return remMinutes > 0 ? '${hours}h ${remMinutes}m' : '${hours}h';
}

String? _formatRelativeTime(int createdAtMs, {DateTime? now}) {
  if (createdAtMs <= 0) return null;
  final ref = now ?? DateTime.now();
  final diff = ref.difference(DateTime.fromMillisecondsSinceEpoch(createdAtMs));
  if (diff.isNegative || diff.inSeconds < 45) return 'just now';
  if (diff.inMinutes < 60) return '${diff.inMinutes}m ago';
  if (diff.inHours < 24) return '${diff.inHours}h ago';
  if (diff.inDays < 30) return '${diff.inDays}d ago';
  final months = diff.inDays ~/ 30;
  return '${months}mo ago';
}

String? _firstCleanLine(String text, {String? skipMatching}) {
  final skip = skipMatching?.trim().toLowerCase();
  for (final rawLine in text.split('\n')) {
    var line = rawLine.trim();
    if (line.isEmpty) continue;
    line = line
        .replaceFirst(_markdownLeadPattern, '')
        .replaceAll('**', '')
        .replaceAll('`', '')
        .trim();
    if (line.isEmpty) continue;
    if (skip != null && skip.isNotEmpty && line.toLowerCase() == skip) {
      continue;
    }
    return line;
  }
  return null;
}

class StudioRunPresentation {
  const StudioRunPresentation({
    required this.job,
    required this.title,
    required this.workerLabel,
    required this.kindLabel,
    required this.statusLabel,
    required this.statusTone,
    required this.isActive,
    required this.cleanedPrompt,
    required this.embeddedLogs,
    this.changeRequestId,
    this.subtaskId,
    this.contextBadge,
    this.contextTitle,
    this.assistantOutput,
    this.previewSnippet,
    this.durationLabel,
    this.relativeTimeLabel,
  });

  final StudioJobInfo job;
  final String title;
  final String workerLabel;
  final String kindLabel;
  final String statusLabel;
  final AppTone statusTone;
  final bool isActive;
  final String cleanedPrompt;
  final List<StudioCrLogEntryInfo> embeddedLogs;
  final String? changeRequestId;
  final String? subtaskId;
  final String? contextBadge;
  final String? contextTitle;
  final String? assistantOutput;
  final String? previewSnippet;
  final String? durationLabel;
  final String? relativeTimeLabel;

  bool get isCrLinked =>
      (changeRequestId != null && changeRequestId!.isNotEmpty) ||
      (contextBadge != null && contextBadge!.isNotEmpty);

  bool get isErrorPreview =>
      job.errorMessage != null && job.errorMessage!.trim().isNotEmpty;

  String get timingLabel {
    final parts = <String>[?durationLabel, ?relativeTimeLabel];
    return parts.join(' · ');
  }
}

StudioRunPresentation resolveStudioRunPresentation(
  StudioJobInfo job, {
  Map<String, StudioChangeRequestInfo> crsById = const {},
  Map<String, StudioWorkerInfo> workersByRole = const {},
  DateTime? now,
}) {
  final headerMatch = _crHeaderPattern.firstMatch(job.promptText);
  final crId = job.changeRequestId ?? headerMatch?.group(1)?.trim();
  final stId = job.subtaskId ?? headerMatch?.group(2)?.trim();
  final cleanedPrompt = _stripInjectedPromptBlocks(job.promptText);

  final cr = (crId != null && crId.isNotEmpty) ? crsById[crId] : null;
  StudioCrSubtaskInfo? subtask;
  if (cr != null && stId != null && stId.isNotEmpty) {
    for (final item in cr.subtasks) {
      if (item.id == stId) {
        subtask = item;
        break;
      }
    }
  }

  String? issueKey = cr?.issueKey.trim();
  if (issueKey == null || issueKey.isEmpty) {
    issueKey = job.changeRequestIssueKey;
  }
  String? crTitle = cr?.title.trim();
  if (crTitle == null || crTitle.isEmpty) {
    crTitle = job.changeRequestTitle;
  }
  String? subtaskTitle = subtask?.title.trim();
  if (subtaskTitle == null || subtaskTitle.isEmpty) {
    subtaskTitle = job.subtaskTitle;
  }
  String? subtaskKind = subtask?.kind.trim().toLowerCase();
  if (subtaskKind == null || subtaskKind.isEmpty) {
    subtaskKind = job.subtaskKind?.toLowerCase();
  }

  final workerLabel = humanizeStudioWorkerRole(job.workerRole, workersByRole);
  final kindLabel = switch ((job.jobKind.toLowerCase(), subtaskKind)) {
    ('cr_review', _) || (_, 'review') => 'AI Review',
    (_, 'fix') => 'Fix',
    (_, 'implementation') => 'Task',
    _ => _titleCase(job.jobKind).isEmpty ? 'Run' : _titleCase(job.jobKind),
  };

  String title = '';
  String? contextBadge = (issueKey != null && issueKey.isNotEmpty)
      ? issueKey
      : null;
  String? contextTitle;

  if (subtaskTitle != null && subtaskTitle.isNotEmpty) {
    title = subtaskTitle;
    if (crTitle != null &&
        crTitle.isNotEmpty &&
        crTitle.toLowerCase() != subtaskTitle.toLowerCase()) {
      contextTitle = crTitle;
    }
  } else if (crTitle != null && crTitle.isNotEmpty) {
    title = crTitle;
  } else {
    String? extractedCrLine;
    for (final rawLine in cleanedPrompt.split('\n')) {
      final line = rawLine.trim();
      final match = _changeRequestLinePattern.firstMatch(line);
      if (match != null) {
        extractedCrLine = match
            .group(1)!
            .replaceFirst(_trailingCrIdPattern, '')
            .trim();
        break;
      }
    }
    if (extractedCrLine != null && extractedCrLine.isNotEmpty) {
      final keyMatch = _issueKeyPrefixPattern.firstMatch(extractedCrLine);
      if (keyMatch != null) {
        contextBadge ??= keyMatch.group(1)!.trim();
        title = keyMatch.group(2)!.trim();
      } else {
        title = extractedCrLine;
      }
    } else {
      final lines = cleanedPrompt
          .split('\n')
          .map((l) => l.trim())
          .where((l) => l.isNotEmpty)
          .toList(growable: false);
      String? firstUseful;
      for (final line in lines) {
        final lower = line.toLowerCase();
        if (lower.startsWith('review the change request') ||
            lower.startsWith('you are reviewing')) {
          continue;
        }
        firstUseful = line;
        break;
      }
      title =
          firstUseful ??
          (lines.isNotEmpty ? lines.first : '$workerLabel · $kindLabel');
    }
  }

  final statusLower = job.status.trim().toLowerCase();
  final statusTone = switch (statusLower) {
    'failed' => AppTone.destructive,
    'interrupted' => AppTone.warning,
    'completed' => AppTone.success,
    'running' => AppTone.info,
    _ => AppTone.neutral,
  };
  final statusLabel = switch (statusLower) {
    'running' => 'Running',
    'queued' => 'Queued',
    'completed' => 'Completed',
    'failed' => 'Failed',
    'interrupted' => 'Interrupted',
    'cancelled' || 'canceled' => 'Cancelled',
    _ => _titleCase(statusLower).isEmpty ? 'Queued' : _titleCase(statusLower),
  };
  final isActive = statusLower == 'queued' || statusLower == 'running';

  final output = job.assistantOutput;
  final logs = job.embeddedLogs;
  String? previewSnippet;
  if (job.errorMessage != null && job.errorMessage!.trim().isNotEmpty) {
    previewSnippet = _firstCleanLine(job.errorMessage!);
  } else if (output != null && output.isNotEmpty) {
    previewSnippet = _firstCleanLine(output);
  } else if (logs.isNotEmpty) {
    previewSnippet = _firstCleanLine(logs.last.message);
  } else if (cleanedPrompt.isNotEmpty) {
    previewSnippet = _firstCleanLine(cleanedPrompt, skipMatching: title);
  }

  return StudioRunPresentation(
    job: job,
    title: title,
    workerLabel: workerLabel,
    kindLabel: kindLabel,
    statusLabel: statusLabel,
    statusTone: statusTone,
    isActive: isActive,
    cleanedPrompt: cleanedPrompt,
    embeddedLogs: logs,
    changeRequestId: crId,
    subtaskId: stId,
    contextBadge: contextBadge,
    contextTitle: contextTitle,
    assistantOutput: output,
    previewSnippet: previewSnippet,
    durationLabel: _formatDuration(job.createdAtMs, job.completedAtMs),
    relativeTimeLabel: _formatRelativeTime(job.createdAtMs, now: now),
  );
}

enum _StudioRunFilter { all, active, completed, failed }

enum _RunDetailSection { output, prompt, logs }

Future<void> showStudioRunDetailDialog(
  BuildContext context, {
  required StudioRunPresentation presentation,
  Future<void> Function()? onCancel,
  VoidCallback? onOpenBoard,
}) {
  return showDialog<void>(
    context: context,
    builder: (_) => StudioRunDetailDialog(
      presentation: presentation,
      onCancel: onCancel,
      onOpenBoard: onOpenBoard,
    ),
  );
}

class StudioRunDetailDialog extends StatefulWidget {
  const StudioRunDetailDialog({
    super.key,
    required this.presentation,
    this.onCancel,
    this.onOpenBoard,
  });

  final StudioRunPresentation presentation;
  final Future<void> Function()? onCancel;
  final VoidCallback? onOpenBoard;

  @override
  State<StudioRunDetailDialog> createState() => _StudioRunDetailDialogState();
}

class _StudioRunDetailDialogState extends State<StudioRunDetailDialog> {
  late _RunDetailSection _section;
  bool _showRawPrompt = false;
  bool _cancelling = false;

  @override
  void initState() {
    super.initState();
    final p = widget.presentation;
    if ((p.assistantOutput != null && p.assistantOutput!.isNotEmpty) ||
        (p.job.errorMessage != null && p.job.errorMessage!.trim().isNotEmpty)) {
      _section = _RunDetailSection.output;
    } else if (p.embeddedLogs.isNotEmpty) {
      _section = _RunDetailSection.logs;
    } else {
      _section = _RunDetailSection.prompt;
    }
  }

  Future<void> _handleCancel() async {
    final cb = widget.onCancel;
    if (cb == null || _cancelling) return;
    setState(() => _cancelling = true);
    try {
      await cb();
      if (mounted) Navigator.of(context).pop();
    } finally {
      if (mounted) setState(() => _cancelling = false);
    }
  }

  Widget _buildMetaChip(AppColors colors, String text, {bool mono = false}) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: colors.muted,
        borderRadius: AppRadii.radiusSm,
        border: Border.all(color: colors.hairline),
      ),
      child: Text(
        text,
        style: mono
            ? AppTypography.monoStyle(
                12.0,
                color: colors.foreground,
                height: 1.2,
              )
            : TextStyle(fontSize: 12.0, color: colors.foreground, height: 1.2),
      ),
    );
  }

  Widget _buildOutputBody(AppColors colors, StudioRunPresentation p) {
    final err = p.job.errorMessage?.trim();
    final out = p.assistantOutput;
    if ((err == null || err.isEmpty) && (out == null || out.isEmpty)) {
      return SidebarEmptyState(
        icon: Icons.notes_outlined,
        title: p.isActive ? 'Run in progress' : 'No output recorded',
        description: p.isActive
            ? 'Output will appear here when the worker completes.'
            : 'Check the Prompt or Logs tab for execution details.',
        margin: EdgeInsets.zero,
      );
    }
    return SingleChildScrollView(
      padding: const EdgeInsets.all(14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (err != null && err.isNotEmpty) ...[
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: colors.tintFill(colors.destructive),
                borderRadius: AppRadii.radiusMd,
                border: Border.all(
                  color: colors.tintBorder(colors.destructive),
                ),
              ),
              child: SelectableText(
                err,
                style: TextStyle(
                  fontSize: 13.0,
                  height: 1.4,
                  color: colors.destructive,
                ),
              ),
            ),
            if (out != null && out.isNotEmpty) const SizedBox(height: 12),
          ],
          if (out != null && out.isNotEmpty)
            MarkdownView(
              source: out,
              textStyle: TextStyle(
                fontSize: 13.5,
                height: 1.5,
                color: colors.foreground,
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildPromptBody(AppColors colors, StudioRunPresentation p) {
    final hasRawDiff = p.cleanedPrompt != p.job.promptText.trim();
    final content = _showRawPrompt ? p.job.promptText : p.cleanedPrompt;
    return SingleChildScrollView(
      padding: const EdgeInsets.all(14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (hasRawDiff)
            Padding(
              padding: const EdgeInsets.only(bottom: 10),
              child: Align(
                alignment: Alignment.centerRight,
                child: TextButton.icon(
                  onPressed: () =>
                      setState(() => _showRawPrompt = !_showRawPrompt),
                  icon: Icon(
                    _showRawPrompt ? Icons.visibility_off_outlined : Icons.code,
                    size: 13.5,
                  ),
                  label: Text(
                    _showRawPrompt ? 'Show cleaned prompt' : 'Show raw prompt',
                  ),
                ),
              ),
            ),
          Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: colors.muted,
              borderRadius: AppRadii.radiusMd,
              border: Border.all(color: colors.hairline),
            ),
            child: SelectableText(
              content.isEmpty ? 'No prompt text recorded.' : content,
              style: _showRawPrompt
                  ? AppTypography.monoStyle(
                      12.5,
                      color: colors.foreground,
                      height: 1.45,
                    )
                  : TextStyle(
                      fontSize: 13.5,
                      height: 1.5,
                      color: colors.foreground,
                    ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildLogsBody(AppColors colors, StudioRunPresentation p) {
    if (p.embeddedLogs.isEmpty) {
      return const SidebarEmptyState(
        icon: Icons.terminal,
        title: 'No logs recorded',
        description: 'Execution logs appear here when emitted by the worker.',
        margin: EdgeInsets.zero,
      );
    }
    return ListView.separated(
      padding: const EdgeInsets.all(12),
      itemCount: p.embeddedLogs.length,
      separatorBuilder: (_, _) => const SizedBox(height: 6),
      itemBuilder: (_, index) {
        final entry = p.embeddedLogs[index];
        final level = entry.level.toLowerCase();
        final levelColor = switch (level) {
          'error' => colors.destructive,
          'warn' || 'warning' => colors.warning,
          _ => colors.mutedForeground,
        };
        final ts = entry.timestampMs > 0
            ? DateTime.fromMillisecondsSinceEpoch(entry.timestampMs)
            : null;
        final timeText = ts == null
            ? ''
            : '${ts.hour.toString().padLeft(2, '0')}:'
                  '${ts.minute.toString().padLeft(2, '0')}:'
                  '${ts.second.toString().padLeft(2, '0')}';
        return SelectableText.rich(
          TextSpan(
            style: AppTypography.monoStyle(
              12.0,
              color: colors.foreground,
              height: 1.4,
            ),
            children: [
              if (timeText.isNotEmpty)
                TextSpan(
                  text: '$timeText ',
                  style: TextStyle(color: colors.mutedForeground),
                ),
              TextSpan(
                text: '[${entry.level.toUpperCase()}] ',
                style: TextStyle(
                  color: levelColor,
                  fontWeight: FontWeight.w600,
                ),
              ),
              if (entry.source.isNotEmpty)
                TextSpan(
                  text: '${entry.source}: ',
                  style: TextStyle(color: colors.mutedForeground),
                ),
              TextSpan(text: entry.message),
            ],
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final p = widget.presentation;
    final timing = p.timingLabel;
    final subtitle = timing.isEmpty
        ? '${p.workerLabel} · ${p.kindLabel}'
        : '${p.workerLabel} · ${p.kindLabel} · $timing';
    final copyText = switch (_section) {
      _RunDetailSection.output => p.assistantOutput ?? p.job.errorMessage ?? '',
      _RunDetailSection.prompt => p.cleanedPrompt,
      _RunDetailSection.logs =>
        p.embeddedLogs
            .map((e) => '[${e.level}] ${e.source}: ${e.message}')
            .join('\n'),
    };
    final copyLabel = switch (_section) {
      _RunDetailSection.output => 'Copy Output',
      _RunDetailSection.prompt => 'Copy Prompt',
      _RunDetailSection.logs => 'Copy Logs',
    };

    return DialogShell(
      title: p.title,
      subtitle: subtitle,
      icon: Icons.play_circle_outline,
      maxWidth: 780,
      maxHeight: 660,
      trailing: StatusBadge(
        label: p.statusLabel,
        tone: p.statusTone,
        pulse: p.job.status == 'running',
      ),
      footer: Row(
        children: [
          if (p.isActive && widget.onCancel != null)
            OutlinedButton(
              onPressed: _cancelling ? null : () => unawaited(_handleCancel()),
              style: AppButtonStyles.toolbarDestructive(context),
              child: Text(_cancelling ? 'Cancelling…' : 'Cancel Run'),
            ),
          if (p.isCrLinked && widget.onOpenBoard != null) ...[
            if (p.isActive && widget.onCancel != null) const SizedBox(width: 6),
            OutlinedButton.icon(
              onPressed: () {
                Navigator.of(context).pop();
                widget.onOpenBoard!();
              },
              icon: const Icon(Icons.view_kanban_outlined, size: 15),
              label: const Text('Open Board'),
            ),
          ],
          const Spacer(),
          if (copyText.trim().isNotEmpty) ...[
            CopyButton(
              text: copyText,
              compactLabel: copyLabel,
              tooltip: copyLabel,
              height: AppControlSize.toolbar,
            ),
            const SizedBox(width: 8),
          ],
          OutlinedButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
      child: KeyedSubtree(
        key: const Key('studio-run-detail-dialog'),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Wrap(
                spacing: 6,
                runSpacing: 6,
                children: [
                  _buildMetaChip(colors, 'Worker: ${p.workerLabel}'),
                  _buildMetaChip(colors, 'Kind: ${p.kindLabel}'),
                  if (p.contextBadge != null || p.contextTitle != null)
                    _buildMetaChip(
                      colors,
                      [
                        if (p.contextBadge != null) p.contextBadge!,
                        if (p.contextTitle != null) p.contextTitle!,
                      ].join(' · '),
                    ),
                  if (p.durationLabel != null)
                    _buildMetaChip(colors, 'Duration: ${p.durationLabel}'),
                  if (p.job.costUsd != null)
                    _buildMetaChip(
                      colors,
                      'Cost: \$${p.job.costUsd!.toStringAsFixed(2)}',
                    ),
                  if (p.job.seed != null && p.job.seed!.isNotEmpty)
                    _buildMetaChip(colors, 'Seed: ${p.job.seed}', mono: true),
                  if (p.job.mcpServer != null && p.job.mcpServer!.isNotEmpty)
                    _buildMetaChip(
                      colors,
                      p.job.mcpTool != null && p.job.mcpTool!.isNotEmpty
                          ? '${p.job.mcpServer} · ${p.job.mcpTool}'
                          : p.job.mcpServer!,
                      mono: true,
                    ),
                ],
              ),
              const SizedBox(height: 12),
              SegmentedControl<_RunDetailSection>(
                value: _section,
                expand: true,
                onChanged: (next) => setState(() => _section = next),
                options: [
                  const SegmentOption(
                    value: _RunDetailSection.output,
                    label: 'Output',
                    icon: Icons.notes_outlined,
                  ),
                  const SegmentOption(
                    value: _RunDetailSection.prompt,
                    label: 'Prompt',
                    icon: Icons.subject_outlined,
                  ),
                  SegmentOption(
                    value: _RunDetailSection.logs,
                    label: p.embeddedLogs.isNotEmpty
                        ? 'Logs (${p.embeddedLogs.length})'
                        : 'Logs',
                    icon: Icons.terminal,
                  ),
                ],
              ),
              const SizedBox(height: 10),
              Expanded(
                child: Container(
                  decoration: BoxDecoration(
                    color: colors.card,
                    borderRadius: AppRadii.radiusLg,
                    border: Border.all(color: colors.border),
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: switch (_section) {
                    _RunDetailSection.output => _buildOutputBody(colors, p),
                    _RunDetailSection.prompt => _buildPromptBody(colors, p),
                    _RunDetailSection.logs => _buildLogsBody(colors, p),
                  },
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class StudioRunCard extends StatelessWidget {
  const StudioRunCard({
    super.key,
    required this.presentation,
    required this.expanded,
    required this.onToggleExpanded,
    this.onCancel,
    this.onOpenBoard,
  });

  final StudioRunPresentation presentation;
  final bool expanded;
  final VoidCallback onToggleExpanded;
  final Future<void> Function()? onCancel;
  final VoidCallback? onOpenBoard;

  void _openDialog(BuildContext context) {
    unawaited(
      showStudioRunDetailDialog(
        context,
        presentation: presentation,
        onCancel: onCancel,
        onOpenBoard: onOpenBoard,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final p = presentation;
    final job = p.job;
    final statusLower = job.status.toLowerCase();
    final borderColor = statusLower == 'failed'
        ? colors.destructive.withValues(alpha: 0.35)
        : statusLower == 'running'
        ? colors.info.withValues(alpha: 0.35)
        : colors.border;

    final metaParts = <String>[
      p.workerLabel,
      p.kindLabel,
      if (p.durationLabel != null)
        p.durationLabel!
      else if (p.relativeTimeLabel != null)
        p.relativeTimeLabel!,
      if (job.costUsd != null) '\$${job.costUsd!.toStringAsFixed(2)}',
      if (job.seed != null && job.seed!.isNotEmpty) 'seed ${job.seed}',
    ];

    final hasOutput =
        p.assistantOutput != null && p.assistantOutput!.isNotEmpty;
    final hasError =
        job.errorMessage != null && job.errorMessage!.trim().isNotEmpty;
    final showPromptInExpanded =
        p.cleanedPrompt.isNotEmpty &&
        p.cleanedPrompt.trim().toLowerCase() != p.title.trim().toLowerCase();

    return Container(
      key: Key('studio-job-${job.id}'),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: borderColor),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          TapSurface(
            key: Key('studio-run-toggle-${job.id}'),
            borderRadius: BorderRadius.zero,
            onTap: onToggleExpanded,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(10, 10, 8, 10),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Padding(
                        padding: const EdgeInsets.only(top: 1),
                        child: Icon(
                          expanded ? Icons.expand_more : Icons.chevron_right,
                          size: 16,
                          color: colors.mutedForeground,
                        ),
                      ),
                      const SizedBox(width: 4),
                      Expanded(
                        child: Text(
                          p.title,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w600,
                            height: 1.3,
                            color: colors.foregroundStrong,
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      StatusBadge(
                        label: p.statusLabel,
                        tone: p.statusTone,
                        pulse: statusLower == 'running',
                      ),
                      const SizedBox(width: 2),
                      Tooltip(
                        message: 'View full run',
                        child: InkWell(
                          key: Key('studio-run-dialog-${job.id}'),
                          borderRadius: AppRadii.radiusSm,
                          onTap: () => _openDialog(context),
                          child: Padding(
                            padding: const EdgeInsets.all(4),
                            child: Icon(
                              Icons.open_in_new,
                              size: 14,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                  if (statusLower == 'running') ...[
                    const SizedBox(height: 6),
                    Padding(
                      padding: const EdgeInsets.only(left: 20, right: 4),
                      child: LiveActivityLine(
                        label: job.activity != null
                            ? (job.activity!.detail != null &&
                                      job.activity!.detail!.trim().isNotEmpty
                                  ? '${job.activity!.label}: ${job.activity!.detail!.trim()}'
                                  : job.activity!.label)
                            : 'Working…',
                        step: job.activity?.step ?? 0,
                        retries: job.activity?.llmRetries ?? 0,
                        startedAtMs:
                            job.activity != null &&
                                job.activity!.phaseStartedAtMs > 0
                            ? job.activity!.phaseStartedAtMs
                            : job.createdAtMs,
                        dotColor: job.activity?.phase == 'llm_retrying'
                            ? colors.warning
                            : colors.info,
                        textColor: colors.info,
                        fontSize: 12.0,
                        dotSize: 5.5,
                      ),
                    ),
                  ],
                  const SizedBox(height: 6),
                  Padding(
                    padding: const EdgeInsets.only(left: 20, right: 4),
                    child: Wrap(
                      spacing: 6,
                      runSpacing: 4,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        if (p.contextBadge != null || p.contextTitle != null)
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 5.5,
                              vertical: 1.5,
                            ),
                            decoration: BoxDecoration(
                              color: colors.muted,
                              borderRadius: AppRadii.radiusSm,
                              border: Border.all(color: colors.hairline),
                            ),
                            child: Text(
                              [
                                if (p.contextBadge != null) p.contextBadge!,
                                if (p.contextTitle != null) p.contextTitle!,
                              ].join(' · '),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 12.5,
                                fontWeight: FontWeight.w500,
                                color: colors.foreground,
                              ),
                            ),
                          ),
                        Text(
                          metaParts.join(' · '),
                          style: TextStyle(
                            fontSize: 12.0,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ],
                    ),
                  ),
                  if (!expanded && p.previewSnippet != null) ...[
                    const SizedBox(height: 5),
                    Padding(
                      padding: const EdgeInsets.only(left: 20, right: 4),
                      child: Text(
                        p.previewSnippet!,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12.5,
                          color: p.isErrorPreview
                              ? colors.destructive
                              : colors.mutedForeground,
                        ),
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ),
          if (expanded) ...[
            const AppDivider(),
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 10, 12, 10),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (hasError) ...[
                    Container(
                      padding: const EdgeInsets.all(10),
                      decoration: BoxDecoration(
                        color: colors.tintFill(colors.destructive),
                        borderRadius: AppRadii.radiusMd,
                      ),
                      child: SelectableText(
                        job.errorMessage!.trim(),
                        style: TextStyle(
                          fontSize: 12.5,
                          height: 1.4,
                          color: colors.destructive,
                        ),
                      ),
                    ),
                    const SizedBox(height: 10),
                  ],
                  if (showPromptInExpanded) ...[
                    Text(
                      'TASK',
                      style: AppTypography.sectionLabelStyle(
                        colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 4),
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxHeight: 90),
                      child: SingleChildScrollView(
                        child: SelectableText(
                          p.cleanedPrompt,
                          style: TextStyle(
                            fontSize: 12.5,
                            height: 1.4,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(height: 10),
                  ],
                  if (hasOutput) ...[
                    Row(
                      children: [
                        Text(
                          'OUTPUT',
                          style: AppTypography.sectionLabelStyle(
                            colors.mutedForeground,
                          ),
                        ),
                        const Spacer(),
                        CopyButton(
                          text: p.assistantOutput!,
                          compactLabel: 'Copy',
                          iconSize: 12.5,
                        ),
                        const SizedBox(width: 4),
                        TextButton(
                          onPressed: () => _openDialog(context),
                          style: AppButtonStyles.xsText(context),
                          child: const Text('Open'),
                        ),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Container(
                      decoration: BoxDecoration(
                        color: colors.muted,
                        borderRadius: AppRadii.radiusMd,
                        border: Border.all(color: colors.hairline),
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxHeight: 220),
                        child: SingleChildScrollView(
                          padding: const EdgeInsets.all(10),
                          child: MarkdownView(
                            source: p.assistantOutput!,
                            textStyle: TextStyle(
                              fontSize: 13.0,
                              height: 1.45,
                              color: colors.foreground,
                            ),
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(height: 10),
                  ] else if (p.embeddedLogs.isNotEmpty) ...[
                    Text(
                      'LOGS (${p.embeddedLogs.length})',
                      style: AppTypography.sectionLabelStyle(
                        colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 4),
                    Container(
                      decoration: BoxDecoration(
                        color: colors.muted,
                        borderRadius: AppRadii.radiusMd,
                        border: Border.all(color: colors.hairline),
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxHeight: 160),
                        child: SingleChildScrollView(
                          padding: const EdgeInsets.all(10),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              for (final entry in p.embeddedLogs)
                                Padding(
                                  padding: const EdgeInsets.only(bottom: 3),
                                  child: SelectableText(
                                    '[${entry.level.toUpperCase()}] ${entry.source}: ${entry.message}',
                                    style: AppTypography.monoStyle(
                                      12.5,
                                      color:
                                          entry.level.toLowerCase() == 'error'
                                          ? colors.destructive
                                          : colors.foreground,
                                      height: 1.35,
                                    ),
                                  ),
                                ),
                            ],
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(height: 10),
                  ],
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      OutlinedButton.icon(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () => _openDialog(context),
                        icon: const Icon(Icons.open_in_new, size: 13),
                        label: const Text('Details'),
                      ),
                      if (p.isCrLinked && onOpenBoard != null)
                        OutlinedButton.icon(
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: onOpenBoard,
                          icon: const Icon(
                            Icons.view_kanban_outlined,
                            size: 13,
                          ),
                          label: const Text('Board'),
                        ),
                      if (p.isActive && onCancel != null)
                        OutlinedButton(
                          onPressed: () => unawaited(onCancel!()),
                          style: AppButtonStyles.compactDestructive(context),
                          child: const Text('Cancel'),
                        ),
                    ],
                  ),
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}

class StudioRunsList extends StatefulWidget {
  const StudioRunsList({
    super.key,
    required this.jobs,
    this.crsById = const {},
    this.workersByRole = const {},
    this.onCancelJob,
    this.onOpenBoard,
    this.onOpenWorkers,
    this.shrinkWrap = false,
    this.padding = EdgeInsets.zero,
  });

  final List<StudioJobInfo> jobs;
  final Map<String, StudioChangeRequestInfo> crsById;
  final Map<String, StudioWorkerInfo> workersByRole;
  final Future<void> Function(StudioJobInfo job)? onCancelJob;
  final VoidCallback? onOpenBoard;
  final VoidCallback? onOpenWorkers;
  final bool shrinkWrap;
  final EdgeInsetsGeometry padding;

  @override
  State<StudioRunsList> createState() => _StudioRunsListState();
}

class _StudioRunsListState extends State<StudioRunsList> {
  final Set<String> _expandedIds = <String>{};

  void _toggle(String jobId) {
    setState(() {
      if (!_expandedIds.remove(jobId)) {
        _expandedIds.add(jobId);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    if (widget.jobs.isEmpty) {
      return SidebarEmptyState(
        icon: Icons.play_circle_outline,
        title: 'No worker runs yet',
        description: 'Dispatched tasks and change request runs appear here.',
        margin: EdgeInsets.zero,
        expand: !widget.shrinkWrap,
        action: widget.onOpenWorkers == null
            ? null
            : OutlinedButton.icon(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: widget.onOpenWorkers,
                icon: const Icon(Icons.groups_outlined, size: 14),
                label: const Text('Open Workers & Models'),
              ),
      );
    }

    if (widget.shrinkWrap) {
      return Padding(
        padding: widget.padding,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            for (var i = 0; i < widget.jobs.length; i++) ...[
              if (i > 0) const SizedBox(height: 8),
              Builder(
                builder: (_) {
                  final job = widget.jobs[i];
                  final presentation = resolveStudioRunPresentation(
                    job,
                    crsById: widget.crsById,
                    workersByRole: widget.workersByRole,
                  );
                  return StudioRunCard(
                    presentation: presentation,
                    expanded: _expandedIds.contains(job.id),
                    onToggleExpanded: () => _toggle(job.id),
                    onCancel: widget.onCancelJob == null
                        ? null
                        : () => widget.onCancelJob!(job),
                    onOpenBoard: widget.onOpenBoard,
                  );
                },
              ),
            ],
          ],
        ),
      );
    }

    return ListView.separated(
      padding: widget.padding,
      itemCount: widget.jobs.length,
      separatorBuilder: (_, _) => const SizedBox(height: 8),
      itemBuilder: (_, index) {
        final job = widget.jobs[index];
        final presentation = resolveStudioRunPresentation(
          job,
          crsById: widget.crsById,
          workersByRole: widget.workersByRole,
        );
        return StudioRunCard(
          presentation: presentation,
          expanded: _expandedIds.contains(job.id),
          onToggleExpanded: () => _toggle(job.id),
          onCancel: widget.onCancelJob == null
              ? null
              : () => widget.onCancelJob!(job),
          onOpenBoard: widget.onOpenBoard,
        );
      },
    );
  }
}

class StudioRunsDrawerTab extends StatefulWidget {
  const StudioRunsDrawerTab({
    super.key,
    required this.client,
    required this.project,
    this.refreshRevision = 0,
    this.initialJobs,
    this.initialWorkers,
    this.initialChangeRequests,
    this.onOpenBoard,
    this.onOpenWorkers,
  });

  final StudioApiClient? client;
  final StudioProjectInfo project;
  final int refreshRevision;
  final List<StudioJobInfo>? initialJobs;
  final List<StudioWorkerInfo>? initialWorkers;
  final List<StudioChangeRequestInfo>? initialChangeRequests;
  final VoidCallback? onOpenBoard;
  final VoidCallback? onOpenWorkers;

  @override
  State<StudioRunsDrawerTab> createState() => _StudioRunsDrawerTabState();
}

class _StudioRunsDrawerTabState extends State<StudioRunsDrawerTab> {
  final TextEditingController _searchCtrl = TextEditingController();
  List<StudioJobInfo> _jobs = const [];
  Map<String, StudioWorkerInfo> _workersByRole = const {};
  Map<String, StudioChangeRequestInfo> _crsById = const {};
  _StudioRunFilter _filter = _StudioRunFilter.all;
  bool _loading = false;
  String? _error;
  Timer? _pollTimer;

  @override
  void initState() {
    super.initState();
    _jobs = widget.initialJobs ?? const [];
    _workersByRole = {
      for (final w in widget.initialWorkers ?? const <StudioWorkerInfo>[])
        w.roleId: w,
    };
    _crsById = {
      for (final cr
          in widget.initialChangeRequests ?? const <StudioChangeRequestInfo>[])
        cr.id: cr,
    };
    if (widget.initialJobs == null && widget.client != null) {
      unawaited(_reload());
    }
  }

  @override
  void didUpdateWidget(covariant StudioRunsDrawerTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.project.id != widget.project.id) {
      _stopPolling();
      if (widget.initialJobs == null && widget.client != null) {
        unawaited(_reload());
      }
    } else if (oldWidget.refreshRevision != widget.refreshRevision ||
        !identical(oldWidget.client, widget.client)) {
      if (widget.initialJobs == null && widget.client != null) {
        unawaited(_reload());
      }
    }
  }

  @override
  void dispose() {
    _stopPolling();
    _searchCtrl.dispose();
    super.dispose();
  }

  void _syncPolling() {
    final hasActive = _jobs.any(
      (j) => j.status == 'queued' || j.status == 'running',
    );
    if (hasActive && widget.client != null && widget.initialJobs == null) {
      _pollTimer ??= Timer.periodic(
        const Duration(milliseconds: 1200),
        (_) => unawaited(_reloadJobsOnly()),
      );
    } else {
      _stopPolling();
    }
  }

  void _stopPolling() {
    _pollTimer?.cancel();
    _pollTimer = null;
  }

  int _jobsPollSeq = 0;
  bool _jobsPollInFlight = false;

  Future<void> _reloadJobsOnly() async {
    final client = widget.client;
    if (client == null || _jobsPollInFlight) return;
    final projectId = widget.project.id;
    final seq = ++_jobsPollSeq;
    _jobsPollInFlight = true;
    try {
      final jobs = await client.listJobs(projectId);
      if (!mounted || seq != _jobsPollSeq || widget.project.id != projectId) {
        return;
      }
      setState(() => _jobs = jobs);
      _syncPolling();
    } catch (_) {
      _syncPolling();
    } finally {
      _jobsPollInFlight = false;
    }
  }

  Future<void> _reload() async {
    final client = widget.client;
    if (client == null) return;
    final projectId = widget.project.id;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final results = await Future.wait<Object?>([
        client.listJobs(projectId),
        client
            .listWorkers(projectId)
            .then<List<StudioWorkerInfo>?>((v) => v)
            .catchError((Object _) => null),
        client
            .listChangeRequests(projectId)
            .then<List<StudioChangeRequestInfo>?>((v) => v)
            .catchError((Object _) => null),
      ]);
      if (!mounted || widget.project.id != projectId) return;
      final jobs = results[0] as List<StudioJobInfo>;
      final workers = results[1] as List<StudioWorkerInfo>?;
      final crs = results[2] as List<StudioChangeRequestInfo>?;
      final workersByRole = workers != null
          ? {for (final w in workers) w.roleId: w}
          : _workersByRole;
      final crsById = crs != null
          ? {for (final cr in crs) cr.id: cr}
          : _crsById;
      setState(() {
        _jobs = jobs;
        _workersByRole = workersByRole;
        _crsById = crsById;
        _loading = false;
      });
      _syncPolling();
    } catch (err) {
      if (!mounted || widget.project.id != projectId) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  Future<void> _cancelJob(StudioJobInfo job) async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.cancelJob(widget.project.id, job.id);
      await _reloadJobsOnly();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  List<StudioJobInfo> _filteredJobs() {
    final query = _searchCtrl.text.trim().toLowerCase();
    return _jobs
        .where((job) {
          final status = job.status.toLowerCase();
          final matchesFilter = switch (_filter) {
            _StudioRunFilter.all => true,
            _StudioRunFilter.active =>
              status == 'queued' || status == 'running',
            _StudioRunFilter.completed => status == 'completed',
            _StudioRunFilter.failed =>
              status == 'failed' ||
                  status == 'interrupted' ||
                  status == 'cancelled' ||
                  status == 'canceled',
          };
          if (!matchesFilter) return false;
          if (query.isEmpty) return true;
          final p = resolveStudioRunPresentation(
            job,
            crsById: _crsById,
            workersByRole: _workersByRole,
          );
          return p.title.toLowerCase().contains(query) ||
              p.workerLabel.toLowerCase().contains(query) ||
              p.kindLabel.toLowerCase().contains(query) ||
              (p.contextBadge?.toLowerCase().contains(query) ?? false) ||
              (p.contextTitle?.toLowerCase().contains(query) ?? false) ||
              (p.previewSnippet?.toLowerCase().contains(query) ?? false);
        })
        .toList(growable: false);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final activeCount = _jobs
        .where((j) => j.status == 'queued' || j.status == 'running')
        .length;
    final completedCount = _jobs.where((j) => j.status == 'completed').length;
    final failedCount = _jobs
        .where(
          (j) =>
              j.status == 'failed' ||
              j.status == 'interrupted' ||
              j.status == 'cancelled' ||
              j.status == 'canceled',
        )
        .length;
    final filtered = _filteredJobs();
    final hasFilters =
        _filter != _StudioRunFilter.all || _searchCtrl.text.trim().isNotEmpty;
    final summaryText = activeCount > 0
        ? '$activeCount active · ${_jobs.length} ${_jobs.length == 1 ? 'run' : 'runs'}'
        : '${_jobs.length} ${_jobs.length == 1 ? 'run' : 'runs'}';

    return Padding(
      key: const Key('studio-runs-tab'),
      padding: const EdgeInsets.fromLTRB(12, 10, 12, 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  summaryText,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 13.0,
                    fontWeight: FontWeight.w500,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              IconButton(
                key: const Key('studio-runs-refresh'),
                tooltip: 'Refresh runs',
                onPressed: widget.client == null || _loading
                    ? null
                    : () => unawaited(_reload()),
                icon: Icon(
                  Icons.refresh,
                  size: 15,
                  color: colors.mutedForeground,
                ),
                constraints: const BoxConstraints.tightFor(
                  width: 26,
                  height: 26,
                ),
                padding: EdgeInsets.zero,
              ),
            ],
          ),
          if (_error != null) ...[
            const SizedBox(height: 6),
            Text(
              _error!,
              style: TextStyle(fontSize: 12.5, color: colors.destructive),
            ),
          ],
          if (_jobs.isNotEmpty) ...[
            const SizedBox(height: 8),
            SegmentedControl<_StudioRunFilter>(
              value: _filter,
              expand: true,
              onChanged: (next) => setState(() => _filter = next),
              options: [
                const SegmentOption(value: _StudioRunFilter.all, label: 'All'),
                SegmentOption(
                  value: _StudioRunFilter.active,
                  label: activeCount > 0 ? 'Active ($activeCount)' : 'Active',
                ),
                SegmentOption(
                  value: _StudioRunFilter.completed,
                  label: completedCount > 0 ? 'Done ($completedCount)' : 'Done',
                ),
                SegmentOption(
                  value: _StudioRunFilter.failed,
                  label: failedCount > 0 ? 'Failed ($failedCount)' : 'Failed',
                ),
              ],
            ),
            const SizedBox(height: 8),
            SearchField(
              fieldKey: const Key('studio-runs-search'),
              controller: _searchCtrl,
              hintText: 'Filter runs…',
              onChanged: (_) => setState(() {}),
            ),
          ],
          const SizedBox(height: 10),
          Expanded(
            child: filtered.isEmpty && hasFilters
                ? SidebarEmptyState(
                    icon: Icons.filter_list_off,
                    title: 'No matching runs',
                    description: 'Try a different filter or search query.',
                    margin: EdgeInsets.zero,
                    action: OutlinedButton(
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: () {
                        _searchCtrl.clear();
                        setState(() => _filter = _StudioRunFilter.all);
                      },
                      child: const Text('Clear filters'),
                    ),
                  )
                : StudioRunsList(
                    jobs: filtered,
                    crsById: _crsById,
                    workersByRole: _workersByRole,
                    onCancelJob: widget.client == null ? null : _cancelJob,
                    onOpenBoard: widget.onOpenBoard,
                    onOpenWorkers: widget.onOpenWorkers,
                  ),
          ),
        ],
      ),
    );
  }
}
