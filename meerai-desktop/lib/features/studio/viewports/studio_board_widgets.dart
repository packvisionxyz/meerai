import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/network_policy_editor.dart'
    show
        extractSuggestedNetworkPatternsFromText,
        mergeNetworkAllowlistPatterns,
        showAddNetworkUrlDialog,
        suggestNetworkUrlPattern;
import '../../../ui/widgets/markdown_view.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';

InputDecoration boardInputDecoration(
  AppColors colors, {
  String? hintText,
  String? labelText,
  Widget? prefixIcon,
  BoxConstraints? prefixIconConstraints,
  Widget? suffixIcon,
  BoxConstraints? suffixIconConstraints,
  Color? fillColor,
  EdgeInsetsGeometry? contentPadding,
  double? height,
}) {
  final normalBorder = OutlineInputBorder(
    borderRadius: AppRadii.radiusMd,
    borderSide: BorderSide(color: colors.border),
  );
  final focusedBorder = OutlineInputBorder(
    borderRadius: AppRadii.radiusMd,
    borderSide: BorderSide(
      color: colors.focusRing,
      width: AppBorderWidth.focus,
    ),
  );
  final disabledBorder = OutlineInputBorder(
    borderRadius: AppRadii.radiusMd,
    borderSide: BorderSide(color: colors.hairline),
  );
  return InputDecoration(
    isDense: true,
    filled: true,
    fillColor: fillColor ?? colors.input,
    hintText: hintText,
    labelText: labelText,
    hintStyle: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
    labelStyle: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
    prefixIcon: prefixIcon,
    prefixIconConstraints: prefixIconConstraints,
    suffixIcon: suffixIcon,
    suffixIconConstraints: suffixIconConstraints,
    constraints: height == null ? null : BoxConstraints.tightFor(height: height),
    contentPadding:
        contentPadding ??
        const EdgeInsets.symmetric(horizontal: 10, vertical: 9),
    border: normalBorder,
    enabledBorder: normalBorder,
    focusedBorder: focusedBorder,
    disabledBorder: disabledBorder,
  );
}

class _InlineFormattedText extends StatelessWidget {
  const _InlineFormattedText({
    required this.text,
    required this.style,
  });

  final String text;
  final TextStyle style;

  static final RegExp _codeSpanPattern = RegExp(r'`([^`]+)`');

  @override
  Widget build(BuildContext context) {
    if (!text.contains('`')) {
      return SelectableText(text, style: style);
    }
    final colors = AppColors.of(context);
    final codeStyle = AppTypography.monoStyle(
      (style.fontSize ?? 13) - 1.0,
      color: colors.foregroundStrong,
      height: style.height ?? 1.45,
    ).copyWith(backgroundColor: colors.inlineCodeBackground);
    final spans = <InlineSpan>[];
    var cursor = 0;
    for (final match in _codeSpanPattern.allMatches(text)) {
      if (match.start > cursor) {
        spans.add(TextSpan(text: text.substring(cursor, match.start)));
      }
      spans.add(TextSpan(text: ' ${match.group(1)} ', style: codeStyle));
      cursor = match.end;
    }
    if (cursor < text.length) {
      spans.add(TextSpan(text: text.substring(cursor)));
    }
    return SelectableText.rich(TextSpan(style: style, children: spans));
  }
}

String formatTicketOrigin(String origin) {
  return switch (origin.trim().toLowerCase()) {
    'product_manager' => 'Product Manager',
    'director' => 'Director',
    'review' => 'Review',
    'agent' => 'Agent',
    _ => 'Operator',
  };
}

enum StudioIssuePriorityOption {
  low('low', 'Low'),
  medium('medium', 'Medium'),
  high('high', 'High'),
  urgent('urgent', 'Urgent');

  const StudioIssuePriorityOption(this.id, this.label);
  final String id;
  final String label;

  static StudioIssuePriorityOption fromId(String? raw) {
    return switch (raw?.trim().toLowerCase()) {
      'low' => low,
      'high' => high,
      'urgent' => urgent,
      _ => medium,
    };
  }
}

Color priorityColor(AppColors colors, String? priority) {
  return switch (StudioIssuePriorityOption.fromId(priority)) {
    StudioIssuePriorityOption.urgent => colors.destructive,
    StudioIssuePriorityOption.high => colors.warning,
    StudioIssuePriorityOption.medium => colors.info,
    StudioIssuePriorityOption.low => colors.success,
  };
}

IconData priorityIcon(String? priority) {
  return switch (StudioIssuePriorityOption.fromId(priority)) {
    StudioIssuePriorityOption.urgent => Icons.keyboard_double_arrow_up,
    StudioIssuePriorityOption.high => Icons.keyboard_arrow_up,
    StudioIssuePriorityOption.medium => Icons.drag_handle,
    StudioIssuePriorityOption.low => Icons.keyboard_arrow_down,
  };
}

String subtaskMiniStatusLabel(String status) {
  return switch (status) {
    'completed' => 'Done',
    'running' => 'In Progress',
    'failed' => 'Failed',
    'cancelled' => 'Paused',
    _ => 'To Do',
  };
}

String displayIssueKey(StudioChangeRequestInfo cr, int fallbackIndex) {
  if (cr.issueKey.trim().isNotEmpty) return cr.issueKey.trim();
  return 'KAN-${1 + fallbackIndex}';
}

String assigneeInitials(String name) {
  final parts = name
      .trim()
      .split(RegExp(r'[\s\-_]+'))
      .where((p) => p.isNotEmpty)
      .toList(growable: false);
  if (parts.isEmpty) return '?';
  if (parts.length == 1) {
    return parts.first.substring(0, parts.first.length >= 2 ? 2 : 1).toUpperCase();
  }
  return '${parts.first[0]}${parts.last[0]}'.toUpperCase();
}

Color assigneeAvatarColor(AppColors colors, String name) {
  final palette = <Color>[
    colors.info,
    colors.success,
    colors.warning,
    colors.primary,
    colors.destructive,
  ];
  var hash = 0;
  for (final code in name.trim().toLowerCase().codeUnits) {
    hash = (hash * 31 + code) & 0x7fffffff;
  }
  return palette[hash % palette.length];
}

class PriorityBadge extends StatelessWidget {
  const PriorityBadge({
    super.key,
    required this.priority,
    this.compact = false,
  });

  final String priority;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final opt = StudioIssuePriorityOption.fromId(priority);
    final fg = priorityColor(colors, opt.id);
    return Tooltip(
      message: 'Priority: ${opt.label}',
      child: Container(
        padding: EdgeInsets.symmetric(
          horizontal: compact ? 4 : 6,
          vertical: compact ? 1.5 : 2,
        ),
        decoration: BoxDecoration(
          color: fg.withValues(alpha: 0.14),
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: fg.withValues(alpha: 0.32)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(priorityIcon(opt.id), size: 12, color: fg),
            if (!compact) ...[
              const SizedBox(width: 2),
              Text(
                opt.label,
                style: TextStyle(
                  fontSize: 12.0,
                  fontWeight: FontWeight.w600,
                  color: fg,
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class AssigneeAvatar extends StatelessWidget {
  const AssigneeAvatar({
    super.key,
    required this.assignee,
    this.size = 20,
  });

  final String? assignee;
  final double size;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final trimmed = assignee?.trim() ?? '';
    if (trimmed.isEmpty) {
      return Tooltip(
        message: 'Unassigned',
        child: Container(
          width: size,
          height: size,
          decoration: BoxDecoration(
            color: colors.secondary,
            shape: BoxShape.circle,
            border: Border.all(color: colors.hairline),
          ),
          child: Icon(
            Icons.person_outline,
            size: size * 0.62,
            color: colors.mutedForeground,
          ),
        ),
      );
    }
    final bg = assigneeAvatarColor(colors, trimmed);
    return Tooltip(
      message: trimmed,
      child: Container(
        width: size,
        height: size,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: bg.withValues(alpha: 0.22),
          shape: BoxShape.circle,
          border: Border.all(color: bg.withValues(alpha: 0.5)),
        ),
        child: Text(
          assigneeInitials(trimmed),
          style: TextStyle(
            fontSize: size * 0.42,
            fontWeight: FontWeight.w700,
            color: bg,
            height: 1.0,
          ),
        ),
      ),
    );
  }
}

Widget subtaskStatusIcon(AppColors colors, String status, {double size = 14}) {
  return switch (status) {
    'completed' => Icon(Icons.check_circle, size: size, color: colors.success),
    'failed' => Icon(Icons.error, size: size, color: colors.destructive),
    'running' => Icon(Icons.play_circle_filled, size: size, color: colors.info),
    'cancelled' => Icon(
      Icons.pause_circle_filled,
      size: size,
      color: colors.warning,
    ),
    _ => Icon(
      Icons.radio_button_unchecked,
      size: size,
      color: colors.mutedForeground.withValues(alpha: 0.75),
    ),
  };
}

AppTone toneForCrStatus(String status, {bool hasFailedSubtask = false}) {
  if (hasFailedSubtask) return AppTone.destructive;
  return switch (status) {
    'in_progress' => AppTone.info,
    'in_review' => AppTone.primary,
    'applied' => AppTone.success,
    'paused' || 'changes_requested' || 'queued' => AppTone.warning,
    _ => AppTone.neutral,
  };
}

AppTone toneForSubtaskStatus(String status) {
  return switch (status) {
    'completed' => AppTone.success,
    'failed' => AppTone.destructive,
    'running' => AppTone.info,
    'cancelled' => AppTone.warning,
    _ => AppTone.neutral,
  };
}

AppTone toneForLogLevel(String level) {
  return switch (level.toLowerCase()) {
    'error' => AppTone.destructive,
    'decision' => AppTone.warning,
    'tool' => AppTone.info,
    'output' => AppTone.success,
    _ => AppTone.neutral,
  };
}

String columnLabelForCrStatus(
  String status, {
  String? columnId,
  List<StudioBoardColumnInfo> columns = StudioBoardColumnInfo.defaultColumns,
}) {
  if (columnId != null && columnId.isNotEmpty) {
    for (final col in columns) {
      if (col.id == columnId) return col.label;
    }
  }
  final targetId = switch (status) {
    'queued' => 'todo',
    'in_progress' || 'paused' => 'in_progress',
    'in_review' => 'in_review',
    'applied' || 'cancelled' => 'done',
    _ => 'backlog',
  };
  for (final col in columns) {
    if (col.id == targetId) return col.label;
  }
  return targetId;
}

class CreateMilestoneDialog extends StatefulWidget {
  const CreateMilestoneDialog({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient client;
  final String projectId;

  @override
  State<CreateMilestoneDialog> createState() => _CreateMilestoneDialogState();
}

class _CreateMilestoneDialogState extends State<CreateMilestoneDialog> {
  final _titleCtrl = TextEditingController();
  final _descCtrl = TextEditingController();
  bool _saving = false;
  String? _error;

  @override
  void dispose() {
    _titleCtrl.dispose();
    _descCtrl.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final title = _titleCtrl.text.trim();
    if (title.isEmpty) return;
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.client.createMilestone(
        widget.projectId,
        title: title,
        description: _descCtrl.text.trim(),
      );
      if (mounted) Navigator.of(context).pop(true);
    } catch (err) {
      if (mounted) {
        setState(() {
          _error = err.toString();
          _saving = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return AlertDialog(
      title: const Text('New Milestone'),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextField(
              key: const Key('studio-milestone-title-input'),
              controller: _titleCtrl,
              decoration: boardInputDecoration(
                colors,
                labelText: 'Title',
                fillColor: colors.background,
              ),
            ),
            const SizedBox(height: 10),
            TextField(
              controller: _descCtrl,
              maxLines: 2,
              decoration: boardInputDecoration(
                colors,
                labelText: 'Description',
                fillColor: colors.background,
              ),
            ),
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(_error!, style: const TextStyle(color: Colors.red)),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: _saving ? null : () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('studio-milestone-submit-btn'),
          onPressed: _saving ? null : () => unawaited(_submit()),
          child: const Text('Create'),
        ),
      ],
    );
  }
}

class CreateCrDialog extends StatefulWidget {
  const CreateCrDialog({
    super.key,
    required this.client,
    required this.projectId,
    required this.milestones,
    this.initialMilestoneId,
    this.initialColumnId,
    this.availableAgents = const [],
  });

  final StudioApiClient client;
  final String projectId;
  final List<StudioMilestoneInfo> milestones;
  final String? initialMilestoneId;
  final String? initialColumnId;
  final List<({String id, String label})> availableAgents;

  @override
  State<CreateCrDialog> createState() => _CreateCrDialogState();
}

class _CreateCrDialogState extends State<CreateCrDialog> {
  final _titleCtrl = TextEditingController();
  final _briefCtrl = TextEditingController();
  String _leadAgent = '';
  String _priority = 'medium';
  String? _milestoneId;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _milestoneId = widget.initialMilestoneId;
  }

  @override
  void dispose() {
    _titleCtrl.dispose();
    _briefCtrl.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final title = _titleCtrl.text.trim();
    if (title.isEmpty) return;
    setState(() {
      _saving = true;
      _error = null;
    });
    final col = widget.initialColumnId;
    String? status;
    String? columnId;
    if (col != null && col.isNotEmpty) {
      if (StudioBoardColumnInfo.builtInIds.contains(col)) {
        status = switch (col) {
          'todo' => 'queued',
          'in_progress' => 'in_progress',
          'in_review' => 'in_review',
          'done' => 'applied',
          _ => 'planned',
        };
      } else {
        columnId = col;
      }
    }
    try {
      await widget.client.createChangeRequest(
        widget.projectId,
        title: title,
        brief: _briefCtrl.text.trim(),
        milestoneId: _milestoneId,
        status: status,
        priority: _priority,
        assignee: _leadAgent.isEmpty ? null : _leadAgent,
        columnId: columnId,
      );
      if (mounted) Navigator.of(context).pop(true);
    } catch (err) {
      if (mounted) {
        setState(() {
          _error = err.toString();
          _saving = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return AlertDialog(
      title: const Text('New Task'),
      content: SizedBox(
        width: 460,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const Key('studio-cr-title-input'),
              controller: _titleCtrl,
              autofocus: true,
              decoration: boardInputDecoration(
                colors,
                labelText: 'Title',
                fillColor: colors.background,
              ),
            ),
            const SizedBox(height: 10),
            TextField(
              controller: _briefCtrl,
              maxLines: 3,
              decoration: boardInputDecoration(
                colors,
                labelText: 'Description / Goals',
                fillColor: colors.background,
              ),
            ),
            const SizedBox(height: 10),
            Row(
              children: [
                Expanded(
                  child: Select<String>(
                    dense: true,
                    value: _priority,
                    options: [
                      for (final opt in StudioIssuePriorityOption.values)
                        SelectOption<String>(
                          value: opt.id,
                          label: opt.label,
                          leading: Icon(
                            priorityIcon(opt.id),
                            size: 14,
                            color: priorityColor(colors, opt.id),
                          ),
                        ),
                    ],
                    onChanged: (v) {
                      if (v != null) setState(() => _priority = v);
                    },
                  ),
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Select<String>(
                    dropdownKey: const Key('studio-cr-lead-agent-select'),
                    dense: true,
                    value: _leadAgent,
                    options: [
                      const SelectOption<String>(
                        value: '',
                        label: 'Default (Director)',
                        leading: Icon(Icons.smart_toy_outlined, size: 14),
                      ),
                      for (final agent in widget.availableAgents)
                        SelectOption<String>(
                          value: agent.id,
                          label: agent.label,
                          leading: const Icon(
                            Icons.smart_toy_outlined,
                            size: 14,
                          ),
                        ),
                    ],
                    onChanged: (v) {
                      if (v != null) setState(() => _leadAgent = v);
                    },
                  ),
                ),
              ],
            ),
            const SizedBox(height: 10),
            Text(
              'Execution isolation: Director decides when scheduled',
              key: const Key('studio-cr-auto-mode-caption'),
              style: TextStyle(
                fontSize: 12.5,
                color: colors.mutedForeground,
              ),
            ),
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(_error!, style: const TextStyle(color: Colors.red)),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: _saving ? null : () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('studio-cr-submit-btn'),
          onPressed: _saving ? null : () => unawaited(_submit()),
          child: const Text('Create'),
        ),
      ],
    );
  }
}

class RenameColumnDialog extends StatefulWidget {
  const RenameColumnDialog({
    super.key,
    required this.initialLabel,
  });

  final String initialLabel;

  @override
  State<RenameColumnDialog> createState() => _RenameColumnDialogState();
}

class _RenameColumnDialogState extends State<RenameColumnDialog> {
  late final TextEditingController _ctrl;

  @override
  void initState() {
    super.initState();
    _ctrl = TextEditingController(text: widget.initialLabel);
  }

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return AlertDialog(
      title: const Text('Rename Column'),
      content: SizedBox(
        width: 340,
        child: TextField(
          key: const Key('studio-board-rename-column-input'),
          controller: _ctrl,
          autofocus: true,
          onSubmitted: (v) {
            if (v.trim().isNotEmpty) Navigator.of(context).pop(v.trim());
          },
          decoration: boardInputDecoration(
            colors,
            labelText: 'Column name',
            fillColor: colors.background,
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('studio-board-rename-column-submit'),
          onPressed: () {
            final v = _ctrl.text.trim();
            if (v.isNotEmpty) Navigator.of(context).pop(v);
          },
          child: const Text('Save'),
        ),
      ],
    );
  }
}

class CrDiffDialog extends StatelessWidget {
  const CrDiffDialog({super.key, required this.cr, required this.diff});

  final StudioChangeRequestInfo cr;
  final StudioCrDiffInfo diff;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return AlertDialog(
      title: Text('Diff: ${cr.title} (${diff.filesChanged} file(s))'),
      content: SizedBox(
        width: 640,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final f in diff.files)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 2),
                  child: Text(
                    '[${f.kind}] ${f.path}',
                    style: const TextStyle(
                      fontFamily: 'monospace',
                      fontSize: 13.5,
                    ),
                  ),
                ),
              if (diff.patch != null && diff.patch!.isNotEmpty) ...[
                const SizedBox(height: 10),
                Container(
                  padding: const EdgeInsets.all(8),
                  decoration: BoxDecoration(
                    color: colors.card,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: colors.hairline),
                  ),
                  child: SelectableText(
                    diff.patch!,
                    style: const TextStyle(
                      fontFamily: 'monospace',
                      fontSize: 13.5,
                    ),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Close'),
        ),
      ],
    );
  }
}

class RequestChangesDialog extends StatefulWidget {
  const RequestChangesDialog({super.key});

  @override
  State<RequestChangesDialog> createState() => _RequestChangesDialogState();
}

class _RequestChangesDialogState extends State<RequestChangesDialog> {
  final _ctrl = TextEditingController();

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return AlertDialog(
      title: const Text('Request Changes'),
      content: TextField(
        controller: _ctrl,
        maxLines: 3,
        autofocus: true,
        decoration: boardInputDecoration(
          colors,
          labelText: 'Feedback',
          fillColor: colors.background,
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(_ctrl.text),
          child: const Text('Send Feedback'),
        ),
      ],
    );
  }
}

class BackToInProgressDialog extends StatefulWidget {
  const BackToInProgressDialog({super.key, this.title});

  final String? title;

  @override
  State<BackToInProgressDialog> createState() => _BackToInProgressDialogState();
}

class _BackToInProgressDialogState extends State<BackToInProgressDialog> {
  final _ctrl = TextEditingController();

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return AlertDialog(
      key: const Key('studio-back-in-progress-dialog'),
      title: const Text('Back to In Progress'),
      content: SizedBox(
        width: 440,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              'Review rounds will reset and AI will create a fix task from prior feedback. Add optional instructions below.',
              style: AppTypography.bodySecondary(colors.mutedForeground),
            ),
            const SizedBox(height: 10),
            TextField(
              key: const Key('studio-back-in-progress-input'),
              controller: _ctrl,
              maxLines: 3,
              autofocus: true,
              decoration: boardInputDecoration(
                colors,
                labelText: 'Instructions (optional)',
                hintText: 'e.g. Focus on relative paths and add a regression test…',
                fillColor: colors.background,
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('studio-back-in-progress-confirm-btn'),
          onPressed: () => Navigator.of(context).pop(_ctrl.text.trim()),
          child: const Text('Back to In Progress'),
        ),
      ],
    );
  }
}

enum _CrLogChannelKind { all, ticket, subtask, job }

enum _CrLogLevelFilter { all, error, warn, info }

class _CrLogChannel {
  const _CrLogChannel({
    required this.id,
    required this.kind,
    required this.label,
    required this.shortTag,
    required this.entries,
    required this.errorCount,
    this.subtitle,
    this.status,
    this.subtask,
    this.job,
    this.costUsd,
    this.durationMs,
  });

  final String id;
  final _CrLogChannelKind kind;
  final String label;
  final String shortTag;
  final List<StudioCrLogEntryInfo> entries;
  final int errorCount;
  final String? subtitle;
  final String? status;
  final StudioCrSubtaskInfo? subtask;
  final StudioJobInfo? job;
  final double? costUsd;
  final int? durationMs;
}

class _CrLogBuildResult {
  const _CrLogBuildResult({
    required this.channels,
    required this.tagByEntryIdentity,
    required this.countBySubtaskId,
    required this.errorCountBySubtaskId,
  });

  final List<_CrLogChannel> channels;
  final Map<StudioCrLogEntryInfo, String> tagByEntryIdentity;
  final Map<String, int> countBySubtaskId;
  final Map<String, int> errorCountBySubtaskId;
}

class _CrDetailSnapshot {
  const _CrDetailSnapshot({
    required this.cr,
    required this.subtasks,
    required this.jobs,
    required this.logs,
    required this.history,
    required this.logData,
    required this.loading,
    required this.busy,
  });

  final StudioChangeRequestInfo cr;
  final List<StudioCrSubtaskInfo> subtasks;
  final List<StudioJobInfo> jobs;
  final List<StudioCrLogEntryInfo> logs;
  final List<StudioTicketHistoryEntryInfo> history;
  final _CrLogBuildResult logData;
  final bool loading;
  final bool busy;
}

String _formatBoardTime(int ms) {
  if (ms <= 0) return '--:--:--';
  final dt = DateTime.fromMillisecondsSinceEpoch(ms);
  String two(int n) => n.toString().padLeft(2, '0');
  return '${two(dt.hour)}:${two(dt.minute)}:${two(dt.second)}';
}

String _formatBoardDateTimeShort(int ms) {
  if (ms <= 0) return '--';
  final dt = DateTime.fromMillisecondsSinceEpoch(ms);
  String two(int n) => n.toString().padLeft(2, '0');
  return '${dt.month}/${dt.day} ${two(dt.hour)}:${two(dt.minute)}';
}

String _formatBoardDuration(int ms) {
  if (ms < 1000) return '${ms}ms';
  final totalSec = ms ~/ 1000;
  if (totalSec < 60) return '${totalSec}s';
  final min = totalSec ~/ 60;
  final sec = totalSec % 60;
  return '${min}m ${sec}s';
}

Color _logStatusDotColor(AppColors colors, String? status) => switch (status) {
  'completed' || 'succeeded' => colors.success,
  'failed' => colors.destructive,
  'running' => colors.info,
  'cancelled' || 'queued' => colors.warning,
  _ => colors.mutedForeground,
};

bool _matchesLogLevelFilter(
  StudioCrLogEntryInfo entry,
  _CrLogLevelFilter filter,
) {
  final lvl = entry.level.toLowerCase();
  return switch (filter) {
    _CrLogLevelFilter.all => true,
    _CrLogLevelFilter.error => lvl == 'error',
    _CrLogLevelFilter.warn =>
      lvl == 'warn' || lvl == 'warning' || lvl == 'decision',
    _CrLogLevelFilter.info =>
      lvl == 'info' || lvl == 'tool' || lvl == 'output',
  };
}

_CrLogBuildResult _buildCrLogChannels(
  List<StudioCrSubtaskInfo> subtasks,
  List<StudioJobInfo> jobs,
  List<StudioCrLogEntryInfo> rawLogs,
) {
  final subtaskById = <String, StudioCrSubtaskInfo>{
    for (final st in subtasks) st.id: st,
  };
  final subtaskIndexById = <String, int>{
    for (var i = 0; i < subtasks.length; i++) subtasks[i].id: i,
  };
  final roleToSubtaskIds = <String, List<String>>{};
  for (final st in subtasks) {
    final role = st.roleId.trim();
    if (role.isNotEmpty) {
      roleToSubtaskIds.putIfAbsent(role, () => []).add(st.id);
    }
  }

  final jobById = <String, StudioJobInfo>{for (final j in jobs) j.id: j};
  final jobSubtaskMap = <String, String>{};
  for (final j in jobs) {
    final sid = j.subtaskId;
    if (sid != null && sid.isNotEmpty) {
      jobSubtaskMap[j.id] = sid;
    }
  }

  final dedupMap = <String, StudioCrLogEntryInfo>{};
  void addEntry(StudioCrLogEntryInfo entry) {
    final key =
        '${entry.timestampMs}\u0000${entry.level}\u0000${entry.source}\u0000${entry.message}';
    final existing = dedupMap[key];
    if (existing == null) {
      dedupMap[key] = entry;
      return;
    }
    final existingScore =
        (existing.jobId != null ? 1 : 0) + (existing.subtaskId != null ? 2 : 0);
    final nextScore =
        (entry.jobId != null ? 1 : 0) + (entry.subtaskId != null ? 2 : 0);
    if (nextScore > existingScore) {
      dedupMap[key] = entry;
    }
  }

  for (final j in jobs) {
    for (final entry in j.embeddedLogs) {
      addEntry(entry);
    }
  }
  for (final entry in rawLogs) {
    addEntry(entry);
  }

  final allEntries = dedupMap.values.toList()
    ..sort((a, b) {
      final cmp = a.timestampMs.compareTo(b.timestampMs);
      if (cmp != 0) return cmp;
      final srcCmp = a.source.compareTo(b.source);
      if (srcCmp != 0) return srcCmp;
      return a.message.compareTo(b.message);
    });

  final ticketEntries = <StudioCrLogEntryInfo>[];
  final subtaskEntries = <String, List<StudioCrLogEntryInfo>>{
    for (final st in subtasks) st.id: <StudioCrLogEntryInfo>[],
  };
  final jobEntries = <String, List<StudioCrLogEntryInfo>>{};
  final tagByEntry = Map<StudioCrLogEntryInfo, String>.identity();

  String jobShortLabel(StudioJobInfo j) {
    if (j.jobKind == 'cr_review') return 'AI Review';
    final shortId = j.id.length > 6 ? j.id.substring(0, 6) : j.id;
    return '${j.workerRole} ($shortId)';
  }

  String jobShortTag(StudioJobInfo j) =>
      j.jobKind == 'cr_review' ? 'Review' : 'Job';

  for (final entry in allEntries) {
    final explicitSubtaskId = entry.subtaskId;
    if (explicitSubtaskId != null &&
        subtaskById.containsKey(explicitSubtaskId)) {
      subtaskEntries[explicitSubtaskId]!.add(entry);
      tagByEntry[entry] = '#${subtaskIndexById[explicitSubtaskId]! + 1}';
      continue;
    }

    final explicitJobId = entry.jobId;
    if (explicitJobId != null) {
      final mappedSubtaskId = jobSubtaskMap[explicitJobId];
      if (mappedSubtaskId != null &&
          subtaskById.containsKey(mappedSubtaskId)) {
        subtaskEntries[mappedSubtaskId]!.add(entry);
        tagByEntry[entry] = '#${subtaskIndexById[mappedSubtaskId]! + 1}';
        continue;
      }
      final job = jobById[explicitJobId];
      if (job != null) {
        jobEntries.putIfAbsent(job.id, () => []).add(entry);
        tagByEntry[entry] = jobShortTag(job);
        continue;
      }
    }

    final matchingRoleSubtasks = roleToSubtaskIds[entry.source.trim()];
    if (matchingRoleSubtasks != null && matchingRoleSubtasks.length == 1) {
      final sid = matchingRoleSubtasks.first;
      subtaskEntries[sid]!.add(entry);
      tagByEntry[entry] = '#${subtaskIndexById[sid]! + 1}';
      continue;
    }

    ticketEntries.add(entry);
    tagByEntry[entry] = 'Ticket';
  }

  int countErrors(List<StudioCrLogEntryInfo> list) =>
      list.where((e) => e.level.toLowerCase() == 'error').length;

  final standaloneJobs = jobs
      .where((j) {
        final sid = jobSubtaskMap[j.id];
        return sid == null || !subtaskById.containsKey(sid);
      })
      .toList(growable: false);

  final hasMultipleSources = subtasks.isNotEmpty || standaloneJobs.isNotEmpty;
  final channels = <_CrLogChannel>[
    _CrLogChannel(
      id: 'all',
      kind: _CrLogChannelKind.all,
      label: 'All',
      shortTag: 'All',
      entries: allEntries,
      errorCount: countErrors(allEntries),
    ),
  ];

  if (ticketEntries.isNotEmpty || hasMultipleSources) {
    channels.add(
      _CrLogChannel(
        id: 'ticket',
        kind: _CrLogChannelKind.ticket,
        label: 'Ticket',
        shortTag: 'Ticket',
        subtitle: 'Orchestration & scheduler',
        entries: ticketEntries,
        errorCount: countErrors(ticketEntries),
      ),
    );
  }

  final countBySubtaskId = <String, int>{};
  final errorCountBySubtaskId = <String, int>{};
  for (var i = 0; i < subtasks.length; i++) {
    final st = subtasks[i];
    final list = subtaskEntries[st.id] ?? const [];
    final errs = countErrors(list);
    countBySubtaskId[st.id] = list.length;
    errorCountBySubtaskId[st.id] = errs;
    channels.add(
      _CrLogChannel(
        id: 'subtask-${st.id}',
        kind: _CrLogChannelKind.subtask,
        label: '#${i + 1} ${st.title}',
        shortTag: '#${i + 1}',
        subtitle: st.roleId,
        status: st.status,
        subtask: st,
        entries: list,
        errorCount: errs,
        costUsd: st.costUsd > 0 ? st.costUsd : null,
      ),
    );
  }

  for (final j in standaloneJobs) {
    final list = jobEntries[j.id] ?? const [];
    final duration = (j.completedAtMs != null && j.createdAtMs > 0)
        ? (j.completedAtMs! - j.createdAtMs).clamp(0, 1 << 30)
        : null;
    channels.add(
      _CrLogChannel(
        id: 'job-${j.id}',
        kind: _CrLogChannelKind.job,
        label: jobShortLabel(j),
        shortTag: jobShortTag(j),
        subtitle: j.workerRole,
        status: j.status,
        job: j,
        entries: list,
        errorCount: countErrors(list),
        costUsd: j.costUsd != null && j.costUsd! > 0 ? j.costUsd : null,
        durationMs: duration,
      ),
    );
  }

  return _CrLogBuildResult(
    channels: channels,
    tagByEntryIdentity: tagByEntry,
    countBySubtaskId: countBySubtaskId,
    errorCountBySubtaskId: errorCountBySubtaskId,
  );
}

String? _nextRunningSubtaskChannelFor(
  List<StudioCrSubtaskInfo> prevSubtasks,
  List<StudioCrSubtaskInfo> nextSubtasks,
  String selectedLogChannelId,
) {
  if (!selectedLogChannelId.startsWith('subtask-')) return null;
  final selectedStId = selectedLogChannelId.substring('subtask-'.length);
  StudioCrSubtaskInfo? prevSelected;
  for (final st in prevSubtasks) {
    if (st.id == selectedStId) {
      prevSelected = st;
      break;
    }
  }
  StudioCrSubtaskInfo? nextSelected;
  for (final st in nextSubtasks) {
    if (st.id == selectedStId) {
      nextSelected = st;
      break;
    }
  }
  if (prevSelected?.status != 'running' || nextSelected?.status == 'running') {
    return null;
  }
  final prevRunningIds = prevSubtasks
      .where((s) => s.status == 'running')
      .map((s) => s.id)
      .toSet();
  final newlyRunning = nextSubtasks
      .where((s) => s.status == 'running' && !prevRunningIds.contains(s.id))
      .firstOrNull;
  final target =
      newlyRunning ??
      nextSubtasks.where((s) => s.status == 'running').firstOrNull;
  return target == null ? null : 'subtask-${target.id}';
}

class _CrLogEntriesPane extends StatefulWidget {
  const _CrLogEntriesPane({
    super.key,
    required this.entries,
    required this.loading,
    required this.emptyMessage,
    this.tagByEntryIdentity = const {},
    this.showTaskTag = false,
    this.trailingMeta,
  });

  final List<StudioCrLogEntryInfo> entries;
  final bool loading;
  final String emptyMessage;
  final Map<StudioCrLogEntryInfo, String> tagByEntryIdentity;
  final bool showTaskTag;
  final Widget? trailingMeta;

  @override
  State<_CrLogEntriesPane> createState() => _CrLogEntriesPaneState();
}

class _CrLogEntriesPaneState extends State<_CrLogEntriesPane> {
  final _scrollCtrl = ScrollController();
  _CrLogLevelFilter _levelFilter = _CrLogLevelFilter.all;
  bool _followLogs = true;
  bool _copied = false;
  String? _lastSignature;

  @override
  void initState() {
    super.initState();
    _scrollCtrl.addListener(_onScroll);
    _scheduleAutoScroll();
  }

  @override
  void didUpdateWidget(covariant _CrLogEntriesPane oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.entries, widget.entries) ||
        oldWidget.showTaskTag != widget.showTaskTag) {
      _scheduleAutoScroll();
    }
  }

  @override
  void dispose() {
    _scrollCtrl.removeListener(_onScroll);
    _scrollCtrl.dispose();
    super.dispose();
  }

  void _onScroll() {
    if (!_scrollCtrl.hasClients) return;
    final pos = _scrollCtrl.position;
    _followLogs = (pos.maxScrollExtent - pos.pixels) <= 28.0;
  }

  List<StudioCrLogEntryInfo> get _visibleEntries => widget.entries
      .where((e) => _matchesLogLevelFilter(e, _levelFilter))
      .toList(growable: false);

  void _scheduleAutoScroll() {
    final visible = _visibleEntries;
    final tailKey = visible.isEmpty
        ? ''
        : '${visible.last.timestampMs}:${visible.last.message}';
    final sig = '${_levelFilter.name}:${visible.length}:$tailKey';
    if (sig == _lastSignature) return;
    _lastSignature = sig;
    if (!_followLogs) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || !_scrollCtrl.hasClients || !_followLogs) return;
      _scrollCtrl.jumpTo(_scrollCtrl.position.maxScrollExtent);
    });
  }

  void _scrollToEnd() {
    _followLogs = true;
    if (!_scrollCtrl.hasClients) return;
    unawaited(
      _scrollCtrl.animateTo(
        _scrollCtrl.position.maxScrollExtent,
        duration: const Duration(milliseconds: 220),
        curve: Curves.easeOut,
      ),
    );
  }

  void _copyVisible() {
    final text = _visibleEntries
        .map(
          (e) =>
              '${_formatBoardTime(e.timestampMs)} [${e.level}] ${e.source}: ${e.message}',
        )
        .join('\n');
    unawaited(Clipboard.setData(ClipboardData(text: text)));
    if (!mounted) return;
    setState(() => _copied = true);
    Future<void>.delayed(const Duration(seconds: 2), () {
      if (mounted) setState(() => _copied = false);
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final visible = _visibleEntries;
    int countFor(_CrLogLevelFilter f) =>
        widget.entries.where((e) => _matchesLogLevelFilter(e, f)).length;
    final errorCount = countFor(_CrLogLevelFilter.error);
    final warnCount = countFor(_CrLogLevelFilter.warn);
    final infoCount = countFor(_CrLogLevelFilter.info);

    Widget buildLevelPill(
      _CrLogLevelFilter filter,
      String label,
      int count, {
      Color? accent,
    }) {
      final selected = _levelFilter == filter;
      final effectiveAccent = accent ?? colors.info;
      return TapSurface(
        key: Key('studio-cr-log-level-${filter.name}'),
        borderRadius: AppRadii.radiusSm,
        color: selected
            ? (accent != null
                  ? colors.tintFill(effectiveAccent)
                  : colors.secondary)
            : Colors.transparent,
        onTap: () {
          setState(() {
            _levelFilter = filter;
            _followLogs = true;
            _lastSignature = null;
          });
          if (_scrollCtrl.hasClients) {
            _scrollCtrl.jumpTo(0);
          }
        },
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
          decoration: BoxDecoration(
            borderRadius: AppRadii.radiusSm,
            border: Border.all(
              color: selected
                  ? (accent != null
                        ? colors.tintBorder(effectiveAccent)
                        : colors.border)
                  : Colors.transparent,
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                label,
                style: TextStyle(
                  fontSize: 13.0,
                  fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                  color: selected
                      ? (accent != null
                            ? colors.toneTextColor(
                                filter == _CrLogLevelFilter.error
                                    ? AppTone.destructive
                                    : AppTone.warning,
                              )
                            : colors.foregroundStrong)
                      : colors.mutedForeground,
                ),
              ),
              const SizedBox(width: 4),
              Text(
                '$count',
                style: AppTypography.monoStyle(
                  12.0,
                  color: selected
                      ? colors.foreground
                      : colors.mutedForeground.withValues(alpha: 0.8),
                ),
              ),
            ],
          ),
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
            color: colors.background.withValues(alpha: 0.45),
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Wrap(
            spacing: 8,
            runSpacing: 4,
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Wrap(
                spacing: 2,
                runSpacing: 2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  buildLevelPill(
                    _CrLogLevelFilter.all,
                    'All',
                    widget.entries.length,
                  ),
                  buildLevelPill(
                    _CrLogLevelFilter.error,
                    'Errors',
                    errorCount,
                    accent: errorCount > 0 ? colors.destructive : null,
                  ),
                  buildLevelPill(
                    _CrLogLevelFilter.warn,
                    'Warn',
                    warnCount,
                    accent: warnCount > 0 ? colors.warning : null,
                  ),
                  buildLevelPill(_CrLogLevelFilter.info, 'Info', infoCount),
                ],
              ),
              Wrap(
                spacing: 6,
                runSpacing: 4,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  if (widget.trailingMeta != null) widget.trailingMeta!,
                  if (visible.isNotEmpty) ...[
                    IconButton(
                      tooltip: _copied ? 'Copied' : 'Copy visible logs',
                      visualDensity: VisualDensity.compact,
                      constraints: const BoxConstraints.tightFor(
                        width: 24,
                        height: 24,
                      ),
                      padding: EdgeInsets.zero,
                      icon: Icon(
                        _copied ? Icons.check : Icons.copy_outlined,
                        size: 13.5,
                        color: _copied
                            ? colors.success
                            : colors.mutedForeground,
                      ),
                      onPressed: _copyVisible,
                    ),
                    IconButton(
                      tooltip: 'Scroll to latest',
                      visualDensity: VisualDensity.compact,
                      constraints: const BoxConstraints.tightFor(
                        width: 24,
                        height: 24,
                      ),
                      padding: EdgeInsets.zero,
                      icon: Icon(
                        Icons.vertical_align_bottom,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                      onPressed: _scrollToEnd,
                    ),
                  ],
                ],
              ),
            ],
          ),
        ),
        Expanded(
          child: Container(
            key: const Key('studio-cr-detail-logs-viewport'),
            color: colors.surfaceElevated,
            child: visible.isEmpty
                ? Padding(
                    padding: const EdgeInsets.all(16),
                    child: Align(
                      alignment: Alignment.topLeft,
                      child: Text(
                        widget.loading
                            ? 'Loading logs…'
                            : (widget.entries.isNotEmpty
                                  ? 'No matching logs for this filter.'
                                  : widget.emptyMessage),
                        style: AppTypography.monoStyle(
                          13.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                  )
                : Scrollbar(
                    controller: _scrollCtrl,
                    thumbVisibility: visible.length > 8,
                    child: SingleChildScrollView(
                      controller: _scrollCtrl,
                      primary: false,
                      padding: const EdgeInsets.all(10),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          for (final e in visible)
                            Builder(
                              builder: (context) {
                                final lvl = e.level.toLowerCase();
                                final rowBg = lvl == 'error'
                                    ? colors
                                          .tintFill(colors.destructive)
                                          .withValues(alpha: 0.45)
                                    : (lvl == 'warn' ||
                                              lvl == 'warning' ||
                                              lvl == 'decision'
                                          ? colors
                                                .tintFill(colors.warning)
                                                .withValues(alpha: 0.25)
                                          : Colors.transparent);
                                final taskTag = widget.showTaskTag
                                    ? widget.tagByEntryIdentity[e]
                                    : null;
                                return Container(
                                  margin: const EdgeInsets.only(bottom: 2),
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 6,
                                    vertical: 3,
                                  ),
                                  decoration: BoxDecoration(
                                    color: rowBg,
                                    borderRadius: BorderRadius.circular(4),
                                  ),
                                  child: Row(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: [
                                      Text(
                                        _formatBoardTime(e.timestampMs),
                                        style: AppTypography.monoStyle(
                                          12.5,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                      const SizedBox(width: 6),
                                      Container(
                                        padding: const EdgeInsets.symmetric(
                                          horizontal: 5,
                                          vertical: 1,
                                        ),
                                        decoration: BoxDecoration(
                                          color: colors.tintFill(
                                            colors
                                                .toneColors(
                                                  toneForLogLevel(e.level),
                                                )
                                                .$1,
                                          ),
                                          borderRadius: BorderRadius.circular(
                                            4,
                                          ),
                                        ),
                                        child: Text(
                                          e.level,
                                          style: AppTypography.monoStyle(
                                            12.0,
                                            color: colors.toneTextColor(
                                              toneForLogLevel(e.level),
                                            ),
                                          ),
                                        ),
                                      ),
                                      if (taskTag != null) ...[
                                        const SizedBox(width: 5),
                                        Container(
                                          padding: const EdgeInsets.symmetric(
                                            horizontal: 4.5,
                                            vertical: 1,
                                          ),
                                          decoration: BoxDecoration(
                                            color: colors.secondary,
                                            borderRadius: BorderRadius.circular(
                                              4,
                                            ),
                                            border: Border.all(
                                              color: colors.hairline,
                                            ),
                                          ),
                                          child: Text(
                                            taskTag,
                                            style: AppTypography.monoStyle(
                                              12.0,
                                              color: colors.mutedForeground,
                                            ),
                                          ),
                                        ),
                                      ],
                                      const SizedBox(width: 6),
                                      Text(
                                        '${e.source}:',
                                        style: AppTypography.monoStyle(
                                          13.0,
                                          color: colors.foregroundStrong,
                                        ),
                                      ),
                                      const SizedBox(width: 5),
                                      Expanded(
                                        child: SelectableText(
                                          e.message,
                                          style: AppTypography.monoStyle(13.0),
                                        ),
                                      ),
                                    ],
                                  ),
                                );
                              },
                            ),
                        ],
                      ),
                    ),
                  ),
          ),
        ),
      ],
    );
  }
}

class _CrLogsDialog extends StatefulWidget {
  const _CrLogsDialog({
    required this.detailListenable,
    required this.initialChannelId,
    required this.onRetrySubtask,
  });

  final ValueListenable<_CrDetailSnapshot> detailListenable;
  final String initialChannelId;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    bool freshSession,
  })
  onRetrySubtask;

  @override
  State<_CrLogsDialog> createState() => _CrLogsDialogState();
}

class _CrLogsDialogState extends State<_CrLogsDialog> {
  late String _selectedChannelId;
  late List<StudioCrSubtaskInfo> _prevSubtasks;

  @override
  void initState() {
    super.initState();
    _selectedChannelId = widget.initialChannelId;
    _prevSubtasks = widget.detailListenable.value.subtasks;
    widget.detailListenable.addListener(_onDetailChanged);
  }

  @override
  void dispose() {
    widget.detailListenable.removeListener(_onDetailChanged);
    super.dispose();
  }

  void _onDetailChanged() {
    if (!mounted) return;
    final nextSubtasks = widget.detailListenable.value.subtasks;
    final switched = _nextRunningSubtaskChannelFor(
      _prevSubtasks,
      nextSubtasks,
      _selectedChannelId,
    );
    _prevSubtasks = nextSubtasks;
    if (switched != null && switched != _selectedChannelId) {
      setState(() => _selectedChannelId = switched);
    } else {
      setState(() {});
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final snap = widget.detailListenable.value;
    final channels = snap.logData.channels;
    final activeChannel = channels.firstWhere(
      (c) => c.id == _selectedChannelId,
      orElse: () => channels.first,
    );
    final allEntries = channels.first.entries;
    final anyRunning =
        snap.cr.status == 'in_progress' ||
        snap.subtasks.any((s) => s.status == 'running');

    return Dialog(
      key: const Key('studio-cr-detail-logs-dialog'),
      insetPadding: const EdgeInsets.all(24),
      backgroundColor: colors.background,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 960, maxHeight: 740),
        child: SizedBox(
          width: 960,
          height: 640,
          child: Column(
            key: const Key('studio-cr-detail-logs'),
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                padding: const EdgeInsets.fromLTRB(20, 14, 12, 14),
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.terminal_outlined,
                      size: 16,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Row(
                        children: [
                          Text(
                            'Activity & Logs (${allEntries.length})',
                            style: TextStyle(
                              fontSize: 16,
                              fontWeight: FontWeight.w600,
                              color: colors.foregroundStrong,
                            ),
                          ),
                          if (anyRunning) ...[
                            const SizedBox(width: 8),
                            Container(
                              width: 7,
                              height: 7,
                              decoration: BoxDecoration(
                                color: colors.info,
                                shape: BoxShape.circle,
                              ),
                            ),
                            const SizedBox(width: 4),
                            Text(
                              'Live',
                              style: TextStyle(
                                fontSize: 13.0,
                                fontWeight: FontWeight.w600,
                                color: colors.toneTextColor(AppTone.info),
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                    IconButton(
                      tooltip: 'Close',
                      visualDensity: VisualDensity.compact,
                      onPressed: () => Navigator.of(context).pop(),
                      icon: const Icon(Icons.close, size: 17),
                    ),
                  ],
                ),
              ),
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: Wrap(
                  spacing: 4,
                  runSpacing: 4,
                  children: [
                    for (final ch in channels)
                      Tooltip(
                        message: ch.subtitle == null
                            ? ch.label
                            : '${ch.label} · ${ch.subtitle}',
                        child: TapSurface(
                          key: Key('studio-cr-log-tab-${ch.id}'),
                          borderRadius: AppRadii.radiusSm,
                          color: ch.id == activeChannel.id
                              ? colors.surfaceElevated
                              : Colors.transparent,
                          onTap: () =>
                              setState(() => _selectedChannelId = ch.id),
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 5,
                            ),
                            decoration: BoxDecoration(
                              borderRadius: AppRadii.radiusSm,
                              border: Border.all(
                                color: ch.id == activeChannel.id
                                    ? colors.border
                                    : Colors.transparent,
                              ),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                if (ch.kind == _CrLogChannelKind.all)
                                  Icon(
                                    Icons.layers_outlined,
                                    size: 12,
                                    color: ch.id == activeChannel.id
                                        ? colors.foregroundStrong
                                        : colors.mutedForeground,
                                  )
                                else if (ch.kind == _CrLogChannelKind.ticket)
                                  Icon(
                                    Icons.confirmation_number_outlined,
                                    size: 12,
                                    color: ch.id == activeChannel.id
                                        ? colors.foregroundStrong
                                        : colors.mutedForeground,
                                  )
                                else
                                  Container(
                                    width: 7,
                                    height: 7,
                                    decoration: BoxDecoration(
                                      color: _logStatusDotColor(
                                        colors,
                                        ch.status,
                                      ),
                                      shape: BoxShape.circle,
                                    ),
                                  ),
                                const SizedBox(width: 5),
                                ConstrainedBox(
                                  constraints: const BoxConstraints(
                                    maxWidth: 180,
                                  ),
                                  child: Text(
                                    ch.label,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 13.5,
                                      fontWeight: ch.id == activeChannel.id
                                          ? FontWeight.w600
                                          : FontWeight.w500,
                                      color: ch.id == activeChannel.id
                                          ? colors.foregroundStrong
                                          : colors.mutedForeground,
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 5),
                                Container(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 4.5,
                                    vertical: 1,
                                  ),
                                  decoration: BoxDecoration(
                                    color: ch.errorCount > 0
                                        ? colors.tintFill(colors.destructive)
                                        : colors.secondary,
                                    borderRadius: BorderRadius.circular(4),
                                  ),
                                  child: Text(
                                    '${ch.entries.length}',
                                    style: AppTypography.monoStyle(
                                      12.0,
                                      color: ch.errorCount > 0
                                          ? colors.toneTextColor(
                                              AppTone.destructive,
                                            )
                                          : colors.mutedForeground,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
              Expanded(
                child: _CrLogEntriesPane(
                  key: ValueKey('logs-pane-${activeChannel.id}'),
                  entries: activeChannel.entries,
                  loading: snap.loading,
                  emptyMessage: 'No activity logs yet.',
                  tagByEntryIdentity: snap.logData.tagByEntryIdentity,
                  showTaskTag: activeChannel.kind == _CrLogChannelKind.all,
                  trailingMeta:
                      (activeChannel.kind == _CrLogChannelKind.subtask ||
                          activeChannel.kind == _CrLogChannelKind.job)
                      ? Wrap(
                          spacing: 6,
                          runSpacing: 4,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          children: [
                            if (activeChannel.status != null)
                              StatusBadge(
                                label: activeChannel.status!.replaceAll(
                                  '_',
                                  ' ',
                                ),
                                tone: switch (activeChannel.status) {
                                  'completed' || 'succeeded' => AppTone.success,
                                  'failed' => AppTone.destructive,
                                  'running' => AppTone.info,
                                  'cancelled' || 'queued' => AppTone.warning,
                                  _ => AppTone.neutral,
                                },
                              ),
                            if (activeChannel.subtitle != null &&
                                activeChannel.subtitle!.isNotEmpty)
                              Text(
                                activeChannel.subtitle!,
                                style: AppTypography.monoStyle(
                                  12.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            if (activeChannel.durationMs != null)
                              Text(
                                _formatBoardDuration(activeChannel.durationMs!),
                                style: AppTypography.monoStyle(
                                  12.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            if (activeChannel.costUsd != null)
                              Text(
                                '\$${activeChannel.costUsd!.toStringAsFixed(2)}',
                                style: AppTypography.monoStyle(
                                  12.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            if (activeChannel.subtask != null &&
                                (activeChannel.subtask!.status == 'failed' ||
                                    activeChannel.subtask!.status ==
                                        'cancelled'))
                              SizedBox(
                                height: 24,
                                child: OutlinedButton.icon(
                                  style: OutlinedButton.styleFrom(
                                    visualDensity: VisualDensity.compact,
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 7,
                                    ),
                                    foregroundColor: colors.toneTextColor(
                                      AppTone.destructive,
                                    ),
                                    side: BorderSide(
                                      color: colors.tintBorder(
                                        colors.destructive,
                                      ),
                                    ),
                                  ),
                                  onPressed: snap.busy
                                      ? null
                                      : () => unawaited(
                                          widget.onRetrySubtask(
                                            snap.cr,
                                            activeChannel.subtask!,
                                          ),
                                        ),
                                  icon: const Icon(Icons.refresh, size: 12),
                                  label: const Text(
                                    'Retry',
                                    style: TextStyle(fontSize: 12.5),
                                  ),
                                ),
                              ),
                          ],
                        )
                      : null,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _CrHistoryDialog extends StatelessWidget {
  const _CrHistoryDialog({required this.detailListenable});

  final ValueListenable<_CrDetailSnapshot> detailListenable;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ValueListenableBuilder<_CrDetailSnapshot>(
      valueListenable: detailListenable,
      builder: (context, snap, _) {
        final history = snap.history;
        return Dialog(
          key: const Key('studio-cr-history-dialog'),
          insetPadding: const EdgeInsets.all(24),
          backgroundColor: colors.background,
          clipBehavior: Clip.antiAlias,
          shape: RoundedRectangleBorder(
            borderRadius: AppRadii.radiusXl,
            side: BorderSide(color: colors.modalEdge),
          ),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 700, maxHeight: 620),
            child: SizedBox(
              width: 700,
              height: 520,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Container(
                    padding: const EdgeInsets.fromLTRB(20, 14, 12, 14),
                    decoration: BoxDecoration(
                      color: colors.card,
                      border: Border(bottom: BorderSide(color: colors.hairline)),
                    ),
                    child: Row(
                      children: [
                        Icon(
                          Icons.manage_history_outlined,
                          size: 16,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Text(
                            'History (${history.length})',
                            style: TextStyle(
                              fontSize: 16,
                              fontWeight: FontWeight.w600,
                              color: colors.foregroundStrong,
                            ),
                          ),
                        ),
                        IconButton(
                          tooltip: 'Close',
                          visualDensity: VisualDensity.compact,
                          onPressed: () => Navigator.of(context).pop(),
                          icon: const Icon(Icons.close, size: 17),
                        ),
                      ],
                    ),
                  ),
                  Expanded(
                    child: Padding(
                      padding: const EdgeInsets.all(18),
                      child: Container(
                        key: const Key('studio-cr-detail-history'),
                        decoration: BoxDecoration(
                          color: colors.surfaceElevated,
                          borderRadius: BorderRadius.circular(10),
                          border: Border.all(color: colors.hairline),
                        ),
                        clipBehavior: Clip.antiAlias,
                        child: history.isEmpty
                            ? Padding(
                                padding: const EdgeInsets.all(18),
                                child: Text(
                                  snap.loading
                                      ? 'Loading history…'
                                      : 'No history recorded yet.',
                                  style: AppTypography.monoStyle(
                                    13.5,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                              )
                            : ListView.separated(
                                padding: const EdgeInsets.all(16),
                                itemCount: history.length,
                                separatorBuilder: (_, _) =>
                                    Divider(height: 16, color: colors.hairline),
                                itemBuilder: (context, index) {
                                  final e = history[history.length - 1 - index];
                                  return Row(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: [
                                      Text(
                                        _formatBoardTime(e.timestampMs),
                                        style: AppTypography.monoStyle(
                                          13.5,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      Container(
                                        padding: const EdgeInsets.symmetric(
                                          horizontal: 6,
                                          vertical: 1.5,
                                        ),
                                        decoration: BoxDecoration(
                                          color: colors.secondary,
                                          borderRadius: BorderRadius.circular(
                                            4,
                                          ),
                                          border: Border.all(
                                            color: colors.hairline,
                                          ),
                                        ),
                                        child: Text(
                                          e.actor,
                                          style: AppTypography.monoStyle(
                                            13.0,
                                            color: colors.foregroundStrong,
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      Text(
                                        e.kind.replaceAll('_', ' '),
                                        style: AppTypography.monoStyle(
                                          13.5,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      Expanded(
                                        child: SelectableText(
                                          e.summary,
                                          style: TextStyle(
                                            fontSize: 13.5,
                                            height: 1.42,
                                            color: colors.foreground,
                                          ),
                                        ),
                                      ),
                                    ],
                                  );
                                },
                              ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

class _CrScopeDialog extends StatefulWidget {
  const _CrScopeDialog({required this.cr, required this.onSave});

  final StudioChangeRequestInfo cr;
  final Future<void> Function(List<String> dependsOn, List<String> ownedPaths)
  onSave;

  @override
  State<_CrScopeDialog> createState() => _CrScopeDialogState();
}

class _CrScopeDialogState extends State<_CrScopeDialog> {
  late final TextEditingController _depsCtrl;
  late final TextEditingController _pathsCtrl;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _depsCtrl = TextEditingController(text: widget.cr.dependsOn.join(', '));
    _pathsCtrl = TextEditingController(text: widget.cr.ownedPaths.join(', '));
    _depsCtrl.addListener(_onChanged);
    _pathsCtrl.addListener(_onChanged);
  }

  @override
  void dispose() {
    _depsCtrl.removeListener(_onChanged);
    _pathsCtrl.removeListener(_onChanged);
    _depsCtrl.dispose();
    _pathsCtrl.dispose();
    super.dispose();
  }

  void _onChanged() {
    if (mounted) setState(() {});
  }

  List<String> _parseList(String raw) => raw
      .split(',')
      .map((s) => s.trim())
      .where((s) => s.isNotEmpty)
      .toList(growable: false);

  Future<void> _save() async {
    if (_saving) return;
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.onSave(
        _parseList(_depsCtrl.text),
        _parseList(_pathsCtrl.text),
      );
      if (mounted) Navigator.of(context).pop();
    } catch (err) {
      if (mounted) {
        setState(() {
          _error = err.toString();
          _saving = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final deps = _parseList(_depsCtrl.text);
    final paths = _parseList(_pathsCtrl.text);

    Widget chipWrap(List<String> items) => Wrap(
      spacing: 5,
      runSpacing: 5,
      children: [
        for (final item in items)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
            decoration: BoxDecoration(
              color: colors.secondary,
              borderRadius: BorderRadius.circular(4),
              border: Border.all(color: colors.hairline),
            ),
            child: Text(
              item,
              style: AppTypography.monoStyle(12.5, color: colors.foreground),
            ),
          ),
      ],
    );

    return Dialog(
      key: const Key('studio-cr-scope-dialog'),
      insetPadding: const EdgeInsets.all(24),
      backgroundColor: colors.background,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 580),
        child: SizedBox(
          width: 580,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                padding: const EdgeInsets.fromLTRB(20, 14, 12, 14),
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.account_tree_outlined,
                      size: 16,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        'Dependencies & File Scope',
                        style: TextStyle(
                          fontSize: 16,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                    ),
                    IconButton(
                      tooltip: 'Close',
                      visualDensity: VisualDensity.compact,
                      onPressed: () => Navigator.of(context).pop(),
                      icon: const Icon(Icons.close, size: 17),
                    ),
                  ],
                ),
              ),
              Padding(
                padding: const EdgeInsets.all(18),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (_error != null) ...[
                      Container(
                        padding: const EdgeInsets.all(10),
                        margin: const EdgeInsets.only(bottom: 12),
                        decoration: BoxDecoration(
                          color: colors.tintFill(colors.destructive),
                          borderRadius: BorderRadius.circular(8),
                          border: Border.all(
                            color: colors.tintBorder(colors.destructive),
                          ),
                        ),
                        child: Text(
                          _error!,
                          style: TextStyle(
                            fontSize: 13.5,
                            color: colors.toneTextColor(AppTone.destructive),
                          ),
                        ),
                      ),
                    ],
                    Text(
                      'Depends on (comma-separated)',
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w500,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 6),
                    TextField(
                      key: Key('studio-cr-deps-${widget.cr.id}'),
                      controller: _depsCtrl,
                      style: AppTypography.monoStyle(13.5),
                      decoration: boardInputDecoration(
                        colors,
                        hintText: 'e.g. PRO-1, PRO-2',
                        fillColor: colors.surfaceElevated,
                      ),
                    ),
                    if (deps.isNotEmpty) ...[
                      const SizedBox(height: 8),
                      chipWrap(deps),
                    ],
                    const SizedBox(height: 16),
                    Text(
                      'Owned paths (globs, comma-separated)',
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w500,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 6),
                    TextField(
                      key: Key('studio-cr-owned-paths-${widget.cr.id}'),
                      controller: _pathsCtrl,
                      style: AppTypography.monoStyle(13.5),
                      decoration: boardInputDecoration(
                        colors,
                        hintText: 'e.g. src/audio/**, assets/sfx/**',
                        fillColor: colors.surfaceElevated,
                      ),
                    ),
                    if (paths.isNotEmpty) ...[
                      const SizedBox(height: 8),
                      chipWrap(paths),
                    ],
                  ],
                ),
              ),
              Container(
                padding: const EdgeInsets.fromLTRB(18, 10, 18, 12),
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(top: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    TextButton(
                      onPressed: _saving
                          ? null
                          : () => Navigator.of(context).pop(),
                      child: const Text('Cancel'),
                    ),
                    const SizedBox(width: 8),
                    FilledButton(
                      key: Key('studio-cr-scope-save-${widget.cr.id}'),
                      onPressed: _saving ? null : () => unawaited(_save()),
                      child: Text(_saving ? 'Saving…' : 'Save'),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _CrDescriptionDialog extends StatelessWidget {
  const _CrDescriptionDialog({required this.cr, required this.onEdit});

  final StudioChangeRequestInfo cr;
  final VoidCallback onEdit;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Dialog(
      key: const Key('studio-cr-description-dialog'),
      insetPadding: const EdgeInsets.all(24),
      backgroundColor: colors.background,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 740, maxHeight: 680),
        child: SizedBox(
          width: 740,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                padding: const EdgeInsets.fromLTRB(20, 14, 12, 14),
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.subject,
                      size: 16,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        'Description',
                        style: TextStyle(
                          fontSize: 16,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                    ),
                    TextButton.icon(
                      style: TextButton.styleFrom(
                        visualDensity: VisualDensity.compact,
                      ),
                      onPressed: () {
                        Navigator.of(context).pop();
                        onEdit();
                      },
                      icon: const Icon(Icons.edit_outlined, size: 13.5),
                      label: const Text('Edit', style: TextStyle(fontSize: 13.5)),
                    ),
                    const SizedBox(width: 4),
                    IconButton(
                      tooltip: 'Close',
                      visualDensity: VisualDensity.compact,
                      onPressed: () => Navigator.of(context).pop(),
                      icon: const Icon(Icons.close, size: 17),
                    ),
                  ],
                ),
              ),
              Flexible(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.all(20),
                  child: MarkdownView(
                    source: cr.brief,
                    textStyle: TextStyle(
                      fontSize: 13.5,
                      height: 1.55,
                      color: colors.foreground,
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

enum _SubtaskModalTab { summary, logs }

class _SubtaskDetailDialog extends StatefulWidget {
  const _SubtaskDetailDialog({
    required this.subtaskId,
    required this.detailListenable,
    required this.onRetrySubtask,
    required this.onUpdateSubtask,
  });

  final String subtaskId;
  final ValueListenable<_CrDetailSnapshot> detailListenable;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession,
  })
  onRetrySubtask;
  final Future<void> Function(
    StudioCrSubtaskInfo st, {
    String? title,
    String? status,
  })
  onUpdateSubtask;

  @override
  State<_SubtaskDetailDialog> createState() => _SubtaskDetailDialogState();
}

class _SubtaskDetailDialogState extends State<_SubtaskDetailDialog> {
  final _guidanceCtrl = TextEditingController();
  _SubtaskModalTab _tab = _SubtaskModalTab.summary;
  bool _copiedNote = false;
  String? _copiedPath;

  @override
  void dispose() {
    _guidanceCtrl.dispose();
    super.dispose();
  }

  void _copyValue(String text, void Function() mark, void Function() clear) {
    unawaited(Clipboard.setData(ClipboardData(text: text)));
    if (!mounted) return;
    setState(mark);
    Future<void>.delayed(const Duration(seconds: 2), () {
      if (mounted) setState(clear);
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ValueListenableBuilder<_CrDetailSnapshot>(
      valueListenable: widget.detailListenable,
      builder: (context, snap, _) {
        final index = snap.subtasks.indexWhere((s) => s.id == widget.subtaskId);
        if (index < 0) {
          return Dialog(
            key: Key('studio-subtask-detail-dialog-${widget.subtaskId}'),
            insetPadding: const EdgeInsets.all(24),
            backgroundColor: colors.background,
            shape: RoundedRectangleBorder(
              borderRadius: AppRadii.radiusXl,
              side: BorderSide(color: colors.modalEdge),
            ),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 420),
              child: Padding(
                padding: const EdgeInsets.all(20),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            'Subtask removed',
                            style: TextStyle(
                              fontSize: 14,
                              fontWeight: FontWeight.w600,
                              color: colors.foregroundStrong,
                            ),
                          ),
                        ),
                        IconButton(
                          tooltip: 'Close',
                          visualDensity: VisualDensity.compact,
                          onPressed: () => Navigator.of(context).pop(),
                          icon: const Icon(Icons.close, size: 17),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    Text(
                      'This subtask is no longer part of the ticket.',
                      style: TextStyle(
                        fontSize: 13.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
            ),
          );
        }

        final st = snap.subtasks[index];
        final isFailed = st.status == 'failed';
        final canRetry = st.status == 'failed' || st.status == 'cancelled';
        final completedIds = snap.subtasks
            .where((s) => s.status == 'completed')
            .map((s) => s.id)
            .toSet();
        final blockedDeps = st.dependsOn
            .where((dep) => !completedIds.contains(dep))
            .toList(growable: false);
        final anyRunning = snap.subtasks.any((s) => s.status == 'running');
        final canRunPending =
            st.status == 'pending' &&
            blockedDeps.isEmpty &&
            !anyRunning &&
            snap.cr.status != 'applied';
        final subtaskChannel = snap.logData.channels
            .where((c) => c.id == 'subtask-${st.id}')
            .firstOrNull;
        final subtaskLogs = subtaskChannel?.entries ?? const [];
        final subtaskErrors = subtaskChannel?.errorCount ?? 0;
        final hasHandoffNote =
            st.handoffNote != null && st.handoffNote!.trim().isNotEmpty;
        final hasPrompt = st.promptText.trim().isNotEmpty;
        final hasSummaryContent =
            hasHandoffNote ||
            st.outputPaths.isNotEmpty ||
            st.dependsOn.isNotEmpty ||
            hasPrompt;

        final subtaskById = <String, StudioCrSubtaskInfo>{
          for (final item in snap.subtasks) item.id: item,
        };

        Widget sectionLabel(
          IconData icon,
          String label, {
          Widget? trailing,
        }) => Row(
          children: [
            Icon(icon, size: 14, color: colors.mutedForeground),
            const SizedBox(width: 6),
            Expanded(
              child: Text(
                label,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            ?trailing,
          ],
        );

        Widget tabButton({
          required Key key,
          required _SubtaskModalTab tab,
          required String label,
          int? badgeCount,
          bool errorBadge = false,
        }) {
          final selected = _tab == tab;
          return TapSurface(
            key: key,
            borderRadius: AppRadii.radiusSm,
            color: selected ? colors.surfaceElevated : Colors.transparent,
            onTap: () => setState(() => _tab = tab),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              decoration: BoxDecoration(
                borderRadius: AppRadii.radiusSm,
                border: Border.all(
                  color: selected ? colors.border : Colors.transparent,
                ),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    label,
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                      color: selected
                          ? colors.foregroundStrong
                          : colors.mutedForeground,
                    ),
                  ),
                  if (badgeCount != null) ...[
                    const SizedBox(width: 6),
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 5,
                        vertical: 1,
                      ),
                      decoration: BoxDecoration(
                        color: errorBadge
                            ? colors.tintFill(colors.destructive)
                            : colors.secondary,
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(
                        '$badgeCount',
                        style: AppTypography.monoStyle(
                          12.0,
                          color: errorBadge
                              ? colors.toneTextColor(AppTone.destructive)
                              : colors.mutedForeground,
                        ),
                      ),
                    ),
                  ],
                ],
              ),
            ),
          );
        }

        return Dialog(
          key: Key('studio-subtask-detail-dialog-${widget.subtaskId}'),
          insetPadding: const EdgeInsets.all(24),
          backgroundColor: colors.background,
          clipBehavior: Clip.antiAlias,
          shape: RoundedRectangleBorder(
            borderRadius: AppRadii.radiusXl,
            side: BorderSide(color: colors.modalEdge),
          ),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 780, maxHeight: 720),
            child: SizedBox(
              width: 780,
              height: 620,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Container(
                    padding: const EdgeInsets.fromLTRB(20, 14, 12, 14),
                    decoration: BoxDecoration(
                      color: colors.card,
                      border: Border(bottom: BorderSide(color: colors.hairline)),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Expanded(
                              child: Wrap(
                                spacing: 6,
                                runSpacing: 4,
                                crossAxisAlignment: WrapCrossAlignment.center,
                                children: [
                                  Container(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 6,
                                      vertical: 2,
                                    ),
                                    decoration: BoxDecoration(
                                      color: colors.secondary,
                                      borderRadius: BorderRadius.circular(4),
                                      border: Border.all(
                                        color: colors.hairline,
                                      ),
                                    ),
                                    child: Text(
                                      '#${index + 1}',
                                      style: AppTypography.monoStyle(
                                        12.5,
                                        color: colors.foregroundStrong,
                                      ),
                                    ),
                                  ),
                                  subtaskStatusIcon(colors, st.status, size: 15),
                                  StatusBadge(
                                    label: subtaskMiniStatusLabel(st.status),
                                    tone: switch (st.status) {
                                      'completed' => AppTone.success,
                                      'running' => AppTone.info,
                                      'failed' => AppTone.destructive,
                                      'cancelled' => AppTone.warning,
                                      _ => AppTone.neutral,
                                    },
                                  ),
                                  Container(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 6,
                                      vertical: 2,
                                    ),
                                    decoration: BoxDecoration(
                                      color: colors.secondary,
                                      borderRadius: BorderRadius.circular(4),
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Icon(
                                          Icons.smart_toy_outlined,
                                          size: 11,
                                          color: colors.mutedForeground,
                                        ),
                                        const SizedBox(width: 4),
                                        Text(
                                          st.roleId,
                                          style: TextStyle(
                                            fontSize: 12.5,
                                            fontWeight: FontWeight.w500,
                                            color: colors.mutedForeground,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                  if (st.costUsd > 0)
                                    StatusBadge(
                                      label:
                                          '\$${st.costUsd.toStringAsFixed(2)}',
                                    ),
                                  if (st.completedAtMs != null &&
                                      st.completedAtMs! > 0)
                                    Text(
                                      'Completed ${_formatBoardDateTimeShort(st.completedAtMs!)}',
                                      style: TextStyle(
                                        fontSize: 13.0,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                ],
                              ),
                            ),
                            IconButton(
                              tooltip: 'Close',
                              visualDensity: VisualDensity.compact,
                              onPressed: () => Navigator.of(context).pop(),
                              icon: const Icon(Icons.close, size: 17),
                            ),
                          ],
                        ),
                        const SizedBox(height: 6),
                        Text(
                          st.title,
                          style: TextStyle(
                            fontSize: 16.0,
                            fontWeight: FontWeight.w600,
                            height: 1.3,
                            color: colors.foregroundStrong,
                          ),
                        ),
                      ],
                    ),
                  ),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 14,
                      vertical: 6,
                    ),
                    decoration: BoxDecoration(
                      color: colors.card,
                      border: Border(bottom: BorderSide(color: colors.hairline)),
                    ),
                    child: Row(
                      children: [
                        tabButton(
                          key: const Key('studio-subtask-modal-tab-summary'),
                          tab: _SubtaskModalTab.summary,
                          label: 'Summary',
                        ),
                        const SizedBox(width: 4),
                        tabButton(
                          key: const Key('studio-subtask-modal-tab-logs'),
                          tab: _SubtaskModalTab.logs,
                          label: 'Logs',
                          badgeCount: subtaskLogs.length,
                          errorBadge: subtaskErrors > 0,
                        ),
                        const Spacer(),
                        if (st.status != 'running')
                          TextButton.icon(
                            style: TextButton.styleFrom(
                              visualDensity: VisualDensity.compact,
                            ),
                            onPressed: snap.busy
                                ? null
                                : () => unawaited(
                                    widget.onUpdateSubtask(
                                      st,
                                      status: st.status == 'completed'
                                          ? 'pending'
                                          : 'completed',
                                    ),
                                  ),
                            icon: Icon(
                              st.status == 'completed'
                                  ? Icons.undo
                                  : Icons.check_circle_outline,
                              size: 14,
                            ),
                            label: Text(
                              st.status == 'completed'
                                  ? 'Reopen'
                                  : 'Mark Done',
                              style: const TextStyle(fontSize: 13.5),
                            ),
                          ),
                      ],
                    ),
                  ),
                  Expanded(
                    child: _tab == _SubtaskModalTab.logs
                        ? _CrLogEntriesPane(
                            key: ValueKey('subtask-logs-pane-${st.id}'),
                            entries: subtaskLogs,
                            loading: snap.loading,
                            emptyMessage: 'No logs recorded for this subtask.',
                          )
                        : SingleChildScrollView(
                            padding: const EdgeInsets.all(18),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                if (canRetry) ...[
                                  Container(
                                    padding: const EdgeInsets.all(12),
                                    margin: const EdgeInsets.only(bottom: 18),
                                    decoration: BoxDecoration(
                                      color: colors.tintFill(
                                        colors.destructive,
                                      ),
                                      borderRadius: BorderRadius.circular(8),
                                      border: Border.all(
                                        color: colors.tintBorder(
                                          colors.destructive,
                                        ),
                                      ),
                                    ),
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.stretch,
                                      children: [
                                        TextField(
                                          controller: _guidanceCtrl,
                                          style: TextStyle(
                                            fontSize: 13.5,
                                            color: colors.foreground,
                                          ),
                                          decoration: boardInputDecoration(
                                            colors,
                                            height: 34,
                                            fillColor: colors.background,
                                            hintText:
                                                'Optional guidance before retrying…',
                                            contentPadding:
                                                const EdgeInsets.symmetric(
                                                  horizontal: 10,
                                                  vertical: 8,
                                                ),
                                          ),
                                        ),
                                        const SizedBox(height: 8),
                                        Wrap(
                                          spacing: 8,
                                          runSpacing: 6,
                                          children: [
                                            FilledButton.tonalIcon(
                                              style: FilledButton.styleFrom(
                                                visualDensity:
                                                    VisualDensity.compact,
                                              ),
                                              onPressed: snap.busy
                                                  ? null
                                                  : () {
                                                      final note = _guidanceCtrl
                                                          .text
                                                          .trim();
                                                      unawaited(
                                                        widget.onRetrySubtask(
                                                          snap.cr,
                                                          st,
                                                          prompt: note.isEmpty
                                                              ? null
                                                              : note,
                                                        ),
                                                      );
                                                      _guidanceCtrl.clear();
                                                    },
                                              icon: const Icon(
                                                Icons.refresh,
                                                size: 14,
                                              ),
                                              label: const Text(
                                                'Retry',
                                                style: TextStyle(fontSize: 13.5),
                                              ),
                                            ),
                                            OutlinedButton.icon(
                                              style:
                                                  AppButtonStyles.compactOutlined(
                                                    context,
                                                  ),
                                              onPressed: snap.busy
                                                  ? null
                                                  : () {
                                                      final note = _guidanceCtrl
                                                          .text
                                                          .trim();
                                                      unawaited(
                                                        widget.onRetrySubtask(
                                                          snap.cr,
                                                          st,
                                                          prompt: note.isEmpty
                                                              ? null
                                                              : note,
                                                          freshSession: true,
                                                        ),
                                                      );
                                                      _guidanceCtrl.clear();
                                                    },
                                              icon: const Icon(
                                                Icons.restart_alt,
                                                size: 14,
                                              ),
                                              label: const Text(
                                                'Retry Fresh',
                                                style: TextStyle(fontSize: 13.5),
                                              ),
                                            ),
                                          ],
                                        ),
                                      ],
                                    ),
                                  ),
                                ] else if (canRunPending) ...[
                                  Align(
                                    alignment: Alignment.centerLeft,
                                    child: Padding(
                                      padding: const EdgeInsets.only(
                                        bottom: 16,
                                      ),
                                      child: FilledButton.tonalIcon(
                                        onPressed: snap.busy
                                            ? null
                                            : () => unawaited(
                                                widget.onRetrySubtask(
                                                  snap.cr,
                                                  st,
                                                ),
                                              ),
                                        icon: const Icon(
                                          Icons.play_arrow,
                                          size: 15,
                                        ),
                                        label: const Text(
                                          'Run Subtask',
                                          style: TextStyle(fontSize: 13.5),
                                        ),
                                      ),
                                    ),
                                  ),
                                ],
                                if (hasHandoffNote) ...[
                                  sectionLabel(
                                    isFailed
                                        ? Icons.error_outline
                                        : Icons.description_outlined,
                                    isFailed
                                        ? 'Failure Details'
                                        : 'Result & Notes',
                                    trailing: IconButton(
                                      tooltip: _copiedNote
                                          ? 'Copied'
                                          : 'Copy notes',
                                      visualDensity: VisualDensity.compact,
                                      constraints:
                                          const BoxConstraints.tightFor(
                                            width: 26,
                                            height: 26,
                                          ),
                                      padding: EdgeInsets.zero,
                                      icon: Icon(
                                        _copiedNote
                                            ? Icons.check
                                            : Icons.copy_outlined,
                                        size: 14,
                                        color: _copiedNote
                                            ? colors.success
                                            : colors.mutedForeground,
                                      ),
                                      onPressed: () => _copyValue(
                                        st.handoffNote!.trim(),
                                        () => _copiedNote = true,
                                        () => _copiedNote = false,
                                      ),
                                    ),
                                  ),
                                  const SizedBox(height: 8),
                                  Container(
                                    padding: const EdgeInsets.all(14),
                                    decoration: BoxDecoration(
                                      color: isFailed
                                          ? colors.tintFill(colors.destructive)
                                          : colors.surfaceElevated,
                                      borderRadius: BorderRadius.circular(8),
                                      border: Border.all(
                                        color: isFailed
                                            ? colors.tintBorder(
                                                colors.destructive,
                                              )
                                            : colors.hairline,
                                      ),
                                    ),
                                    child: MarkdownView(
                                      source: st.handoffNote!.trim(),
                                      textStyle: TextStyle(
                                        fontSize: 13.5,
                                        height: 1.5,
                                        color: isFailed
                                            ? colors.toneTextColor(
                                                AppTone.destructive,
                                              )
                                            : colors.foreground,
                                      ),
                                    ),
                                  ),
                                  const SizedBox(height: 18),
                                ],
                                if (st.outputPaths.isNotEmpty) ...[
                                  sectionLabel(
                                    Icons.insert_drive_file_outlined,
                                    'Output Files (${st.outputPaths.length})',
                                  ),
                                  const SizedBox(height: 8),
                                  Container(
                                    decoration: BoxDecoration(
                                      color: colors.surfaceElevated,
                                      borderRadius: BorderRadius.circular(8),
                                      border: Border.all(
                                        color: colors.hairline,
                                      ),
                                    ),
                                    child: Column(
                                      children: [
                                        for (
                                          var i = 0;
                                          i < st.outputPaths.length;
                                          i++
                                        ) ...[
                                          if (i > 0)
                                            Divider(
                                              height: 1,
                                              color: colors.hairline,
                                            ),
                                          Padding(
                                            padding: const EdgeInsets.fromLTRB(
                                              12,
                                              6,
                                              6,
                                              6,
                                            ),
                                            child: Row(
                                              children: [
                                                Expanded(
                                                  child: SelectableText(
                                                    st.outputPaths[i],
                                                    style:
                                                        AppTypography.monoStyle(
                                                          13.5,
                                                          color:
                                                              colors.foreground,
                                                        ),
                                                  ),
                                                ),
                                                IconButton(
                                                  tooltip:
                                                      _copiedPath ==
                                                          st.outputPaths[i]
                                                      ? 'Copied'
                                                      : 'Copy path',
                                                  visualDensity:
                                                      VisualDensity.compact,
                                                  constraints:
                                                      const BoxConstraints.tightFor(
                                                        width: 26,
                                                        height: 26,
                                                      ),
                                                  padding: EdgeInsets.zero,
                                                  icon: Icon(
                                                    _copiedPath ==
                                                            st.outputPaths[i]
                                                        ? Icons.check
                                                        : Icons.copy_outlined,
                                                    size: 13.5,
                                                    color:
                                                        _copiedPath ==
                                                            st.outputPaths[i]
                                                        ? colors.success
                                                        : colors
                                                              .mutedForeground,
                                                  ),
                                                  onPressed: () {
                                                    final p = st.outputPaths[i];
                                                    _copyValue(
                                                      p,
                                                      () => _copiedPath = p,
                                                      () {
                                                        if (_copiedPath == p) {
                                                          _copiedPath = null;
                                                        }
                                                      },
                                                    );
                                                  },
                                                ),
                                              ],
                                            ),
                                          ),
                                        ],
                                      ],
                                    ),
                                  ),
                                  const SizedBox(height: 18),
                                ],
                                if (st.dependsOn.isNotEmpty) ...[
                                  sectionLabel(
                                    Icons.link,
                                    'Dependencies (${st.dependsOn.length})',
                                  ),
                                  const SizedBox(height: 8),
                                  Container(
                                    padding: const EdgeInsets.all(10),
                                    decoration: BoxDecoration(
                                      color: colors.surfaceElevated,
                                      borderRadius: BorderRadius.circular(8),
                                      border: Border.all(
                                        color: colors.hairline,
                                      ),
                                    ),
                                    child: Column(
                                      children: [
                                        for (final depId in st.dependsOn)
                                          Builder(
                                            builder: (context) {
                                              final dep = subtaskById[depId];
                                              final done = completedIds
                                                  .contains(depId);
                                              return Padding(
                                                padding:
                                                    const EdgeInsets.symmetric(
                                                      vertical: 4,
                                                    ),
                                                child: Row(
                                                  children: [
                                                    subtaskStatusIcon(
                                                      colors,
                                                      dep?.status ??
                                                          (done
                                                              ? 'completed'
                                                              : 'pending'),
                                                      size: 14,
                                                    ),
                                                    const SizedBox(width: 8),
                                                    Expanded(
                                                      child: Text(
                                                        dep?.title ?? depId,
                                                        style: TextStyle(
                                                          fontSize: 13.5,
                                                          color: done
                                                              ? colors
                                                                    .mutedForeground
                                                              : colors
                                                                    .foreground,
                                                        ),
                                                      ),
                                                    ),
                                                  ],
                                                ),
                                              );
                                            },
                                          ),
                                      ],
                                    ),
                                  ),
                                  const SizedBox(height: 18),
                                ],
                                if (hasPrompt) ...[
                                  sectionLabel(
                                    Icons.assignment_outlined,
                                    'Instructions / Prompt',
                                  ),
                                  const SizedBox(height: 8),
                                  Container(
                                    padding: const EdgeInsets.all(14),
                                    decoration: BoxDecoration(
                                      color: colors.surfaceElevated,
                                      borderRadius: BorderRadius.circular(8),
                                      border: Border.all(
                                        color: colors.hairline,
                                      ),
                                    ),
                                    child: MarkdownView(
                                      source: st.promptText.trim(),
                                      textStyle: TextStyle(
                                        fontSize: 13.5,
                                        height: 1.5,
                                        color: colors.foreground,
                                      ),
                                    ),
                                  ),
                                ],
                                if (!hasSummaryContent)
                                  Padding(
                                    padding: const EdgeInsets.symmetric(
                                      vertical: 28,
                                    ),
                                    child: Center(
                                      child: Text(
                                        'No notes, outputs, or instructions recorded yet.',
                                        style: TextStyle(
                                          fontSize: 13.5,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                  ),
                              ],
                            ),
                          ),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

class _CrReviewReportDialog extends StatefulWidget {
  const _CrReviewReportDialog({
    required this.cr,
    required this.busy,
    this.onSendBackToInProgress,
  });

  final StudioChangeRequestInfo cr;
  final bool busy;
  final Future<void> Function(String? guidance)? onSendBackToInProgress;

  @override
  State<_CrReviewReportDialog> createState() => _CrReviewReportDialogState();
}

class _CrReviewReportDialogState extends State<_CrReviewReportDialog> {
  final _guidanceCtrl = TextEditingController();
  bool _copied = false;
  bool _submitting = false;

  @override
  void dispose() {
    _guidanceCtrl.dispose();
    super.dispose();
  }

  void _copyReport(String text) {
    unawaited(Clipboard.setData(ClipboardData(text: text)));
    if (!mounted) return;
    setState(() => _copied = true);
    Future<void>.delayed(const Duration(seconds: 2), () {
      if (mounted) setState(() => _copied = false);
    });
  }

  Future<void> _sendBack() async {
    final handler = widget.onSendBackToInProgress;
    if (handler == null || _submitting || widget.busy) return;
    setState(() => _submitting = true);
    final note = _guidanceCtrl.text.trim();
    try {
      await handler(note.isEmpty ? null : note);
      if (mounted) Navigator.of(context).pop();
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final cr = widget.cr;
    final verdict = cr.lastReviewVerdict;
    final summary = cr.lastReviewSummary?.trim() ?? '';
    final canSendBack =
        widget.onSendBackToInProgress != null &&
        (verdict == 'escalated' || verdict == 'changes_requested');
    final (heading, badgeLabel, tone, icon) = switch (verdict) {
      'escalated' => (
        'Escalated for human review',
        'Escalated',
        AppTone.destructive,
        Icons.report_gmailerrorred_outlined,
      ),
      'changes_requested' => (
        'AI review requested changes',
        'Changes Requested',
        AppTone.warning,
        Icons.rate_review_outlined,
      ),
      'approved' => (
        'AI review approved',
        'Approved',
        AppTone.success,
        Icons.verified_outlined,
      ),
      _ => (
        'AI review report',
        'In Review',
        AppTone.primary,
        Icons.article_outlined,
      ),
    };
    final accent = colors.toneColors(tone).$1;

    return Dialog(
      key: const Key('studio-cr-review-report-dialog'),
      insetPadding: const EdgeInsets.all(24),
      backgroundColor: colors.background,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 780, maxHeight: 720),
        child: SizedBox(
          width: 780,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                padding: const EdgeInsets.fromLTRB(20, 14, 12, 14),
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  children: [
                    Icon(icon, size: 18, color: accent),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Wrap(
                        spacing: 8,
                        runSpacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(
                            heading,
                            style: TextStyle(
                              fontSize: 16,
                              fontWeight: FontWeight.w600,
                              color: colors.foregroundStrong,
                            ),
                          ),
                          StatusBadge(label: badgeLabel, tone: tone),
                          if (cr.reviewRound > 0)
                            StatusBadge(label: 'Round ${cr.reviewRound}'),
                        ],
                      ),
                    ),
                    if (summary.isNotEmpty)
                      IconButton(
                        tooltip: _copied ? 'Copied' : 'Copy review report',
                        visualDensity: VisualDensity.compact,
                        onPressed: () => _copyReport(summary),
                        icon: Icon(
                          _copied ? Icons.check : Icons.copy_outlined,
                          size: 16,
                          color: _copied
                              ? colors.success
                              : colors.mutedForeground,
                        ),
                      ),
                    IconButton(
                      tooltip: 'Close',
                      visualDensity: VisualDensity.compact,
                      onPressed: () => Navigator.of(context).pop(),
                      icon: const Icon(Icons.close, size: 17),
                    ),
                  ],
                ),
              ),
              Flexible(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.all(20),
                  child: Container(
                    padding: const EdgeInsets.all(18),
                    decoration: BoxDecoration(
                      color: colors.surfaceElevated,
                      borderRadius: BorderRadius.circular(10),
                      border: Border.all(color: colors.hairline),
                    ),
                    child: summary.isEmpty
                        ? Text(
                            'No review summary recorded.',
                            style: TextStyle(
                              fontSize: 13.5,
                              color: colors.mutedForeground,
                            ),
                          )
                        : MarkdownView(
                            source: summary,
                            textStyle: TextStyle(
                              fontSize: 14.0,
                              height: 1.55,
                              color: colors.foreground,
                            ),
                          ),
                  ),
                ),
              ),
              if (canSendBack)
                Container(
                  padding: const EdgeInsets.fromLTRB(20, 12, 20, 14),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border(top: BorderSide(color: colors.hairline)),
                  ),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      SizedBox(
                        height: 36,
                        child: TextField(
                          key: Key('studio-cr-review-report-guidance-${cr.id}'),
                          controller: _guidanceCtrl,
                          style: TextStyle(
                            fontSize: 13.5,
                            color: colors.foreground,
                          ),
                          decoration: boardInputDecoration(
                            colors,
                            height: 36,
                            fillColor: colors.surfaceElevated,
                            hintText:
                                'Optional guidance before sending back to In Progress…',
                            contentPadding: const EdgeInsets.symmetric(
                              horizontal: 10,
                              vertical: 8,
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(height: 10),
                      Row(
                        mainAxisAlignment: MainAxisAlignment.end,
                        children: [
                          TextButton(
                            onPressed: _submitting
                                ? null
                                : () => Navigator.of(context).pop(),
                            child: const Text('Close'),
                          ),
                          const SizedBox(width: 8),
                          FilledButton.icon(
                            key: Key(
                              'studio-cr-review-report-back-in-progress-${cr.id}',
                            ),
                            style: AppButtonStyles.fieldFilled(context),
                            onPressed: (_submitting || widget.busy)
                                ? null
                                : () => unawaited(_sendBack()),
                            icon: const Icon(Icons.replay, size: 15),
                            label: Text(
                              _submitting ? 'Sending…' : 'Back to In Progress',
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class CrDetailDialog extends StatefulWidget {
  const CrDetailDialog({
    super.key,
    required this.client,
    required this.projectId,
    required this.initialCr,
    required this.columns,
    required this.availableAgents,
    required this.fallbackIssueKey,
    required this.onShowDiff,
    required this.onApply,
    required this.onStop,
    required this.onContinue,
    required this.onRevert,
    required this.onRetrySubtask,
    required this.onRequestChanges,
    required this.onMoveToColumn,
    required this.onChanged,
    this.refreshListenable,
  });

  final StudioApiClient client;
  final String projectId;
  final StudioChangeRequestInfo initialCr;
  final List<StudioBoardColumnInfo> columns;
  final List<({String id, String label})> availableAgents;
  final String fallbackIssueKey;
  final Future<void> Function(StudioChangeRequestInfo cr) onShowDiff;
  final Future<void> Function(StudioChangeRequestInfo cr) onApply;
  final Future<void> Function(StudioChangeRequestInfo cr) onStop;
  final Future<void> Function(StudioChangeRequestInfo cr, {String? prompt})
  onContinue;
  final Future<bool> Function(StudioChangeRequestInfo cr) onRevert;
  final Future<bool> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession,
  })
  onRetrySubtask;
  final Future<void> Function(StudioChangeRequestInfo cr) onRequestChanges;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioBoardColumnInfo targetCol,
  )
  onMoveToColumn;
  final VoidCallback onChanged;
  final Listenable? refreshListenable;

  @override
  State<CrDetailDialog> createState() => _CrDetailDialogState();
}

class _CrDetailDialogState extends State<CrDetailDialog> {
  final _steerCtrl = TextEditingController();
  final _guidanceCtrl = TextEditingController();
  final _titleCtrl = TextEditingController();
  final _briefCtrl = TextEditingController();
  final _addSubtaskCtrl = TextEditingController();
  final _editSubtaskCtrl = TextEditingController();
  final _mainScrollCtrl = ScrollController();

  late final ValueNotifier<_CrDetailSnapshot> _detailNotifier;

  StudioChangeRequestDetailInfo? _detail;
  bool _loading = true;
  bool _fetchingDetail = false;
  bool _reloadDetailPending = false;
  bool _busy = false;
  bool _editingTitle = false;
  bool _editingBrief = false;
  bool _copiedIssueKey = false;
  String? _copiedCommitSha;
  String? _editingSubtaskId;
  String? _error;
  Timer? _pollTimer;
  Timer? _liveRefreshDebounce;

  _CrDetailSnapshot _buildSnapshot() {
    final cr = _detail?.changeRequest ?? widget.initialCr;
    final subtasks = _detail?.subtasks ?? cr.subtasks;
    final jobs = _detail?.jobs ?? const <StudioJobInfo>[];
    final logs = _detail?.logs ?? const <StudioCrLogEntryInfo>[];
    final history = _detail?.history ?? const <StudioTicketHistoryEntryInfo>[];
    return _CrDetailSnapshot(
      cr: cr,
      subtasks: subtasks,
      jobs: jobs,
      logs: logs,
      history: history,
      logData: _buildCrLogChannels(subtasks, jobs, logs),
      loading: _loading,
      busy: _busy,
    );
  }

  void _syncDetailNotifier() {
    _detailNotifier.value = _buildSnapshot();
  }

  @override
  void initState() {
    super.initState();
    _titleCtrl.text = widget.initialCr.title;
    _briefCtrl.text = widget.initialCr.brief;
    _detailNotifier = ValueNotifier<_CrDetailSnapshot>(_buildSnapshot());
    widget.refreshListenable?.addListener(_onExternalRefresh);
    unawaited(_loadDetail());
  }

  @override
  void didUpdateWidget(covariant CrDetailDialog oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.refreshListenable, widget.refreshListenable)) {
      oldWidget.refreshListenable?.removeListener(_onExternalRefresh);
      widget.refreshListenable?.addListener(_onExternalRefresh);
    }
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _liveRefreshDebounce?.cancel();
    widget.refreshListenable?.removeListener(_onExternalRefresh);
    _steerCtrl.dispose();
    _guidanceCtrl.dispose();
    _titleCtrl.dispose();
    _briefCtrl.dispose();
    _addSubtaskCtrl.dispose();
    _editSubtaskCtrl.dispose();
    _mainScrollCtrl.dispose();
    _detailNotifier.dispose();
    super.dispose();
  }

  void _onExternalRefresh() {
    if (!mounted) return;
    _liveRefreshDebounce?.cancel();
    _liveRefreshDebounce = Timer(const Duration(milliseconds: 120), () {
      if (!mounted) return;
      unawaited(_loadDetail(silent: true));
    });
  }

  void _syncPolling(StudioChangeRequestDetailInfo? detail) {
    final hasActive =
        detail != null &&
        (detail.changeRequest.status == 'in_progress' ||
            detail.changeRequest.status == 'queued' ||
            detail.changeRequest.reviewQueuePosition != null ||
            detail.subtasks.any((s) => s.status == 'running'));
    if (hasActive) {
      _pollTimer ??= Timer.periodic(
        const Duration(seconds: 2),
        (_) => unawaited(_loadDetail(silent: true)),
      );
    } else {
      _pollTimer?.cancel();
      _pollTimer = null;
    }
  }

  bool _boardVisibleStateChanged(
    StudioChangeRequestDetailInfo prev,
    StudioChangeRequestDetailInfo next,
  ) {
    final pCr = prev.changeRequest;
    final nCr = next.changeRequest;
    if (pCr.status != nCr.status ||
        pCr.columnId != nCr.columnId ||
        pCr.reviewRound != nCr.reviewRound ||
        pCr.lastReviewVerdict != nCr.lastReviewVerdict ||
        pCr.reviewQueuePosition != nCr.reviewQueuePosition ||
        prev.subtasks.length != next.subtasks.length) {
      return true;
    }
    for (var i = 0; i < prev.subtasks.length; i++) {
      if (prev.subtasks[i].id != next.subtasks[i].id ||
          prev.subtasks[i].status != next.subtasks[i].status) {
        return true;
      }
    }
    return false;
  }

  Future<void> _loadDetail({bool silent = false}) async {
    if (_fetchingDetail) {
      _reloadDetailPending = true;
      return;
    }
    _fetchingDetail = true;
    if (!silent) {
      setState(() {
        _loading = true;
        _error = null;
      });
      _syncDetailNotifier();
    }
    try {
      final fetched = await widget.client.getChangeRequestDetail(
        widget.projectId,
        widget.initialCr.id,
      );
      if (!mounted) return;
      final prev = _detail;
      final notifyBoard =
          silent && prev != null && _boardVisibleStateChanged(prev, fetched);
      setState(() {
        _detail = fetched;
        if (!_editingTitle) _titleCtrl.text = fetched.changeRequest.title;
        if (!_editingBrief) _briefCtrl.text = fetched.changeRequest.brief;
        _loading = false;
      });
      _syncDetailNotifier();
      _syncPolling(fetched);
      if (notifyBoard) {
        widget.onChanged();
      }
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
      _syncDetailNotifier();
    } finally {
      _fetchingDetail = false;
      if (_reloadDetailPending && mounted) {
        _reloadDetailPending = false;
        unawaited(_loadDetail(silent: true));
      }
    }
  }

  Future<void> _patchCr({
    String? title,
    String? brief,
    List<String>? dependsOn,
    List<String>? ownedPaths,
    String? status,
    String? priority,
    String? assignee,
    String? columnId,
  }) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final updated = await widget.client.updateChangeRequest(
        widget.projectId,
        widget.initialCr.id,
        title: title,
        brief: brief,
        dependsOn: dependsOn,
        ownedPaths: ownedPaths,
        status: status,
        priority: priority,
        assignee: assignee,
        columnId: columnId,
      );
      if (!mounted) return;
      setState(() {
        final prev = _detail;
        _detail = StudioChangeRequestDetailInfo(
          changeRequest: updated,
          subtasks: prev?.subtasks ?? updated.subtasks,
          jobs: prev?.jobs ?? const [],
          logs: prev?.logs ?? const [],
          history: prev?.history ?? const [],
        );
        _editingTitle = false;
        _editingBrief = false;
      });
      _syncDetailNotifier();
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _addSubtask() async {
    final title = _addSubtaskCtrl.text.trim();
    if (_busy || title.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final created = await widget.client.createChangeRequestSubtask(
        widget.projectId,
        widget.initialCr.id,
        title: title,
      );
      if (!mounted) return;
      setState(() {
        _addSubtaskCtrl.clear();
        final prev = _detail;
        final currentSubtasks = prev?.subtasks ?? widget.initialCr.subtasks;
        final nextSubtasks = [...currentSubtasks, created];
        final baseCr = prev?.changeRequest ?? widget.initialCr;
        _detail = StudioChangeRequestDetailInfo(
          changeRequest: baseCr.copyWith(subtasks: nextSubtasks),
          subtasks: nextSubtasks,
          jobs: prev?.jobs ?? const [],
          logs: prev?.logs ?? const [],
          history: prev?.history ?? const [],
        );
      });
      _syncDetailNotifier();
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _updateSubtask(
    StudioCrSubtaskInfo st, {
    String? title,
    String? status,
  }) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final updated = await widget.client.updateChangeRequestSubtask(
        widget.projectId,
        widget.initialCr.id,
        st.id,
        title: title,
        status: status,
      );
      if (!mounted) return;
      setState(() {
        _editingSubtaskId = null;
        final prev = _detail;
        final currentSubtasks = prev?.subtasks ?? widget.initialCr.subtasks;
        final nextSubtasks = currentSubtasks
            .map((item) => item.id == st.id ? updated : item)
            .toList(growable: false);
        final baseCr = prev?.changeRequest ?? widget.initialCr;
        _detail = StudioChangeRequestDetailInfo(
          changeRequest: baseCr.copyWith(subtasks: nextSubtasks),
          subtasks: nextSubtasks,
          jobs: prev?.jobs ?? const [],
          logs: prev?.logs ?? const [],
          history: prev?.history ?? const [],
        );
      });
      _syncDetailNotifier();
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _deleteSubtask(StudioCrSubtaskInfo st) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      await widget.client.deleteChangeRequestSubtask(
        widget.projectId,
        widget.initialCr.id,
        st.id,
      );
      if (!mounted) return;
      setState(() {
        final prev = _detail;
        final currentSubtasks = prev?.subtasks ?? widget.initialCr.subtasks;
        final nextSubtasks = currentSubtasks
            .where((item) => item.id != st.id)
            .toList(growable: false);
        final baseCr = prev?.changeRequest ?? widget.initialCr;
        _detail = StudioChangeRequestDetailInfo(
          changeRequest: baseCr.copyWith(subtasks: nextSubtasks),
          subtasks: nextSubtasks,
          jobs: prev?.jobs ?? const [],
          logs: prev?.logs ?? const [],
          history: prev?.history ?? const [],
        );
      });
      _syncDetailNotifier();
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _reorderSubtaskInDetail(
    String subtaskId,
    int targetIndex,
  ) async {
    final prev = _detail;
    final currentSubtasks = List<StudioCrSubtaskInfo>.from(
      prev?.subtasks ?? widget.initialCr.subtasks,
    );
    final oldIdx = currentSubtasks.indexWhere((s) => s.id == subtaskId);
    if (oldIdx < 0) return;
    final moved = currentSubtasks.removeAt(oldIdx);
    final clamped = (targetIndex > oldIdx ? targetIndex - 1 : targetIndex)
        .clamp(0, currentSubtasks.length);
    currentSubtasks.insert(clamped, moved);
    setState(() {
      final baseCr = prev?.changeRequest ?? widget.initialCr;
      _detail = StudioChangeRequestDetailInfo(
        changeRequest: baseCr.copyWith(subtasks: currentSubtasks),
        subtasks: currentSubtasks,
        jobs: prev?.jobs ?? const [],
        logs: prev?.logs ?? const [],
        history: prev?.history ?? const [],
      );
    });
    _syncDetailNotifier();
    try {
      await widget.client.moveChangeRequestSubtask(
        widget.projectId,
        subtaskId,
        targetChangeRequestId: widget.initialCr.id,
        targetIndex: clamped,
      );
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _runSchedule(String schedule) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final currentMode =
          (_detail?.changeRequest ?? widget.initialCr).executionMode;
      await widget.client.executeChangeRequest(
        widget.projectId,
        widget.initialCr.id,
        executionMode: currentMode == 'auto' ? null : currentMode,
        schedule: schedule,
      );
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _steerActive() async {
    final text = _steerCtrl.text.trim();
    if (_busy || text.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      await widget.client.steerChangeRequest(
        widget.projectId,
        widget.initialCr.id,
        prompt: text,
      );
      _steerCtrl.clear();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _retryOne(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession = false,
  }) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final note = (prompt ?? _guidanceCtrl.text).trim();
      final ok = await widget.onRetrySubtask(
        cr,
        st,
        prompt: note.isEmpty ? null : note,
        freshSession: freshSession,
      );
      if (ok) {
        if (prompt == null) _guidanceCtrl.clear();
        await _loadDetail(silent: true);
      }
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _retryAllFailed(
    StudioChangeRequestInfo cr,
    List<StudioCrSubtaskInfo> subtasks,
  ) async {
    if (_busy) return;
    final failed = subtasks
        .where((s) => s.status == 'failed' || s.status == 'cancelled')
        .toList(growable: false);
    if (failed.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final note = _guidanceCtrl.text.trim();
      for (final st in failed) {
        final ok = await widget.onRetrySubtask(
          cr,
          st,
          prompt: note.isEmpty ? null : note,
          freshSession: false,
        );
        if (!ok) break;
      }
      _guidanceCtrl.clear();
      await _loadDetail(silent: true);
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _moveToColumn(
    StudioChangeRequestInfo cr,
    String colId,
  ) async {
    if (_busy) return;
    StudioBoardColumnInfo? targetCol;
    for (final col in widget.columns) {
      if (col.id == colId) {
        targetCol = col;
        break;
      }
    }
    if (targetCol == null) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      await widget.onMoveToColumn(cr, targetCol);
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  void _copyTextToClipboard(String text, void Function(bool) setFlag) {
    unawaited(Clipboard.setData(ClipboardData(text: text)));
    if (!mounted) return;
    setState(() => setFlag(true));
    Future<void>.delayed(const Duration(seconds: 2), () {
      if (mounted) setState(() => setFlag(false));
    });
  }

  void _openSubtaskModal(String subtaskId) {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _SubtaskDetailDialog(
          subtaskId: subtaskId,
          detailListenable: _detailNotifier,
          onRetrySubtask: _retryOne,
          onUpdateSubtask: _updateSubtask,
        ),
      ),
    );
  }

  void _openLogsModal({String initialChannelId = 'all'}) {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _CrLogsDialog(
          detailListenable: _detailNotifier,
          initialChannelId: initialChannelId,
          onRetrySubtask: (cr, st, {bool freshSession = false}) =>
              _retryOne(cr, st, freshSession: freshSession),
        ),
      ),
    );
  }

  void _openHistoryModal() {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _CrHistoryDialog(detailListenable: _detailNotifier),
      ),
    );
  }

  void _openScopeModal(StudioChangeRequestInfo cr) {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _CrScopeDialog(
          cr: cr,
          onSave: (dependsOn, ownedPaths) async {
            final updated = await widget.client.updateChangeRequest(
              widget.projectId,
              widget.initialCr.id,
              dependsOn: dependsOn,
              ownedPaths: ownedPaths,
            );
            if (!mounted) return;
            setState(() {
              final prev = _detail;
              _detail = StudioChangeRequestDetailInfo(
                changeRequest: updated,
                subtasks: prev?.subtasks ?? updated.subtasks,
                jobs: prev?.jobs ?? const [],
                logs: prev?.logs ?? const [],
                history: prev?.history ?? const [],
              );
            });
            _syncDetailNotifier();
            widget.onChanged();
            await _loadDetail(silent: true);
          },
        ),
      ),
    );
  }

  void _openDescriptionModal(StudioChangeRequestInfo cr) {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _CrDescriptionDialog(
          cr: cr,
          onEdit: () {
            if (!mounted) return;
            _briefCtrl.text = cr.brief;
            setState(() => _editingBrief = true);
          },
        ),
      ),
    );
  }

  void _openReviewReportModal(StudioChangeRequestInfo cr) {
    final canSendBack =
        cr.lastReviewVerdict == 'escalated' ||
        cr.lastReviewVerdict == 'changes_requested';
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _CrReviewReportDialog(
          cr: cr,
          busy: _busy,
          onSendBackToInProgress: canSendBack
              ? (guidance) async {
                  await widget.onContinue(cr, prompt: guidance);
                  if (mounted) {
                    _guidanceCtrl.clear();
                    await _loadDetail(silent: true);
                  }
                }
              : null,
        ),
      ),
    );
  }

  Widget _sectionHeader(
    AppColors colors,
    IconData icon,
    String title, {
    Widget? trailing,
  }) {
    return Row(
      children: [
        Icon(icon, size: 16, color: colors.mutedForeground),
        const SizedBox(width: 8),
        Expanded(
          child: Text(
            title,
            style: TextStyle(
              fontSize: 13.5,
              fontWeight: FontWeight.w600,
              color: colors.foregroundStrong,
            ),
          ),
        ),
        ?trailing,
      ],
    );
  }

  Widget _sidebarMetaRow(AppColors colors, String label, Widget value) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            label,
            style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
          ),
          const SizedBox(height: 4),
          value,
        ],
      ),
    );
  }

  Color _columnDotColor(AppColors colors, String colId) => switch (colId) {
    'backlog' => colors.mutedForeground,
    'todo' => colors.info,
    'in_progress' => colors.warning,
    'in_review' => colors.primary,
    'done' => colors.success,
    _ => colors.info,
  };

  Widget _sidebarCompactMetaRow(AppColors colors, String label, Widget value) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          SizedBox(
            width: 72,
            child: Text(
              label,
              style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
            ),
          ),
          Expanded(child: value),
        ],
      ),
    );
  }

  Widget _buildLauncherRow(
    AppColors colors, {
    required Key key,
    required IconData icon,
    required String title,
    required String preview,
    required VoidCallback onTap,
    Widget? badge,
    bool live = false,
  }) {
    return TapSurface(
      key: key,
      borderRadius: AppRadii.radiusMd,
      color: colors.surfaceElevated,
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
        decoration: BoxDecoration(
          borderRadius: AppRadii.radiusMd,
          border: Border.all(color: colors.hairline),
        ),
        child: Row(
          children: [
            Icon(icon, size: 15, color: colors.mutedForeground),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Row(
                    children: [
                      Text(
                        title,
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                      if (badge != null) ...[
                        const SizedBox(width: 6),
                        badge,
                      ],
                      if (live) ...[
                        const SizedBox(width: 6),
                        Container(
                          width: 6.5,
                          height: 6.5,
                          decoration: BoxDecoration(
                            color: colors.info,
                            shape: BoxShape.circle,
                          ),
                        ),
                      ],
                    ],
                  ),
                  const SizedBox(height: 2),
                  Text(
                    preview,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(width: 8),
            Icon(
              Icons.chevron_right,
              size: 16,
              color: colors.mutedForeground,
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildMissionControlBanner(
    AppColors colors,
    StudioChangeRequestInfo cr,
    List<StudioCrSubtaskInfo> subtasks,
    int doneCount,
    int failedCount,
    bool hasFailedSubtask,
  ) {
    final roles = subtasks
        .map((s) => s.roleId.trim())
        .where((r) => r.isNotEmpty)
        .toSet()
        .toList(growable: false);
    final leadLabel = (cr.assignee != null && cr.assignee!.trim().isNotEmpty)
        ? cr.assignee!.trim()
        : 'Director (default)';
    final roleSummary = roles.isEmpty ? leadLabel : roles.join(', ');

    final Color tint;
    final IconData icon;
    final String heading;
    final String subtitle;
    final List<Widget> controls = <Widget>[];
    var showSteer = false;
    var showGuidance = false;
    String guidanceHint = 'Optional guidance before Continue or Retry…';
    String reviewSummaryPreview = '';

    if (cr.status == 'in_progress') {
      tint = hasFailedSubtask ? colors.destructive : colors.info;
      icon = hasFailedSubtask ? Icons.error_outline : Icons.smart_toy_outlined;
      heading = hasFailedSubtask
          ? 'Agent step failed — review or retry'
          : 'Agents running';
      subtitle = subtasks.isEmpty
          ? 'Working in ${cr.executionMode == 'git_worktree' ? 'isolated worktree' : 'project workspace'}'
          : '$doneCount/${subtasks.length} steps completed'
                '${failedCount > 0 ? ' · $failedCount failed' : ''}';
      final isWorktree = cr.executionMode == 'git_worktree';
      final quickDoneLabel = isWorktree ? 'Apply' : 'Mark Done';
      controls.add(
        OutlinedButton.icon(
          key: Key('studio-cr-detail-stop-${cr.id}'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: _busy
              ? null
              : () async {
                  await widget.onStop(cr);
                  await _loadDetail(silent: true);
                },
          icon: const Icon(Icons.pause_outlined, size: 14),
          label: const Text('Stop', style: TextStyle(fontSize: 13.5)),
        ),
      );
      controls.add(
        FilledButton.icon(
          style: AppButtonStyles.compactFilled(context),
          onPressed: _busy
              ? null
              : () async {
                  await widget.onApply(cr);
                  await _loadDetail(silent: true);
                },
          icon: const Icon(Icons.check, size: 14),
          label: Text(quickDoneLabel, style: const TextStyle(fontSize: 13.5)),
        ),
      );
      showSteer = true;
      showGuidance = hasFailedSubtask;
    } else if (cr.status == 'queued') {
      tint = colors.warning;
      icon = Icons.schedule;
      heading = 'Queued in To Do';
      subtitle = 'Starts automatically after active work completes';
      controls.add(
        FilledButton.icon(
          key: Key('studio-cr-detail-parallel-${cr.id}'),
          style: AppButtonStyles.compactFilled(context),
          onPressed: _busy ? null : () => unawaited(_runSchedule('parallel')),
          icon: const Icon(Icons.bolt, size: 14),
          label: const Text('Run Now', style: TextStyle(fontSize: 13.5)),
        ),
      );
    } else if (cr.status == 'paused' || cr.status == 'changes_requested') {
      tint = colors.warning;
      icon = cr.status == 'paused'
          ? Icons.pause_circle_outline
          : Icons.rate_review_outlined;
      heading = cr.status == 'paused'
          ? 'Paused · Session & partial work preserved'
          : 'Changes requested';
      subtitle = 'Add optional guidance below, then resume the agents';
      controls.add(
        FilledButton.icon(
          key: Key('studio-cr-detail-continue-${cr.id}'),
          style: AppButtonStyles.compactFilled(context),
          onPressed: _busy
              ? null
              : () async {
                  final note = _guidanceCtrl.text.trim();
                  await widget.onContinue(
                    cr,
                    prompt: note.isEmpty ? null : note,
                  );
                  _guidanceCtrl.clear();
                  await _loadDetail(silent: true);
                },
          icon: const Icon(Icons.play_arrow, size: 14),
          label: const Text('Continue', style: TextStyle(fontSize: 13.5)),
        ),
      );
      showGuidance = true;
    } else if (cr.status == 'in_review') {
      final isWorktree = cr.executionMode == 'git_worktree';
      final commitLabel = isWorktree ? 'Apply & Commit' : 'Commit';
      final doneNoCommitLabel = isWorktree
          ? 'Apply (No Commit)'
          : 'Mark Done (No Commit)';
      final quickDoneLabel = isWorktree ? 'Apply' : 'Mark Done';
      final hasRunningReview = subtasks.any(
        (s) => s.kind == 'review' && s.status == 'running',
      );
      if (hasRunningReview) {
        tint = colors.info;
        icon = Icons.auto_awesome_outlined;
        heading = 'AI review running';
        subtitle =
            'Automated reviewer is inspecting changes (Round ${cr.reviewRound > 0 ? cr.reviewRound : 1})';
        controls.add(
          OutlinedButton.icon(
            key: Key('studio-cr-detail-stop-${cr.id}'),
            style: AppButtonStyles.compactOutlined(context),
            onPressed: _busy
                ? null
                : () async {
                    await widget.onStop(cr);
                    await _loadDetail(silent: true);
                  },
            icon: const Icon(Icons.pause_outlined, size: 14),
            label: const Text('Stop', style: TextStyle(fontSize: 13.5)),
          ),
        );
        controls.add(
          OutlinedButton.icon(
            style: AppButtonStyles.compactOutlined(context),
            onPressed: () => unawaited(widget.onShowDiff(cr)),
            icon: const Icon(Icons.difference_outlined, size: 14),
            label: const Text('Inspect Diff', style: TextStyle(fontSize: 13.5)),
          ),
        );
        controls.add(
          FilledButton.icon(
            style: AppButtonStyles.compactFilled(context),
            onPressed: _busy
                ? null
                : () async {
                    await widget.onApply(cr);
                    await _loadDetail(silent: true);
                  },
            icon: const Icon(Icons.check, size: 14),
            label: Text(quickDoneLabel, style: const TextStyle(fontSize: 13.5)),
          ),
        );
      } else {
        final verdict = cr.lastReviewVerdict;
        final needsFixes =
            verdict == 'escalated' || verdict == 'changes_requested';
        final isApproved = verdict == 'approved';
        reviewSummaryPreview = cr.lastReviewSummary?.trim() ?? '';
        tint = switch (verdict) {
          'approved' => colors.success,
          'changes_requested' => colors.warning,
          'escalated' => colors.destructive,
          _ => colors.primary,
        };
        icon = verdict == 'escalated'
            ? Icons.report_gmailerrorred_outlined
            : Icons.verified_outlined;
        heading = switch (verdict) {
          'approved' => 'AI review approved',
          'changes_requested' => 'AI review requested changes',
          'escalated' => 'Escalated for human review',
          _ => cr.reviewQueuePosition != null
              ? 'Review queue #${cr.reviewQueuePosition}'
              : 'Ready for your review',
        };
        subtitle = switch (verdict) {
          'escalated' => cr.reviewRound == 0
              ? 'Worker escalated a blocker — inspect details, fix the missing tool or asset, or send back to In Progress.'
              : 'Escalated for human review — inspect findings, resolve any blocker, or send back to In Progress.',
          'changes_requested' =>
            'Review requested fixes — inspect findings or send back to In Progress.',
          'approved' => isWorktree
              ? 'Automated review passed — inspect diff or apply to workspace.'
              : 'Automated review passed — inspect diff or commit changes.',
          _ => cr.reviewQueuePosition != null
              ? 'Waiting for the active AI review to finish before starting automatically'
              : (isWorktree
                    ? 'Inspect the diff, run AI review, or apply to workspace'
                    : 'Inspect the diff, run AI review, or commit changes'),
        };
        Future<void> triggerAiReview() async {
          setState(() => _busy = true);
          _syncDetailNotifier();
          try {
            await widget.client.triggerChangeRequestReview(
              widget.projectId,
              cr.id,
            );
            await _loadDetail(silent: true);
            widget.onChanged();
          } finally {
            if (mounted) {
              setState(() => _busy = false);
              _syncDetailNotifier();
            }
          }
        }
        Future<void> applyAndCommit() async {
          setState(() => _busy = true);
          _syncDetailNotifier();
          try {
            await widget.client.applyChangeRequest(
              widget.projectId,
              cr.id,
              commit: true,
            );
            await _loadDetail(silent: true);
            widget.onChanged();
          } finally {
            if (mounted) {
              setState(() => _busy = false);
              _syncDetailNotifier();
            }
          }
        }
        Widget moreMenu(List<MenuItem<String>> items) {
          final fg = !_busy ? colors.foreground : colors.mutedForeground;
          return PopupMenu<String>(
            key: Key('studio-cr-detail-more-${cr.id}'),
            enabled: !_busy,
            tooltip: 'More actions',
            borderRadius: AppRadii.radiusMd,
            items: items,
            onSelected: (choice) {
              switch (choice) {
                case 'commit':
                  unawaited(applyAndCommit());
                case 'apply_only':
                  unawaited(() async {
                    await widget.onApply(cr);
                    await _loadDetail(silent: true);
                  }());
                case 'ai_review':
                  unawaited(triggerAiReview());
              }
            },
            child: Container(
              height: 30,
              padding: const EdgeInsets.symmetric(horizontal: 10),
              decoration: BoxDecoration(
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.border),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    'More',
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w500,
                      color: fg,
                    ),
                  ),
                  const SizedBox(width: 2),
                  Icon(Icons.expand_more, size: 15, color: fg),
                ],
              ),
            ),
          );
        }

        if (needsFixes) {
          Future<void> addUrlPattern() async {
            List<StudioPermissionRequestInfo> pendingNet = const [];
            try {
              final all = await widget.client.listPermissionRequests(
                widget.projectId,
                pendingOnly: true,
              );
              pendingNet = all
                  .where((p) => p.kind == 'network')
                  .toList(growable: false);
            } catch (_) {}
            if (!mounted) return;
            final suggested = <String>[];
            for (final p in pendingNet) {
              final pat = suggestNetworkUrlPattern(p.target);
              if (pat.isNotEmpty && !suggested.contains(pat)) {
                suggested.add(pat);
              }
            }
            for (final pat in extractSuggestedNetworkPatternsFromText(
              reviewSummaryPreview,
            )) {
              if (!suggested.contains(pat)) suggested.add(pat);
            }
            final result = await showAddNetworkUrlDialog(
              context,
              initialPatterns: suggested.join('\n'),
              showResumeOption: true,
            );
            if (result == null || result.patterns.isEmpty || !mounted) return;
            setState(() => _busy = true);
            _syncDetailNotifier();
            try {
              final policy = await widget.client.getProjectNetworkPolicy(
                widget.projectId,
              );
              final nextMode = policy.mode == 'deny'
                  ? 'allowlist'
                  : policy.mode;
              final merged = mergeNetworkAllowlistPatterns(
                policy.allowlist,
                result.patterns,
              );
              await widget.client.updateProjectNetworkPolicy(
                widget.projectId,
                mode: nextMode,
                allowlist: merged,
              );
              for (final p in pendingNet) {
                final pat = suggestNetworkUrlPattern(p.target);
                if (result.patterns.contains(pat) ||
                    result.patterns.contains(p.target)) {
                  await widget.client.decidePermissionRequest(
                    widget.projectId,
                    p.id,
                    approve: true,
                    target: result.patterns.contains(pat) ? pat : p.target,
                  );
                }
              }
              if (result.resumeAfterAdd) {
                await widget.onContinue(
                  cr,
                  prompt:
                      'Added URL pattern(s) to network allowlist: ${result.patterns.join(', ')}',
                );
              }
              await _loadDetail(silent: true);
              widget.onChanged();
            } finally {
              if (mounted) {
                setState(() => _busy = false);
                _syncDetailNotifier();
              }
            }
          }

          controls.add(
            FilledButton.icon(
              key: Key('studio-cr-detail-back-in-progress-${cr.id}'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: _busy
                  ? null
                  : () async {
                      final note = _guidanceCtrl.text.trim();
                      await widget.onContinue(
                        cr,
                        prompt: note.isEmpty ? null : note,
                      );
                      _guidanceCtrl.clear();
                      await _loadDetail(silent: true);
                    },
              icon: const Icon(Icons.replay, size: 14),
              label: const Text('Back to In Progress'),
            ),
          );
          if (verdict == 'escalated') {
            controls.add(
              OutlinedButton.icon(
                key: Key('studio-cr-detail-add-url-${cr.id}'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _busy ? null : () => unawaited(addUrlPattern()),
                icon: const Icon(Icons.public_outlined, size: 14),
                label: const Text('Add URL pattern'),
              ),
            );
          }
          controls.add(
            OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => unawaited(widget.onShowDiff(cr)),
              icon: const Icon(Icons.difference_outlined, size: 14),
              label: const Text('Inspect Diff'),
            ),
          );
          controls.add(
            moreMenu([
              MenuItem(
                value: 'commit',
                label: commitLabel,
                icon: Icons.commit,
                itemKey: Key('studio-cr-detail-apply-commit-${cr.id}'),
              ),
              MenuItem(
                value: 'apply_only',
                label: doneNoCommitLabel,
                icon: Icons.check,
                itemKey: Key('studio-cr-detail-apply-${cr.id}'),
              ),
              MenuItem(
                value: 'ai_review',
                label: 'Re-run AI Review',
                icon: Icons.auto_awesome_outlined,
                itemKey: Key('studio-cr-detail-ai-review-${cr.id}'),
              ),
            ]),
          );
          showGuidance = true;
          guidanceHint =
              'Optional guidance before sending back to In Progress…';
        } else if (isApproved) {
          controls.add(
            FilledButton.icon(
              key: Key('studio-cr-detail-apply-commit-${cr.id}'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: _busy ? null : () => unawaited(applyAndCommit()),
              icon: const Icon(Icons.commit, size: 14),
              label: Text(commitLabel),
            ),
          );
          controls.add(
            OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => unawaited(widget.onShowDiff(cr)),
              icon: const Icon(Icons.difference_outlined, size: 14),
              label: const Text('Inspect Diff'),
            ),
          );
          controls.add(
            moreMenu([
              MenuItem(
                value: 'apply_only',
                label: doneNoCommitLabel,
                icon: Icons.check,
                itemKey: Key('studio-cr-detail-apply-${cr.id}'),
              ),
              MenuItem(
                value: 'ai_review',
                label: 'Re-run AI Review',
                icon: Icons.auto_awesome_outlined,
                itemKey: Key('studio-cr-detail-ai-review-${cr.id}'),
              ),
            ]),
          );
        } else {
          controls.add(
            FilledButton.icon(
              key: Key('studio-cr-detail-apply-commit-${cr.id}'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: _busy ? null : () => unawaited(applyAndCommit()),
              icon: const Icon(Icons.commit, size: 14),
              label: Text(commitLabel),
            ),
          );
          controls.add(
            OutlinedButton.icon(
              key: Key('studio-cr-detail-ai-review-${cr.id}'),
              style: AppButtonStyles.compactOutlined(context),
              onPressed: _busy ? null : () => unawaited(triggerAiReview()),
              icon: const Icon(Icons.auto_awesome_outlined, size: 14),
              label: const Text('AI Review'),
            ),
          );
          controls.add(
            OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => unawaited(widget.onShowDiff(cr)),
              icon: const Icon(Icons.difference_outlined, size: 14),
              label: const Text('Inspect Diff'),
            ),
          );
          controls.add(
            moreMenu([
              MenuItem(
                value: 'apply_only',
                label: doneNoCommitLabel,
                icon: Icons.check,
                itemKey: Key('studio-cr-detail-apply-${cr.id}'),
              ),
            ]),
          );
        }
      }
    } else if (cr.status == 'applied' || cr.status == 'cancelled') {
      tint = cr.status == 'applied' ? colors.success : colors.mutedForeground;
      icon = cr.status == 'applied'
          ? Icons.check_circle_outline
          : Icons.cancel_outlined;
      heading = cr.status == 'applied' ? 'Applied to workspace' : 'Cancelled';
      subtitle = cr.status == 'applied'
          ? (cr.commitSha != null && cr.commitSha!.length >= 7
                ? 'Committed (${cr.commitSha!.substring(0, 7)}) and checkpointed'
                : 'Changes are saved to your project checkpoint')
          : 'This ticket is closed';
      controls.add(
        OutlinedButton.icon(
          style: AppButtonStyles.compactOutlined(context),
          onPressed: () => unawaited(widget.onShowDiff(cr)),
          icon: const Icon(Icons.difference_outlined, size: 14),
          label: const Text('Inspect Diff', style: TextStyle(fontSize: 13.5)),
        ),
      );
    } else {
      tint = colors.info;
      icon = Icons.smart_toy_outlined;
      heading = 'Ready for agents';
      subtitle = subtasks.isEmpty
          ? 'No steps yet · Will dispatch $roleSummary directly'
          : '${subtasks.length} ${subtasks.length == 1 ? "step" : "steps"} · $roleSummary · Run directly without moving to To Do';
      controls.add(
        OutlinedButton.icon(
          key: Key('studio-cr-detail-queue-${cr.id}'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: _busy ? null : () => unawaited(_runSchedule('queue')),
          icon: const Icon(Icons.schedule, size: 14),
          label: const Text('Queue in To Do', style: TextStyle(fontSize: 13.5)),
        ),
      );
      controls.add(
        FilledButton.icon(
          key: Key('studio-cr-detail-parallel-${cr.id}'),
          style: AppButtonStyles.compactFilled(context),
          onPressed: _busy ? null : () => unawaited(_runSchedule('parallel')),
          icon: const Icon(Icons.bolt, size: 14),
          label: const Text('Run Now', style: TextStyle(fontSize: 13.5)),
        ),
      );
    }

    final hasRunningReview =
        cr.status == 'in_review' &&
        subtasks.any((s) => s.kind == 'review' && s.status == 'running');
    final showLiveDot =
        (cr.status == 'in_progress' && !hasFailedSubtask) || hasRunningReview;
    final showProgress = cr.status == 'in_progress' && subtasks.isNotEmpty;
    final showInputZone = showSteer || showGuidance;

    return Container(
      key: Key('studio-cr-mission-banner-${cr.id}'),
      decoration: BoxDecoration(
        color: colors.tintFill(tint),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: colors.tintBorder(tint)),
      ),
      clipBehavior: Clip.antiAlias,
      child: Stack(
        children: [
          Positioned(
            left: 0,
            top: 0,
            bottom: 0,
            width: 3.5,
            child: ColoredBox(color: tint),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 14, 12),
            child: LayoutBuilder(
              builder: (context, constraints) {
                final inlineActions =
                    controls.isNotEmpty &&
                    controls.length <= 2 &&
                    constraints.maxWidth >= 460;
                final statusBlock = Row(
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    Container(
                      width: 30,
                      height: 30,
                      decoration: BoxDecoration(
                        color: tint.withValues(alpha: 0.16),
                        borderRadius: BorderRadius.circular(8),
                      ),
                      child: Icon(icon, size: 16, color: tint),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              if (showLiveDot) ...[
                                Container(
                                  width: 7,
                                  height: 7,
                                  decoration: BoxDecoration(
                                    color: tint,
                                    shape: BoxShape.circle,
                                  ),
                                ),
                                const SizedBox(width: 6),
                              ],
                              Expanded(
                                child: Text(
                                  heading,
                                  style: TextStyle(
                                    fontSize: 13.5,
                                    fontWeight: FontWeight.w600,
                                    color: colors.foregroundStrong,
                                  ),
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 2),
                          Text(
                            subtitle,
                            style: TextStyle(
                              fontSize: 13.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                );
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (inlineActions)
                      Row(
                        crossAxisAlignment: CrossAxisAlignment.center,
                        children: [
                          Expanded(child: statusBlock),
                          const SizedBox(width: 12),
                          Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              for (var i = 0; i < controls.length; i++) ...[
                                if (i > 0) const SizedBox(width: 8),
                                controls[i],
                              ],
                            ],
                          ),
                        ],
                      )
                    else ...[
                      statusBlock,
                      if (reviewSummaryPreview.isNotEmpty) ...[
                        const SizedBox(height: 10),
                        Container(
                          padding: const EdgeInsets.all(12),
                          decoration: BoxDecoration(
                            color: colors.background,
                            borderRadius: BorderRadius.circular(8),
                            border: Border.all(color: colors.hairline),
                          ),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                reviewSummaryPreview,
                                maxLines: 3,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 13.5,
                                  height: 1.48,
                                  color: colors.foreground,
                                ),
                              ),
                              const SizedBox(height: 6),
                              TextButton.icon(
                                key: Key(
                                  'studio-cr-open-review-report-${cr.id}',
                                ),
                                style: TextButton.styleFrom(
                                  visualDensity: VisualDensity.compact,
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 6,
                                  ),
                                ),
                                onPressed: () => _openReviewReportModal(cr),
                                icon: const Icon(Icons.open_in_full, size: 13),
                                label: const Text(
                                  'Read full review',
                                  style: TextStyle(fontSize: 13.5),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ],
                      if (controls.isNotEmpty) ...[
                        const SizedBox(height: 10),
                        Wrap(
                          spacing: 8,
                          runSpacing: 6,
                          children: controls,
                        ),
                      ],
                    ],
                    if (showProgress) ...[
                      const SizedBox(height: 10),
                      ClipRRect(
                        borderRadius: BorderRadius.circular(2),
                        child: LinearProgressIndicator(
                          value: doneCount / subtasks.length,
                          minHeight: 3,
                          backgroundColor: colors
                              .tintBorder(tint)
                              .withValues(alpha: 0.35),
                          valueColor: AlwaysStoppedAnimation<Color>(tint),
                        ),
                      ),
                    ],
                    if (showInputZone) ...[
                      const SizedBox(height: 10),
                      Divider(
                        height: 1,
                        color: colors.tintBorder(tint).withValues(alpha: 0.5),
                      ),
                      const SizedBox(height: 10),
                    ],
                    if (showSteer)
                      Row(
                        children: [
                          Expanded(
                            child: SizedBox(
                              height: 34,
                              child: TextField(
                                key: const Key('studio-cr-steer-input'),
                                controller: _steerCtrl,
                                style: TextStyle(
                                  fontSize: 13.5,
                                  color: colors.foreground,
                                ),
                                onSubmitted: (_) => unawaited(_steerActive()),
                                decoration: boardInputDecoration(
                                  colors,
                                  height: 34,
                                  fillColor: colors.background,
                                  hintText:
                                      'Steer active agent mid-turn (e.g. keep existing API shape)…',
                                  contentPadding: const EdgeInsets.symmetric(
                                    horizontal: 10,
                                    vertical: 8,
                                  ),
                                ),
                              ),
                            ),
                          ),
                          const SizedBox(width: 8),
                          SizedBox(
                            height: 34,
                            child: FilledButton.tonalIcon(
                              key: const Key('studio-cr-steer-btn'),
                              onPressed: _busy
                                  ? null
                                  : () => unawaited(_steerActive()),
                              icon: const Icon(Icons.send_rounded, size: 13),
                              label: const Text(
                                'Steer',
                                style: TextStyle(fontSize: 13.5),
                              ),
                            ),
                          ),
                        ],
                      ),
                    if (showSteer && showGuidance) const SizedBox(height: 8),
                    if (showGuidance)
                      SizedBox(
                        height: 34,
                        child: TextField(
                          key: const Key('studio-cr-continue-guidance'),
                          controller: _guidanceCtrl,
                          style: TextStyle(
                            fontSize: 13.5,
                            color: colors.foreground,
                          ),
                          decoration: boardInputDecoration(
                            colors,
                            height: 34,
                            fillColor: colors.background,
                            hintText: guidanceHint,
                            contentPadding: const EdgeInsets.symmetric(
                              horizontal: 10,
                              vertical: 8,
                            ),
                          ),
                        ),
                      ),
                  ],
                );
              },
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildSidebar(
    AppColors colors,
    StudioChangeRequestInfo cr,
    List<StudioCrSubtaskInfo> subtasks,
    bool isDone,
  ) {
    final activeColId =
        cr.columnId != null && widget.columns.any((c) => c.id == cr.columnId)
        ? cr.columnId!
        : switch (cr.status) {
            'queued' => 'todo',
            'in_progress' || 'paused' => 'in_progress',
            'in_review' => 'in_review',
            'applied' || 'cancelled' => 'done',
            _ => 'backlog',
          };
    final roles = subtasks
        .map((s) => s.roleId.trim())
        .where((r) => r.isNotEmpty)
        .toSet()
        .toList(growable: false);
    final selectedLeadAgent = (cr.assignee ?? '').trim();
    final hasSelectedLead =
        selectedLeadAgent.isEmpty ||
        widget.availableAgents.any((a) => a.id == selectedLeadAgent);
    final leadOptions = <SelectOption<String>>[
      const SelectOption<String>(
        value: '',
        label: 'Default (Director)',
        leading: Icon(Icons.smart_toy_outlined, size: 14),
      ),
      if (!hasSelectedLead)
        SelectOption<String>(
          value: selectedLeadAgent,
          label: selectedLeadAgent,
          leading: const Icon(Icons.smart_toy_outlined, size: 14),
        ),
      for (final agent in widget.availableAgents)
        SelectOption<String>(
          value: agent.id,
          label: agent.label,
          leading: const Icon(Icons.smart_toy_outlined, size: 14),
        ),
    ];

    return ColoredBox(
      color: colors.card,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              'DETAILS',
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: FontWeight.w700,
                letterSpacing: 0.7,
                color: colors.mutedForeground,
              ),
            ),
            const SizedBox(height: 12),
            _sidebarMetaRow(
              colors,
              'Status',
              Select<String>(
                dropdownKey: Key('studio-detail-status-select-${cr.id}'),
                dense: true,
                enabled: !_busy,
                value: activeColId,
                options: [
                  for (final col in widget.columns)
                    SelectOption<String>(
                      value: col.id,
                      label: col.label,
                      leading: Container(
                        width: 7,
                        height: 7,
                        decoration: BoxDecoration(
                          color: _columnDotColor(colors, col.id),
                          shape: BoxShape.circle,
                        ),
                      ),
                    ),
                ],
                onChanged: (colId) {
                  if (colId == null || colId == activeColId) return;
                  unawaited(_moveToColumn(cr, colId));
                },
              ),
            ),
            _sidebarMetaRow(
              colors,
              'Priority',
              Select<String>(
                dropdownKey: Key('studio-detail-priority-select-${cr.id}'),
                dense: true,
                enabled: !_busy,
                value: StudioIssuePriorityOption.fromId(cr.priority).id,
                options: [
                  for (final opt in StudioIssuePriorityOption.values)
                    SelectOption<String>(
                      value: opt.id,
                      label: opt.label,
                      leading: Icon(
                        priorityIcon(opt.id),
                        size: 14,
                        color: priorityColor(colors, opt.id),
                      ),
                    ),
                ],
                onChanged: (p) {
                  if (p != null && p != cr.priority) {
                    unawaited(_patchCr(priority: p));
                  }
                },
              ),
            ),
            _sidebarMetaRow(
              colors,
              'Lead Agent',
              Select<String>(
                dropdownKey: Key('studio-detail-assignee-select-${cr.id}'),
                dense: true,
                enabled: !_busy,
                value: selectedLeadAgent,
                options: leadOptions,
                onChanged: (value) {
                  if (value == null || value == selectedLeadAgent) return;
                  unawaited(_patchCr(assignee: value));
                },
              ),
            ),
            _sidebarCompactMetaRow(
              colors,
              'Origin',
              Align(
                alignment: Alignment.centerLeft,
                child: Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 7,
                    vertical: 3,
                  ),
                  decoration: BoxDecoration(
                    color: colors.secondary,
                    borderRadius: BorderRadius.circular(5),
                    border: Border.all(color: colors.hairline),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        Icons.outbox_outlined,
                        size: 12,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 5),
                      Flexible(
                        child: Text(
                          formatTicketOrigin(cr.origin),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w500,
                            color: colors.foregroundStrong,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            _sidebarCompactMetaRow(
              colors,
              'Isolation',
              Text(
                switch (cr.executionMode) {
                  'git_worktree' => 'Git Worktree',
                  'checkpoint_direct' => 'Checkpoint',
                  _ => 'Auto (Director)',
                },
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w500,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            if (cr.totalCostUsd > 0)
              _sidebarCompactMetaRow(
                colors,
                'Cost',
                Text(
                  '\$${cr.totalCostUsd.toStringAsFixed(2)}',
                  style: TextStyle(
                    fontSize: 13.5,
                    fontWeight: FontWeight.w500,
                    color: colors.foregroundStrong,
                  ),
                ),
              ),
            const SizedBox(height: 4),
            _sidebarMetaRow(
              colors,
              'Agents',
              roles.isEmpty
                  ? Text(
                      'Director (default)',
                      style: TextStyle(
                        fontSize: 13.5,
                        color: colors.foregroundStrong,
                      ),
                    )
                  : Wrap(
                      spacing: 4,
                      runSpacing: 4,
                      children: [
                        for (final role in roles)
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 6,
                              vertical: 2.5,
                            ),
                            decoration: BoxDecoration(
                              color: colors.secondary,
                              borderRadius: BorderRadius.circular(5),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Icon(
                                  Icons.smart_toy_outlined,
                                  size: 11,
                                  color: colors.mutedForeground,
                                ),
                                const SizedBox(width: 4),
                                Text(
                                  role,
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    color: colors.foreground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                      ],
                    ),
            ),
            if (cr.reviewRound > 0 ||
                cr.lastReviewVerdict != null ||
                cr.reviewQueuePosition != null)
              _sidebarMetaRow(
                colors,
                'Review',
                Wrap(
                  spacing: 5,
                  runSpacing: 4,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    if (cr.reviewRound > 0)
                      StatusBadge(label: 'Round ${cr.reviewRound}'),
                    if (cr.reviewQueuePosition != null)
                      StatusBadge(
                        label: 'Queue #${cr.reviewQueuePosition}',
                        tone: AppTone.info,
                      ),
                    if (cr.lastReviewVerdict != null &&
                        cr.lastReviewVerdict!.isNotEmpty)
                      StatusBadge(
                        label: cr.lastReviewVerdict!.replaceAll('_', ' '),
                        tone: switch (cr.lastReviewVerdict) {
                          'approved' => AppTone.success,
                          'changes_requested' => AppTone.warning,
                          'escalated' => AppTone.destructive,
                          _ => AppTone.neutral,
                        },
                      ),
                  ],
                ),
              ),
            if (cr.commits.isNotEmpty ||
                (cr.commitSha != null && cr.commitSha!.trim().isNotEmpty))
              _sidebarMetaRow(
                colors,
                cr.commits.length > 1
                    ? 'Commits (${cr.commits.length})'
                    : 'Commit',
                Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    for (final commit in (cr.commits.isNotEmpty
                        ? cr.commits
                        : [
                            StudioTicketCommitInfo(
                              sha: cr.commitSha!.trim(),
                              shortSha: cr.commitSha!.trim().length > 7
                                  ? cr.commitSha!.trim().substring(0, 7)
                                  : cr.commitSha!.trim(),
                            ),
                          ]))
                      Padding(
                        padding: const EdgeInsets.only(bottom: 4),
                        child: Tooltip(
                          message: commit.summary.isNotEmpty
                              ? '${commit.shortSha} — ${commit.summary}'
                              : commit.sha,
                          child: TapSurface(
                            borderRadius: AppRadii.radiusXs,
                            onTap: () => _copyTextToClipboard(
                              commit.sha,
                              (v) => _copiedCommitSha = v ? commit.sha : null,
                            ),
                            child: Container(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 6,
                                vertical: 3,
                              ),
                              decoration: BoxDecoration(
                                color: colors.secondary,
                                borderRadius: BorderRadius.circular(5),
                                border: Border.all(color: colors.hairline),
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  Icon(
                                    Icons.commit,
                                    size: 12,
                                    color: colors.mutedForeground,
                                  ),
                                  const SizedBox(width: 4),
                                  Flexible(
                                    child: Text(
                                      commit.summary.isNotEmpty
                                          ? '${commit.shortSha} ${commit.summary}'
                                          : commit.shortSha,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: AppTypography.monoStyle(
                                        13.0,
                                        color: colors.foregroundStrong,
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 4),
                                  Icon(
                                    _copiedCommitSha == commit.sha
                                        ? Icons.check
                                        : Icons.copy_outlined,
                                    size: 11,
                                    color: _copiedCommitSha == commit.sha
                                        ? colors.success
                                        : colors.mutedForeground,
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            if (cr.createdAtMs > 0 || cr.updatedAtMs > 0)
              _sidebarMetaRow(
                colors,
                'Timeline',
                Text(
                  'Created ${_formatBoardDateTimeShort(cr.createdAtMs)}'
                  '${cr.updatedAtMs > 0 ? '\nUpdated ${_formatBoardDateTimeShort(cr.updatedAtMs)}' : ''}',
                  style: TextStyle(
                    fontSize: 13.0,
                    height: 1.4,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            const SizedBox(height: 12),
            Divider(height: 1, color: colors.hairline),
            const SizedBox(height: 14),
            Text(
              'ACTIONS',
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: FontWeight.w700,
                letterSpacing: 0.7,
                color: colors.mutedForeground,
              ),
            ),
            const SizedBox(height: 10),
            if (cr.status != 'in_review' && !isDone)
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: SizedBox(
                  height: 32,
                  child: OutlinedButton.icon(
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: () => unawaited(widget.onShowDiff(cr)),
                    icon: const Icon(Icons.difference_outlined, size: 15),
                    label: const Text('Inspect Diff'),
                  ),
                ),
              ),
            if (!isDone &&
                (cr.status == 'in_progress' ||
                    (cr.status == 'in_review' &&
                        cr.lastReviewVerdict != 'escalated' &&
                        cr.lastReviewVerdict != 'changes_requested')))
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: SizedBox(
                  height: 32,
                  child: OutlinedButton.icon(
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: () async {
                      await widget.onRequestChanges(cr);
                      await _loadDetail(silent: true);
                    },
                    icon: const Icon(Icons.rate_review_outlined, size: 15),
                    label: const Text('Request Changes'),
                  ),
                ),
              ),
            if (!isDone &&
                (cr.baseCheckpointId != null ||
                    cr.worktreePath != null ||
                    cr.status == 'paused' ||
                    cr.status == 'in_review'))
              SizedBox(
                height: 32,
                child: OutlinedButton.icon(
                  key: Key('studio-cr-detail-revert-${cr.id}'),
                  style: AppButtonStyles.compactDestructive(context),
                  onPressed: _busy
                      ? null
                      : () async {
                          final reverted = await widget.onRevert(cr);
                          if (reverted && mounted) {
                            await _loadDetail(silent: true);
                          }
                        },
                  icon: const Icon(Icons.undo, size: 15),
                  label: const Text('Revert'),
                ),
              ),
            if (isDone)
              Text(
                'No pending actions.',
                style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
              ),
          ],
        ),
      ),
    );
  }

  Widget _buildMainContent(
    AppColors colors,
    StudioChangeRequestInfo cr,
    List<StudioCrSubtaskInfo> subtasks,
    List<StudioJobInfo> jobs,
    List<StudioCrLogEntryInfo> logs,
    List<StudioTicketHistoryEntryInfo> history,
    bool hasFailedSubtask,
  ) {
    final completedIds = subtasks
        .where((s) => s.status == 'completed')
        .map((s) => s.id)
        .toSet();
    final doneCount = completedIds.length;
    final failedCount = subtasks.where((s) => s.status == 'failed').length;
    final anyRunning = subtasks.any((s) => s.status == 'running');
    final progress = subtasks.isEmpty ? 0.0 : doneCount / subtasks.length;
    final percent = (progress * 100).round();
    final progressColor = hasFailedSubtask
        ? colors.destructive
        : (subtasks.isNotEmpty && doneCount == subtasks.length
              ? colors.success
              : (anyRunning || cr.status == 'in_progress'
                    ? colors.info
                    : colors.mutedForeground));
    final logData = _buildCrLogChannels(subtasks, jobs, logs);
    final allLogEntries = logData.channels.first.entries;
    final totalLogErrors = logData.channels.first.errorCount;
    final isBriefLong =
        cr.brief.length > 420 || '\n'.allMatches(cr.brief).length > 6;
    final latestLogPreview = allLogEntries.isEmpty
        ? 'No activity logs yet.'
        : '${allLogEntries.last.source}: ${allLogEntries.last.message}';
    final scopePreview = (cr.dependsOn.isEmpty && cr.ownedPaths.isEmpty)
        ? 'None configured'
        : '${cr.dependsOn.length} ${cr.dependsOn.length == 1 ? 'dep' : 'deps'} · ${cr.ownedPaths.length} ${cr.ownedPaths.length == 1 ? 'path' : 'paths'}';
    final latestHistoryPreview = history.isEmpty
        ? 'No history recorded yet.'
        : history.last.summary;

    return Padding(
      padding: const EdgeInsets.all(20),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (_error != null) ...[
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.tintFill(colors.destructive),
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: colors.tintBorder(colors.destructive)),
              ),
              child: SelectableText(
                _error!,
                style: TextStyle(
                  fontSize: 13.5,
                  color: colors.toneTextColor(AppTone.destructive),
                ),
              ),
            ),
            const SizedBox(height: 14),
          ],
          _buildMissionControlBanner(
            colors,
            cr,
            subtasks,
            doneCount,
            failedCount,
            hasFailedSubtask,
          ),
          const SizedBox(height: 20),
          _sectionHeader(
            colors,
            Icons.subject,
            'Description',
            trailing: !_editingBrief
                ? TextButton.icon(
                    key: Key('studio-detail-edit-brief-btn-${cr.id}'),
                    style: TextButton.styleFrom(
                      visualDensity: VisualDensity.compact,
                    ),
                    onPressed: () {
                      _briefCtrl.text = cr.brief;
                      setState(() => _editingBrief = true);
                    },
                    icon: const Icon(Icons.edit_outlined, size: 13),
                    label: const Text('Edit', style: TextStyle(fontSize: 13.5)),
                  )
                : null,
          ),
          const SizedBox(height: 8),
          if (_editingBrief)
            Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                TextField(
                  key: Key('studio-detail-brief-input-${cr.id}'),
                  controller: _briefCtrl,
                  maxLines: 6,
                  autofocus: true,
                  style: TextStyle(
                    fontSize: 13.5,
                    height: 1.5,
                    color: colors.foreground,
                  ),
                  decoration: boardInputDecoration(
                    colors,
                    hintText: 'Describe this task…',
                    fillColor: colors.surfaceElevated,
                    contentPadding: const EdgeInsets.all(12),
                  ),
                ),
                const SizedBox(height: 8),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    TextButton(
                      onPressed: () => setState(() => _editingBrief = false),
                      child: const Text('Cancel'),
                    ),
                    const SizedBox(width: 6),
                    FilledButton(
                      key: Key('studio-detail-save-brief-btn-${cr.id}'),
                      onPressed: _busy
                          ? null
                          : () => unawaited(
                              _patchCr(brief: _briefCtrl.text.trim()),
                            ),
                      child: const Text('Save'),
                    ),
                  ],
                ),
              ],
            )
          else if (isBriefLong)
            Container(
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: colors.surfaceElevated,
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.hairline),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    cr.brief,
                    maxLines: 6,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13.5,
                      height: 1.55,
                      color: colors.foreground,
                    ),
                  ),
                  const SizedBox(height: 8),
                  TextButton.icon(
                    key: Key('studio-detail-expand-brief-btn-${cr.id}'),
                    style: TextButton.styleFrom(
                      visualDensity: VisualDensity.compact,
                      padding: const EdgeInsets.symmetric(horizontal: 6),
                    ),
                    onPressed: () => _openDescriptionModal(cr),
                    icon: const Icon(Icons.open_in_full, size: 13),
                    label: const Text(
                      'Read full description',
                      style: TextStyle(fontSize: 13.5),
                    ),
                  ),
                ],
              ),
            )
          else
            TapSurface(
              borderRadius: AppRadii.radiusMd,
              color: colors.surfaceElevated,
              onTap: () {
                _briefCtrl.text = cr.brief;
                setState(() => _editingBrief = true);
              },
              child: Container(
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.hairline),
                ),
                child: cr.brief.isEmpty
                    ? Text(
                        'Add a description…',
                        style: TextStyle(
                          fontSize: 13.5,
                          color: colors.mutedForeground,
                        ),
                      )
                    : _InlineFormattedText(
                        text: cr.brief,
                        style: TextStyle(
                          fontSize: 13.5,
                          height: 1.55,
                          color: colors.foreground,
                        ),
                      ),
              ),
            ),
          const SizedBox(height: 20),
          if (cr.acceptanceCriteria.isNotEmpty) ...[
            _sectionHeader(
              colors,
              Icons.checklist,
              'Acceptance Criteria (${cr.acceptanceCriteria.length})',
            ),
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              decoration: BoxDecoration(
                color: colors.surfaceElevated,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: colors.hairline),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final item in cr.acceptanceCriteria)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 4),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Padding(
                            padding: const EdgeInsets.only(top: 3, right: 10),
                            child: Icon(
                              Icons.check_box_outline_blank,
                              size: 14,
                              color: colors.mutedForeground,
                            ),
                          ),
                          Expanded(
                            child: _InlineFormattedText(
                              text: item,
                              style: TextStyle(
                                fontSize: 13.5,
                                height: 1.5,
                                color: colors.foreground,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                ],
              ),
            ),
            const SizedBox(height: 18),
            Divider(height: 1, color: colors.hairline),
            const SizedBox(height: 18),
          ],
          _sectionHeader(
            colors,
            Icons.task_alt,
            'Subtasks (${subtasks.length})',
            trailing: Wrap(
              spacing: 8,
              runSpacing: 4,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (subtasks.isNotEmpty)
                  Text(
                    '$doneCount/${subtasks.length} · $percent%',
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w500,
                      color: colors.mutedForeground,
                    ),
                  ),
                if (failedCount > 0)
                  FilledButton.tonalIcon(
                    key: Key('studio-cr-detail-retry-failed-${cr.id}'),
                    style: FilledButton.styleFrom(
                      visualDensity: VisualDensity.compact,
                      backgroundColor: colors.tintFill(colors.destructive),
                      foregroundColor: colors.toneTextColor(
                        AppTone.destructive,
                      ),
                    ),
                    onPressed: _busy
                        ? null
                        : () => unawaited(_retryAllFailed(cr, subtasks)),
                    icon: const Icon(Icons.refresh, size: 14),
                    label: Text(
                      'Retry Failed ($failedCount)',
                      style: const TextStyle(fontSize: 13.5),
                    ),
                  ),
              ],
            ),
          ),
          const SizedBox(height: 8),
          if (subtasks.isNotEmpty) ...[
            ClipRRect(
              borderRadius: BorderRadius.circular(4),
              child: LinearProgressIndicator(
                value: progress,
                minHeight: 5,
                backgroundColor: colors.secondary,
                valueColor: AlwaysStoppedAnimation<Color>(progressColor),
              ),
            ),
            const SizedBox(height: 10),
          ],
          for (var i = 0; i < subtasks.length; i++) ...[
            DragTarget<String>(
              onWillAcceptWithDetails: (d) => d.data != subtasks[i].id,
              onAcceptWithDetails: (d) =>
                  unawaited(_reorderSubtaskInDetail(d.data, i)),
              builder: (context, cand, _) {
                final active = cand.isNotEmpty;
                return AnimatedContainer(
                  duration: const Duration(milliseconds: 120),
                  height: active ? 10 : 4,
                  margin: const EdgeInsets.symmetric(vertical: 1),
                  decoration: active
                      ? BoxDecoration(
                          color: colors.info,
                          borderRadius: BorderRadius.circular(2),
                        )
                      : null,
                );
              },
            ),
            _buildDetailSubtaskRow(
              colors,
              cr,
              subtasks[i],
              completedIds,
              anyRunning,
              logCount: logData.countBySubtaskId[subtasks[i].id] ?? 0,
              errorCount: logData.errorCountBySubtaskId[subtasks[i].id] ?? 0,
            ),
          ],
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: SizedBox(
                  height: 34,
                  child: TextField(
                    key: const Key('studio-detail-add-subtask-input'),
                    controller: _addSubtaskCtrl,
                    style: TextStyle(fontSize: 13.5, color: colors.foreground),
                    onSubmitted: (_) => unawaited(_addSubtask()),
                    decoration: boardInputDecoration(
                      colors,
                      height: 34,
                      fillColor: colors.surfaceElevated,
                      hintText: 'Add an agent step or subtask…',
                      contentPadding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 8,
                      ),
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              SizedBox(
                height: 34,
                child: FilledButton.tonalIcon(
                  key: const Key('studio-detail-add-subtask-btn'),
                  onPressed: _busy ? null : () => unawaited(_addSubtask()),
                  icon: const Icon(Icons.add, size: 15),
                  label: const Text('Add'),
                ),
              ),
            ],
          ),
          const SizedBox(height: 18),
          Divider(height: 1, color: colors.hairline),
          const SizedBox(height: 16),
          _sectionHeader(
            colors,
            Icons.dashboard_customize_outlined,
            'Details & Activity',
          ),
          const SizedBox(height: 10),
          _buildLauncherRow(
            colors,
            key: Key('studio-cr-open-logs-${cr.id}'),
            icon: Icons.terminal_outlined,
            title: 'Activity & Logs',
            live: anyRunning || cr.status == 'in_progress',
            badge: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 5,
                    vertical: 1,
                  ),
                  decoration: BoxDecoration(
                    color: colors.secondary,
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    '${allLogEntries.length}',
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
                if (totalLogErrors > 0) ...[
                  const SizedBox(width: 4),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 5,
                      vertical: 1,
                    ),
                    decoration: BoxDecoration(
                      color: colors.tintFill(colors.destructive),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      '$totalLogErrors ${totalLogErrors == 1 ? 'error' : 'errors'}',
                      style: AppTypography.monoStyle(
                        12.0,
                        color: colors.toneTextColor(AppTone.destructive),
                      ),
                    ),
                  ),
                ],
              ],
            ),
            preview: latestLogPreview,
            onTap: () => _openLogsModal(initialChannelId: 'all'),
          ),
          const SizedBox(height: 6),
          _buildLauncherRow(
            colors,
            key: Key('studio-cr-open-scope-${cr.id}'),
            icon: Icons.account_tree_outlined,
            title: 'Dependencies & File Scope',
            preview: scopePreview,
            onTap: () => _openScopeModal(cr),
          ),
          const SizedBox(height: 6),
          _buildLauncherRow(
            colors,
            key: Key('studio-cr-open-history-${cr.id}'),
            icon: Icons.manage_history_outlined,
            title: 'History',
            badge: Container(
              padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
              decoration: BoxDecoration(
                color: colors.secondary,
                borderRadius: BorderRadius.circular(4),
              ),
              child: Text(
                '${history.length}',
                style: AppTypography.monoStyle(
                  12.0,
                  color: colors.mutedForeground,
                ),
              ),
            ),
            preview: latestHistoryPreview,
            onTap: _openHistoryModal,
          ),
        ],
      ),
    );
  }

  Widget _buildDetailSubtaskRow(
    AppColors colors,
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
    Set<String> completedIds,
    bool anyRunning, {
    int logCount = 0,
    int errorCount = 0,
  }) {
    final blockedDeps = st.dependsOn
        .where((dep) => !completedIds.contains(dep))
        .toList(growable: false);
    final canRetry = st.status == 'failed' || st.status == 'cancelled';
    final canRunPending =
        st.status == 'pending' &&
        blockedDeps.isEmpty &&
        !anyRunning &&
        cr.status != 'applied';
    final isFailed = st.status == 'failed';
    final isEditing = _editingSubtaskId == st.id;
    final hasNotes =
        (st.handoffNote != null && st.handoffNote!.trim().isNotEmpty) ||
        st.promptText.trim().isNotEmpty;
    final miniStatusValue = switch (st.status) {
      'completed' => 'completed',
      'running' => 'running',
      _ => 'pending',
    };
    final miniStatusColor = switch (miniStatusValue) {
      'completed' => colors.success,
      'running' => colors.info,
      _ => colors.mutedForeground,
    };

    final card = Container(
      key: Key('studio-cr-subtask-row-${st.id}'),
      decoration: BoxDecoration(
        color: isFailed
            ? colors.tintFill(colors.destructive).withValues(alpha: 0.35)
            : colors.surfaceElevated,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(
          color: isFailed
              ? colors.tintBorder(colors.destructive)
              : colors.hairline,
        ),
      ),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(8, 9, 8, 9),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.center,
              children: [
                Icon(
                  Icons.drag_indicator,
                  size: 14,
                  color: colors.mutedForeground.withValues(alpha: 0.55),
                ),
                const SizedBox(width: 4),
                TapSurface(
                  key: Key('studio-detail-subtask-toggle-${st.id}'),
                  borderRadius: BorderRadius.circular(12),
                  onTap: _busy
                      ? null
                      : () => unawaited(
                          _updateSubtask(
                            st,
                            status: st.status == 'completed'
                                ? 'pending'
                                : 'completed',
                          ),
                        ),
                  child: Padding(
                    padding: const EdgeInsets.all(2),
                    child: subtaskStatusIcon(colors, st.status, size: 16),
                  ),
                ),
                const SizedBox(width: 6),
                Expanded(
                  child: isEditing
                      ? Row(
                          children: [
                            Expanded(
                              child: SizedBox(
                                height: 30,
                                child: TextField(
                                  controller: _editSubtaskCtrl,
                                  autofocus: true,
                                  style: TextStyle(
                                    fontSize: 13.5,
                                    color: colors.foreground,
                                  ),
                                  onSubmitted: (v) {
                                    final t = v.trim();
                                    if (t.isNotEmpty) {
                                      unawaited(_updateSubtask(st, title: t));
                                    }
                                  },
                                  decoration: boardInputDecoration(
                                    colors,
                                    height: 30,
                                    fillColor: colors.background,
                                    contentPadding: const EdgeInsets.symmetric(
                                      horizontal: 8,
                                      vertical: 5,
                                    ),
                                  ),
                                ),
                              ),
                            ),
                            IconButton(
                              visualDensity: VisualDensity.compact,
                              constraints: const BoxConstraints.tightFor(
                                width: 24,
                                height: 24,
                              ),
                              padding: EdgeInsets.zero,
                              icon: const Icon(Icons.check, size: 14),
                              onPressed: () {
                                final t = _editSubtaskCtrl.text.trim();
                                if (t.isNotEmpty) {
                                  unawaited(_updateSubtask(st, title: t));
                                }
                              },
                            ),
                            IconButton(
                              visualDensity: VisualDensity.compact,
                              constraints: const BoxConstraints.tightFor(
                                width: 24,
                                height: 24,
                              ),
                              padding: EdgeInsets.zero,
                              icon: const Icon(Icons.close, size: 14),
                              onPressed: () =>
                                  setState(() => _editingSubtaskId = null),
                            ),
                          ],
                        )
                      : TapSurface(
                          key: Key('studio-detail-subtask-open-${st.id}'),
                          borderRadius: AppRadii.radiusSm,
                          onTap: () => _openSubtaskModal(st.id),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 4,
                              vertical: 2,
                            ),
                            child: Text(
                              st.title,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 13.5,
                                fontWeight: FontWeight.w600,
                                color: st.status == 'completed'
                                    ? colors.mutedForeground
                                    : colors.foregroundStrong,
                                decoration: st.status == 'completed'
                                    ? TextDecoration.lineThrough
                                    : null,
                              ),
                            ),
                          ),
                        ),
                ),
                if (!isEditing) ...[
                  const SizedBox(width: 6),
                  if (canRetry) ...[
                    SizedBox(
                      height: 26,
                      child: OutlinedButton.icon(
                        key: Key('studio-cr-subtask-retry-${st.id}'),
                        style: OutlinedButton.styleFrom(
                          visualDensity: VisualDensity.compact,
                          padding: const EdgeInsets.symmetric(horizontal: 8),
                          foregroundColor: colors.toneTextColor(
                            AppTone.destructive,
                          ),
                          side: BorderSide(
                            color: colors.tintBorder(colors.destructive),
                          ),
                        ),
                        onPressed: _busy
                            ? null
                            : () => unawaited(_retryOne(cr, st)),
                        icon: const Icon(Icons.refresh, size: 13),
                        label: const Text(
                          'Retry',
                          style: TextStyle(fontSize: 13.0),
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                  ] else if (canRunPending) ...[
                    SizedBox(
                      height: 26,
                      child: FilledButton.tonalIcon(
                        key: Key('studio-cr-subtask-run-${st.id}'),
                        style: FilledButton.styleFrom(
                          visualDensity: VisualDensity.compact,
                          padding: const EdgeInsets.symmetric(horizontal: 8),
                        ),
                        onPressed: _busy
                            ? null
                            : () => unawaited(_retryOne(cr, st)),
                        icon: const Icon(Icons.play_arrow, size: 13),
                        label: const Text(
                          'Run',
                          style: TextStyle(fontSize: 13.0),
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                  ],
                  PopupMenu<String>(
                    key: Key('studio-detail-subtask-status-${st.id}'),
                    tooltip: 'Change status',
                    enabled: !_busy,
                    borderRadius: AppRadii.radiusSm,
                    onSelected: (v) {
                      if (v != st.status) {
                        unawaited(_updateSubtask(st, status: v));
                      }
                    },
                    items: const [
                      MenuItem(value: 'pending', label: 'To Do'),
                      MenuItem(value: 'running', label: 'In Progress'),
                      MenuItem(value: 'completed', label: 'Done'),
                    ],
                    child: Container(
                      height: 26,
                      padding: const EdgeInsets.symmetric(horizontal: 8),
                      decoration: BoxDecoration(
                        color: colors.background,
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: colors.border),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Container(
                            width: 6,
                            height: 6,
                            decoration: BoxDecoration(
                              color: miniStatusColor,
                              shape: BoxShape.circle,
                            ),
                          ),
                          const SizedBox(width: 5),
                          Text(
                            subtaskMiniStatusLabel(miniStatusValue),
                            style: TextStyle(
                              fontSize: 13.0,
                              fontWeight: FontWeight.w500,
                              color: colors.foreground,
                            ),
                          ),
                          const SizedBox(width: 2),
                          Icon(
                            Icons.keyboard_arrow_down,
                            size: 13,
                            color: colors.mutedForeground,
                          ),
                        ],
                      ),
                    ),
                  ),
                  const SizedBox(width: 2),
                  IconButton(
                    key: Key('studio-detail-subtask-edit-${st.id}'),
                    tooltip: 'Edit subtask',
                    visualDensity: VisualDensity.compact,
                    padding: EdgeInsets.zero,
                    constraints: const BoxConstraints.tightFor(
                      width: 24,
                      height: 24,
                    ),
                    icon: Icon(
                      Icons.edit_outlined,
                      size: 13.5,
                      color: colors.mutedForeground,
                    ),
                    onPressed: () {
                      _editSubtaskCtrl.text = st.title;
                      setState(() => _editingSubtaskId = st.id);
                    },
                  ),
                  IconButton(
                    key: Key('studio-detail-subtask-delete-${st.id}'),
                    tooltip: 'Delete subtask',
                    visualDensity: VisualDensity.compact,
                    padding: EdgeInsets.zero,
                    constraints: const BoxConstraints.tightFor(
                      width: 24,
                      height: 24,
                    ),
                    icon: Icon(
                      Icons.delete_outline,
                      size: 13.5,
                      color: colors.mutedForeground,
                    ),
                    onPressed: _busy
                        ? null
                        : () => unawaited(_deleteSubtask(st)),
                  ),
                  Tooltip(
                    message: 'Inspect subtask details',
                    child: TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      onTap: () => _openSubtaskModal(st.id),
                      child: SizedBox(
                        width: 22,
                        height: 24,
                        child: Icon(
                          Icons.chevron_right,
                          size: 15,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                  ),
                ],
              ],
            ),
            Padding(
              padding: const EdgeInsets.only(left: 46, top: 5),
              child: Wrap(
                spacing: 6,
                runSpacing: 4,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: colors.secondary,
                      borderRadius: BorderRadius.circular(5),
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          Icons.smart_toy_outlined,
                          size: 11,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 4),
                        Text(
                          st.roleId,
                          style: TextStyle(
                            fontSize: 12.5,
                            fontWeight: FontWeight.w500,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ],
                    ),
                  ),
                  if (blockedDeps.isNotEmpty)
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 2,
                      ),
                      decoration: BoxDecoration(
                        color: colors.tintFill(colors.warning),
                        borderRadius: BorderRadius.circular(5),
                        border: Border.all(
                          color: colors.tintBorder(colors.warning),
                        ),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(
                            Icons.link,
                            size: 11,
                            color: colors.toneTextColor(AppTone.warning),
                          ),
                          const SizedBox(width: 4),
                          Text(
                            'Waiting on: ${blockedDeps.join(', ')}',
                            style: TextStyle(
                              fontSize: 12.5,
                              fontWeight: FontWeight.w500,
                              color: colors.toneTextColor(AppTone.warning),
                            ),
                          ),
                        ],
                      ),
                    ),
                  if (st.costUsd > 0)
                    StatusBadge(label: '\$${st.costUsd.toStringAsFixed(2)}'),
                  if (hasNotes)
                    TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      color: isFailed
                          ? colors.tintFill(colors.destructive)
                          : colors.background,
                      onTap: () => _openSubtaskModal(st.id),
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 2,
                        ),
                        decoration: BoxDecoration(
                          borderRadius: AppRadii.radiusSm,
                          border: Border.all(
                            color: isFailed
                                ? colors.tintBorder(colors.destructive)
                                : colors.hairline,
                          ),
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(
                              Icons.description_outlined,
                              size: 11,
                              color: isFailed
                                  ? colors.toneTextColor(AppTone.destructive)
                                  : colors.mutedForeground,
                            ),
                            const SizedBox(width: 3),
                            Text(
                              isFailed ? 'Error' : 'Notes',
                              style: TextStyle(
                                fontSize: 12.5,
                                fontWeight: FontWeight.w500,
                                color: isFailed
                                    ? colors.toneTextColor(AppTone.destructive)
                                    : colors.mutedForeground,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  if (st.outputPaths.isNotEmpty)
                    TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      color: colors.background,
                      onTap: () => _openSubtaskModal(st.id),
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 2,
                        ),
                        decoration: BoxDecoration(
                          borderRadius: AppRadii.radiusSm,
                          border: Border.all(color: colors.hairline),
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(
                              Icons.insert_drive_file_outlined,
                              size: 11,
                              color: colors.mutedForeground,
                            ),
                            const SizedBox(width: 3),
                            Text(
                              '${st.outputPaths.length} ${st.outputPaths.length == 1 ? 'file' : 'files'}',
                              style: TextStyle(
                                fontSize: 12.5,
                                fontWeight: FontWeight.w500,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  Tooltip(
                    message: 'View task logs',
                    child: TapSurface(
                      key: Key('studio-detail-subtask-logs-${st.id}'),
                      borderRadius: AppRadii.radiusSm,
                      color: errorCount > 0
                          ? colors.tintFill(colors.destructive)
                          : colors.background,
                      onTap: () =>
                          _openLogsModal(initialChannelId: 'subtask-${st.id}'),
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 2,
                        ),
                        decoration: BoxDecoration(
                          borderRadius: AppRadii.radiusSm,
                          border: Border.all(
                            color: errorCount > 0
                                ? colors.tintBorder(colors.destructive)
                                : colors.hairline,
                          ),
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(
                              Icons.terminal_outlined,
                              size: 11,
                              color: errorCount > 0
                                  ? colors.toneTextColor(AppTone.destructive)
                                  : colors.mutedForeground,
                            ),
                            if (logCount > 0) ...[
                              const SizedBox(width: 3),
                              Text(
                                '$logCount',
                                style: AppTypography.monoStyle(
                                  12.0,
                                  color: errorCount > 0
                                      ? colors.toneTextColor(
                                          AppTone.destructive,
                                        )
                                      : colors.mutedForeground,
                                ),
                              ),
                            ],
                          ],
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
            if (isFailed &&
                st.handoffNote != null &&
                st.handoffNote!.trim().isNotEmpty) ...[
              const SizedBox(height: 6),
              Padding(
                padding: const EdgeInsets.only(left: 46),
                child: TapSurface(
                  borderRadius: BorderRadius.circular(6),
                  color: colors.tintFill(colors.destructive),
                  onTap: () => _openSubtaskModal(st.id),
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 5,
                    ),
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(6),
                      border: Border.all(
                        color: colors.tintBorder(colors.destructive),
                      ),
                    ),
                    child: Text(
                      st.handoffNote!.trim(),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.5,
                        color: colors.toneTextColor(AppTone.destructive),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ],
        ),
      ),
    );

    return Draggable<String>(
      data: st.id,
      axis: Axis.vertical,
      feedback: Material(
        elevation: 6,
        color: colors.card,
        borderRadius: BorderRadius.circular(8),
        child: Container(
          width: 360,
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: colors.info),
          ),
          child: Text(
            st.title,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 13.5,
              fontWeight: FontWeight.w600,
              color: colors.foregroundStrong,
            ),
          ),
        ),
      ),
      childWhenDragging: Opacity(opacity: 0.3, child: card),
      child: card,
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final cr = _detail?.changeRequest ?? widget.initialCr;
    final subtasks = _detail?.subtasks ?? cr.subtasks;
    final jobs = _detail?.jobs ?? const [];
    final logs = _detail?.logs ?? const [];
    final history = _detail?.history ?? const [];
    final isDone = cr.status == 'applied' || cr.status == 'cancelled';
    final hasFailedSubtask = subtasks.any((s) => s.status == 'failed');
    final anyRunning =
        cr.status == 'in_progress' || subtasks.any((s) => s.status == 'running');
    final doneCount = subtasks.where((s) => s.status == 'completed').length;
    final issueKey = cr.issueKey.trim().isNotEmpty
        ? cr.issueKey.trim()
        : widget.fallbackIssueKey;
    final activeColId =
        cr.columnId != null && widget.columns.any((c) => c.id == cr.columnId)
        ? cr.columnId!
        : switch (cr.status) {
            'queued' => 'todo',
            'in_progress' || 'paused' => 'in_progress',
            'in_review' => 'in_review',
            'applied' || 'cancelled' => 'done',
            _ => 'backlog',
          };
    final columnLabel = columnLabelForCrStatus(
      cr.status,
      columnId: cr.columnId,
      columns: widget.columns,
    );
    final priorityOpt = StudioIssuePriorityOption.fromId(cr.priority);
    final hasVitals =
        subtasks.isNotEmpty ||
        cr.totalCostUsd > 0 ||
        cr.commits.isNotEmpty ||
        (cr.commitSha != null && cr.commitSha!.trim().isNotEmpty) ||
        cr.dependsOn.isNotEmpty ||
        cr.ownedPaths.isNotEmpty;

    Widget vitalChip(IconData icon, String text) {
      return Container(
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
        decoration: BoxDecoration(
          color: colors.secondary,
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: colors.hairline),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 10.5, color: colors.mutedForeground),
            const SizedBox(width: 4),
            Text(
              text,
              style: AppTypography.monoStyle(
                12.0,
                color: colors.mutedForeground,
              ),
            ),
          ],
        ),
      );
    }

    return Dialog(
      insetPadding: const EdgeInsets.all(20),
      backgroundColor: colors.background,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 1120, maxHeight: 840),
        child: LayoutBuilder(
          builder: (context, dialogConstraints) {
            final isWide = dialogConstraints.maxWidth >= 700;
            final showVitals = !isWide && hasVitals;
            return Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Container(
                  padding: const EdgeInsets.fromLTRB(20, 10, 12, 11),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border(bottom: BorderSide(color: colors.hairline)),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Expanded(
                            child: Wrap(
                              spacing: 6,
                              runSpacing: 4,
                              crossAxisAlignment: WrapCrossAlignment.center,
                              children: [
                                Tooltip(
                                  message: _copiedIssueKey
                                      ? 'Copied key'
                                      : 'Copy issue key',
                                  child: TapSurface(
                                    borderRadius: AppRadii.radiusXs,
                                    color: colors.secondary,
                                    onTap: () => _copyTextToClipboard(
                                      issueKey,
                                      (v) => _copiedIssueKey = v,
                                    ),
                                    child: Container(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 6,
                                        vertical: 2,
                                      ),
                                      decoration: BoxDecoration(
                                        borderRadius: BorderRadius.circular(4),
                                        border: Border.all(
                                          color: colors.hairline,
                                        ),
                                      ),
                                      child: Row(
                                        mainAxisSize: MainAxisSize.min,
                                        children: [
                                          Text(
                                            issueKey,
                                            style: AppTypography.monoStyle(
                                              13.0,
                                              color: colors.foregroundStrong,
                                            ),
                                          ),
                                          const SizedBox(width: 4),
                                          Icon(
                                            _copiedIssueKey
                                                ? Icons.check
                                                : Icons.copy_outlined,
                                            size: 10.5,
                                            color: _copiedIssueKey
                                                ? colors.success
                                                : colors.mutedForeground,
                                          ),
                                        ],
                                      ),
                                    ),
                                  ),
                                ),
                                Text(
                                  '›',
                                  style: TextStyle(
                                    fontSize: 13.5,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                                Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    Container(
                                      width: 7,
                                      height: 7,
                                      decoration: BoxDecoration(
                                        color: _columnDotColor(
                                          colors,
                                          activeColId,
                                        ),
                                        shape: BoxShape.circle,
                                      ),
                                    ),
                                    const SizedBox(width: 5),
                                    Text(
                                      columnLabel,
                                      style: TextStyle(
                                        fontSize: 13.5,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ],
                                ),
                                StatusBadge(
                                  label: cr.status.replaceAll('_', ' '),
                                  tone: toneForCrStatus(
                                    cr.status,
                                    hasFailedSubtask: hasFailedSubtask,
                                  ),
                                ),
                                if (!isWide)
                                  Container(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 6,
                                      vertical: 2,
                                    ),
                                    decoration: BoxDecoration(
                                      color: colors.secondary,
                                      borderRadius: BorderRadius.circular(4),
                                      border: Border.all(
                                        color: colors.hairline,
                                      ),
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Icon(
                                          priorityIcon(priorityOpt.id),
                                          size: 11,
                                          color: priorityColor(
                                            colors,
                                            priorityOpt.id,
                                          ),
                                        ),
                                        const SizedBox(width: 4),
                                        Text(
                                          priorityOpt.label,
                                          style: TextStyle(
                                            fontSize: 12.5,
                                            fontWeight: FontWeight.w500,
                                            color: colors.foreground,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                if (cr.reviewQueuePosition != null)
                                  StatusBadge(
                                    label: 'Review #${cr.reviewQueuePosition}',
                                    tone: AppTone.info,
                                  )
                                else if (cr.reviewRound > 0)
                                  StatusBadge(
                                    label: 'Round ${cr.reviewRound}',
                                  ),
                                if (anyRunning)
                                  Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      Container(
                                        width: 7,
                                        height: 7,
                                        decoration: BoxDecoration(
                                          color: colors.info,
                                          shape: BoxShape.circle,
                                        ),
                                      ),
                                      const SizedBox(width: 4),
                                      Text(
                                        'Live',
                                        style: TextStyle(
                                          fontSize: 13.0,
                                          fontWeight: FontWeight.w600,
                                          color: colors.toneTextColor(
                                            AppTone.info,
                                          ),
                                        ),
                                      ),
                                    ],
                                  ),
                              ],
                            ),
                          ),
                          const SizedBox(width: 8),
                          IconButton(
                            tooltip: 'Refresh ticket details',
                            visualDensity: VisualDensity.compact,
                            onPressed: _loading
                                ? null
                                : () => unawaited(_loadDetail()),
                            icon: const Icon(Icons.refresh, size: 17),
                          ),
                          IconButton(
                            tooltip: 'Close',
                            visualDensity: VisualDensity.compact,
                            onPressed: () => Navigator.of(context).pop(),
                            icon: const Icon(Icons.close, size: 17),
                          ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      if (_editingTitle)
                        Row(
                          children: [
                            Expanded(
                              child: SizedBox(
                                height: 36,
                                child: TextField(
                                  key: Key(
                                    'studio-detail-title-input-${cr.id}',
                                  ),
                                  controller: _titleCtrl,
                                  autofocus: true,
                                  style: TextStyle(
                                    fontSize: 18.0,
                                    fontWeight: FontWeight.w600,
                                    color: colors.foregroundStrong,
                                  ),
                                  onSubmitted: (v) {
                                    final t = v.trim();
                                    if (t.isNotEmpty) {
                                      unawaited(_patchCr(title: t));
                                    }
                                  },
                                  decoration: boardInputDecoration(
                                    colors,
                                    height: 36,
                                    fillColor: colors.background,
                                    contentPadding: const EdgeInsets.symmetric(
                                      horizontal: 10,
                                      vertical: 7,
                                    ),
                                  ),
                                ),
                              ),
                            ),
                            IconButton(
                              icon: const Icon(Icons.check, size: 18),
                              onPressed: () {
                                final t = _titleCtrl.text.trim();
                                if (t.isNotEmpty) {
                                  unawaited(_patchCr(title: t));
                                }
                              },
                            ),
                          ],
                        )
                      else
                        TapSurface(
                          borderRadius: AppRadii.radiusXs,
                          onTap: () {
                            _titleCtrl.text = cr.title;
                            setState(() => _editingTitle = true);
                          },
                          child: Padding(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 2,
                              vertical: 1,
                            ),
                            child: Row(
                              children: [
                                Expanded(
                                  child: Text(
                                    cr.title,
                                    style: TextStyle(
                                      fontSize: 18.0,
                                      fontWeight: FontWeight.w600,
                                      height: 1.25,
                                      color: colors.foregroundStrong,
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 6),
                                Icon(
                                  Icons.edit_outlined,
                                  size: 13.5,
                                  color: colors.mutedForeground.withValues(
                                    alpha: 0.55,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      if (showVitals) ...[
                        const SizedBox(height: 6),
                        Wrap(
                          spacing: 6,
                          runSpacing: 4,
                          children: [
                            if (!isWide && subtasks.isNotEmpty)
                              vitalChip(
                                Icons.task_alt,
                                '$doneCount/${subtasks.length} steps',
                              ),
                            if (!isWide && cr.totalCostUsd > 0)
                              vitalChip(
                                Icons.payments_outlined,
                                '\$${cr.totalCostUsd.toStringAsFixed(2)}',
                              ),
                            if (!isWide && cr.commits.length > 1)
                              vitalChip(
                                Icons.commit,
                                '${cr.commits.length} commits',
                              )
                            else if (!isWide && cr.commits.length == 1)
                              vitalChip(Icons.commit, cr.commits.first.shortSha)
                            else if (!isWide &&
                                cr.commitSha != null &&
                                cr.commitSha!.trim().isNotEmpty)
                              vitalChip(
                                Icons.commit,
                                cr.commitSha!.trim().length > 7
                                    ? cr.commitSha!.trim().substring(0, 7)
                                    : cr.commitSha!.trim(),
                              ),
                            if (cr.dependsOn.isNotEmpty)
                              vitalChip(
                                Icons.link,
                                '${cr.dependsOn.length} deps',
                              ),
                            if (cr.ownedPaths.isNotEmpty)
                              vitalChip(
                                Icons.folder_outlined,
                                '${cr.ownedPaths.length} paths',
                              ),
                          ],
                        ),
                      ],
                    ],
                  ),
                ),
                Flexible(
                  child: isWide
                      ? Row(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            Expanded(
                              child: Scrollbar(
                                controller: _mainScrollCtrl,
                                thumbVisibility: true,
                                child: SingleChildScrollView(
                                  controller: _mainScrollCtrl,
                                  primary: false,
                                  child: _buildMainContent(
                                    colors,
                                    cr,
                                    subtasks,
                                    jobs,
                                    logs,
                                    history,
                                    hasFailedSubtask,
                                  ),
                                ),
                              ),
                            ),
                            VerticalDivider(width: 1, color: colors.hairline),
                            SizedBox(
                              width: 268,
                              child: SingleChildScrollView(
                                primary: false,
                                child: _buildSidebar(
                                  colors,
                                  cr,
                                  subtasks,
                                  isDone,
                                ),
                              ),
                            ),
                          ],
                        )
                      : SingleChildScrollView(
                          primary: false,
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              _buildMainContent(
                                colors,
                                cr,
                                subtasks,
                                jobs,
                                logs,
                                history,
                                hasFailedSubtask,
                              ),
                              Divider(height: 1, color: colors.hairline),
                              _buildSidebar(
                                colors,
                                cr,
                                subtasks,
                                isDone,
                              ),
                            ],
                          ),
                        ),
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}
