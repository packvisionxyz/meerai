import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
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
    hintStyle: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
    labelStyle: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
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
  return 'KAN-${101 + fallbackIndex}';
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
                  fontSize: 10,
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
    'queued' || 'paused' => 'todo',
    'in_progress' => 'in_progress',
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
  String _mode = 'checkpoint_direct';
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
        executionMode: _mode,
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
            Wrap(
              spacing: 8,
              children: [
                ChoiceChip(
                  label: const Text('Checkpoint'),
                  selected: _mode == 'checkpoint_direct',
                  onSelected: (_) =>
                      setState(() => _mode = 'checkpoint_direct'),
                ),
                ChoiceChip(
                  label: const Text('Git Worktree'),
                  selected: _mode == 'git_worktree',
                  onSelected: (_) => setState(() => _mode = 'git_worktree'),
                ),
              ],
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
                      fontSize: 12,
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
                      fontSize: 11.5,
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

  StudioChangeRequestDetailInfo? _detail;
  bool _loading = true;
  bool _busy = false;
  bool _editingTitle = false;
  bool _editingBrief = false;
  String? _editingSubtaskId;
  String? _error;
  Timer? _pollTimer;

  @override
  void initState() {
    super.initState();
    _titleCtrl.text = widget.initialCr.title;
    _briefCtrl.text = widget.initialCr.brief;
    unawaited(_loadDetail());
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _steerCtrl.dispose();
    _guidanceCtrl.dispose();
    _titleCtrl.dispose();
    _briefCtrl.dispose();
    _addSubtaskCtrl.dispose();
    _editSubtaskCtrl.dispose();
    super.dispose();
  }

  void _syncPolling(StudioChangeRequestDetailInfo? detail) {
    final hasActive =
        detail != null &&
        (detail.changeRequest.status == 'in_progress' ||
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

  Future<void> _loadDetail({bool silent = false}) async {
    if (!silent) {
      setState(() {
        _loading = true;
        _error = null;
      });
    }
    try {
      final fetched = await widget.client.getChangeRequestDetail(
        widget.projectId,
        widget.initialCr.id,
      );
      if (!mounted) return;
      setState(() {
        _detail = fetched;
        if (!_editingTitle) _titleCtrl.text = fetched.changeRequest.title;
        if (!_editingBrief) _briefCtrl.text = fetched.changeRequest.brief;
        _loading = false;
      });
      _syncPolling(fetched);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  Future<void> _patchCr({
    String? title,
    String? brief,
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
    try {
      final updated = await widget.client.updateChangeRequest(
        widget.projectId,
        widget.initialCr.id,
        title: title,
        brief: brief,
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
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _addSubtask() async {
    final title = _addSubtaskCtrl.text.trim();
    if (_busy || title.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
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
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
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
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _deleteSubtask(StudioCrSubtaskInfo st) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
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
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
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
    try {
      await widget.client.executeChangeRequest(
        widget.projectId,
        widget.initialCr.id,
        executionMode: (_detail?.changeRequest ?? widget.initialCr).executionMode,
        schedule: schedule,
      );
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _steerActive() async {
    final text = _steerCtrl.text.trim();
    if (_busy || text.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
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
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _retryOne(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    bool freshSession = false,
  }) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final note = _guidanceCtrl.text.trim();
      final ok = await widget.onRetrySubtask(
        cr,
        st,
        prompt: note.isEmpty ? null : note,
        freshSession: freshSession,
      );
      if (ok) {
        _guidanceCtrl.clear();
        await _loadDetail(silent: true);
      }
    } finally {
      if (mounted) setState(() => _busy = false);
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
      if (mounted) setState(() => _busy = false);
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
    try {
      await widget.onMoveToColumn(cr, targetCol);
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  String _formatTime(int ms) {
    if (ms <= 0) return '--:--:--';
    final dt = DateTime.fromMillisecondsSinceEpoch(ms);
    String two(int n) => n.toString().padLeft(2, '0');
    return '${two(dt.hour)}:${two(dt.minute)}:${two(dt.second)}';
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
              fontSize: 13,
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
            style: TextStyle(fontSize: 10.5, color: colors.mutedForeground),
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
      controls.add(
        OutlinedButton.icon(
          key: Key('studio-cr-detail-stop-${cr.id}'),
          style: OutlinedButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: _busy
              ? null
              : () async {
                  await widget.onStop(cr);
                  await _loadDetail(silent: true);
                },
          icon: const Icon(Icons.pause_outlined, size: 14),
          label: const Text('Stop', style: TextStyle(fontSize: 12)),
        ),
      );
      controls.add(
        FilledButton.icon(
          style: FilledButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: _busy
              ? null
              : () async {
                  await widget.onApply(cr);
                  await _loadDetail(silent: true);
                },
          icon: const Icon(Icons.check, size: 14),
          label: const Text('Apply', style: TextStyle(fontSize: 12)),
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
          style: FilledButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: _busy ? null : () => unawaited(_runSchedule('parallel')),
          icon: const Icon(Icons.bolt, size: 14),
          label: const Text('Run Now', style: TextStyle(fontSize: 12)),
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
          style: FilledButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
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
          icon: const Icon(Icons.play_arrow, size: 15),
          label: const Text('Continue', style: TextStyle(fontSize: 12)),
        ),
      );
      showGuidance = true;
    } else if (cr.status == 'in_review') {
      tint = switch (cr.lastReviewVerdict) {
        'approved' => colors.success,
        'changes_requested' => colors.warning,
        'escalated' => colors.destructive,
        _ => colors.primary,
      };
      icon = Icons.verified_outlined;
      heading = switch (cr.lastReviewVerdict) {
        'approved' => 'AI review approved',
        'changes_requested' => 'AI review requested changes',
        'escalated' => 'Escalated for human review',
        _ => 'Ready for your review',
      };
      subtitle = cr.lastReviewSummary != null &&
              cr.lastReviewSummary!.trim().isNotEmpty
          ? cr.lastReviewSummary!.trim()
          : 'Inspect the diff, run AI review, or apply to workspace';
      controls.add(
        OutlinedButton.icon(
          style: OutlinedButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: () => unawaited(widget.onShowDiff(cr)),
          icon: const Icon(Icons.difference_outlined, size: 14),
          label: const Text('Inspect Diff', style: TextStyle(fontSize: 12)),
        ),
      );
      controls.add(
        OutlinedButton.icon(
          key: Key('studio-cr-detail-ai-review-${cr.id}'),
          style: OutlinedButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: _busy
              ? null
              : () async {
                  setState(() => _busy = true);
                  try {
                    await widget.client.triggerChangeRequestReview(
                      widget.projectId,
                      cr.id,
                    );
                    await _loadDetail(silent: true);
                    widget.onChanged();
                  } finally {
                    if (mounted) setState(() => _busy = false);
                  }
                },
          icon: const Icon(Icons.auto_awesome_outlined, size: 14),
          label: const Text('AI Review', style: TextStyle(fontSize: 12)),
        ),
      );
      controls.add(
        OutlinedButton.icon(
          style: OutlinedButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: _busy
              ? null
              : () async {
                  await widget.onApply(cr);
                  await _loadDetail(silent: true);
                },
          icon: const Icon(Icons.check, size: 14),
          label: const Text('Apply', style: TextStyle(fontSize: 12)),
        ),
      );
      controls.add(
        FilledButton.icon(
          key: Key('studio-cr-detail-apply-commit-${cr.id}'),
          style: FilledButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: _busy
              ? null
              : () async {
                  setState(() => _busy = true);
                  try {
                    await widget.client.applyChangeRequest(
                      widget.projectId,
                      cr.id,
                      commit: true,
                    );
                    await _loadDetail(silent: true);
                    widget.onChanged();
                  } finally {
                    if (mounted) setState(() => _busy = false);
                  }
                },
          icon: const Icon(Icons.commit, size: 14),
          label: const Text('Apply & Commit', style: TextStyle(fontSize: 12)),
        ),
      );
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
          style: OutlinedButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: () => unawaited(widget.onShowDiff(cr)),
          icon: const Icon(Icons.difference_outlined, size: 14),
          label: const Text('Inspect Diff', style: TextStyle(fontSize: 12)),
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
          style: OutlinedButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: _busy ? null : () => unawaited(_runSchedule('queue')),
          icon: const Icon(Icons.schedule, size: 14),
          label: const Text('Queue in To Do', style: TextStyle(fontSize: 12)),
        ),
      );
      controls.add(
        FilledButton.icon(
          key: Key('studio-cr-detail-parallel-${cr.id}'),
          style: FilledButton.styleFrom(
            visualDensity: VisualDensity.compact,
          ),
          onPressed: _busy ? null : () => unawaited(_runSchedule('parallel')),
          icon: const Icon(Icons.bolt, size: 14),
          label: const Text('Run Now', style: TextStyle(fontSize: 12)),
        ),
      );
    }

    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.tintFill(tint),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: colors.tintBorder(tint)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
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
                    Text(
                      heading,
                      style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                        color: colors.foregroundStrong,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      subtitle,
                      style: TextStyle(
                        fontSize: 11.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 10),
              Wrap(
                spacing: 6,
                runSpacing: 6,
                alignment: WrapAlignment.end,
                children: controls,
              ),
            ],
          ),
          if (showSteer) ...[
            const SizedBox(height: 10),
            Row(
              children: [
                Expanded(
                  child: SizedBox(
                    height: 34,
                    child: TextField(
                      key: const Key('studio-cr-steer-input'),
                      controller: _steerCtrl,
                      style: TextStyle(fontSize: 12.5, color: colors.foreground),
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
                  child: FilledButton.tonal(
                    key: const Key('studio-cr-steer-btn'),
                    onPressed: _busy ? null : () => unawaited(_steerActive()),
                    child: const Text('Steer'),
                  ),
                ),
              ],
            ),
          ],
          if (showGuidance) ...[
            const SizedBox(height: 10),
            SizedBox(
              height: 34,
              child: TextField(
                key: const Key('studio-cr-continue-guidance'),
                controller: _guidanceCtrl,
                style: TextStyle(fontSize: 12.5, color: colors.foreground),
                decoration: boardInputDecoration(
                  colors,
                  height: 34,
                  fillColor: colors.background,
                  hintText: 'Optional guidance before Continue or Retry…',
                  contentPadding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 8,
                  ),
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildSidebar(
    AppColors colors,
    StudioChangeRequestInfo cr,
    List<StudioCrSubtaskInfo> subtasks,
    bool isDone,
    bool hasFailedSubtask,
  ) {
    final doneCount = subtasks.where((s) => s.status == 'completed').length;
    final activeColId =
        cr.columnId != null && widget.columns.any((c) => c.id == cr.columnId)
        ? cr.columnId!
        : switch (cr.status) {
            'queued' || 'paused' => 'todo',
            'in_progress' => 'in_progress',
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
                fontSize: 10.5,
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
            _sidebarMetaRow(
              colors,
              'Origin',
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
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
                    Text(
                      formatTicketOrigin(cr.origin),
                      style: TextStyle(
                        fontSize: 11.5,
                        fontWeight: FontWeight.w500,
                        color: colors.foregroundStrong,
                      ),
                    ),
                  ],
                ),
              ),
            ),
            _sidebarMetaRow(
              colors,
              'Agents',
              roles.isEmpty
                  ? Text(
                      'Director (default)',
                      style: TextStyle(
                        fontSize: 12,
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
                                    fontSize: 11,
                                    color: colors.foreground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                      ],
                    ),
            ),
            _sidebarMetaRow(
              colors,
              'Isolation',
              Text(
                cr.executionMode == 'git_worktree'
                    ? 'Git Worktree'
                    : 'Checkpoint',
                style: TextStyle(
                  fontSize: 12,
                  fontWeight: FontWeight.w500,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            if (subtasks.isNotEmpty)
              _sidebarMetaRow(
                colors,
                'Progress',
                Text(
                  '$doneCount / ${subtasks.length} completed',
                  style: TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w500,
                    color: colors.foregroundStrong,
                  ),
                ),
              ),
            if (cr.totalCostUsd > 0)
              _sidebarMetaRow(
                colors,
                'Cost',
                Text(
                  '\$${cr.totalCostUsd.toStringAsFixed(2)}',
                  style: TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w500,
                    color: colors.foregroundStrong,
                  ),
                ),
              ),
            const SizedBox(height: 12),
            Divider(height: 1, color: colors.hairline),
            const SizedBox(height: 14),
            Text(
              'ACTIONS',
              style: TextStyle(
                fontSize: 10.5,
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
                  height: 34,
                  child: OutlinedButton.icon(
                    onPressed: () => unawaited(widget.onShowDiff(cr)),
                    icon: const Icon(Icons.difference_outlined, size: 15),
                    label: const Text('Inspect Diff'),
                  ),
                ),
              ),
            if (!isDone &&
                (cr.status == 'in_progress' || cr.status == 'in_review'))
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: SizedBox(
                  height: 34,
                  child: OutlinedButton.icon(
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
                height: 34,
                child: OutlinedButton.icon(
                  key: Key('studio-cr-detail-revert-${cr.id}'),
                  style: OutlinedButton.styleFrom(
                    foregroundColor: colors.toneTextColor(AppTone.destructive),
                    side: BorderSide(
                      color: colors.tintBorder(colors.destructive),
                    ),
                  ),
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
                style: TextStyle(fontSize: 12, color: colors.mutedForeground),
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
                  fontSize: 12,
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
                    label: const Text('Edit', style: TextStyle(fontSize: 11.5)),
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
                    fontSize: 13,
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
                          fontSize: 13,
                          color: colors.mutedForeground,
                        ),
                      )
                    : _InlineFormattedText(
                        text: cr.brief,
                        style: TextStyle(
                          fontSize: 13,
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
                                fontSize: 12.5,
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
            const SizedBox(height: 20),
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
                      fontSize: 11.5,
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
                      style: const TextStyle(fontSize: 11.5),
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
                    style: TextStyle(fontSize: 12.5, color: colors.foreground),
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
          const SizedBox(height: 20),
          _sectionHeader(
            colors,
            Icons.manage_history_outlined,
            'History (${history.length})',
          ),
          const SizedBox(height: 8),
          Container(
            key: const Key('studio-cr-detail-history'),
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: colors.surfaceElevated,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: colors.hairline),
            ),
            child: history.isEmpty
                ? Text(
                    _loading ? 'Loading history…' : 'No history recorded yet.',
                    style: AppTypography.monoStyle(
                      11.5,
                      color: colors.mutedForeground,
                    ),
                  )
                : Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      for (final e in history.reversed)
                        Padding(
                          padding: const EdgeInsets.symmetric(vertical: 3),
                          child: Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                _formatTime(e.timestampMs),
                                style: AppTypography.monoStyle(
                                  10.5,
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
                                  color: colors.secondary,
                                  borderRadius: BorderRadius.circular(4),
                                  border: Border.all(color: colors.hairline),
                                ),
                                child: Text(
                                  e.actor,
                                  style: AppTypography.monoStyle(
                                    10,
                                    color: colors.foregroundStrong,
                                  ),
                                ),
                              ),
                              const SizedBox(width: 6),
                              Text(
                                e.kind.replaceAll('_', ' '),
                                style: AppTypography.monoStyle(
                                  10.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                              const SizedBox(width: 6),
                              Expanded(
                                child: SelectableText(
                                  e.summary,
                                  style: TextStyle(
                                    fontSize: 11.5,
                                    height: 1.35,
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
          const SizedBox(height: 20),
          _sectionHeader(
            colors,
            Icons.history,
            'Activity & Logs (${logs.length})',
          ),
          const SizedBox(height: 8),
          Container(
            key: const Key('studio-cr-detail-logs'),
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: colors.surfaceElevated,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: colors.hairline),
            ),
            child: logs.isEmpty
                ? Text(
                    _loading ? 'Loading logs…' : 'No activity logs yet.',
                    style: AppTypography.monoStyle(
                      11.5,
                      color: colors.mutedForeground,
                    ),
                  )
                : Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      for (final e in logs)
                        Padding(
                          padding: const EdgeInsets.symmetric(vertical: 3),
                          child: Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                _formatTime(e.timestampMs),
                                style: AppTypography.monoStyle(
                                  10.5,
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
                                        .toneColors(toneForLogLevel(e.level))
                                        .$1,
                                  ),
                                  borderRadius: BorderRadius.circular(4),
                                ),
                                child: Text(
                                  e.level,
                                  style: AppTypography.monoStyle(
                                    10,
                                    color: colors.toneTextColor(
                                      toneForLogLevel(e.level),
                                    ),
                                  ),
                                ),
                              ),
                              const SizedBox(width: 6),
                              Text(
                                '${e.source}:',
                                style: AppTypography.monoStyle(
                                  11,
                                  color: colors.foregroundStrong,
                                ),
                              ),
                              const SizedBox(width: 5),
                              Expanded(
                                child: SelectableText(
                                  e.message,
                                  style: AppTypography.monoStyle(11),
                                ),
                              ),
                            ],
                          ),
                        ),
                    ],
                  ),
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
    bool anyRunning,
  ) {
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
      padding: const EdgeInsets.fromLTRB(8, 10, 10, 10),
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
              const SizedBox(width: 8),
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
                                  fontSize: 12.5,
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
                    : Text(
                        st.title,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13,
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
              if (!isEditing) ...[
                const SizedBox(width: 8),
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
                        style: TextStyle(fontSize: 11),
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
                        style: TextStyle(fontSize: 11),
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
                            fontSize: 11,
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
                  onPressed: _busy ? null : () => unawaited(_deleteSubtask(st)),
                ),
              ],
            ],
          ),
          Padding(
            padding: const EdgeInsets.only(left: 46, top: 6),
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
                          fontSize: 10.5,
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
                            fontSize: 10.5,
                            fontWeight: FontWeight.w500,
                            color: colors.toneTextColor(AppTone.warning),
                          ),
                        ),
                      ],
                    ),
                  ),
                if (st.costUsd > 0)
                  StatusBadge(label: '\$${st.costUsd.toStringAsFixed(2)}'),
              ],
            ),
          ),
          if (st.handoffNote != null && st.handoffNote!.trim().isNotEmpty) ...[
            const SizedBox(height: 8),
            Padding(
              padding: const EdgeInsets.only(left: 46),
              child: Container(
                padding: const EdgeInsets.all(9),
                decoration: BoxDecoration(
                  color: isFailed
                      ? colors.tintFill(colors.destructive)
                      : colors.background,
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(
                    color: isFailed
                        ? colors.tintBorder(colors.destructive)
                        : colors.hairline,
                  ),
                ),
                child: SelectableText(
                  st.handoffNote!,
                  style: TextStyle(
                    fontSize: 11.5,
                    height: 1.4,
                    color: isFailed
                        ? colors.toneTextColor(AppTone.destructive)
                        : colors.mutedForeground,
                  ),
                ),
              ),
            ),
          ],
          if (st.outputPaths.isNotEmpty) ...[
            const SizedBox(height: 6),
            Padding(
              padding: const EdgeInsets.only(left: 46),
              child: Wrap(
                spacing: 4,
                runSpacing: 4,
                children: [
                  for (final path in st.outputPaths)
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 2,
                      ),
                      decoration: BoxDecoration(
                        color: colors.background,
                        borderRadius: BorderRadius.circular(4),
                        border: Border.all(color: colors.hairline),
                      ),
                      child: Text(
                        path,
                        style: AppTypography.monoStyle(
                          10.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ],
        ],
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
              fontSize: 12,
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
    final logs = _detail?.logs ?? const [];
    final history = _detail?.history ?? const [];
    final isDone = cr.status == 'applied' || cr.status == 'cancelled';
    final hasFailedSubtask = subtasks.any((s) => s.status == 'failed');
    final issueKey = cr.issueKey.trim().isNotEmpty
        ? cr.issueKey.trim()
        : widget.fallbackIssueKey;
    final columnLabel = columnLabelForCrStatus(
      cr.status,
      columnId: cr.columnId,
      columns: widget.columns,
    );

    return Dialog(
      insetPadding: const EdgeInsets.all(24),
      backgroundColor: colors.background,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 1020, maxHeight: 760),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(
              padding: const EdgeInsets.fromLTRB(20, 12, 12, 14),
              decoration: BoxDecoration(
                color: colors.card,
                border: Border(bottom: BorderSide(color: colors.hairline)),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    children: [
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 2,
                        ),
                        decoration: BoxDecoration(
                          color: colors.secondary,
                          borderRadius: BorderRadius.circular(4),
                          border: Border.all(color: colors.hairline),
                        ),
                        child: Text(
                          issueKey,
                          style: AppTypography.monoStyle(
                            11,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 6),
                        child: Text(
                          '›',
                          style: TextStyle(
                            fontSize: 13,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      Text(
                        columnLabel,
                        style: TextStyle(
                          fontSize: 12,
                          color: colors.mutedForeground,
                        ),
                      ),
                      const SizedBox(width: 8),
                      StatusBadge(
                        label: cr.status.replaceAll('_', ' '),
                        tone: toneForCrStatus(
                          cr.status,
                          hasFailedSubtask: hasFailedSubtask,
                        ),
                      ),
                      const Spacer(),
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
                  const SizedBox(height: 8),
                  if (_editingTitle)
                    Row(
                      children: [
                        Expanded(
                          child: SizedBox(
                            height: 38,
                            child: TextField(
                              key: Key('studio-detail-title-input-${cr.id}'),
                              controller: _titleCtrl,
                              autofocus: true,
                              style: TextStyle(
                                fontSize: 16.5,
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
                                height: 38,
                                fillColor: colors.background,
                                contentPadding: const EdgeInsets.symmetric(
                                  horizontal: 10,
                                  vertical: 8,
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
                        child: Text(
                          cr.title,
                          style: TextStyle(
                            fontSize: 17.5,
                            fontWeight: FontWeight.w600,
                            height: 1.25,
                            color: colors.foregroundStrong,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
            Flexible(
              child: LayoutBuilder(
                builder: (context, constraints) {
                  final main = SingleChildScrollView(
                    child: _buildMainContent(
                      colors,
                      cr,
                      subtasks,
                      logs,
                      history,
                      hasFailedSubtask,
                    ),
                  );
                  final sidebar = SingleChildScrollView(
                    child: _buildSidebar(
                      colors,
                      cr,
                      subtasks,
                      isDone,
                      hasFailedSubtask,
                    ),
                  );
                  if (constraints.maxWidth >= 700) {
                    return Row(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Expanded(child: main),
                        VerticalDivider(width: 1, color: colors.hairline),
                        SizedBox(width: 248, child: sidebar),
                      ],
                    );
                  }
                  return SingleChildScrollView(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        _buildMainContent(
                          colors,
                          cr,
                          subtasks,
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
                          hasFailedSubtask,
                        ),
                      ],
                    ),
                  );
                },
              ),
            ),
          ],
        ),
      ),
    );
  }
}
