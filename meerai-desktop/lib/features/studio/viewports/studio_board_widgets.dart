import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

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
      .split(RegExp(r'\s+'))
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
              decoration: const InputDecoration(
                labelText: 'Title',
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 8),
            TextField(
              controller: _descCtrl,
              maxLines: 2,
              decoration: const InputDecoration(
                labelText: 'Description',
                border: OutlineInputBorder(),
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
    this.knownAssignees = const [],
  });

  final StudioApiClient client;
  final String projectId;
  final List<StudioMilestoneInfo> milestones;
  final String? initialMilestoneId;
  final String? initialColumnId;
  final List<String> knownAssignees;

  @override
  State<CreateCrDialog> createState() => _CreateCrDialogState();
}

class _CreateCrDialogState extends State<CreateCrDialog> {
  final _titleCtrl = TextEditingController();
  final _briefCtrl = TextEditingController();
  final _assigneeCtrl = TextEditingController();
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
    _assigneeCtrl.dispose();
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
    final assignee = _assigneeCtrl.text.trim();
    try {
      await widget.client.createChangeRequest(
        widget.projectId,
        title: title,
        brief: _briefCtrl.text.trim(),
        milestoneId: _milestoneId,
        status: status,
        priority: _priority,
        assignee: assignee.isEmpty ? null : assignee,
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
              decoration: const InputDecoration(
                labelText: 'Title',
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 8),
            TextField(
              controller: _briefCtrl,
              maxLines: 3,
              decoration: const InputDecoration(
                labelText: 'Description / Goals',
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 10),
            Row(
              children: [
                Expanded(
                  child: DropdownButtonFormField<String>(
                    initialValue: _priority,
                    decoration: const InputDecoration(
                      labelText: 'Priority',
                      isDense: true,
                      border: OutlineInputBorder(),
                    ),
                    items: [
                      for (final opt in StudioIssuePriorityOption.values)
                        DropdownMenuItem(
                          value: opt.id,
                          child: Text(opt.label),
                        ),
                    ],
                    onChanged: (v) {
                      if (v != null) setState(() => _priority = v);
                    },
                  ),
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: TextField(
                    controller: _assigneeCtrl,
                    decoration: const InputDecoration(
                      labelText: 'Assignee',
                      hintText: 'e.g. Alex Chen',
                      isDense: true,
                      border: OutlineInputBorder(),
                    ),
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
          decoration: const InputDecoration(
            labelText: 'Column name',
            border: OutlineInputBorder(),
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
    return AlertDialog(
      title: const Text('Request Changes'),
      content: TextField(
        controller: _ctrl,
        maxLines: 3,
        autofocus: true,
        decoration: const InputDecoration(
          labelText: 'Feedback',
          border: OutlineInputBorder(),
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
    required this.knownAssignees,
    required this.fallbackIssueKey,
    required this.onShowDiff,
    required this.onApply,
    required this.onStop,
    required this.onContinue,
    required this.onRevert,
    required this.onRetrySubtask,
    required this.onRequestChanges,
    required this.onChanged,
  });

  final StudioApiClient client;
  final String projectId;
  final StudioChangeRequestInfo initialCr;
  final List<StudioBoardColumnInfo> columns;
  final List<String> knownAssignees;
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
  final VoidCallback onChanged;

  @override
  State<CrDetailDialog> createState() => _CrDetailDialogState();
}

class _CrDetailDialogState extends State<CrDetailDialog> {
  final _steerCtrl = TextEditingController();
  final _guidanceCtrl = TextEditingController();
  final _titleCtrl = TextEditingController();
  final _briefCtrl = TextEditingController();
  final _assigneeCtrl = TextEditingController();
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
    _assigneeCtrl.text = widget.initialCr.assignee ?? '';
    unawaited(_loadDetail());
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _steerCtrl.dispose();
    _guidanceCtrl.dispose();
    _titleCtrl.dispose();
    _briefCtrl.dispose();
    _assigneeCtrl.dispose();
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
        _assigneeCtrl.text = fetched.changeRequest.assignee ?? '';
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
        );
        _editingTitle = false;
        _editingBrief = false;
      });
      widget.onChanged();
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
        );
      });
      widget.onChanged();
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
        );
      });
      widget.onChanged();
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
        );
      });
      widget.onChanged();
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

    return Padding(
      padding: const EdgeInsets.all(14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            'DETAILS',
            style: TextStyle(
              fontSize: 10.5,
              fontWeight: FontWeight.w700,
              letterSpacing: 0.6,
              color: colors.mutedForeground,
            ),
          ),
          const SizedBox(height: 10),
          _sidebarMetaRow(
            colors,
            'Status',
            DropdownButtonFormField<String>(
              key: Key('studio-detail-status-select-${cr.id}'),
              initialValue: activeColId,
              isExpanded: true,
              decoration: const InputDecoration(
                isDense: true,
                contentPadding: EdgeInsets.symmetric(
                  horizontal: 8,
                  vertical: 8,
                ),
                border: OutlineInputBorder(),
              ),
              items: [
                for (final col in widget.columns)
                  DropdownMenuItem(
                    value: col.id,
                    child: Text(
                      col.label,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(fontSize: 12),
                    ),
                  ),
              ],
              onChanged: _busy
                  ? null
                  : (colId) {
                      if (colId == null || colId == activeColId) return;
                      if (StudioBoardColumnInfo.builtInIds.contains(colId)) {
                        final status = switch (colId) {
                          'todo' => 'queued',
                          'in_progress' => 'in_progress',
                          'in_review' => 'in_review',
                          'done' => 'applied',
                          _ => 'planned',
                        };
                        unawaited(_patchCr(status: status, columnId: ''));
                      } else {
                        unawaited(_patchCr(columnId: colId));
                      }
                    },
            ),
          ),
          _sidebarMetaRow(
            colors,
            'Priority',
            DropdownButtonFormField<String>(
              key: Key('studio-detail-priority-select-${cr.id}'),
              initialValue: StudioIssuePriorityOption.fromId(cr.priority).id,
              isExpanded: true,
              decoration: const InputDecoration(
                isDense: true,
                contentPadding: EdgeInsets.symmetric(
                  horizontal: 8,
                  vertical: 8,
                ),
                border: OutlineInputBorder(),
              ),
              items: [
                for (final opt in StudioIssuePriorityOption.values)
                  DropdownMenuItem(
                    value: opt.id,
                    child: Row(
                      children: [
                        Icon(
                          priorityIcon(opt.id),
                          size: 14,
                          color: priorityColor(colors, opt.id),
                        ),
                        const SizedBox(width: 6),
                        Text(opt.label, style: const TextStyle(fontSize: 12)),
                      ],
                    ),
                  ),
              ],
              onChanged: _busy
                  ? null
                  : (p) {
                      if (p != null && p != cr.priority) {
                        unawaited(_patchCr(priority: p));
                      }
                    },
            ),
          ),
          _sidebarMetaRow(
            colors,
            'Assignee',
            Row(
              children: [
                AssigneeAvatar(assignee: cr.assignee, size: 22),
                const SizedBox(width: 6),
                Expanded(
                  child: TextField(
                    key: Key('studio-detail-assignee-input-${cr.id}'),
                    controller: _assigneeCtrl,
                    style: const TextStyle(fontSize: 12),
                    decoration: const InputDecoration(
                      isDense: true,
                      hintText: 'Unassigned',
                      contentPadding: EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 8,
                      ),
                      border: OutlineInputBorder(),
                    ),
                    onSubmitted: (v) => unawaited(_patchCr(assignee: v.trim())),
                  ),
                ),
                IconButton(
                  key: Key('studio-detail-assignee-save-${cr.id}'),
                  tooltip: 'Save assignee',
                  visualDensity: VisualDensity.compact,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints.tightFor(
                    width: 26,
                    height: 26,
                  ),
                  onPressed: _busy
                      ? null
                      : () => unawaited(
                          _patchCr(assignee: _assigneeCtrl.text.trim()),
                        ),
                  icon: const Icon(Icons.check, size: 15),
                ),
              ],
            ),
          ),
          _sidebarMetaRow(
            colors,
            'Mode',
            StatusBadge(
              label: cr.executionMode == 'git_worktree'
                  ? 'Worktree'
                  : 'Checkpoint',
            ),
          ),
          if (subtasks.isNotEmpty)
            _sidebarMetaRow(
              colors,
              'Subtasks',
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
          const SizedBox(height: 10),
          Divider(height: 1, color: colors.hairline),
          const SizedBox(height: 12),
          Text(
            'ACTIONS',
            style: TextStyle(
              fontSize: 10.5,
              fontWeight: FontWeight.w700,
              letterSpacing: 0.6,
              color: colors.mutedForeground,
            ),
          ),
          const SizedBox(height: 8),
          if (!isDone) ...[
            if (cr.status == 'in_progress')
              OutlinedButton.icon(
                key: Key('studio-cr-detail-stop-${cr.id}'),
                onPressed: _busy
                    ? null
                    : () async {
                        await widget.onStop(cr);
                        await _loadDetail(silent: true);
                      },
                icon: const Icon(Icons.pause_outlined, size: 15),
                label: const Text('Stop'),
              )
            else if (cr.status == 'paused' ||
                cr.status == 'changes_requested')
              FilledButton.icon(
                key: Key('studio-cr-detail-continue-${cr.id}'),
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
                label: const Text('Continue'),
              )
            else
              FilledButton.icon(
                key: Key('studio-cr-detail-parallel-${cr.id}'),
                onPressed: _busy
                    ? null
                    : () => unawaited(_runSchedule('parallel')),
                icon: const Icon(Icons.bolt, size: 15),
                label: const Text('Run Now (Parallel)'),
              ),
            const SizedBox(height: 6),
            if (cr.status != 'in_progress') ...[
              OutlinedButton.icon(
                key: Key('studio-cr-detail-queue-${cr.id}'),
                onPressed: _busy ? null : () => unawaited(_runSchedule('queue')),
                icon: const Icon(Icons.schedule, size: 15),
                label: const Text('Queue in To Do'),
              ),
              const SizedBox(height: 6),
            ],
            OutlinedButton.icon(
              onPressed: () => unawaited(widget.onShowDiff(cr)),
              icon: const Icon(Icons.difference_outlined, size: 15),
              label: const Text('Diff'),
            ),
            const SizedBox(height: 6),
            if (cr.status == 'in_progress' || cr.status == 'in_review') ...[
              FilledButton.tonalIcon(
                onPressed: () async {
                  await widget.onApply(cr);
                  await _loadDetail(silent: true);
                },
                icon: const Icon(Icons.check, size: 15),
                label: const Text('Apply'),
              ),
              const SizedBox(height: 6),
              TextButton.icon(
                onPressed: () async {
                  await widget.onRequestChanges(cr);
                  await _loadDetail(silent: true);
                },
                icon: const Icon(Icons.rate_review_outlined, size: 15),
                label: const Text('Request Changes'),
              ),
              const SizedBox(height: 6),
            ],
            if (cr.baseCheckpointId != null ||
                cr.worktreePath != null ||
                cr.status == 'paused' ||
                cr.status == 'in_review') ...[
              TextButton.icon(
                key: Key('studio-cr-detail-revert-${cr.id}'),
                style: TextButton.styleFrom(
                  foregroundColor: colors.toneTextColor(AppTone.destructive),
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
              const SizedBox(height: 6),
            ],
          ] else ...[
            OutlinedButton.icon(
              onPressed: () => unawaited(widget.onShowDiff(cr)),
              icon: const Icon(Icons.difference_outlined, size: 15),
              label: const Text('Diff'),
            ),
            const SizedBox(height: 6),
          ],
          const SizedBox(height: 8),
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
    );
  }

  Widget _buildMainContent(
    AppColors colors,
    StudioChangeRequestInfo cr,
    List<StudioCrSubtaskInfo> subtasks,
    List<StudioCrLogEntryInfo> logs,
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
    final showGuidanceInput =
        cr.status == 'paused' ||
        cr.status == 'changes_requested' ||
        hasFailedSubtask;

    return Padding(
      padding: const EdgeInsets.all(16),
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
            const SizedBox(height: 12),
          ],
          if (cr.status == 'in_progress') ...[
            Row(
              children: [
                Expanded(
                  child: TextField(
                    key: const Key('studio-cr-steer-input'),
                    controller: _steerCtrl,
                    decoration: const InputDecoration(
                      isDense: true,
                      hintText:
                          'Steer active worker mid-turn (e.g. keep existing API shape)…',
                      border: OutlineInputBorder(),
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                FilledButton.tonal(
                  key: const Key('studio-cr-steer-btn'),
                  onPressed: _busy ? null : () => unawaited(_steerActive()),
                  child: const Text('Steer'),
                ),
              ],
            ),
            const SizedBox(height: 12),
          ],
          if (showGuidanceInput) ...[
            TextField(
              key: const Key('studio-cr-continue-guidance'),
              controller: _guidanceCtrl,
              decoration: const InputDecoration(
                isDense: true,
                hintText: 'Optional guidance before Continue or Retry…',
                border: OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 14),
          ],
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
                  maxLines: 5,
                  autofocus: true,
                  decoration: const InputDecoration(
                    hintText: 'Describe this task…',
                    border: OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 6),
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
            InkWell(
              borderRadius: BorderRadius.circular(8),
              onTap: () {
                _briefCtrl.text = cr.brief;
                setState(() => _editingBrief = true);
              },
              child: Container(
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: colors.muted.withValues(alpha: 0.35),
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(color: colors.hairline),
                ),
                child: cr.brief.isEmpty
                    ? Text(
                        'Add a description…',
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.mutedForeground,
                        ),
                      )
                    : SelectableText(
                        cr.brief,
                        style: TextStyle(
                          fontSize: 12.5,
                          height: 1.45,
                          color: colors.foreground,
                        ),
                      ),
              ),
            ),
          const SizedBox(height: 16),
          if (cr.acceptanceCriteria.isNotEmpty) ...[
            _sectionHeader(
              colors,
              Icons.checklist,
              'Acceptance Criteria (${cr.acceptanceCriteria.length})',
            ),
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.muted.withValues(alpha: 0.28),
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: colors.hairline),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final item in cr.acceptanceCriteria)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 3),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Padding(
                            padding: const EdgeInsets.only(top: 2, right: 8),
                            child: Icon(
                              Icons.check_box_outline_blank,
                              size: 14,
                              color: colors.mutedForeground,
                            ),
                          ),
                          Expanded(
                            child: SelectableText(
                              item,
                              style: TextStyle(
                                fontSize: 12,
                                height: 1.4,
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
            const SizedBox(height: 16),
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
                minHeight: 6,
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
                  height: active ? 10 : 2,
                  margin: const EdgeInsets.symmetric(vertical: 2),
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
          const SizedBox(height: 6),
          Row(
            children: [
              Expanded(
                child: TextField(
                  key: const Key('studio-detail-add-subtask-input'),
                  controller: _addSubtaskCtrl,
                  style: const TextStyle(fontSize: 12),
                  onSubmitted: (_) => unawaited(_addSubtask()),
                  decoration: const InputDecoration(
                    isDense: true,
                    hintText: 'Add a subtask…',
                    contentPadding: EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 9,
                    ),
                    border: OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              FilledButton.tonalIcon(
                key: const Key('studio-detail-add-subtask-btn'),
                onPressed: _busy ? null : () => unawaited(_addSubtask()),
                icon: const Icon(Icons.add, size: 15),
                label: const Text('Add'),
              ),
            ],
          ),
          const SizedBox(height: 14),
          _sectionHeader(
            colors,
            Icons.history,
            'Activity & Logs (${logs.length})',
          ),
          const SizedBox(height: 8),
          Container(
            key: const Key('studio-cr-detail-logs'),
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              color: colors.background,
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

    final card = Container(
      key: Key('studio-cr-subtask-row-${st.id}'),
      margin: const EdgeInsets.only(bottom: 4),
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: isFailed
            ? colors.tintFill(colors.destructive).withValues(alpha: 0.4)
            : colors.muted.withValues(alpha: 0.35),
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
                color: colors.mutedForeground.withValues(alpha: 0.65),
              ),
              const SizedBox(width: 4),
              InkWell(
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
                            child: TextField(
                              controller: _editSubtaskCtrl,
                              autofocus: true,
                              style: const TextStyle(fontSize: 12),
                              onSubmitted: (v) {
                                final t = v.trim();
                                if (t.isNotEmpty) {
                                  unawaited(_updateSubtask(st, title: t));
                                }
                              },
                              decoration: const InputDecoration(
                                isDense: true,
                                contentPadding: EdgeInsets.symmetric(
                                  horizontal: 8,
                                  vertical: 6,
                                ),
                                border: OutlineInputBorder(),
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
                    : Wrap(
                        spacing: 6,
                        runSpacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(
                            st.title,
                            style: TextStyle(
                              fontSize: 12.5,
                              fontWeight: FontWeight.w600,
                              color: st.status == 'completed'
                                  ? colors.mutedForeground
                                  : colors.foregroundStrong,
                              decoration: st.status == 'completed'
                                  ? TextDecoration.lineThrough
                                  : null,
                            ),
                          ),
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 6,
                              vertical: 1.5,
                            ),
                            decoration: BoxDecoration(
                              color: colors.secondary,
                              borderRadius: BorderRadius.circular(4),
                            ),
                            child: Text(
                              st.roleId,
                              style: TextStyle(
                                fontSize: 10.5,
                                fontWeight: FontWeight.w500,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ),
                          if (blockedDeps.isNotEmpty)
                            StatusBadge(
                              label: 'Waiting on: ${blockedDeps.join(', ')}',
                              tone: AppTone.warning,
                            ),
                          if (st.costUsd > 0)
                            StatusBadge(
                              label: '\$${st.costUsd.toStringAsFixed(2)}',
                            ),
                        ],
                      ),
              ),
              if (!isEditing) ...[
                const SizedBox(width: 4),
                DropdownButtonHideUnderline(
                  child: DropdownButton<String>(
                    key: Key('studio-detail-subtask-status-${st.id}'),
                    value: miniStatusValue,
                    isDense: true,
                    style: TextStyle(fontSize: 10.5, color: colors.foreground),
                    items: const [
                      DropdownMenuItem(value: 'pending', child: Text('To Do')),
                      DropdownMenuItem(
                        value: 'running',
                        child: Text('In Progress'),
                      ),
                      DropdownMenuItem(value: 'completed', child: Text('Done')),
                    ],
                    onChanged: _busy
                        ? null
                        : (v) {
                            if (v != null && v != st.status) {
                              unawaited(_updateSubtask(st, status: v));
                            }
                          },
                  ),
                ),
                IconButton(
                  key: Key('studio-detail-subtask-edit-${st.id}'),
                  tooltip: 'Edit subtask',
                  visualDensity: VisualDensity.compact,
                  padding: EdgeInsets.zero,
                  constraints: const BoxConstraints.tightFor(
                    width: 22,
                    height: 22,
                  ),
                  icon: Icon(
                    Icons.edit_outlined,
                    size: 13,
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
                    width: 22,
                    height: 22,
                  ),
                  icon: Icon(
                    Icons.delete_outline,
                    size: 13,
                    color: colors.mutedForeground,
                  ),
                  onPressed: _busy ? null : () => unawaited(_deleteSubtask(st)),
                ),
              ],
            ],
          ),
          if (canRetry || canRunPending) ...[
            const SizedBox(height: 6),
            Align(
              alignment: Alignment.centerRight,
              child: canRetry
                  ? OutlinedButton.icon(
                      key: Key('studio-cr-subtask-retry-${st.id}'),
                      style: OutlinedButton.styleFrom(
                        visualDensity: VisualDensity.compact,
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
                      icon: const Icon(Icons.refresh, size: 14),
                      label: const Text(
                        'Retry',
                        style: TextStyle(fontSize: 11.5),
                      ),
                    )
                  : OutlinedButton.icon(
                      key: Key('studio-cr-subtask-run-${st.id}'),
                      style: OutlinedButton.styleFrom(
                        visualDensity: VisualDensity.compact,
                      ),
                      onPressed: _busy
                          ? null
                          : () => unawaited(_retryOne(cr, st)),
                      icon: const Icon(Icons.play_arrow, size: 14),
                      label: const Text(
                        'Run',
                        style: TextStyle(fontSize: 11.5),
                      ),
                    ),
            ),
          ],
          if (st.handoffNote != null && st.handoffNote!.trim().isNotEmpty) ...[
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(8),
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
          ],
          if (st.outputPaths.isNotEmpty) ...[
            const SizedBox(height: 6),
            Wrap(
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
    final isDone = cr.status == 'applied' || cr.status == 'cancelled';
    final hasFailedSubtask = subtasks.any((s) => s.status == 'failed');
    final issueKey = cr.issueKey.trim().isNotEmpty
        ? cr.issueKey.trim()
        : widget.fallbackIssueKey;

    return Dialog(
      insetPadding: const EdgeInsets.all(24),
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(12),
        side: BorderSide(color: colors.hairline),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 960, maxHeight: 720),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(
              padding: const EdgeInsets.fromLTRB(16, 14, 12, 12),
              decoration: BoxDecoration(
                color: colors.card,
                border: Border(bottom: BorderSide(color: colors.hairline)),
              ),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Padding(
                    padding: const EdgeInsets.only(top: 3, right: 10),
                    child: Container(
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
                  ),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        if (_editingTitle)
                          Row(
                            children: [
                              Expanded(
                                child: TextField(
                                  key: Key('studio-detail-title-input-${cr.id}'),
                                  controller: _titleCtrl,
                                  autofocus: true,
                                  onSubmitted: (v) {
                                    final t = v.trim();
                                    if (t.isNotEmpty) {
                                      unawaited(_patchCr(title: t));
                                    }
                                  },
                                  decoration: const InputDecoration(
                                    isDense: true,
                                    border: OutlineInputBorder(),
                                  ),
                                ),
                              ),
                              IconButton(
                                icon: const Icon(Icons.check, size: 16),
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
                          InkWell(
                            borderRadius: BorderRadius.circular(4),
                            onTap: () {
                              _titleCtrl.text = cr.title;
                              setState(() => _editingTitle = true);
                            },
                            child: Text(
                              cr.title,
                              style: TextStyle(
                                fontSize: 15.5,
                                fontWeight: FontWeight.w600,
                                color: colors.foregroundStrong,
                              ),
                            ),
                          ),
                        const SizedBox(height: 5),
                        Wrap(
                          spacing: 6,
                          runSpacing: 4,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          children: [
                            Text(
                              'in ${columnLabelForCrStatus(cr.status, columnId: cr.columnId, columns: widget.columns)}',
                              style: TextStyle(
                                fontSize: 11.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                            PriorityBadge(priority: cr.priority),
                            StatusBadge(
                              label: cr.status.replaceAll('_', ' '),
                              tone: toneForCrStatus(
                                cr.status,
                                hasFailedSubtask: hasFailedSubtask,
                              ),
                            ),
                            StatusBadge(
                              label: cr.executionMode == 'git_worktree'
                                  ? 'Worktree'
                                  : 'Checkpoint',
                            ),
                          ],
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    tooltip: 'Refresh ticket details',
                    onPressed: _loading ? null : () => unawaited(_loadDetail()),
                    icon: const Icon(Icons.refresh, size: 18),
                  ),
                  IconButton(
                    tooltip: 'Close',
                    onPressed: () => Navigator.of(context).pop(),
                    icon: const Icon(Icons.close, size: 18),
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
                  if (constraints.maxWidth >= 680) {
                    return Row(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Expanded(child: main),
                        VerticalDivider(width: 1, color: colors.hairline),
                        SizedBox(width: 228, child: sidebar),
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
