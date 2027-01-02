import 'dart:async';
import 'dart:convert';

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
import '../../../ui/shared/provider_model_controls.dart'
    show formatContextWindowShort;
import '../../../ui/shared/workspace_diff_view.dart';
import '../../../ui/widgets/app_banner.dart';
import '../../../ui/widgets/app_selection_area.dart';
import '../../../ui/widgets/app_spinner.dart';
import '../../../ui/widgets/drag_auto_scroller.dart';
import '../../../ui/widgets/field.dart';
import '../../../ui/widgets/markdown_view.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../utils/coalesced_refresh.dart';
import '../../../ui/widgets/search_field.dart';
import '../../../ui/widgets/segmented_control.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/shells.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../../../ui/widgets/transcript.dart' show LiveActivityLine;
import '../studio_history_search_dialog.dart';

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
    constraints: height == null
        ? null
        : BoxConstraints.tightFor(height: height),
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
  const _InlineFormattedText({required this.text, required this.style});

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
    'running' => 'Running',
    'paused' => 'Paused',
    'waiting_approval' => 'Waiting Approval',
    'waiting_question' => 'Waiting Answer',
    'failed' => 'Failed',
    'cancelled' => 'Stopped',
    _ => 'Pending',
  };
}

bool canResetSubtask(StudioChangeRequestInfo cr, StudioCrSubtaskInfo st) {
  return cr.status != 'applied' &&
      (st.status != 'pending' ||
          st.handoffNote != null ||
          st.jobId != null ||
          st.outputPaths.isNotEmpty);
}

bool isSubtaskResumable(StudioCrSubtaskInfo st) {
  return st.status == 'paused' || st.status == 'cancelled';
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
    return parts.first
        .substring(0, parts.first.length >= 2 ? 2 : 1)
        .toUpperCase();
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
  const AssigneeAvatar({super.key, required this.assignee, this.size = 20});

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
    'running' => Icon(Icons.play_circle_filled, size: size, color: colors.info),
    'paused' => Icon(
      Icons.pause_circle_filled,
      size: size,
      color: colors.warning,
    ),
    'waiting_approval' => Icon(
      Icons.shield_outlined,
      size: size,
      color: colors.warning,
    ),
    'waiting_question' => Icon(
      Icons.help_outline,
      size: size,
      color: colors.warning,
    ),
    'failed' => Icon(Icons.error, size: size, color: colors.destructive),
    'cancelled' => Icon(
      Icons.stop_circle_outlined,
      size: size,
      color: colors.mutedForeground,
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
    'blocked' => AppTone.destructive,
    'paused' || 'changes_requested' || 'queued' => AppTone.warning,
    _ => AppTone.neutral,
  };
}

AppTone toneForSubtaskStatus(String status) {
  return switch (status) {
    'completed' => AppTone.success,
    'running' => AppTone.info,
    'paused' || 'waiting_approval' || 'waiting_question' => AppTone.warning,
    'failed' => AppTone.destructive,
    'cancelled' => AppTone.neutral,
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
    'in_progress' || 'paused' || 'changes_requested' => 'in_progress',
    'in_review' => 'in_review',
    'applied' || 'cancelled' => 'done',
    _ => 'backlog',
  };
  for (final col in columns) {
    if (col.id == targetId) return col.label;
  }
  return targetId;
}

class CreateInitiativeDialog extends StatefulWidget {
  const CreateInitiativeDialog({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient client;
  final String projectId;

  @override
  State<CreateInitiativeDialog> createState() => _CreateInitiativeDialogState();
}

class _CreateInitiativeDialogState extends State<CreateInitiativeDialog> {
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
      await widget.client.createInitiative(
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
      title: const Text('New Initiative'),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextField(
              key: const Key('studio-initiative-title-input'),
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
              const SizedBox(height: AppSpacing.sm),
              AppBanner(tone: AppTone.destructive, message: _error!),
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
          key: const Key('studio-initiative-submit-btn'),
          onPressed: _saving ? null : () => unawaited(_submit()),
          child: const Text('Create'),
        ),
      ],
    );
  }
}

class CreateEpicDialog extends StatefulWidget {
  const CreateEpicDialog({
    super.key,
    required this.client,
    required this.projectId,
    required this.initiatives,
    this.initialInitiativeId,
  });

  final StudioApiClient client;
  final String projectId;
  final List<StudioInitiativeInfo> initiatives;
  final String? initialInitiativeId;

  @override
  State<CreateEpicDialog> createState() => _CreateEpicDialogState();
}

class _CreateEpicDialogState extends State<CreateEpicDialog> {
  final _titleCtrl = TextEditingController();
  final _briefCtrl = TextEditingController();
  String? _initiativeId;
  String _priority = 'medium';
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _initiativeId = widget.initialInitiativeId;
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
    try {
      await widget.client.createEpic(
        widget.projectId,
        title: title,
        brief: _briefCtrl.text.trim(),
        initiativeId: _initiativeId,
        priority: _priority,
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
      title: const Text('New Epic'),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const Key('studio-epic-title-input'),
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
              maxLines: 2,
              decoration: boardInputDecoration(
                colors,
                labelText: 'Brief / Scope',
                fillColor: colors.background,
              ),
            ),
            if (widget.initiatives.isNotEmpty) ...[
              const SizedBox(height: 10),
              Select<String>(
                dense: true,
                value: _initiativeId ?? '',
                options: [
                  const SelectOption<String>(
                    value: '',
                    label: 'No Initiative',
                    leading: Icon(Icons.flag_outlined, size: 14),
                  ),
                  for (final ms in widget.initiatives)
                    SelectOption<String>(
                      value: ms.id,
                      label: ms.title,
                      leading: const Icon(Icons.flag_outlined, size: 14),
                    ),
                ],
                onChanged: (v) {
                  setState(
                    () => _initiativeId = (v == null || v.isEmpty) ? null : v,
                  );
                },
              ),
            ],
            const SizedBox(height: 10),
            Select<String>(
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
            if (_error != null) ...[
              const SizedBox(height: AppSpacing.sm),
              AppBanner(tone: AppTone.destructive, message: _error!),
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
          key: const Key('studio-epic-submit-btn'),
          onPressed: _saving ? null : () => unawaited(_submit()),
          child: const Text('Create'),
        ),
      ],
    );
  }
}

class EditEpicDialog extends StatefulWidget {
  const EditEpicDialog({
    super.key,
    required this.client,
    required this.projectId,
    required this.epic,
    required this.initiatives,
  });

  final StudioApiClient client;
  final String projectId;
  final StudioEpicInfo epic;
  final List<StudioInitiativeInfo> initiatives;

  @override
  State<EditEpicDialog> createState() => _EditEpicDialogState();
}

class _EditEpicDialogState extends State<EditEpicDialog> {
  late final TextEditingController _titleCtrl;
  late final TextEditingController _briefCtrl;
  late String? _initiativeId;
  late String _status;
  late String _priority;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _titleCtrl = TextEditingController(text: widget.epic.title);
    _briefCtrl = TextEditingController(text: widget.epic.brief);
    _initiativeId = widget.epic.initiativeId;
    _status = widget.epic.status;
    _priority = widget.epic.priority;
  }

  @override
  void dispose() {
    _titleCtrl.dispose();
    _briefCtrl.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final title = _titleCtrl.text.trim();
    if (title.isEmpty) return;
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.client.updateEpic(
        widget.projectId,
        widget.epic.id,
        title: title,
        brief: _briefCtrl.text.trim(),
        initiativeId: _initiativeId ?? '',
        status: _status,
        priority: _priority,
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

  Future<void> _confirmDelete() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Delete Epic'),
        content: Text(
          'Delete "${widget.epic.title}"? Tickets in this Epic remain on the Board without an Epic.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const Key('studio-epic-delete-confirm-btn'),
            style: FilledButton.styleFrom(
              backgroundColor: AppColors.of(ctx).destructive,
              foregroundColor: AppColors.of(ctx).destructiveForeground,
            ),
            onPressed: () => Navigator.of(ctx).pop(true),
            child: const Text('Delete'),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.client.deleteEpic(widget.projectId, widget.epic.id);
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
      title: const Text('Edit Epic'),
      content: SizedBox(
        width: 420,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const Key('studio-edit-epic-title-input'),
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
              maxLines: 2,
              decoration: boardInputDecoration(
                colors,
                labelText: 'Brief / Scope',
                fillColor: colors.background,
              ),
            ),
            const SizedBox(height: 10),
            Select<String>(
              dropdownKey: const Key('studio-edit-epic-initiative-select'),
              dense: true,
              value: _initiativeId ?? '',
              options: [
                const SelectOption<String>(
                  value: '',
                  label: 'No Initiative',
                  leading: Icon(Icons.flag_outlined, size: 14),
                ),
                for (final ms in widget.initiatives)
                  SelectOption<String>(
                    value: ms.id,
                    label: ms.title,
                    leading: const Icon(Icons.flag_outlined, size: 14),
                  ),
              ],
              onChanged: (v) {
                setState(
                  () => _initiativeId = (v == null || v.isEmpty) ? null : v,
                );
              },
            ),
            const SizedBox(height: 10),
            Row(
              children: [
                Expanded(
                  child: Select<String>(
                    dropdownKey: const Key('studio-edit-epic-status-select'),
                    dense: true,
                    value: _status,
                    options: const [
                      SelectOption<String>(value: 'planned', label: 'Planned'),
                      SelectOption<String>(value: 'active', label: 'Active'),
                      SelectOption<String>(
                        value: 'completed',
                        label: 'Completed',
                      ),
                      SelectOption<String>(
                        value: 'archived',
                        label: 'Archived',
                      ),
                    ],
                    onChanged: (v) {
                      if (v != null) setState(() => _status = v);
                    },
                  ),
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Select<String>(
                    dropdownKey: const Key('studio-edit-epic-priority-select'),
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
              ],
            ),
            if (_error != null) ...[
              const SizedBox(height: AppSpacing.sm),
              AppBanner(tone: AppTone.destructive, message: _error!),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          key: const Key('studio-edit-epic-delete-btn'),
          style: TextButton.styleFrom(foregroundColor: colors.destructive),
          onPressed: _saving ? null : () => unawaited(_confirmDelete()),
          child: const Text('Delete'),
        ),
        const Spacer(),
        TextButton(
          onPressed: _saving ? null : () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('studio-edit-epic-save-btn'),
          onPressed: _saving ? null : () => unawaited(_save()),
          child: const Text('Save'),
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
    required this.initiatives,
    this.epics = const [],
    this.initialInitiativeId,
    this.initialEpicId,
    this.initialColumnId,
    this.availableAgents = const [],
    this.projectRepos = const [],
    this.initialRepoAlias,
  });

  final StudioApiClient client;
  final String projectId;
  final List<StudioInitiativeInfo> initiatives;
  final List<StudioEpicInfo> epics;
  final String? initialInitiativeId;
  final String? initialEpicId;
  final String? initialColumnId;
  final List<({String id, String label})> availableAgents;
  final List<StudioProjectRepoInfo> projectRepos;
  final String? initialRepoAlias;

  @override
  State<CreateCrDialog> createState() => _CreateCrDialogState();
}

class _CreateCrDialogState extends State<CreateCrDialog> {
  final _titleCtrl = TextEditingController();
  final _briefCtrl = TextEditingController();
  String _leadAgent = '';
  String _priority = 'medium';
  String _repoAlias = 'primary';
  String? _initiativeId;
  String? _epicId;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _initiativeId = widget.initialInitiativeId;
    _epicId = widget.initialEpicId;
    if (widget.initialRepoAlias != null &&
        widget.initialRepoAlias!.isNotEmpty) {
      _repoAlias = widget.initialRepoAlias!;
    }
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
        initiativeId: _initiativeId,
        epicId: _epicId,
        repoAlias: _repoAlias == 'primary' ? null : _repoAlias,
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
            if (widget.projectRepos.isNotEmpty) ...[
              const SizedBox(height: 10),
              Select<String>(
                dropdownKey: const Key('studio-cr-repo-select'),
                dense: true,
                value: _repoAlias,
                options: [
                  const SelectOption<String>(
                    value: 'primary',
                    label: 'Repository: primary',
                    leading: Icon(Icons.folder_outlined, size: 14),
                  ),
                  for (final repo in widget.projectRepos)
                    SelectOption<String>(
                      value: repo.alias,
                      label: repo.issueKeyPrefix != null
                          ? 'Repository: ${repo.alias} (${repo.issueKeyPrefix})'
                          : 'Repository: ${repo.alias}',
                      leading: const Icon(Icons.folder_outlined, size: 14),
                    ),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _repoAlias = v);
                },
              ),
            ],
            if (widget.epics.isNotEmpty) ...[
              const SizedBox(height: 10),
              Select<String>(
                dropdownKey: const Key('studio-cr-epic-select'),
                dense: true,
                value: _epicId ?? '',
                options: [
                  const SelectOption<String>(
                    value: '',
                    label: 'No Epic',
                    leading: Icon(Icons.layers_outlined, size: 14),
                  ),
                  for (final epic in widget.epics)
                    SelectOption<String>(
                      value: epic.id,
                      label: epic.title,
                      leading: const Icon(Icons.layers_outlined, size: 14),
                    ),
                ],
                onChanged: (v) {
                  setState(() => _epicId = (v == null || v.isEmpty) ? null : v);
                },
              ),
            ],
            const SizedBox(height: 10),
            Text(
              'Execution isolation: Product Manager decides when scheduled',
              key: const Key('studio-cr-auto-mode-caption'),
              style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
            ),
            if (_error != null) ...[
              const SizedBox(height: AppSpacing.sm),
              AppBanner(tone: AppTone.destructive, message: _error!),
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
  const RenameColumnDialog({super.key, required this.initialLabel});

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

class CrDiffDialog extends StatefulWidget {
  const CrDiffDialog({super.key, required this.cr, required this.diff});

  final StudioChangeRequestInfo cr;
  final StudioCrDiffInfo diff;

  @override
  State<CrDiffDialog> createState() => _CrDiffDialogState();
}

class _CrDiffDialogState extends State<CrDiffDialog> {
  late final ({
    List<WorkspaceGitChangeEntryInfo> entries,
    Map<String, WorkspaceGitFileDiffInfo> diffs,
  })
  _parsed;
  String? _selectedPath;

  @override
  void initState() {
    super.initState();
    final fallbackEntries = [
      for (final f in widget.diff.files)
        WorkspaceGitChangeEntryInfo(
          status: switch (f.kind.toLowerCase()) {
            'added' || 'created' => 'A',
            'deleted' || 'removed' => 'D',
            _ => 'M',
          },
          path: f.path,
          unstaged: true,
        ),
    ];
    _parsed = parseUnifiedPatch(
      widget.diff.patch ?? '',
      fallbackEntries: fallbackEntries,
    );
    _selectedPath = _parsed.entries.isNotEmpty
        ? _parsed.entries.first.path
        : null;
  }

  @override
  Widget build(BuildContext context) {
    final activePath = _selectedPath;
    return DialogShell(
      title: 'Diff: ${widget.cr.title}',
      subtitle: '${widget.diff.filesChanged} file(s)',
      icon: Icons.difference_outlined,
      maxWidth: 1120,
      maxHeight: 780,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (widget.diff.patchTruncated)
            const Padding(
              padding: EdgeInsets.fromLTRB(12, 10, 12, 0),
              child: AppBanner(
                tone: AppTone.warning,
                message: 'Patch output was truncated. Showing partial diff.',
              ),
            ),
          Expanded(
            child: WorkspaceDiffView(
              changes: _parsed.entries,
              selectedPath: activePath,
              selectedDiff: activePath != null
                  ? _parsed.diffs[activePath]
                  : null,
              cachedDiffFor: (path) => _parsed.diffs[path],
              onSelectFile: (entry) =>
                  setState(() => _selectedPath = entry.path),
              allowExpand: false,
              filesPanePersistenceKey: 'studio.crDiff.files',
              splitRatioPersistenceKey: 'studio.crDiff.splitRatio',
            ),
          ),
        ],
      ),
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
                hintText:
                    'e.g. Focus on relative paths and add a regression test…',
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

enum _CrLogLevelFilter { all, important, error, warn, info }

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

enum _LogPaginationState {
  complete,
  moreAvailable,
  loadingOlder;

  bool get hasMore => this != complete;
  bool get isLoadingOlder => this == loadingOlder;
}

class _CrDetailSnapshot {
  const _CrDetailSnapshot({
    required this.cr,
    required this.subtasks,
    required this.jobs,
    required this.logs,
    required this.logPagination,
    required this.totalLogCount,
    required this.history,
    required this.logData,
    required this.loading,
    required this.busy,
  });

  final StudioChangeRequestInfo cr;
  final List<StudioCrSubtaskInfo> subtasks;
  final List<StudioJobInfo> jobs;
  final List<StudioCrLogEntryInfo> logs;
  final _LogPaginationState logPagination;
  final int totalLogCount;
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
  'completed' => colors.success,
  'failed' => colors.destructive,
  'running' => colors.info,
  'paused' ||
  'waiting_approval' ||
  'waiting_question' ||
  'interrupted' ||
  'queued' => colors.warning,
  'cancelled' => colors.mutedForeground,
  _ => colors.mutedForeground,
};

bool _matchesLogLevelFilter(
  StudioCrLogEntryInfo entry,
  _CrLogLevelFilter filter,
) {
  final lvl = entry.level.toLowerCase();
  return switch (filter) {
    _CrLogLevelFilter.all => true,
    _CrLogLevelFilter.important =>
      lvl == 'error' || lvl == 'warn' || lvl == 'warning' || lvl == 'decision',
    _CrLogLevelFilter.error => lvl == 'error',
    _CrLogLevelFilter.warn =>
      lvl == 'warn' || lvl == 'warning' || lvl == 'decision',
    _CrLogLevelFilter.info => lvl == 'info' || lvl == 'tool' || lvl == 'output',
  };
}

class _GroupedCrLogEntry {
  const _GroupedCrLogEntry({required this.entry, this.repeatCount = 1});

  final StudioCrLogEntryInfo entry;
  final int repeatCount;
}

List<_GroupedCrLogEntry> _collapseRepeatedLogs(
  List<StudioCrLogEntryInfo> entries,
) {
  if (entries.isEmpty) return const [];
  final out = <_GroupedCrLogEntry>[];
  for (final e in entries) {
    final lvl = e.level.toLowerCase();
    final collapsible = lvl == 'info' || lvl == 'tool' || lvl == 'output';
    if (collapsible &&
        out.isNotEmpty &&
        out.last.entry.level == e.level &&
        out.last.entry.source == e.source &&
        out.last.entry.message == e.message) {
      out[out.length - 1] = _GroupedCrLogEntry(
        entry: e,
        repeatCount: out.last.repeatCount + 1,
      );
    } else {
      out.add(_GroupedCrLogEntry(entry: e));
    }
  }
  return out;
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
      if (mappedSubtaskId != null && subtaskById.containsKey(mappedSubtaskId)) {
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
    this.logPagination = _LogPaginationState.complete,
    this.totalLogCount = 0,
    this.onLoadOlderLogs,
    this.onSearchAllLogs,
    this.activeJob,
  });

  final List<StudioCrLogEntryInfo> entries;
  final bool loading;
  final String emptyMessage;
  final Map<StudioCrLogEntryInfo, String> tagByEntryIdentity;
  final bool showTaskTag;
  final Widget? trailingMeta;
  final _LogPaginationState logPagination;
  final int totalLogCount;
  final Future<void> Function()? onLoadOlderLogs;
  final Future<List<StudioHistorySearchHitInfo>> Function(String query)?
  onSearchAllLogs;
  final StudioJobInfo? activeJob;

  @override
  State<_CrLogEntriesPane> createState() => _CrLogEntriesPaneState();
}

class _CrLogEntriesPaneState extends State<_CrLogEntriesPane> {
  final _scrollCtrl = ScrollController();
  final _searchCtrl = TextEditingController();
  _CrLogLevelFilter _levelFilter = _CrLogLevelFilter.all;
  String _query = '';
  bool _followLogs = true;
  bool _copied = false;
  String? _lastSignature;
  Timer? _searchDebounce;
  Timer? _activityTimer;
  List<StudioHistorySearchHitInfo> _remoteHits = const [];
  bool _searchingRemote = false;
  final Set<String> _expandedLogKeys = <String>{};

  String _logEntryKey(StudioCrLogEntryInfo entry) {
    if (entry.id > 0) return 'id:${entry.id}';
    return '${entry.timestampMs}:${entry.level}:${entry.source}:${entry.message.hashCode}';
  }

  void _toggleLogExpanded(String key) {
    setState(() {
      if (!_expandedLogKeys.add(key)) {
        _expandedLogKeys.remove(key);
      }
    });
  }

  double _measureSingleLineWidth(
    BuildContext context,
    String text,
    TextStyle style,
  ) {
    final painter = TextPainter(
      text: TextSpan(text: text, style: style),
      maxLines: 1,
      textDirection: Directionality.of(context),
      textScaler: MediaQuery.textScalerOf(context),
    )..layout();
    final width = painter.width;
    painter.dispose();
    return width;
  }

  bool _messageOverflowsOneLine(
    BuildContext context,
    String message,
    TextStyle style,
    double maxWidth,
  ) {
    if (message.contains('\n')) return true;
    if (maxWidth <= 0) return false;
    final painter = TextPainter(
      text: TextSpan(text: message, style: style),
      maxLines: 1,
      textDirection: Directionality.of(context),
      textScaler: MediaQuery.textScalerOf(context),
    )..layout(maxWidth: maxWidth);
    final overflows = painter.didExceedMaxLines;
    painter.dispose();
    return overflows;
  }

  void _syncActivityTimer() {
    final running = widget.activeJob != null;
    if (running && _activityTimer == null) {
      _activityTimer = Timer.periodic(const Duration(seconds: 1), (_) {
        if (mounted) setState(() {});
      });
    } else if (!running && _activityTimer != null) {
      _activityTimer?.cancel();
      _activityTimer = null;
    }
  }

  @override
  void initState() {
    super.initState();
    _scrollCtrl.addListener(_onScroll);
    _syncActivityTimer();
    _scheduleAutoScroll();
  }

  @override
  void didUpdateWidget(covariant _CrLogEntriesPane oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.activeJob?.id != widget.activeJob?.id ||
        oldWidget.activeJob?.status != widget.activeJob?.status) {
      _syncActivityTimer();
    }
    if (!identical(oldWidget.entries, widget.entries) ||
        oldWidget.showTaskTag != widget.showTaskTag) {
      _scheduleAutoScroll();
    }
  }

  @override
  void dispose() {
    _searchDebounce?.cancel();
    _activityTimer?.cancel();
    _scrollCtrl.removeListener(_onScroll);
    _scrollCtrl.dispose();
    _searchCtrl.dispose();
    super.dispose();
  }

  void _scheduleRemoteSearch(String query) {
    _searchDebounce?.cancel();
    final trimmed = query.trim();
    final searcher = widget.onSearchAllLogs;
    if (!widget.logPagination.hasMore || searcher == null || trimmed.isEmpty) {
      if (_remoteHits.isNotEmpty || _searchingRemote) {
        setState(() {
          _remoteHits = const [];
          _searchingRemote = false;
        });
      }
      return;
    }
    _searchDebounce = Timer(const Duration(milliseconds: 250), () {
      unawaited(() async {
        if (!mounted) return;
        setState(() => _searchingRemote = true);
        try {
          final hits = await searcher(trimmed);
          if (!mounted || _query.trim() != trimmed) return;
          setState(() {
            _remoteHits = hits
                .where((h) => h.source == 'log')
                .toList(growable: false);
            _searchingRemote = false;
          });
        } catch (_) {
          if (mounted) setState(() => _searchingRemote = false);
        }
      }());
    });
  }

  void _onScroll() {
    if (!_scrollCtrl.hasClients) return;
    final pos = _scrollCtrl.position;
    _followLogs = (pos.maxScrollExtent - pos.pixels) <= 28.0;
  }

  List<StudioCrLogEntryInfo> get _visibleEntries {
    final q = _query.trim().toLowerCase();
    return widget.entries
        .where((e) => _matchesLogLevelFilter(e, _levelFilter))
        .where((e) {
          if (q.isEmpty) return true;
          return e.message.toLowerCase().contains(q) ||
              e.source.toLowerCase().contains(q) ||
              e.level.toLowerCase().contains(q);
        })
        .toList(growable: false);
  }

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
    final groupedVisible = _collapseRepeatedLogs(visible);
    const rowLineHeight = 20.0;
    const chevronSlotWidth = 18.0;
    final timeStyle = AppTypography.monoStyle(
      12.0,
      color: colors.mutedForeground,
      height: 1.0,
    );
    final levelTextStyle = AppTypography.monoStyle(
      12.0,
      fontWeight: FontWeight.w500,
      height: 1.0,
    );
    final tagTextStyle = AppTypography.monoStyle(
      12.0,
      color: colors.mutedForeground,
      height: 1.0,
    );
    final sourceStyle = AppTypography.monoStyle(
      12.0,
      color: colors.foregroundStrong,
      fontWeight: FontWeight.w600,
      height: 1.0,
    );
    final messageStyle = AppTypography.monoStyle(12.5, height: 1.6);

    var longestLevel = 'tool';
    var longestTaskTag = '';
    var longestSource = '';
    for (final item in groupedVisible) {
      final entry = item.entry;
      if (entry.level.length > longestLevel.length) {
        longestLevel = entry.level;
      }
      if (widget.showTaskTag) {
        final tag = widget.tagByEntryIdentity[entry] ?? '';
        if (tag.length > longestTaskTag.length) {
          longestTaskTag = tag;
        }
      }
      if (entry.source.length > longestSource.length) {
        longestSource = entry.source;
      }
    }
    for (final hit in _remoteHits) {
      final lvl = hit.level ?? 'log';
      if (lvl.length > longestLevel.length) {
        longestLevel = lvl;
      }
    }
    final timeColWidth =
        _measureSingleLineWidth(context, '00:00:00', timeStyle).ceilToDouble() +
        4.0;
    final levelColWidth =
        (_measureSingleLineWidth(
                  context,
                  longestLevel,
                  levelTextStyle,
                ).ceilToDouble() +
                12.0)
            .clamp(48.0, 88.0);
    final taskTagColWidth = longestTaskTag.isNotEmpty
        ? (_measureSingleLineWidth(
                    context,
                    longestTaskTag,
                    tagTextStyle,
                  ).ceilToDouble() +
                  12.0)
              .clamp(36.0, 108.0)
        : 0.0;
    final sourceColWidth = longestSource.isNotEmpty
        ? (_measureSingleLineWidth(
                    context,
                    longestSource,
                    sourceStyle,
                  ).ceilToDouble() +
                  4.0)
              .clamp(48.0, 140.0)
        : 0.0;
    int countFor(_CrLogLevelFilter f) =>
        widget.entries.where((e) => _matchesLogLevelFilter(e, f)).length;
    final importantCount = countFor(_CrLogLevelFilter.important);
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
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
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
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              if (accent != null) ...[
                Container(
                  width: 6,
                  height: 6,
                  decoration: BoxDecoration(
                    color: accent,
                    shape: BoxShape.circle,
                  ),
                ),
                const SizedBox(width: 5),
              ],
              Text(
                label,
                style: TextStyle(
                  fontSize: 12.5,
                  height: 1.2,
                  fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                  color: selected
                      ? (accent != null
                            ? colors.toneTextColor(
                                accent == colors.destructive
                                    ? AppTone.destructive
                                    : AppTone.warning,
                              )
                            : colors.foregroundStrong)
                      : colors.mutedForeground,
                ),
              ),
              const SizedBox(width: 5),
              Text(
                '$count',
                style: AppTypography.monoStyle(
                  12.0,
                  height: 1.2,
                  color: selected
                      ? colors.foreground
                      : colors.mutedForeground.withValues(alpha: 0.78),
                ),
              ),
            ],
          ),
        ),
      );
    }

    final isFiltered =
        _levelFilter != _CrLogLevelFilter.all || _query.trim().isNotEmpty;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
          decoration: BoxDecoration(
            color: colors.card,
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  Expanded(
                    child: SearchField(
                      fieldKey: const Key('studio-cr-log-search-input'),
                      controller: _searchCtrl,
                      hintText: 'Filter messages or sources…',
                      compact: true,
                      pill: false,
                      height: AppControlSize.compact,
                      onChanged: (v) {
                        setState(() {
                          _query = v;
                          _lastSignature = null;
                        });
                        _scheduleRemoteSearch(v);
                      },
                      onClear: () {
                        setState(() {
                          _query = '';
                          _lastSignature = null;
                          _remoteHits = const [];
                          _searchingRemote = false;
                        });
                        _searchDebounce?.cancel();
                      },
                    ),
                  ),
                  const SizedBox(width: AppSpacing.sm),
                  if (widget.trailingMeta != null) ...[
                    widget.trailingMeta!,
                    const SizedBox(width: AppSpacing.xs),
                  ],
                  if (visible.isNotEmpty) ...[
                    IconButton(
                      tooltip: _copied ? 'Copied logs' : 'Copy visible logs',
                      style: AppButtonStyles.compactIcon(context, size: 28),
                      icon: Icon(
                        _copied ? Icons.check : Icons.copy_outlined,
                        size: 14,
                        color: _copied
                            ? colors.success
                            : colors.mutedForeground,
                      ),
                      onPressed: _copyVisible,
                    ),
                    const SizedBox(width: 2),
                    IconButton(
                      tooltip: 'Jump to latest',
                      style: AppButtonStyles.compactIcon(context, size: 28),
                      icon: const Icon(Icons.vertical_align_bottom, size: 15),
                      onPressed: _scrollToEnd,
                    ),
                  ],
                ],
              ),
              const SizedBox(height: AppSpacing.sm),
              Row(
                children: [
                  Expanded(
                    child: Wrap(
                      spacing: 4,
                      runSpacing: 4,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        buildLevelPill(
                          _CrLogLevelFilter.all,
                          'All',
                          widget.entries.length,
                        ),
                        buildLevelPill(
                          _CrLogLevelFilter.important,
                          'Important',
                          importantCount,
                          accent: errorCount > 0
                              ? colors.destructive
                              : (warnCount > 0 ? colors.warning : null),
                        ),
                        buildLevelPill(
                          _CrLogLevelFilter.error,
                          'Errors',
                          errorCount,
                          accent: errorCount > 0 ? colors.destructive : null,
                        ),
                        buildLevelPill(
                          _CrLogLevelFilter.warn,
                          'Warnings',
                          warnCount,
                          accent: warnCount > 0 ? colors.warning : null,
                        ),
                        buildLevelPill(
                          _CrLogLevelFilter.info,
                          'Info',
                          infoCount,
                        ),
                      ],
                    ),
                  ),
                  if (isFiltered && widget.entries.isNotEmpty) ...[
                    const SizedBox(width: AppSpacing.sm),
                    Text(
                      '${visible.length} of ${widget.entries.length}',
                      style: AppTypography.monoStyle(
                        12.0,
                        color: colors.mutedForeground,
                      ),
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
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (widget.logPagination.hasMore &&
                    widget.onLoadOlderLogs != null)
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 5,
                    ),
                    decoration: BoxDecoration(
                      color: colors.background.withValues(alpha: 0.4),
                      border: Border(
                        bottom: BorderSide(color: colors.hairline),
                      ),
                    ),
                    child: Row(
                      children: [
                        Text(
                          'Showing ${widget.entries.length} of ${widget.totalLogCount}',
                          style: AppTypography.monoStyle(
                            12.0,
                            color: colors.mutedForeground,
                          ),
                        ),
                        const Spacer(),
                        TextButton.icon(
                          key: const Key('studio-cr-logs-load-older'),
                          style: AppButtonStyles.xsOutlined(context),
                          onPressed: widget.logPagination.isLoadingOlder
                              ? null
                              : () {
                                  _followLogs = false;
                                  unawaited(widget.onLoadOlderLogs!());
                                },
                          icon: Icon(
                            widget.logPagination.isLoadingOlder
                                ? Icons.hourglass_top
                                : Icons.history,
                            size: 13,
                          ),
                          label: Text(
                            widget.logPagination.isLoadingOlder
                                ? 'Loading…'
                                : 'Load older',
                          ),
                        ),
                      ],
                    ),
                  ),
                Expanded(
                  child: visible.isEmpty && _remoteHits.isEmpty
                      ? Padding(
                          padding: const EdgeInsets.all(16),
                          child: Align(
                            alignment: Alignment.topLeft,
                            child: Text(
                              widget.loading
                                  ? 'Loading logs…'
                                  : (widget.entries.isNotEmpty ||
                                            _searchingRemote
                                        ? (_searchingRemote
                                              ? 'Searching full ticket log history…'
                                              : 'No matching logs for this filter.')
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
                                for (final item in groupedVisible)
                                  Builder(
                                    builder: (context) {
                                      final e = item.entry;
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
                                        margin: const EdgeInsets.only(
                                          bottom: 2,
                                        ),
                                        padding: const EdgeInsets.symmetric(
                                          horizontal: 6,
                                          vertical: 3,
                                        ),
                                        decoration: BoxDecoration(
                                          color: rowBg,
                                          borderRadius: BorderRadius.circular(
                                            4,
                                          ),
                                        ),
                                        child: Row(
                                          crossAxisAlignment:
                                              CrossAxisAlignment.start,
                                          children: [
                                            SizedBox(
                                              width: timeColWidth,
                                              height: rowLineHeight,
                                              child: Align(
                                                alignment: Alignment.centerLeft,
                                                child: Text(
                                                  _formatBoardTime(
                                                    e.timestampMs,
                                                  ),
                                                  maxLines: 1,
                                                  style: timeStyle,
                                                ),
                                              ),
                                            ),
                                            const SizedBox(width: 8),
                                            Container(
                                              width: levelColWidth,
                                              height: rowLineHeight,
                                              alignment: Alignment.center,
                                              decoration: BoxDecoration(
                                                color: colors.tintFill(
                                                  colors
                                                      .toneColors(
                                                        toneForLogLevel(
                                                          e.level,
                                                        ),
                                                      )
                                                      .$1,
                                                ),
                                                borderRadius:
                                                    BorderRadius.circular(4),
                                              ),
                                              child: Text(
                                                e.level,
                                                maxLines: 1,
                                                overflow: TextOverflow.ellipsis,
                                                style: levelTextStyle.copyWith(
                                                  color: colors.toneTextColor(
                                                    toneForLogLevel(e.level),
                                                  ),
                                                ),
                                              ),
                                            ),
                                            if (taskTagColWidth > 0) ...[
                                              const SizedBox(width: 8),
                                              SizedBox(
                                                width: taskTagColWidth,
                                                height: rowLineHeight,
                                                child: taskTag == null
                                                    ? null
                                                    : Container(
                                                        alignment:
                                                            Alignment.center,
                                                        padding:
                                                            const EdgeInsets.symmetric(
                                                              horizontal: 4,
                                                            ),
                                                        decoration: BoxDecoration(
                                                          color:
                                                              colors.secondary,
                                                          borderRadius:
                                                              BorderRadius.circular(
                                                                4,
                                                              ),
                                                          border: Border.all(
                                                            color:
                                                                colors.hairline,
                                                          ),
                                                        ),
                                                        child: Text(
                                                          taskTag,
                                                          maxLines: 1,
                                                          overflow: TextOverflow
                                                              .ellipsis,
                                                          style: tagTextStyle,
                                                        ),
                                                      ),
                                              ),
                                            ],
                                            if (sourceColWidth > 0) ...[
                                              const SizedBox(width: 8),
                                              SizedBox(
                                                width: sourceColWidth,
                                                height: rowLineHeight,
                                                child: Align(
                                                  alignment:
                                                      Alignment.centerLeft,
                                                  child: Tooltip(
                                                    message: e.source,
                                                    child: Text(
                                                      e.source,
                                                      maxLines: 1,
                                                      overflow:
                                                          TextOverflow.ellipsis,
                                                      style: sourceStyle,
                                                    ),
                                                  ),
                                                ),
                                              ),
                                            ],
                                            const SizedBox(width: 6),
                                            Expanded(
                                              child: LayoutBuilder(
                                                builder: (context, constraints) {
                                                  final msg = e.message;
                                                  final newlineIdx = msg
                                                      .indexOf('\n');
                                                  final hasNewlines =
                                                      newlineIdx >= 0;
                                                  final extraLines = hasNewlines
                                                      ? '\n'
                                                            .allMatches(msg)
                                                            .length
                                                      : 0;
                                                  final preview = hasNewlines
                                                      ? msg.substring(
                                                          0,
                                                          newlineIdx,
                                                        )
                                                      : msg;
                                                  final textMaxWidth =
                                                      (constraints.maxWidth -
                                                              chevronSlotWidth -
                                                              4)
                                                          .clamp(
                                                            0.0,
                                                            double.infinity,
                                                          );
                                                  final isCollapsible =
                                                      hasNewlines ||
                                                      _messageOverflowsOneLine(
                                                        context,
                                                        msg,
                                                        messageStyle,
                                                        textMaxWidth,
                                                      );
                                                  if (!isCollapsible) {
                                                    return Row(
                                                      crossAxisAlignment:
                                                          CrossAxisAlignment
                                                              .start,
                                                      children: [
                                                        const SizedBox(
                                                          width:
                                                              chevronSlotWidth,
                                                          height: rowLineHeight,
                                                        ),
                                                        const SizedBox(
                                                          width: 4,
                                                        ),
                                                        Expanded(
                                                          child: SelectableText(
                                                            msg,
                                                            style: messageStyle,
                                                          ),
                                                        ),
                                                      ],
                                                    );
                                                  }
                                                  final key = _logEntryKey(e);
                                                  final expanded =
                                                      _expandedLogKeys.contains(
                                                        key,
                                                      );
                                                  return Row(
                                                    crossAxisAlignment:
                                                        CrossAxisAlignment
                                                            .start,
                                                    children: [
                                                      TapSurface(
                                                        tooltip: expanded
                                                            ? 'Collapse content'
                                                            : 'Show full content',
                                                        semanticLabel: expanded
                                                            ? 'Collapse log row'
                                                            : 'Expand log row',
                                                        borderRadius:
                                                            AppRadii.radiusXs,
                                                        onTap: () =>
                                                            _toggleLogExpanded(
                                                              key,
                                                            ),
                                                        child: SizedBox(
                                                          width:
                                                              chevronSlotWidth,
                                                          height: rowLineHeight,
                                                          child: Center(
                                                            child: Icon(
                                                              expanded
                                                                  ? Icons
                                                                        .expand_more
                                                                  : Icons
                                                                        .chevron_right,
                                                              size: 14,
                                                              color: colors
                                                                  .mutedForeground,
                                                            ),
                                                          ),
                                                        ),
                                                      ),
                                                      const SizedBox(width: 4),
                                                      Expanded(
                                                        child: expanded
                                                            ? SelectableText(
                                                                msg,
                                                                style:
                                                                    messageStyle,
                                                              )
                                                            : MouseRegion(
                                                                cursor:
                                                                    SystemMouseCursors
                                                                        .click,
                                                                child: GestureDetector(
                                                                  behavior:
                                                                      HitTestBehavior
                                                                          .opaque,
                                                                  onTap: () =>
                                                                      _toggleLogExpanded(
                                                                        key,
                                                                      ),
                                                                  child: Text(
                                                                    preview,
                                                                    maxLines: 1,
                                                                    overflow:
                                                                        TextOverflow
                                                                            .ellipsis,
                                                                    style:
                                                                        messageStyle,
                                                                  ),
                                                                ),
                                                              ),
                                                      ),
                                                      if (!expanded &&
                                                          extraLines > 0) ...[
                                                        const SizedBox(
                                                          width: 6,
                                                        ),
                                                        GestureDetector(
                                                          onTap: () =>
                                                              _toggleLogExpanded(
                                                                key,
                                                              ),
                                                          child: Container(
                                                            height:
                                                                rowLineHeight,
                                                            alignment: Alignment
                                                                .center,
                                                            padding:
                                                                const EdgeInsets.symmetric(
                                                                  horizontal: 5,
                                                                ),
                                                            decoration: BoxDecoration(
                                                              color: colors
                                                                  .secondary,
                                                              borderRadius:
                                                                  AppRadii
                                                                      .radiusXs,
                                                              border: Border.all(
                                                                color: colors
                                                                    .hairline,
                                                              ),
                                                            ),
                                                            child: Text(
                                                              '+$extraLines ${extraLines == 1 ? 'line' : 'lines'}',
                                                              style: AppTypography.monoStyle(
                                                                12.0,
                                                                color: colors
                                                                    .mutedForeground,
                                                                height: 1.0,
                                                              ),
                                                            ),
                                                          ),
                                                        ),
                                                      ],
                                                    ],
                                                  );
                                                },
                                              ),
                                            ),
                                            if (item.repeatCount > 1) ...[
                                              const SizedBox(width: 6),
                                              Container(
                                                height: rowLineHeight,
                                                alignment: Alignment.center,
                                                padding:
                                                    const EdgeInsets.symmetric(
                                                      horizontal: 5,
                                                    ),
                                                decoration: BoxDecoration(
                                                  color: colors.secondary,
                                                  borderRadius:
                                                      AppRadii.radiusXs,
                                                  border: Border.all(
                                                    color: colors.hairline,
                                                  ),
                                                ),
                                                child: Text(
                                                  '×${item.repeatCount}',
                                                  style:
                                                      AppTypography.monoStyle(
                                                        12.0,
                                                        color: colors
                                                            .mutedForeground,
                                                        height: 1.0,
                                                      ),
                                                ),
                                              ),
                                            ],
                                          ],
                                        ),
                                      );
                                    },
                                  ),
                                if (_remoteHits.isNotEmpty) ...[
                                  const SizedBox(height: 10),
                                  Divider(height: 1, color: colors.hairline),
                                  const SizedBox(height: 6),
                                  Text(
                                    'Matches from full persisted history (${_remoteHits.length})',
                                    style: TextStyle(
                                      fontSize: 12.0,
                                      fontWeight: FontWeight.w600,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                  const SizedBox(height: 4),
                                  for (final hit in _remoteHits)
                                    Padding(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 6,
                                        vertical: 3,
                                      ),
                                      child: Row(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          SizedBox(
                                            width: timeColWidth,
                                            height: rowLineHeight,
                                            child: Align(
                                              alignment: Alignment.centerLeft,
                                              child: Text(
                                                _formatBoardTime(
                                                  hit.timestampMs,
                                                ),
                                                maxLines: 1,
                                                style: timeStyle,
                                              ),
                                            ),
                                          ),
                                          const SizedBox(width: 8),
                                          Container(
                                            width: levelColWidth,
                                            height: rowLineHeight,
                                            alignment: Alignment.center,
                                            decoration: BoxDecoration(
                                              color: colors.secondary,
                                              borderRadius:
                                                  BorderRadius.circular(4),
                                            ),
                                            child: Text(
                                              hit.level ?? 'log',
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: levelTextStyle.copyWith(
                                                color: colors.mutedForeground,
                                              ),
                                            ),
                                          ),
                                          const SizedBox(width: 8),
                                          Expanded(
                                            child: SelectableText(
                                              hit.snippet,
                                              style: messageStyle,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                ],
                              ],
                            ),
                          ),
                        ),
                ),
                if (widget.activeJob != null)
                  _buildActiveStatusFooter(colors, widget.activeJob!),
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildActiveStatusFooter(AppColors colors, StudioJobInfo job) {
    final activity = job.activity;
    final label = activity != null
        ? (activity.detail != null && activity.detail!.trim().isNotEmpty
              ? '${activity.label}: ${activity.detail!.trim()}'
              : activity.label)
        : 'Working…';
    final startedMs = activity != null && activity.phaseStartedAtMs > 0
        ? activity.phaseStartedAtMs
        : job.createdAtMs;
    final elapsedMs = (DateTime.now().millisecondsSinceEpoch - startedMs).clamp(
      0,
      1 << 30,
    );
    final metaParts = <String>[
      if (activity != null && activity.step > 0) 'step ${activity.step}',
      if (activity != null && activity.llmRetries > 0)
        'retry ${activity.llmRetries}',
      _formatBoardDuration(elapsedMs),
    ];
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
      decoration: BoxDecoration(
        color: colors.card.withValues(alpha: 0.7),
        border: Border(top: BorderSide(color: colors.hairline)),
      ),
      child: Row(
        children: [
          const SizedBox(
            width: 13,
            height: 13,
            child: AppSpinner(size: 13),
          ),
          const SizedBox(width: 8),
          Text(
            '${job.workerRole}:',
            style: AppTypography.monoStyle(
              12.5,
              color: colors.foregroundStrong,
            ),
          ),
          const SizedBox(width: 6),
          Expanded(
            child: Text(
              label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: AppTypography.monoStyle(
                12.5,
                color: colors.info,
              ),
            ),
          ),
          const SizedBox(width: 8),
          Text(
            metaParts.join(' · '),
            style: AppTypography.monoStyle(
              12.0,
              color: colors.mutedForeground,
            ),
          ),
        ],
      ),
    );
  }
}

class _CrLogsDialog extends StatefulWidget {
  const _CrLogsDialog({
    required this.detailListenable,
    required this.initialChannelId,
    required this.initialSubtaskTab,
    required this.onRetrySubtask,
    required this.onUpdateSubtask,
    required this.onLoadOlderLogs,
    required this.onSearchAllLogs,
    this.onStartSubtask,
    this.onResumeSubtask,
    this.onStopSubtask,
    this.onResetSubtask,
  });

  final ValueListenable<_CrDetailSnapshot> detailListenable;
  final String initialChannelId;
  final _SubtaskModalTab initialSubtaskTab;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession,
  })
  onRetrySubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession,
  })?
  onResumeSubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  )?
  onStartSubtask;
  final Future<void> Function(
    StudioCrSubtaskInfo st, {
    String? title,
    String? status,
  })
  onUpdateSubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    bool pause,
  })?
  onStopSubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  )?
  onResetSubtask;
  final Future<void> Function() onLoadOlderLogs;
  final Future<List<StudioHistorySearchHitInfo>> Function(String query)
  onSearchAllLogs;

  @override
  State<_CrLogsDialog> createState() => _CrLogsDialogState();
}

class _CrLogsDialogState extends State<_CrLogsDialog> {
  late String _selectedChannelId;
  late _SubtaskModalTab _subtaskTab;
  late List<StudioCrSubtaskInfo> _prevSubtasks;

  @override
  void initState() {
    super.initState();
    _selectedChannelId = widget.initialChannelId;
    _subtaskTab = widget.initialSubtaskTab;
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

    final overviewChannels = channels
        .where(
          (c) =>
              c.kind == _CrLogChannelKind.all ||
              c.kind == _CrLogChannelKind.ticket,
        )
        .toList(growable: false);
    final subtaskChannels = channels
        .where((c) => c.kind == _CrLogChannelKind.subtask)
        .toList(growable: false);
    final jobChannels = channels
        .where((c) => c.kind == _CrLogChannelKind.job)
        .toList(growable: false);
    final ticketKey = snap.cr.issueKey.trim();

    Widget sectionMicroLabel(String text) => Padding(
      padding: const EdgeInsets.fromLTRB(8, 12, 8, 4),
      child: Text(
        text,
        style: TextStyle(
          fontSize: 12.0,
          fontWeight: FontWeight.w600,
          letterSpacing: 0.6,
          color: colors.mutedForeground,
        ),
      ),
    );

    Widget channelRow(_CrLogChannel ch, {int? subtaskNumber}) {
      final selected = ch.id == activeChannel.id;
      final hasErrors = ch.errorCount > 0;
      return TapSurface(
        key: Key('studio-cr-log-tab-${ch.id}'),
        borderRadius: AppRadii.radiusSm,
        color: selected ? colors.surfaceElevated : Colors.transparent,
        tooltip: ch.subtitle == null
            ? ch.label
            : '${ch.label} · ${ch.subtitle}',
        onTap: () => setState(() => _selectedChannelId = ch.id),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
          decoration: BoxDecoration(
            borderRadius: AppRadii.radiusSm,
            border: Border.all(
              color: selected ? colors.border : Colors.transparent,
            ),
          ),
          child: Row(
            children: [
              if (ch.kind == _CrLogChannelKind.all)
                Icon(
                  Icons.layers_outlined,
                  size: 13.5,
                  color: selected
                      ? colors.foregroundStrong
                      : colors.mutedForeground,
                )
              else if (ch.kind == _CrLogChannelKind.ticket)
                Icon(
                  Icons.confirmation_number_outlined,
                  size: 13.5,
                  color: selected
                      ? colors.foregroundStrong
                      : colors.mutedForeground,
                )
              else if (ch.kind == _CrLogChannelKind.subtask)
                subtaskStatusIcon(colors, ch.status ?? 'pending', size: 13.5)
              else
                Container(
                  width: 8,
                  height: 8,
                  decoration: BoxDecoration(
                    color: _logStatusDotColor(colors, ch.status),
                    shape: BoxShape.circle,
                  ),
                ),
              const SizedBox(width: 7),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Row(
                      children: [
                        if (subtaskNumber != null) ...[
                          Text(
                            '#$subtaskNumber',
                            style: AppTypography.monoStyle(
                              12.0,
                              color: colors.mutedForeground,
                            ),
                          ),
                          const SizedBox(width: 4),
                        ],
                        Expanded(
                          child: Text(
                            ch.label,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 13.0,
                              fontWeight: selected
                                  ? FontWeight.w600
                                  : FontWeight.w500,
                              color: selected
                                  ? colors.foregroundStrong
                                  : colors.mutedForeground,
                            ),
                          ),
                        ),
                      ],
                    ),
                    if (ch.subtitle != null && ch.subtitle!.isNotEmpty)
                      Text(
                        ch.subtitle!,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                  ],
                ),
              ),
              const SizedBox(width: 4),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                decoration: BoxDecoration(
                  color: hasErrors
                      ? colors.tintFill(colors.destructive)
                      : colors.secondary,
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Text(
                  '${ch.entries.length}',
                  style: AppTypography.monoStyle(
                    12.0,
                    color: hasErrors
                        ? colors.toneTextColor(AppTone.destructive)
                        : colors.mutedForeground,
                  ),
                ),
              ),
            ],
          ),
        ),
      );
    }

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
        constraints: const BoxConstraints(maxWidth: 1080, maxHeight: 760),
        child: SizedBox(
          width: 1080,
          height: 668,
          child: Column(
            key: const Key('studio-cr-detail-logs'),
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                padding: const EdgeInsets.fromLTRB(20, 12, 12, 12),
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  children: [
                    if (ticketKey.isNotEmpty) ...[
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
                          ticketKey,
                          style: AppTypography.monoStyle(
                            12.0,
                            color: colors.foregroundStrong,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                    ] else ...[
                      Icon(
                        Icons.terminal_outlined,
                        size: 16,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 8),
                    ],
                    Expanded(
                      child: Row(
                        children: [
                          Flexible(
                            child: Text(
                              snap.cr.title.trim().isNotEmpty
                                  ? snap.cr.title
                                  : 'Activity & Logs (${allEntries.length})',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 15.5,
                                fontWeight: FontWeight.w600,
                                color: colors.foregroundStrong,
                              ),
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
              Expanded(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    SizedBox(
                      width: 248,
                      child: ColoredBox(
                        color: colors.card,
                        child: ListView(
                          padding: const EdgeInsets.all(10),
                          children: [
                            Padding(
                              padding: const EdgeInsets.fromLTRB(8, 2, 8, 4),
                              child: Text(
                                'OVERVIEW',
                                style: TextStyle(
                                  fontSize: 12.0,
                                  fontWeight: FontWeight.w600,
                                  letterSpacing: 0.6,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                            for (final ch in overviewChannels) channelRow(ch),
                            if (subtaskChannels.isNotEmpty) ...[
                              sectionMicroLabel(
                                'SUBTASKS (${subtaskChannels.length})',
                              ),
                              for (var i = 0; i < subtaskChannels.length; i++)
                                channelRow(
                                  subtaskChannels[i],
                                  subtaskNumber: i + 1,
                                ),
                            ],
                            if (jobChannels.isNotEmpty) ...[
                              sectionMicroLabel('JOBS (${jobChannels.length})'),
                              for (final ch in jobChannels) channelRow(ch),
                            ],
                          ],
                        ),
                      ),
                    ),
                    VerticalDivider(width: 1, color: colors.hairline),
                    Expanded(
                      child:
                          (activeChannel.kind == _CrLogChannelKind.subtask &&
                              activeChannel.subtask != null)
                          ? _SubtaskDetailPane(
                              subtaskId: activeChannel.subtask!.id,
                              snap: snap,
                              tab: _subtaskTab,
                              onTabChanged: (t) =>
                                  setState(() => _subtaskTab = t),
                              onSelectSubtask: (id) => setState(
                                () => _selectedChannelId = 'subtask-$id',
                              ),
                              onStartSubtask: widget.onStartSubtask,
                              onResumeSubtask: widget.onResumeSubtask,
                              onRetrySubtask: widget.onRetrySubtask,
                              onUpdateSubtask: widget.onUpdateSubtask,
                              onStopSubtask: widget.onStopSubtask,
                              onResetSubtask: widget.onResetSubtask,
                            )
                          : Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                Container(
                                  padding: const EdgeInsets.fromLTRB(
                                    14,
                                    9,
                                    14,
                                    9,
                                  ),
                                  decoration: BoxDecoration(
                                    color: colors.background.withValues(
                                      alpha: 0.4,
                                    ),
                                    border: Border(
                                      bottom: BorderSide(
                                        color: colors.hairline,
                                      ),
                                    ),
                                  ),
                                  child: Row(
                                    children: [
                                      Expanded(
                                        child: Text(
                                          activeChannel.label,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 13.5,
                                            fontWeight: FontWeight.w600,
                                            color: colors.foregroundStrong,
                                          ),
                                        ),
                                      ),
                                      if (activeChannel.status != null) ...[
                                        const SizedBox(width: 8),
                                        StatusBadge(
                                          label: activeChannel.status!
                                              .replaceAll('_', ' '),
                                          tone: switch (activeChannel.status) {
                                            'completed' => AppTone.success,
                                            'failed' => AppTone.destructive,
                                            'running' => AppTone.info,
                                            'paused' ||
                                            'waiting_approval' ||
                                            'waiting_question' ||
                                            'interrupted' ||
                                            'queued' => AppTone.warning,
                                            'cancelled' => AppTone.neutral,
                                            _ => AppTone.neutral,
                                          },
                                        ),
                                      ],
                                    ],
                                  ),
                                ),
                                Expanded(
                                  child: _CrLogEntriesPane(
                                    key: ValueKey(
                                      'logs-pane-${activeChannel.id}',
                                    ),
                                    entries: activeChannel.entries,
                                    loading: snap.loading,
                                    emptyMessage: 'No activity logs yet.',
                                    tagByEntryIdentity:
                                        snap.logData.tagByEntryIdentity,
                                    showTaskTag:
                                        activeChannel.kind ==
                                        _CrLogChannelKind.all,
                                    logPagination:
                                        activeChannel.kind ==
                                            _CrLogChannelKind.all
                                        ? snap.logPagination
                                        : _LogPaginationState.complete,
                                    totalLogCount: snap.totalLogCount,
                                    onLoadOlderLogs: widget.onLoadOlderLogs,
                                    onSearchAllLogs: widget.onSearchAllLogs,
                                    activeJob: switch (activeChannel.kind) {
                                      _CrLogChannelKind.job =>
                                        activeChannel.job?.status == 'running'
                                            ? activeChannel.job
                                            : null,
                                      _CrLogChannelKind.subtask =>
                                        snap.jobs
                                            .where(
                                              (j) =>
                                                  j.status == 'running' &&
                                                  j.subtaskId ==
                                                      activeChannel.subtask?.id,
                                            )
                                            .firstOrNull,
                                      _CrLogChannelKind.all =>
                                        snap.jobs
                                            .where(
                                              (j) => j.status == 'running',
                                            )
                                            .firstOrNull,
                                      _CrLogChannelKind.ticket => null,
                                    },
                                    trailingMeta:
                                        activeChannel.kind ==
                                            _CrLogChannelKind.job
                                        ? Wrap(
                                            spacing: 6,
                                            runSpacing: 4,
                                            crossAxisAlignment:
                                                WrapCrossAlignment.center,
                                            children: [
                                              if (activeChannel.durationMs !=
                                                  null)
                                                Text(
                                                  _formatBoardDuration(
                                                    activeChannel.durationMs!,
                                                  ),
                                                  style:
                                                      AppTypography.monoStyle(
                                                        12.5,
                                                        color: colors
                                                            .mutedForeground,
                                                      ),
                                                ),
                                              if (activeChannel.costUsd != null)
                                                Text(
                                                  '\$${activeChannel.costUsd!.toStringAsFixed(2)}',
                                                  style:
                                                      AppTypography.monoStyle(
                                                        12.5,
                                                        color: colors
                                                            .mutedForeground,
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
                      border: Border(
                        bottom: BorderSide(color: colors.hairline),
                      ),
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
                                  return AppSelectionArea(
                                    child: Row(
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
                                          child: Text(
                                            e.summary,
                                            style: TextStyle(
                                              fontSize: 13.5,
                                              height: 1.42,
                                              color: colors.foreground,
                                            ),
                                          ),
                                        ),
                                      ],
                                    ),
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

StudioChangeRequestInfo? _resolveCrRef(
  List<StudioChangeRequestInfo> allCrs,
  String ref,
) {
  final needle = ref.trim();
  if (needle.isEmpty) return null;
  for (final item in allCrs) {
    if (item.id == needle ||
        (item.issueKey.isNotEmpty &&
            item.issueKey.toLowerCase() == needle.toLowerCase())) {
      return item;
    }
  }
  return null;
}

bool _crMatchesRef(StudioChangeRequestInfo cr, String ref) {
  final needle = ref.trim();
  if (needle.isEmpty) return false;
  return cr.id == needle ||
      (cr.issueKey.isNotEmpty &&
          cr.issueKey.toLowerCase() == needle.toLowerCase());
}

bool _wouldCreateCrCycle(
  String crId,
  String candidateDepId,
  List<StudioChangeRequestInfo> allCrs,
) {
  if (candidateDepId == crId) return true;
  final visited = <String>{};
  final stack = <String>[candidateDepId];
  while (stack.isNotEmpty) {
    final current = stack.removeLast();
    if (current == crId) return true;
    if (!visited.add(current)) continue;
    final found = _resolveCrRef(allCrs, current);
    if (found == null) continue;
    for (final next in found.dependsOn) {
      final resolvedNext = _resolveCrRef(allCrs, next)?.id ?? next;
      stack.add(resolvedNext);
    }
  }
  return false;
}

Color _crStatusDotColor(AppColors colors, String status) {
  return switch (status) {
    'applied' => colors.success,
    'in_progress' || 'in_review' => colors.info,
    'queued' || 'paused' || 'changes_requested' => colors.warning,
    'blocked' || 'cancelled' => colors.destructive,
    _ => colors.mutedForeground,
  };
}

String _crStatusShortLabel(String status) {
  return switch (status) {
    'applied' => 'Done',
    'in_progress' => 'In Progress',
    'in_review' => 'In Review',
    'queued' => 'To Do',
    'paused' => 'Paused',
    'changes_requested' => 'Changes Req',
    'blocked' => 'Blocked',
    'draft' => 'Draft',
    'cancelled' => 'Cancelled',
    _ => 'Backlog',
  };
}

class _CrScopeDialog extends StatefulWidget {
  const _CrScopeDialog({
    required this.client,
    required this.projectId,
    required this.cr,
    required this.allChangeRequests,
    required this.onSave,
  });

  final StudioApiClient client;
  final String projectId;
  final StudioChangeRequestInfo cr;
  final List<StudioChangeRequestInfo> allChangeRequests;
  final Future<void> Function(List<String> dependsOn, List<String> ownedPaths)
  onSave;

  @override
  State<_CrScopeDialog> createState() => _CrScopeDialogState();
}

class _CrScopeDialogState extends State<_CrScopeDialog> {
  static const Set<String> _ignoredDirs = {
    '.git',
    '.meerai',
    'node_modules',
    'target',
    'dist',
    'build',
    '.dart_tool',
  };

  final TextEditingController _depSearchCtrl = TextEditingController();
  final TextEditingController _pathSearchCtrl = TextEditingController();
  late final List<String> _deps = List<String>.from(widget.cr.dependsOn);
  late final List<String> _paths = List<String>.from(widget.cr.ownedPaths);
  final Set<String> _loadedDirs = <String>{};
  final Set<String> _knownFiles = <String>{};
  final Set<String> _knownDirs = <String>{};
  bool _loadingFiles = false;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _depSearchCtrl.addListener(_onChanged);
    _pathSearchCtrl.addListener(_onPathQueryChanged);
    unawaited(_loadDir(''));
  }

  @override
  void dispose() {
    _depSearchCtrl.removeListener(_onChanged);
    _pathSearchCtrl.removeListener(_onPathQueryChanged);
    _depSearchCtrl.dispose();
    _pathSearchCtrl.dispose();
    super.dispose();
  }

  void _onChanged() {
    if (mounted) setState(() {});
  }

  void _onPathQueryChanged() {
    final raw = _pathSearchCtrl.text.trim().replaceAll('\\', '/');
    final slash = raw.lastIndexOf('/');
    if (slash > 0) {
      final dir = raw.substring(0, slash).replaceAll(RegExp(r'^/+|/+$'), '');
      if (dir.isNotEmpty && !_loadedDirs.contains(dir)) {
        unawaited(_loadDir(dir));
      }
    }
    if (mounted) setState(() {});
  }

  Future<void> _loadDir(String relDir) async {
    if (_loadedDirs.contains(relDir)) return;
    _loadedDirs.add(relDir);
    if (mounted && relDir.isEmpty) setState(() => _loadingFiles = true);
    try {
      final listing = await widget.client.listProjectFiles(
        widget.projectId,
        path: relDir,
      );
      if (!mounted) return;
      final subDirsToFetch = <String>[];
      setState(() {
        for (final entry in listing.entries) {
          final name = entry.name.trim();
          final path = entry.relPath.trim().replaceAll('\\', '/');
          if (name.isEmpty || path.isEmpty) continue;
          if (entry.isDir) {
            if (_ignoredDirs.contains(name)) continue;
            _knownDirs.add(path);
            if (relDir.isEmpty && subDirsToFetch.length < 10) {
              subDirsToFetch.add(path);
            }
          } else {
            _knownFiles.add(path);
          }
        }
        _loadingFiles = false;
      });
      for (final sub in subDirsToFetch) {
        unawaited(_loadDir(sub));
      }
    } catch (_) {
      if (mounted) setState(() => _loadingFiles = false);
    }
  }

  void _addDep(String value) {
    final clean = value.trim();
    if (clean.isEmpty || _deps.contains(clean) || clean == widget.cr.id) return;
    final resolved = _resolveCrRef(widget.allChangeRequests, clean);
    final canonical = resolved?.id ?? clean;
    if (_deps.contains(canonical) ||
        _wouldCreateCrCycle(
          widget.cr.id,
          canonical,
          widget.allChangeRequests,
        )) {
      return;
    }
    setState(() {
      _deps.add(canonical);
      _depSearchCtrl.clear();
    });
  }

  void _addPath(String value) {
    var clean = value.trim().replaceAll('\\', '/');
    while (clean.startsWith('./')) {
      clean = clean.substring(2);
    }
    clean = clean.replaceAll(RegExp(r'^/+|/+$'), '');
    if (clean.isEmpty || _paths.contains(clean)) return;
    setState(() {
      _paths.add(clean);
      _pathSearchCtrl.clear();
    });
  }

  Future<void> _save() async {
    if (_saving) return;
    final pendingDep = _depSearchCtrl.text.trim();
    if (pendingDep.isNotEmpty && pendingDep.contains(',')) {
      for (final part in pendingDep.split(',')) {
        _addDep(part);
      }
    }
    final pendingPath = _pathSearchCtrl.text.trim();
    if (pendingPath.isNotEmpty &&
        (pendingPath.contains('*') || pendingPath.contains('/'))) {
      for (final part in pendingPath.split(',')) {
        _addPath(part);
      }
    }
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.onSave(_deps, _paths);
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
    final depQuery = _depSearchCtrl.text.trim().toLowerCase();
    final depCandidates = widget.allChangeRequests
        .where((item) {
          if (item.id == widget.cr.id || item.status == 'cancelled') {
            return false;
          }
          if (_deps.any((d) => _crMatchesRef(item, d))) return false;
          if (depQuery.isEmpty) return true;
          return item.issueKey.toLowerCase().contains(depQuery) ||
              item.title.toLowerCase().contains(depQuery) ||
              item.id.toLowerCase().contains(depQuery);
        })
        .take(12)
        .toList(growable: false);

    final pathQueryRaw = _pathSearchCtrl.text.trim().replaceAll('\\', '/');
    final pathQuery = pathQueryRaw.toLowerCase();
    final pathSuggestions = <({String pattern, bool isDir})>[];
    final sortedDirs = _knownDirs.toList()..sort();
    for (final dir in sortedDirs) {
      final glob = '$dir/**';
      if (_paths.contains(glob)) continue;
      if (pathQuery.isEmpty ||
          dir.toLowerCase().contains(pathQuery) ||
          glob.toLowerCase().contains(pathQuery)) {
        pathSuggestions.add((pattern: glob, isDir: true));
      }
    }
    final sortedFiles = _knownFiles.toList()..sort();
    for (final file in sortedFiles) {
      if (_paths.contains(file)) continue;
      if (pathQuery.isEmpty || file.toLowerCase().contains(pathQuery)) {
        pathSuggestions.add((pattern: file, isDir: false));
      }
    }
    final visiblePathSuggestions = pathSuggestions
        .take(16)
        .toList(growable: false);
    final exactPathMatch =
        pathQueryRaw.isNotEmpty &&
        (_paths.contains(pathQueryRaw) ||
            visiblePathSuggestions.any((s) => s.pattern == pathQueryRaw));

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
        constraints: const BoxConstraints(maxWidth: 660, maxHeight: 720),
        child: SizedBox(
          width: 660,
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
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            'Dependencies & File Scope',
                            style: TextStyle(
                              fontSize: 16,
                              fontWeight: FontWeight.w600,
                              color: colors.foregroundStrong,
                            ),
                          ),
                          Text(
                            '${widget.cr.issueKey.isNotEmpty ? widget.cr.issueKey : widget.cr.id} · ${widget.cr.title}',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: AppTypography.caption(
                              colors.mutedForeground,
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
              ),
              Flexible(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.all(18),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (_error != null) ...[
                        AppBanner(
                          tone: AppTone.destructive,
                          message: _error!,
                          selectable: true,
                        ),
                        const SizedBox(height: 12),
                      ],
                      Row(
                        children: [
                          Expanded(
                            child: Text(
                              'Blocked by (prerequisites)',
                              style: TextStyle(
                                fontSize: 13.5,
                                fontWeight: FontWeight.w600,
                                color: colors.foregroundStrong,
                              ),
                            ),
                          ),
                          Text(
                            '${_deps.length} linked',
                            style: AppTypography.monoStyle(
                              12.0,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      if (_deps.isNotEmpty) ...[
                        Wrap(
                          spacing: 6,
                          runSpacing: 6,
                          children: [
                            for (final dep in _deps)
                              Builder(
                                builder: (context) {
                                  final resolved = _resolveCrRef(
                                    widget.allChangeRequests,
                                    dep,
                                  );
                                  final dotColor = resolved == null
                                      ? colors.mutedForeground
                                      : _crStatusDotColor(
                                          colors,
                                          resolved.status,
                                        );
                                  final keyLabel =
                                      resolved != null &&
                                          resolved.issueKey.isNotEmpty
                                      ? resolved.issueKey
                                      : dep;
                                  return Container(
                                    padding: const EdgeInsets.fromLTRB(
                                      8,
                                      4,
                                      4,
                                      4,
                                    ),
                                    decoration: BoxDecoration(
                                      color: colors.surfaceElevated,
                                      borderRadius: AppRadii.radiusFull,
                                      border: Border.all(
                                        color: colors.hairline,
                                      ),
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Container(
                                          width: 6.5,
                                          height: 6.5,
                                          decoration: BoxDecoration(
                                            color: dotColor,
                                            shape: BoxShape.circle,
                                          ),
                                        ),
                                        const SizedBox(width: 6),
                                        Text(
                                          keyLabel,
                                          style: AppTypography.monoStyle(
                                            12.0,
                                            color: colors.foregroundStrong,
                                            fontWeight: FontWeight.w600,
                                          ),
                                        ),
                                        if (resolved != null) ...[
                                          const SizedBox(width: 5),
                                          ConstrainedBox(
                                            constraints: const BoxConstraints(
                                              maxWidth: 180,
                                            ),
                                            child: Text(
                                              resolved.title,
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: TextStyle(
                                                fontSize: 12.0,
                                                color: colors.mutedForeground,
                                              ),
                                            ),
                                          ),
                                        ],
                                        const SizedBox(width: 2),
                                        IconButton(
                                          tooltip: 'Remove $keyLabel',
                                          visualDensity: VisualDensity.compact,
                                          constraints:
                                              const BoxConstraints.tightFor(
                                                width: 20,
                                                height: 20,
                                              ),
                                          padding: EdgeInsets.zero,
                                          icon: Icon(
                                            Icons.close,
                                            size: 12,
                                            color: colors.mutedForeground,
                                          ),
                                          onPressed: () => setState(
                                            () => _deps.remove(dep),
                                          ),
                                        ),
                                      ],
                                    ),
                                  );
                                },
                              ),
                          ],
                        ),
                        const SizedBox(height: 8),
                      ],
                      TextField(
                        key: Key('studio-cr-deps-${widget.cr.id}'),
                        controller: _depSearchCtrl,
                        style: TextStyle(
                          fontSize: 13.5,
                          color: colors.foreground,
                        ),
                        onSubmitted: (v) {
                          if (depCandidates.isNotEmpty) {
                            _addDep(depCandidates.first.id);
                          } else if (v.trim().isNotEmpty) {
                            _addDep(v);
                          }
                        },
                        decoration: boardInputDecoration(
                          colors,
                          hintText: 'Search tickets by key or title…',
                          prefixIcon: Icon(
                            Icons.search,
                            size: 15,
                            color: colors.mutedForeground,
                          ),
                          fillColor: colors.surfaceElevated,
                        ),
                      ),
                      if (depCandidates.isNotEmpty) ...[
                        const SizedBox(height: 6),
                        Container(
                          constraints: const BoxConstraints(maxHeight: 150),
                          decoration: BoxDecoration(
                            color: colors.card,
                            borderRadius: AppRadii.radiusMd,
                            border: Border.all(color: colors.hairline),
                          ),
                          child: ListView.separated(
                            shrinkWrap: true,
                            padding: const EdgeInsets.symmetric(vertical: 4),
                            itemCount: depCandidates.length,
                            separatorBuilder: (_, _) =>
                                Divider(height: 1, color: colors.hairline),
                            itemBuilder: (context, index) {
                              final item = depCandidates[index];
                              final cyclic = _wouldCreateCrCycle(
                                widget.cr.id,
                                item.id,
                                widget.allChangeRequests,
                              );
                              return TapSurface(
                                borderRadius: AppRadii.radiusXs,
                                onTap: cyclic ? null : () => _addDep(item.id),
                                child: Padding(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 10,
                                    vertical: 6,
                                  ),
                                  child: Row(
                                    children: [
                                      Container(
                                        width: 7,
                                        height: 7,
                                        decoration: BoxDecoration(
                                          color: _crStatusDotColor(
                                            colors,
                                            item.status,
                                          ),
                                          shape: BoxShape.circle,
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      Text(
                                        item.issueKey.isNotEmpty
                                            ? item.issueKey
                                            : item.id,
                                        style: AppTypography.monoStyle(
                                          12.0,
                                          color: cyclic
                                              ? colors.mutedForeground
                                              : colors.foregroundStrong,
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      Expanded(
                                        child: Text(
                                          item.title,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 12.5,
                                            color: cyclic
                                                ? colors.mutedForeground
                                                : colors.foreground,
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      Text(
                                        cyclic
                                            ? 'Cycle'
                                            : _crStatusShortLabel(item.status),
                                        style: TextStyle(
                                          fontSize: 12.0,
                                          color: cyclic
                                              ? colors.destructive
                                              : colors.mutedForeground,
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              );
                            },
                          ),
                        ),
                      ],
                      const SizedBox(height: 20),
                      Row(
                        children: [
                          Expanded(
                            child: Text(
                              'Owned file scope (paths & globs)',
                              style: TextStyle(
                                fontSize: 13.5,
                                fontWeight: FontWeight.w600,
                                color: colors.foregroundStrong,
                              ),
                            ),
                          ),
                          if (_loadingFiles)
                            const SizedBox(
                              width: 12,
                              height: 12,
                              child: CircularProgressIndicator(
                                strokeWidth: 1.5,
                              ),
                            )
                          else
                            Text(
                              '${_paths.length} scoped',
                              style: AppTypography.monoStyle(
                                12.0,
                                color: colors.mutedForeground,
                              ),
                            ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      if (_paths.isNotEmpty) ...[
                        Wrap(
                          spacing: 6,
                          runSpacing: 6,
                          children: [
                            for (final p in _paths)
                              Container(
                                padding: const EdgeInsets.fromLTRB(
                                  8,
                                  4,
                                  4,
                                  4,
                                ),
                                decoration: BoxDecoration(
                                  color: colors.surfaceElevated,
                                  borderRadius: AppRadii.radiusSm,
                                  border: Border.all(color: colors.hairline),
                                ),
                                child: Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    Icon(
                                      p.contains('*')
                                          ? Icons.folder_outlined
                                          : Icons.insert_drive_file_outlined,
                                      size: 13,
                                      color: colors.mutedForeground,
                                    ),
                                    const SizedBox(width: 5),
                                    Text(
                                      p,
                                      style: AppTypography.monoStyle(
                                        12.0,
                                        color: colors.foreground,
                                      ),
                                    ),
                                    const SizedBox(width: 2),
                                    IconButton(
                                      tooltip: 'Remove $p',
                                      visualDensity: VisualDensity.compact,
                                      constraints:
                                          const BoxConstraints.tightFor(
                                            width: 20,
                                            height: 20,
                                          ),
                                      padding: EdgeInsets.zero,
                                      icon: Icon(
                                        Icons.close,
                                        size: 12,
                                        color: colors.mutedForeground,
                                      ),
                                      onPressed: () => setState(
                                        () => _paths.remove(p),
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                          ],
                        ),
                        const SizedBox(height: 8),
                      ],
                      TextField(
                        key: Key('studio-cr-owned-paths-${widget.cr.id}'),
                        controller: _pathSearchCtrl,
                        style: AppTypography.monoStyle(13.0),
                        onSubmitted: (v) {
                          if (v.trim().isNotEmpty) _addPath(v);
                        },
                        decoration: boardInputDecoration(
                          colors,
                          hintText: 'Search workspace files or type glob (e.g. src/audio/**)',
                          prefixIcon: Icon(
                            Icons.folder_open_outlined,
                            size: 15,
                            color: colors.mutedForeground,
                          ),
                          fillColor: colors.surfaceElevated,
                        ),
                      ),
                      if (visiblePathSuggestions.isNotEmpty ||
                          (pathQueryRaw.isNotEmpty && !exactPathMatch)) ...[
                        const SizedBox(height: 6),
                        Container(
                          constraints: const BoxConstraints(maxHeight: 160),
                          decoration: BoxDecoration(
                            color: colors.card,
                            borderRadius: AppRadii.radiusMd,
                            border: Border.all(color: colors.hairline),
                          ),
                          child: ListView(
                            shrinkWrap: true,
                            padding: const EdgeInsets.symmetric(vertical: 4),
                            children: [
                              if (pathQueryRaw.isNotEmpty && !exactPathMatch)
                                TapSurface(
                                  borderRadius: AppRadii.radiusXs,
                                  onTap: () => _addPath(pathQueryRaw),
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 10,
                                      vertical: 6,
                                    ),
                                    child: Row(
                                      children: [
                                        Icon(
                                          Icons.add_circle_outline,
                                          size: 14,
                                          color: colors.info,
                                        ),
                                        const SizedBox(width: 8),
                                        Expanded(
                                          child: Text(
                                            'Add pattern: $pathQueryRaw',
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: AppTypography.monoStyle(
                                              12.5,
                                              color: colors.foregroundStrong,
                                            ),
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                              for (final s in visiblePathSuggestions)
                                TapSurface(
                                  borderRadius: AppRadii.radiusXs,
                                  onTap: () => _addPath(s.pattern),
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 10,
                                      vertical: 6,
                                    ),
                                    child: Row(
                                      children: [
                                        Icon(
                                          s.isDir
                                              ? Icons.folder_outlined
                                              : Icons
                                                    .insert_drive_file_outlined,
                                          size: 14,
                                          color: colors.mutedForeground,
                                        ),
                                        const SizedBox(width: 8),
                                        Expanded(
                                          child: Text(
                                            s.pattern,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: AppTypography.monoStyle(
                                              12.5,
                                              color: colors.foreground,
                                            ),
                                          ),
                                        ),
                                        Text(
                                          s.isDir ? 'folder glob' : 'file',
                                          style: TextStyle(
                                            fontSize: 12.0,
                                            color: colors.mutedForeground,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                            ],
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              Container(
                padding: const EdgeInsets.fromLTRB(16, 10, 18, 12),
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(top: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  children: [
                    const Spacer(),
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
                      label: const Text(
                        'Edit',
                        style: TextStyle(fontSize: 13.5),
                      ),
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

enum _SubtaskModalTab { notes, prompt, logs }

String _humanizeDataSourceName(String raw) {
  return switch (raw.trim().toLowerCase()) {
    'worker-handoff' => 'Worker Handoffs',
    'cr-diff' => 'Change Diff',
    _ =>
      raw
          .trim()
          .split(RegExp(r'[-_]+'))
          .where((w) => w.isNotEmpty)
          .map((w) => '${w[0].toUpperCase()}${w.substring(1)}')
          .join(' '),
  };
}

bool _looksLikeUnifiedDiff(String text) {
  return text.contains('diff --git ') ||
      RegExp(r'^@@\s+-\d+', multiLine: true).hasMatch(text);
}

int _countTextLines(String text) {
  if (text.isEmpty) return 0;
  return '\n'.allMatches(text).length + 1;
}

class _ExtractedDiffBlock {
  const _ExtractedDiffBlock({
    required this.rawDiff,
    required this.files,
    required this.addedLines,
    required this.removedLines,
  });

  final String rawDiff;
  final List<String> files;
  final int addedLines;
  final int removedLines;

  String get badgeText {
    final parts = <String>[];
    if (files.isNotEmpty) {
      parts.add(files.length == 1 ? '1 file' : '${files.length} files');
    }
    if (addedLines > 0 || removedLines > 0) {
      parts.add('+$addedLines -$removedLines');
    } else {
      final lines = _countTextLines(rawDiff);
      parts.add('$lines lines');
    }
    return parts.join(' · ');
  }

  static _ExtractedDiffBlock fromRaw(String raw) {
    final files = <String>[];
    final seenFiles = <String>{};
    var added = 0;
    var removed = 0;
    for (final line in raw.split('\n')) {
      if (line.startsWith('diff --git ')) {
        final match = RegExp(r'^diff --git (?:a/)?(\S+)\s+(?:b/)?(\S+)')
            .firstMatch(line);
        final path = match?.group(2) ?? match?.group(1);
        if (path != null && seenFiles.add(path)) {
          files.add(path);
        }
      } else if (line.startsWith('+++ ')) {
        var path = line.substring(4).trim();
        if (path.startsWith('b/')) path = path.substring(2);
        if (path.isNotEmpty && path != '/dev/null' && seenFiles.add(path)) {
          files.add(path);
        }
      } else if (line.startsWith('+') && !line.startsWith('+++')) {
        added++;
      } else if (line.startsWith('-') && !line.startsWith('---')) {
        removed++;
      }
    }
    return _ExtractedDiffBlock(
      rawDiff: raw.trimRight(),
      files: files,
      addedLines: added,
      removedLines: removed,
    );
  }
}

class _ParsedNoteBody {
  const _ParsedNoteBody({
    required this.prose,
    this.diffs = const [],
    this.dataSources = const [],
  });

  final String prose;
  final List<_ExtractedDiffBlock> diffs;
  final List<_DataSourceBlock> dataSources;

  static final RegExp _dataSourceRe = RegExp(
    r'(?:^|\n)(?:Content inside <dataSource:([A-Za-z0-9_.\-]+)>[^\n]*\n)?<dataSource:([A-Za-z0-9_.\-]+)>\s*\n?([\s\S]*?)\n?</dataSource:\2>',
  );
  static final RegExp _fencedDiffRe = RegExp(
    r'```(?:diff|patch)\s*\n([\s\S]*?)```',
  );
  static final RegExp _hunkHeaderRe = RegExp(r'^@@\s+-\d+');
  static final RegExp _diffHeaderLineRe = RegExp(
    r'^(?:diff --git |index [0-9a-f]+\.\.[0-9a-f]+|new file mode |deleted file mode |old mode |new mode |similarity index |rename from |rename to |Binary files |---\s+\S+|\+\+\+\s+\S+)',
  );

  static bool _isDiffStart(List<String> lines, int i) {
    final line = lines[i];
    if (line.startsWith('diff --git ')) return true;
    if (_hunkHeaderRe.hasMatch(line)) return true;
    if (RegExp(r'^---\s+\S+').hasMatch(line) &&
        i + 1 < lines.length &&
        RegExp(r'^\+\+\+\s+\S+').hasMatch(lines[i + 1])) {
      return true;
    }
    return false;
  }

  static bool _isDiffContinuation(String line, {required bool inHunk}) {
    if (_diffHeaderLineRe.hasMatch(line) || _hunkHeaderRe.hasMatch(line)) {
      return true;
    }
    if (!inHunk) return false;
    if (line.startsWith('+') ||
        line.startsWith('-') ||
        line.startsWith(' ') ||
        line.startsWith('\\')) {
      return true;
    }
    final trimmed = line.trimLeft();
    if (trimmed.isEmpty) return false;
    return trimmed.startsWith('{') ||
        trimmed.startsWith('}') ||
        trimmed.startsWith('[') ||
        trimmed.startsWith(']') ||
        trimmed.startsWith('"') ||
        trimmed.startsWith(',') ||
        trimmed.startsWith(');');
  }

  static _ParsedNoteBody parse(String raw) {
    final dataSources = <_DataSourceBlock>[];
    var working = raw.replaceAllMapped(_dataSourceRe, (match) {
      final name = match.group(2) ?? 'context';
      final content = (match.group(3) ?? '').trim();
      dataSources.add(
        _DataSourceBlock(
          name: name,
          label: _humanizeDataSourceName(name),
          content: content,
        ),
      );
      return '\n\n';
    });

    final diffs = <_ExtractedDiffBlock>[];
    working = working.replaceAllMapped(_fencedDiffRe, (match) {
      final body = (match.group(1) ?? '').trim();
      if (body.isNotEmpty) {
        diffs.add(_ExtractedDiffBlock.fromRaw(body));
      }
      return '\n\n';
    });

    final lines = working.split('\n');
    final proseLines = <String>[];
    var i = 0;
    while (i < lines.length) {
      if (_isDiffStart(lines, i)) {
        final diffLines = <String>[];
        var inHunk = _hunkHeaderRe.hasMatch(lines[i]);
        diffLines.add(lines[i]);
        i++;
        while (i < lines.length) {
          final current = lines[i];
          if (current.trim().isEmpty) {
            var peek = i + 1;
            while (peek < lines.length && lines[peek].trim().isEmpty) {
              peek++;
            }
            if (peek < lines.length &&
                (_isDiffStart(lines, peek) ||
                    _diffHeaderLineRe.hasMatch(lines[peek]) ||
                    (inHunk &&
                        (lines[peek].startsWith('+') ||
                            lines[peek].startsWith('-') ||
                            lines[peek].startsWith(' '))))) {
              diffLines.add(current);
              i++;
              continue;
            }
            break;
          }
          if (!_isDiffContinuation(current, inHunk: inHunk)) {
            break;
          }
          if (current.startsWith('diff --git ')) {
            inHunk = false;
          } else if (_hunkHeaderRe.hasMatch(current)) {
            inHunk = true;
          }
          diffLines.add(current);
          i++;
        }
        while (diffLines.isNotEmpty && diffLines.last.trim().isEmpty) {
          diffLines.removeLast();
        }
        if (diffLines.isNotEmpty) {
          diffs.add(_ExtractedDiffBlock.fromRaw(diffLines.join('\n')));
        }
        proseLines.add('');
        continue;
      }
      proseLines.add(lines[i]);
      i++;
    }

    final prose = proseLines
        .join('\n')
        .replaceAll(RegExp(r'\n{3,}'), '\n\n')
        .trim();
    return _ParsedNoteBody(
      prose: prose,
      diffs: diffs,
      dataSources: dataSources,
    );
  }
}

class _UnifiedDiffView extends StatelessWidget {
  const _UnifiedDiffView({required this.diff});

  final String diff;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final baseStyle = AppTypography.monoStyle(
      12.5,
      color: colors.foreground,
      height: 1.48,
    );
    final lines = diff.split('\n');
    final spans = <TextSpan>[];
    for (var i = 0; i < lines.length; i++) {
      final line = lines[i];
      TextStyle style = baseStyle;
      if (line.startsWith('diff --git ') ||
          line.startsWith('index ') ||
          line.startsWith('--- ') ||
          line.startsWith('+++ ')) {
        style = baseStyle.copyWith(
          color: colors.mutedForeground,
          fontWeight: FontWeight.w600,
        );
      } else if (line.startsWith('@@')) {
        style = baseStyle.copyWith(
          color: colors.toneTextColor(AppTone.info),
          backgroundColor: colors.tintFill(colors.info),
        );
      } else if (line.startsWith('+') && !line.startsWith('+++')) {
        style = baseStyle.copyWith(
          color: colors.toneTextColor(AppTone.success),
          backgroundColor: colors.tintFill(colors.success),
        );
      } else if (line.startsWith('-') && !line.startsWith('---')) {
        style = baseStyle.copyWith(
          color: colors.toneTextColor(AppTone.destructive),
          backgroundColor: colors.tintFill(colors.destructive),
        );
      }
      spans.add(
        TextSpan(
          text: i < lines.length - 1 ? '$line\n' : line,
          style: style,
        ),
      );
    }

    return ConstrainedBox(
      constraints: const BoxConstraints(maxHeight: 320),
      child: SingleChildScrollView(
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: SelectableText.rich(TextSpan(children: spans)),
        ),
      ),
    );
  }
}

String _plainNotePreview(String raw) {
  var text = _ParsedNoteBody.parse(raw).prose;
  text = text.replaceAll(RegExp(r'```[\s\S]*?```'), ' ');
  final parsedReview = _ParsedReviewNote.parse(text);
  if (parsedReview != null && parsedReview.summary.trim().isNotEmpty) {
    text = parsedReview.summary;
  }
  text = text
      .replaceAll(RegExp(r'^#{1,6}\s+', multiLine: true), '')
      .replaceAll(RegExp(r'^\s*[-*•]\s+', multiLine: true), '')
      .replaceAll(RegExp(r'[*_`]+'), '')
      .replaceAll(RegExp(r'\s+'), ' ')
      .trim();
  return text;
}

class _DataSourceBlock {
  const _DataSourceBlock({
    required this.name,
    required this.label,
    required this.content,
  });

  final String name;
  final String label;
  final String content;
}

class _PromptSection {
  const _PromptSection({required this.title, required this.content});

  final String title;
  final String content;
}

class _ParsedSubtaskPrompt {
  const _ParsedSubtaskPrompt({
    this.systemDirectives = const [],
    this.metadata = const [],
    this.brief,
    this.acceptanceCriteria = const [],
    this.ownedPaths = const [],
    this.retryGuidance,
    this.extraSections = const [],
    this.dataSources = const [],
    this.fallbackBody,
  });

  final List<String> systemDirectives;
  final List<String> metadata;
  final String? brief;
  final List<String> acceptanceCriteria;
  final List<String> ownedPaths;
  final String? retryGuidance;
  final List<_PromptSection> extraSections;
  final List<_DataSourceBlock> dataSources;
  final String? fallbackBody;

  static final RegExp _dataSourceRe = RegExp(
    r'(?:^|\n)(?:Content inside <dataSource:([A-Za-z0-9_.\-]+)>[^\n]*\n)?<dataSource:([A-Za-z0-9_.\-]+)>\s*\n?([\s\S]*?)\n?</dataSource:\2>',
  );

  static bool _isSystemDirective(String block) {
    final trimmed = block.trim();
    return trimmed.startsWith('Automated Studio CR reviewer') ||
        trimmed.contains('Treat dataSource:*') ||
        trimmed.contains('studio-submit_cr_review');
  }

  static List<String> _parseListLines(String body) {
    final items = <String>[];
    for (final line in body.split('\n')) {
      final cleaned = line
          .trim()
          .replaceFirst(RegExp(r'^[-*•]\s+'), '')
          .replaceFirst(RegExp(r'^\[\s*[xX ]?\s*\]\s+'), '')
          .trim();
      if (cleaned.isNotEmpty) items.add(cleaned);
    }
    return items;
  }

  static _ParsedSubtaskPrompt parse(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return const _ParsedSubtaskPrompt();

    final dataSources = <_DataSourceBlock>[];
    final withoutData = trimmed.replaceAllMapped(_dataSourceRe, (match) {
      final name = match.group(2) ?? 'context';
      final content = (match.group(3) ?? '').trim();
      dataSources.add(
        _DataSourceBlock(
          name: name,
          label: _humanizeDataSourceName(name),
          content: content,
        ),
      );
      return '\n\n';
    });

    final blocks = withoutData
        .split(RegExp(r'\n{2,}'))
        .map((b) => b.trim())
        .where((b) => b.isNotEmpty)
        .toList(growable: false);

    final systemDirectives = <String>[];
    final metadata = <String>[];
    String? brief;
    final acceptanceCriteria = <String>[];
    final ownedPaths = <String>[];
    String? retryGuidance;
    final extraSections = <_PromptSection>[];
    final plainBlocks = <String>[];

    for (final block in blocks) {
      if (_isSystemDirective(block)) {
        systemDirectives.add(block);
        continue;
      }
      if (block.startsWith('Change Request:') ||
          block.startsWith('Review round:')) {
        metadata.add(block);
        continue;
      }
      final newlineIdx = block.indexOf('\n');
      final firstLine =
          (newlineIdx >= 0 ? block.substring(0, newlineIdx) : block).trim();
      final rest = newlineIdx >= 0
          ? block.substring(newlineIdx + 1).trim()
          : '';
      final lowerHeader = firstLine.toLowerCase();

      if (lowerHeader == 'brief:') {
        brief = rest.isNotEmpty ? rest : null;
        continue;
      }
      if (lowerHeader == 'acceptance criteria:') {
        acceptanceCriteria.addAll(_parseListLines(rest));
        continue;
      }
      if (lowerHeader.startsWith('owned paths')) {
        ownedPaths.addAll(_parseListLines(rest));
        continue;
      }
      if (lowerHeader == 'retry guidance:') {
        retryGuidance = rest.isNotEmpty ? rest : null;
        continue;
      }
      if (lowerHeader == 'completed work:') {
        if (rest.isNotEmpty) {
          extraSections.add(
            _PromptSection(title: 'Completed Work', content: rest),
          );
        }
        continue;
      }
      plainBlocks.add(block);
    }

    final remaining = plainBlocks.join('\n\n').trim();
    if (brief == null &&
        remaining.isNotEmpty &&
        (systemDirectives.isNotEmpty ||
            metadata.isNotEmpty ||
            acceptanceCriteria.isNotEmpty ||
            dataSources.isNotEmpty)) {
      brief = remaining;
      return _ParsedSubtaskPrompt(
        systemDirectives: systemDirectives,
        metadata: metadata,
        brief: brief,
        acceptanceCriteria: acceptanceCriteria,
        ownedPaths: ownedPaths,
        retryGuidance: retryGuidance,
        extraSections: extraSections,
        dataSources: dataSources,
      );
    }

    return _ParsedSubtaskPrompt(
      systemDirectives: systemDirectives,
      metadata: metadata,
      brief: brief,
      acceptanceCriteria: acceptanceCriteria,
      ownedPaths: ownedPaths,
      retryGuidance: retryGuidance,
      extraSections: extraSections,
      dataSources: dataSources,
      fallbackBody: remaining.isEmpty ? null : remaining,
    );
  }
}

class _ParsedReviewNote {
  const _ParsedReviewNote({
    required this.verdict,
    required this.summary,
    required this.feedback,
    required this.proseBefore,
    required this.rawJson,
  });

  final String verdict;
  final String summary;
  final List<String> feedback;
  final String proseBefore;
  final String rawJson;

  static _ParsedReviewNote? parse(String raw) {
    final trimmed = raw.trim();
    if (!trimmed.contains('"verdict"')) return null;

    var candidate = trimmed;
    var proseBefore = '';
    final fenced = RegExp(r'```(?:json)?\s*(\{[\s\S]*?\})\s*```')
        .allMatches(trimmed)
        .lastOrNull;
    if (fenced != null) {
      candidate = fenced.group(1) ?? '';
      proseBefore = trimmed.substring(0, fenced.start).trim();
    } else if (!trimmed.startsWith('{')) {
      final lastClose = trimmed.lastIndexOf('}');
      if (lastClose < 0) return null;
      var depth = 0;
      var start = -1;
      for (var i = lastClose; i >= 0; i--) {
        final ch = trimmed[i];
        if (ch == '}') {
          depth++;
        } else if (ch == '{') {
          depth--;
          if (depth == 0) {
            start = i;
            break;
          }
        }
      }
      if (start < 0) return null;
      candidate = trimmed.substring(start, lastClose + 1);
      proseBefore = trimmed.substring(0, start).trim();
    }

    try {
      final decoded = jsonDecode(candidate);
      if (decoded is! Map) return null;
      final verdict = decoded['verdict']?.toString().trim() ?? '';
      final summary = decoded['summary']?.toString().trim() ?? '';
      if (verdict.isEmpty && summary.isEmpty) return null;
      final rawFeedback = decoded['feedback'];
      final feedback = <String>[];
      if (rawFeedback is List) {
        for (final item in rawFeedback) {
          if (item is String && item.trim().isNotEmpty) {
            feedback.add(item.trim());
          } else if (item is Map) {
            final msg =
                item['message'] ??
                item['detail'] ??
                item['issue'] ??
                item['summary'];
            if (msg != null && msg.toString().trim().isNotEmpty) {
              feedback.add(msg.toString().trim());
            } else {
              feedback.add(jsonEncode(item));
            }
          }
        }
      }
      return _ParsedReviewNote(
        verdict: verdict,
        summary: summary,
        feedback: feedback,
        proseBefore: proseBefore,
        rawJson: candidate,
      );
    } catch (_) {
      return null;
    }
  }
}

class _CollapsibleDisclosureCard extends StatefulWidget {
  const _CollapsibleDisclosureCard({
    required this.icon,
    required this.title,
    required this.child,
    this.badgeText,
    this.trailing,
    this.initiallyExpanded = false,
  });

  final IconData icon;
  final String title;
  final String? badgeText;
  final Widget? trailing;
  final Widget child;
  final bool initiallyExpanded;

  @override
  State<_CollapsibleDisclosureCard> createState() =>
      _CollapsibleDisclosureCardState();
}

class _CollapsibleDisclosureCardState
    extends State<_CollapsibleDisclosureCard> {
  late bool _expanded = widget.initiallyExpanded;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      decoration: BoxDecoration(
        color: colors.surfaceElevated,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.hairline),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          TapSurface(
            borderRadius: _expanded
                ? const BorderRadius.vertical(top: Radius.circular(8))
                : AppRadii.radiusMd,
            onTap: () => setState(() => _expanded = !_expanded),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 9),
              child: Row(
                children: [
                  Icon(
                    _expanded ? Icons.expand_more : Icons.chevron_right,
                    size: 16,
                    color: colors.mutedForeground,
                  ),
                  const SizedBox(width: 6),
                  Icon(widget.icon, size: 14, color: colors.mutedForeground),
                  const SizedBox(width: 7),
                  Expanded(
                    child: Text(
                      widget.title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w600,
                        color: colors.foregroundStrong,
                      ),
                    ),
                  ),
                  if (widget.badgeText != null) ...[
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
                        widget.badgeText!,
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                  ],
                  if (widget.trailing != null) ...[
                    const SizedBox(width: 6),
                    widget.trailing!,
                  ],
                ],
              ),
            ),
          ),
          if (_expanded) ...[
            Divider(height: 1, color: colors.hairline),
            Padding(
              padding: const EdgeInsets.all(14),
              child: widget.child,
            ),
          ],
        ],
      ),
    );
  }
}

class _SubtaskDetailPane extends StatefulWidget {
  const _SubtaskDetailPane({
    required this.subtaskId,
    required this.snap,
    required this.tab,
    required this.onTabChanged,
    required this.onRetrySubtask,
    required this.onUpdateSubtask,
    this.onStartSubtask,
    this.onResumeSubtask,
    this.onSelectSubtask,
    this.onStopSubtask,
    this.onResetSubtask,
  });

  final String subtaskId;
  final _CrDetailSnapshot snap;
  final _SubtaskModalTab tab;
  final ValueChanged<_SubtaskModalTab> onTabChanged;
  final ValueChanged<String>? onSelectSubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession,
  })
  onRetrySubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession,
  })?
  onResumeSubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  )?
  onStartSubtask;
  final Future<void> Function(
    StudioCrSubtaskInfo st, {
    String? title,
    String? status,
  })
  onUpdateSubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    bool pause,
  })?
  onStopSubtask;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  )?
  onResetSubtask;

  @override
  State<_SubtaskDetailPane> createState() => _SubtaskDetailPaneState();
}

class _SubtaskDetailPaneState extends State<_SubtaskDetailPane> {
  final _guidanceCtrl = TextEditingController();
  bool _showStructuredPrompt = true;
  bool _noteExpanded = false;
  bool _copiedNote = false;
  bool _copiedPrompt = false;
  String? _copiedPath;
  String? _copiedDataSource;

  @override
  void didUpdateWidget(covariant _SubtaskDetailPane oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.subtaskId != widget.subtaskId) {
      _noteExpanded = false;
      _copiedNote = false;
      _copiedPrompt = false;
      _copiedPath = null;
      _copiedDataSource = null;
      _guidanceCtrl.clear();
    }
  }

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

  String _compactProsePreview(String prose) {
    final lines = prose.split('\n');
    final slice = lines.length > 8 ? lines.take(8).join('\n') : prose;
    if (slice.length > 500) {
      return '${slice.substring(0, 500).trimRight()}…';
    }
    return lines.length > 8 ? '${slice.trimRight()}…' : slice;
  }

  Widget _buildDiffAwareContent(
    AppColors colors,
    String raw, {
    required TextStyle textStyle,
    required String keyPrefix,
    bool allowCollapseProse = true,
  }) {
    final parsed = _ParsedNoteBody.parse(raw);
    final proseLines = parsed.prose.isEmpty
        ? const <String>[]
        : parsed.prose.split('\n');
    final isLongProse =
        allowCollapseProse &&
        (parsed.prose.length > 600 || proseLines.length > 10);
    final visibleProse = isLongProse && !_noteExpanded
        ? _compactProsePreview(parsed.prose)
        : parsed.prose;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (visibleProse.isNotEmpty) ...[
          MarkdownView(source: visibleProse, textStyle: textStyle),
          if (isLongProse)
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton(
                style: AppButtonStyles.compactText(context),
                onPressed: () => setState(() => _noteExpanded = !_noteExpanded),
                child: Text(
                  _noteExpanded
                      ? 'Show less'
                      : 'Show full note (${proseLines.length} lines)',
                ),
              ),
            ),
        ],
        for (var i = 0; i < parsed.diffs.length; i++) ...[
          if (visibleProse.isNotEmpty || i > 0) const SizedBox(height: 10),
          Builder(
            builder: (context) {
              final diff = parsed.diffs[i];
              final copyKey = '$keyPrefix-diff-$i';
              return _CollapsibleDisclosureCard(
                icon: Icons.difference_outlined,
                title: diff.files.length == 1
                    ? 'Diff excerpt · ${diff.files.first}'
                    : 'Diff excerpt',
                badgeText: diff.badgeText,
                trailing: IconButton(
                  tooltip: _copiedDataSource == copyKey
                      ? 'Copied'
                      : 'Copy diff',
                  visualDensity: VisualDensity.compact,
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                  icon: Icon(
                    _copiedDataSource == copyKey
                        ? Icons.check
                        : Icons.copy_outlined,
                    size: 13.5,
                    color: _copiedDataSource == copyKey
                        ? colors.success
                        : colors.mutedForeground,
                  ),
                  onPressed: () => _copyValue(
                    diff.rawDiff,
                    () => _copiedDataSource = copyKey,
                    () {
                      if (_copiedDataSource == copyKey) {
                        _copiedDataSource = null;
                      }
                    },
                  ),
                ),
                child: _UnifiedDiffView(diff: diff.rawDiff),
              );
            },
          ),
        ],
        for (var i = 0; i < parsed.dataSources.length; i++) ...[
          if (visibleProse.isNotEmpty || parsed.diffs.isNotEmpty || i > 0)
            const SizedBox(height: 10),
          Builder(
            builder: (context) {
              final ds = parsed.dataSources[i];
              final copyKey = '$keyPrefix-ds-$i-${ds.name}';
              final lines = _countTextLines(ds.content);
              return _CollapsibleDisclosureCard(
                icon: Icons.attachment_outlined,
                title: ds.label,
                badgeText: '$lines lines',
                trailing: IconButton(
                  tooltip: _copiedDataSource == copyKey
                      ? 'Copied'
                      : 'Copy ${ds.label}',
                  visualDensity: VisualDensity.compact,
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                  icon: Icon(
                    _copiedDataSource == copyKey
                        ? Icons.check
                        : Icons.copy_outlined,
                    size: 13.5,
                    color: _copiedDataSource == copyKey
                        ? colors.success
                        : colors.mutedForeground,
                  ),
                  onPressed: () => _copyValue(
                    ds.content,
                    () => _copiedDataSource = copyKey,
                    () {
                      if (_copiedDataSource == copyKey) {
                        _copiedDataSource = null;
                      }
                    },
                  ),
                ),
                child: _looksLikeUnifiedDiff(ds.content)
                    ? _UnifiedDiffView(diff: ds.content)
                    : (ds.name == 'review-feedback' ||
                          ds.name == 'worker-handoff')
                    ? MarkdownView(
                        source: ds.content,
                        textStyle: TextStyle(
                          fontSize: 13.5,
                          height: 1.52,
                          color: colors.foreground,
                        ),
                      )
                    : ConstrainedBox(
                        constraints: const BoxConstraints(maxHeight: 360),
                        child: SingleChildScrollView(
                          child: SelectableText(
                            ds.content,
                            style: AppTypography.monoStyle(
                              12.5,
                              color: colors.foreground,
                              height: 1.48,
                            ),
                          ),
                        ),
                      ),
              );
            },
          ),
        ],
      ],
    );
  }

  Widget _buildNotesCard(
    AppColors colors,
    StudioCrSubtaskInfo st,
    bool isFailed,
  ) {
    final note = st.handoffNote!.trim();
    final accent = isFailed
        ? colors.destructive
        : (st.status == 'completed' ? colors.success : colors.info);
    final parsedReview = _ParsedReviewNote.parse(note);
    final verdictTone = switch (parsedReview?.verdict.toLowerCase()) {
      'approve' || 'approved' => AppTone.success,
      'request_changes' || 'changes_requested' => AppTone.warning,
      'escalate' || 'escalated' => AppTone.destructive,
      _ => isFailed ? AppTone.destructive : AppTone.info,
    };

    return Container(
      decoration: BoxDecoration(
        color: isFailed
            ? colors.tintFill(colors.destructive)
            : colors.surfaceElevated,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(
          color: isFailed
              ? colors.tintBorder(colors.destructive)
              : colors.hairline,
        ),
      ),
      child: ClipRRect(
        borderRadius: AppRadii.radiusMd,
        child: Container(
          decoration: BoxDecoration(
            border: Border(left: BorderSide(color: accent, width: 3)),
          ),
          child: Padding(
            padding: const EdgeInsets.all(14),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Icon(
                      isFailed
                          ? Icons.error_outline
                          : Icons.description_outlined,
                      size: 15,
                      color: accent,
                    ),
                    const SizedBox(width: 7),
                    Expanded(
                      child: Text(
                        isFailed ? 'Failure Report' : 'Result & Notes',
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                    ),
                    if (parsedReview != null &&
                        parsedReview.verdict.isNotEmpty) ...[
                      StatusBadge(
                        label: parsedReview.verdict.replaceAll('_', ' '),
                        tone: verdictTone,
                      ),
                      const SizedBox(width: 6),
                    ],
                    IconButton(
                      tooltip: _copiedNote ? 'Copied' : 'Copy notes',
                      visualDensity: VisualDensity.compact,
                      constraints: const BoxConstraints.tightFor(
                        width: 26,
                        height: 26,
                      ),
                      padding: EdgeInsets.zero,
                      icon: Icon(
                        _copiedNote ? Icons.check : Icons.copy_outlined,
                        size: 14,
                        color: _copiedNote
                            ? colors.success
                            : colors.mutedForeground,
                      ),
                      onPressed: () => _copyValue(
                        note,
                        () => _copiedNote = true,
                        () => _copiedNote = false,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 10),
                if (parsedReview != null) ...[
                  if (parsedReview.summary.isNotEmpty)
                    MarkdownView(
                      source: parsedReview.summary,
                      textStyle: TextStyle(
                        fontSize: 14.0,
                        height: 1.55,
                        color: colors.foregroundStrong,
                      ),
                    ),
                  if (parsedReview.feedback.isNotEmpty) ...[
                    const SizedBox(height: 12),
                    Text(
                      'Feedback (${parsedReview.feedback.length})',
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 6),
                    for (var i = 0; i < parsedReview.feedback.length; i++)
                      Padding(
                        padding: const EdgeInsets.only(bottom: 6),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Container(
                              width: 20,
                              height: 20,
                              margin: const EdgeInsets.only(
                                top: 1,
                                right: 8,
                              ),
                              alignment: Alignment.center,
                              decoration: BoxDecoration(
                                color: colors.secondary,
                                borderRadius: BorderRadius.circular(10),
                              ),
                              child: Text(
                                '${i + 1}',
                                style: AppTypography.monoStyle(
                                  12.0,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                            Expanded(
                              child: MarkdownView(
                                source: parsedReview.feedback[i],
                                textStyle: TextStyle(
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
                  if (parsedReview.proseBefore.isNotEmpty) ...[
                    const SizedBox(height: 10),
                    _CollapsibleDisclosureCard(
                      icon: Icons.article_outlined,
                      title: 'Full report',
                      badgeText:
                          '${_countTextLines(parsedReview.proseBefore)} lines',
                      child: _buildDiffAwareContent(
                        colors,
                        parsedReview.proseBefore,
                        keyPrefix: 'review-report-${st.id}',
                        allowCollapseProse: false,
                        textStyle: TextStyle(
                          fontSize: 13.5,
                          height: 1.52,
                          color: colors.foreground,
                        ),
                      ),
                    ),
                  ],
                  const SizedBox(height: 10),
                  _CollapsibleDisclosureCard(
                    icon: Icons.data_object,
                    title: 'Raw payload',
                    child: SelectableText(
                      parsedReview.rawJson,
                      style: AppTypography.monoStyle(
                        12.5,
                        color: colors.mutedForeground,
                        height: 1.48,
                      ),
                    ),
                  ),
                ] else
                  _buildDiffAwareContent(
                    colors,
                    note,
                    keyPrefix: 'note-${st.id}',
                    textStyle: TextStyle(
                      fontSize: 14.0,
                      height: 1.55,
                      color: isFailed
                          ? colors.toneTextColor(AppTone.destructive)
                          : colors.foreground,
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildPromptTab(AppColors colors, StudioCrSubtaskInfo st) {
    final raw = st.promptText.trim();
    final parsed = _ParsedSubtaskPrompt.parse(raw);
    return SingleChildScrollView(
      padding: const EdgeInsets.all(18),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              SegmentedControl<bool>(
                value: _showStructuredPrompt,
                onChanged: (v) => setState(() => _showStructuredPrompt = v),
                options: const [
                  SegmentOption<bool>(value: true, label: 'Structured'),
                  SegmentOption<bool>(value: false, label: 'Raw'),
                ],
              ),
              const Spacer(),
              OutlinedButton.icon(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => _copyValue(
                  raw,
                  () => _copiedPrompt = true,
                  () => _copiedPrompt = false,
                ),
                icon: Icon(
                  _copiedPrompt ? Icons.check : Icons.copy_outlined,
                  size: 13.5,
                  color: _copiedPrompt ? colors.success : null,
                ),
                label: Text(_copiedPrompt ? 'Copied' : 'Copy prompt'),
              ),
            ],
          ),
          const SizedBox(height: 14),
          if (!_showStructuredPrompt)
            Container(
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: colors.surfaceElevated,
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.hairline),
              ),
              child: SelectableText(
                raw,
                style: AppTypography.monoStyle(
                  12.5,
                  color: colors.foreground,
                  height: 1.48,
                ),
              ),
            )
          else ...[
            if (parsed.metadata.isNotEmpty) ...[
              Wrap(
                spacing: 6,
                runSpacing: 6,
                children: [
                  for (final meta in parsed.metadata)
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 9,
                        vertical: 4,
                      ),
                      decoration: BoxDecoration(
                        color: colors.secondary,
                        borderRadius: AppRadii.radiusFull,
                        border: Border.all(color: colors.hairline),
                      ),
                      child: Text(
                        meta,
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.foreground,
                        ),
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 14),
            ],
            if (parsed.retryGuidance != null) ...[
              Container(
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: colors.tintFill(colors.warning),
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.tintBorder(colors.warning)),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Icon(
                          Icons.replay,
                          size: 14,
                          color: colors.toneTextColor(AppTone.warning),
                        ),
                        const SizedBox(width: 6),
                        Text(
                          'Retry Guidance',
                          style: TextStyle(
                            fontSize: 13.0,
                            fontWeight: FontWeight.w600,
                            color: colors.toneTextColor(AppTone.warning),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 6),
                    MarkdownView(
                      source: parsed.retryGuidance!,
                      textStyle: TextStyle(
                        fontSize: 13.5,
                        height: 1.5,
                        color: colors.foreground,
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 14),
            ],
            if (parsed.brief != null) ...[
              Container(
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: colors.surfaceElevated,
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.hairline),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Icon(
                          Icons.subject,
                          size: 14,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 6),
                        Text(
                          'Task Brief',
                          style: TextStyle(
                            fontSize: 13.0,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    MarkdownView(
                      source: parsed.brief!,
                      textStyle: TextStyle(
                        fontSize: 14.0,
                        height: 1.55,
                        color: colors.foreground,
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 14),
            ],
            if (parsed.acceptanceCriteria.isNotEmpty) ...[
              () {
                final cr = widget.snap.cr;
                final doneFlags = <bool>[
                  for (var i = 0; i < parsed.acceptanceCriteria.length; i++)
                    () {
                      final itemText = parsed.acceptanceCriteria[i].trim();
                      final matchIdx = cr.acceptanceCriteria.indexWhere(
                        (c) => c.trim() == itemText,
                      );
                      if (matchIdx >= 0) {
                        return cr.isAcceptanceCriterionDone(matchIdx);
                      }
                      if (parsed.acceptanceCriteria.length ==
                          cr.acceptanceCriteria.length) {
                        return cr.isAcceptanceCriterionDone(i);
                      }
                      return cr.status == 'applied' ||
                          cr.lastReviewVerdict == 'approved';
                    }(),
                ];
                final doneCount = doneFlags.where((d) => d).length;
                return Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    color: colors.surfaceElevated,
                    borderRadius: AppRadii.radiusMd,
                    border: Border.all(color: colors.hairline),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Row(
                        children: [
                          Icon(
                            Icons.checklist,
                            size: 14,
                            color: colors.mutedForeground,
                          ),
                          const SizedBox(width: 6),
                          Text(
                            doneCount > 0
                                ? 'Acceptance Criteria ($doneCount/${parsed.acceptanceCriteria.length})'
                                : 'Acceptance Criteria (${parsed.acceptanceCriteria.length})',
                            style: TextStyle(
                              fontSize: 13.0,
                              fontWeight: FontWeight.w600,
                              color: colors.foregroundStrong,
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      for (var i = 0; i < parsed.acceptanceCriteria.length; i++)
                        Padding(
                          padding: const EdgeInsets.symmetric(vertical: 3),
                          child: Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Padding(
                                padding: const EdgeInsets.only(
                                  top: 3,
                                  right: 8,
                                ),
                                child: Icon(
                                  doneFlags[i]
                                      ? Icons.check_box
                                      : Icons.check_box_outline_blank,
                                  size: 14,
                                  color: doneFlags[i]
                                      ? colors.success
                                      : colors.mutedForeground,
                                ),
                              ),
                              Expanded(
                                child: MarkdownView(
                                  source: parsed.acceptanceCriteria[i],
                                  textStyle: TextStyle(
                                    fontSize: 13.5,
                                    height: 1.48,
                                    color: colors.foreground,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                    ],
                  ),
                );
              }(),
              const SizedBox(height: 14),
            ],
            if (parsed.ownedPaths.isNotEmpty) ...[
              Container(
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: colors.surfaceElevated,
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.hairline),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Icon(
                          Icons.folder_outlined,
                          size: 14,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 6),
                        Text(
                          'Owned Paths (${parsed.ownedPaths.length})',
                          style: TextStyle(
                            fontSize: 13.0,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final path in parsed.ownedPaths)
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 3,
                            ),
                            decoration: BoxDecoration(
                              color: colors.secondary,
                              borderRadius: BorderRadius.circular(5),
                            ),
                            child: Text(
                              path,
                              style: AppTypography.monoStyle(
                                12.0,
                                color: colors.foreground,
                              ),
                            ),
                          ),
                      ],
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 14),
            ],
            for (final extra in parsed.extraSections) ...[
              _CollapsibleDisclosureCard(
                icon: Icons.notes_outlined,
                title: extra.title,
                initiallyExpanded: true,
                child: MarkdownView(
                  source: extra.content,
                  textStyle: TextStyle(
                    fontSize: 13.5,
                    height: 1.5,
                    color: colors.foreground,
                  ),
                ),
              ),
              const SizedBox(height: 10),
            ],
            if (parsed.fallbackBody != null) ...[
              Container(
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: colors.surfaceElevated,
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.hairline),
                ),
                child: _buildDiffAwareContent(
                  colors,
                  parsed.fallbackBody!,
                  keyPrefix: 'prompt-${st.id}',
                  allowCollapseProse: false,
                  textStyle: TextStyle(
                    fontSize: 14.0,
                    height: 1.55,
                    color: colors.foreground,
                  ),
                ),
              ),
              const SizedBox(height: 10),
            ],
            if (parsed.systemDirectives.isNotEmpty) ...[
              _CollapsibleDisclosureCard(
                icon: Icons.shield_outlined,
                title: 'System Directives',
                badgeText: '${parsed.systemDirectives.length}',
                child: SelectableText(
                  parsed.systemDirectives.join('\n\n'),
                  style: AppTypography.monoStyle(
                    12.5,
                    color: colors.mutedForeground,
                    height: 1.5,
                  ),
                ),
              ),
              const SizedBox(height: 10),
            ],
            for (final ds in parsed.dataSources) ...[
              Builder(
                builder: (context) {
                  final lines = ds.content.isEmpty
                      ? 0
                      : '\n'.allMatches(ds.content).length + 1;
                  return Padding(
                    padding: const EdgeInsets.only(bottom: 10),
                    child: _CollapsibleDisclosureCard(
                      icon: Icons.attachment_outlined,
                      title: ds.label,
                      badgeText: '$lines lines',
                      trailing: IconButton(
                        tooltip: _copiedDataSource == ds.name
                            ? 'Copied'
                            : 'Copy ${ds.label}',
                        visualDensity: VisualDensity.compact,
                        constraints: const BoxConstraints.tightFor(
                          width: 24,
                          height: 24,
                        ),
                        padding: EdgeInsets.zero,
                        icon: Icon(
                          _copiedDataSource == ds.name
                              ? Icons.check
                              : Icons.copy_outlined,
                          size: 13.5,
                          color: _copiedDataSource == ds.name
                              ? colors.success
                              : colors.mutedForeground,
                        ),
                        onPressed: () => _copyValue(
                          ds.content,
                          () => _copiedDataSource = ds.name,
                          () {
                            if (_copiedDataSource == ds.name) {
                              _copiedDataSource = null;
                            }
                          },
                        ),
                      ),
                      child: _looksLikeUnifiedDiff(ds.content)
                          ? _UnifiedDiffView(diff: ds.content)
                          : (ds.name == 'review-feedback' ||
                                ds.name == 'worker-handoff')
                          ? MarkdownView(
                              source: ds.content,
                              textStyle: TextStyle(
                                fontSize: 13.5,
                                height: 1.52,
                                color: colors.foreground,
                              ),
                            )
                          : ConstrainedBox(
                              constraints: const BoxConstraints(maxHeight: 360),
                              child: SingleChildScrollView(
                                child: SelectableText(
                                  ds.content,
                                  style: AppTypography.monoStyle(
                                    12.5,
                                    color: colors.foreground,
                                    height: 1.48,
                                  ),
                                ),
                              ),
                            ),
                    ),
                  );
                },
              ),
            ],
          ],
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final snap = widget.snap;
    final index = snap.subtasks.indexWhere((s) => s.id == widget.subtaskId);
    if (index < 0) {
      return Center(
        key: Key('studio-subtask-detail-pane-${widget.subtaskId}'),
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                'Subtask removed',
                style: TextStyle(
                  fontSize: 14,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
              const SizedBox(height: 6),
              Text(
                'This subtask is no longer part of the ticket.',
                style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
              ),
            ],
          ),
        ),
      );
    }

    final st = snap.subtasks[index];
    final isFailed = st.status == 'failed';
    final isRunning = st.status == 'running';
    final isPaused = st.status == 'paused';
    final isStopped = st.status == 'cancelled';
    final isCompleted = st.status == 'completed';
    final isResumable = isSubtaskResumable(st);
    final isApplied = snap.cr.status == 'applied';
    final canReset =
        canResetSubtask(snap.cr, st) && widget.onResetSubtask != null;
    final hasSession = st.jobId != null && st.jobId!.trim().isNotEmpty;
    final completedIds = snap.subtasks
        .where((s) => s.status == 'completed')
        .map((s) => s.id)
        .toSet();
    final blockedDeps = st.dependsOn
        .where((dep) => !completedIds.contains(dep))
        .toList(growable: false);
    final canStartPending =
        st.status == 'pending' && blockedDeps.isEmpty && !isApplied;
    final subtaskChannel = snap.logData.channels
        .where((c) => c.id == 'subtask-${st.id}')
        .firstOrNull;
    final subtaskLogs = subtaskChannel?.entries ?? const [];
    final subtaskErrors = subtaskChannel?.errorCount ?? 0;
    final hasHandoffNote =
        st.handoffNote != null && st.handoffNote!.trim().isNotEmpty;
    final hasPrompt = st.promptText.trim().isNotEmpty;
    final effectiveTab = (widget.tab == _SubtaskModalTab.prompt && !hasPrompt)
        ? _SubtaskModalTab.notes
        : widget.tab;
    final runningJob = snap.jobs
        .where((j) => j.status == 'running' && j.subtaskId == st.id)
        .firstOrNull;
    final parsedPrompt = hasPrompt
        ? _ParsedSubtaskPrompt.parse(st.promptText)
        : const _ParsedSubtaskPrompt();
    final briefPreview = parsedPrompt.brief ?? parsedPrompt.fallbackBody ?? '';

    final subtaskById = <String, StudioCrSubtaskInfo>{
      for (final item in snap.subtasks) item.id: item,
    };
    final subtaskNumberById = <String, int>{
      for (var idx = 0; idx < snap.subtasks.length; idx++)
        snap.subtasks[idx].id: idx + 1,
    };

    Widget sectionLabel(IconData icon, String label, {Widget? trailing}) => Row(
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
      required IconData icon,
      int? badgeCount,
      bool errorBadge = false,
    }) {
      final selected = effectiveTab == tab;
      return TapSurface(
        key: key,
        borderRadius: AppRadii.radiusSm,
        color: selected ? colors.surfaceElevated : Colors.transparent,
        onTap: () => widget.onTabChanged(tab),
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
              Icon(
                icon,
                size: 14,
                color: selected
                    ? colors.foregroundStrong
                    : colors.mutedForeground,
              ),
              const SizedBox(width: 6),
              Text(
                label,
                style: TextStyle(
                  fontSize: 13.0,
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
                    borderRadius: AppRadii.radiusXs,
                  ),
                  child: Text(
                    '$badgeCount',
                    style: AppTypography.monoStyle(
                      12.0,
                      height: 1.2,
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

    Future<void> triggerResume({String? prompt, bool freshSession = false}) {
      if (widget.onResumeSubtask != null) {
        return widget.onResumeSubtask!(
          snap.cr,
          st,
          prompt: prompt,
          freshSession: freshSession,
        );
      }
      return widget.onRetrySubtask(
        snap.cr,
        st,
        prompt: prompt,
        freshSession: freshSession,
      );
    }

    Future<void> triggerStart() {
      if (widget.onStartSubtask != null) {
        return widget.onStartSubtask!(snap.cr, st);
      }
      return widget.onRetrySubtask(snap.cr, st, freshSession: true);
    }

    final menuItems = <MenuItem<String>>[
      if (!isApplied && (isPaused || isFailed || (isStopped && hasSession)))
        const MenuItem(
          value: 'fresh',
          label: 'Start Fresh',
          icon: Icons.restart_alt,
        ),
      if (!isApplied && !isRunning && !isCompleted)
        const MenuItem(
          value: 'done',
          label: 'Mark Done',
          icon: Icons.check_circle_outline,
        ),
      if (!isApplied && isCompleted)
        const MenuItem(
          value: 'reopen',
          label: 'Reopen',
          icon: Icons.undo_rounded,
        ),
      if (canReset)
        MenuItem(
          value: 'reset',
          label: 'Reset Subtask…',
          icon: Icons.restart_alt,
          destructive: true,
          itemKey: Key('studio-subtask-modal-reset-${st.id}'),
        ),
    ];

    final headerActions = <Widget>[
      if (!isApplied && st.status == 'pending')
        Tooltip(
          message: blockedDeps.isNotEmpty
              ? 'Blocked by incomplete dependencies'
              : 'Start subtask',
          child: FilledButton.icon(
            key: Key('studio-subtask-modal-start-${st.id}'),
            style: AppButtonStyles.compactFilled(context),
            onPressed: snap.busy || !canStartPending
                ? null
                : () => unawaited(triggerStart()),
            icon: const Icon(Icons.play_arrow_rounded, size: 15),
            label: const Text('Start'),
          ),
        ),
      if (!isApplied && isRunning && widget.onStopSubtask != null) ...[
        OutlinedButton.icon(
          key: Key('studio-subtask-modal-pause-${st.id}'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: snap.busy
              ? null
              : () => unawaited(
                  widget.onStopSubtask!(snap.cr, st, pause: true),
                ),
          icon: Icon(
            Icons.pause_rounded,
            size: 14,
            color: colors.toneTextColor(AppTone.warning),
          ),
          label: const Text('Pause'),
        ),
        OutlinedButton.icon(
          key: Key('studio-subtask-modal-stop-${st.id}'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: snap.busy
              ? null
              : () => unawaited(
                  widget.onStopSubtask!(snap.cr, st, pause: false),
                ),
          icon: const Icon(Icons.stop_rounded, size: 14),
          label: const Text('Stop'),
        ),
      ],
      if (!isApplied && isPaused) ...[
        FilledButton.icon(
          key: Key('studio-subtask-modal-resume-${st.id}'),
          style: AppButtonStyles.compactFilled(context),
          onPressed: snap.busy ? null : () => unawaited(triggerResume()),
          icon: const Icon(Icons.play_arrow_rounded, size: 15),
          label: const Text('Continue'),
        ),
        if (widget.onStopSubtask != null)
          OutlinedButton.icon(
            key: Key('studio-subtask-modal-stop-${st.id}'),
            style: AppButtonStyles.compactOutlined(context),
            onPressed: snap.busy
                ? null
                : () => unawaited(
                    widget.onStopSubtask!(snap.cr, st, pause: false),
                  ),
            icon: const Icon(Icons.stop_rounded, size: 14),
            label: const Text('Stop'),
          ),
      ],
      if (!isApplied && isStopped)
        FilledButton.icon(
          key: Key('studio-subtask-modal-resume-${st.id}'),
          style: AppButtonStyles.compactFilled(context),
          onPressed: snap.busy
              ? null
              : () => unawaited(triggerResume(freshSession: !hasSession)),
          icon: const Icon(Icons.play_arrow_rounded, size: 15),
          label: Text(hasSession ? 'Continue' : 'Start'),
        ),
      if (!isApplied && isFailed)
        FilledButton.icon(
          key: Key('studio-subtask-modal-retry-${st.id}'),
          style: AppButtonStyles.compactFilled(context),
          onPressed: snap.busy
              ? null
              : () => unawaited(widget.onRetrySubtask(snap.cr, st)),
          icon: const Icon(Icons.refresh, size: 14),
          label: const Text('Retry'),
        ),
      if (!isApplied && isCompleted)
        OutlinedButton.icon(
          style: AppButtonStyles.compactOutlined(context),
          onPressed: snap.busy
              ? null
              : () => unawaited(
                  widget.onUpdateSubtask(st, status: 'pending'),
                ),
          icon: const Icon(Icons.undo_rounded, size: 14),
          label: const Text('Reopen'),
        ),
      if (menuItems.isNotEmpty)
        PopupMenu<String>(
          key: Key('studio-subtask-modal-more-${st.id}'),
          tooltip: 'Subtask actions',
          enabled: !snap.busy,
          borderRadius: AppRadii.radiusSm,
          items: menuItems,
          onSelected: (choice) {
            switch (choice) {
              case 'fresh':
                unawaited(
                  isFailed
                      ? widget.onRetrySubtask(
                          snap.cr,
                          st,
                          freshSession: true,
                        )
                      : triggerResume(freshSession: true),
                );
              case 'done':
                unawaited(widget.onUpdateSubtask(st, status: 'completed'));
              case 'reopen':
                unawaited(widget.onUpdateSubtask(st, status: 'pending'));
              case 'reset':
                if (widget.onResetSubtask != null) {
                  unawaited(widget.onResetSubtask!(snap.cr, st));
                }
            }
          },
          child: Container(
            width: 30,
            height: 30,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: colors.secondary,
              borderRadius: AppRadii.radiusSm,
            ),
            child: Icon(
              Icons.more_horiz,
              size: 16,
              color: snap.busy ? colors.mutedForeground : colors.foreground,
            ),
          ),
        ),
    ];

    return Column(
      key: Key('studio-subtask-detail-pane-${widget.subtaskId}'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
          decoration: BoxDecoration(
            color: colors.background.withValues(alpha: 0.4),
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Wrap(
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
                      border: Border.all(color: colors.hairline),
                    ),
                    child: Text(
                      '#${index + 1}',
                      style: AppTypography.monoStyle(
                        12.0,
                        color: colors.foregroundStrong,
                      ),
                    ),
                  ),
                  StatusBadge(
                    label: subtaskMiniStatusLabel(st.status),
                    tone: toneForSubtaskStatus(st.status),
                  ),
                  if (st.kind != 'implementation')
                    StatusBadge(
                      label: st.kind == 'review' ? 'Review' : 'Fix',
                      tone: st.kind == 'review'
                          ? AppTone.info
                          : AppTone.warning,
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
                  if (st.context != null && st.context!.contextWindowTokens > 0)
                    Builder(
                      builder: (context) {
                        final ctx = st.context!;
                        final pct = (ctx.usedRatio * 100).round();
                        final tone = ctx.overHighWatermark
                            ? AppTone.destructive
                            : (ctx.usedRatio >= 0.6
                                  ? AppTone.warning
                                  : AppTone.success);
                        final accent = colors.toneColors(tone).$1;
                        final usedShort = formatContextWindowShort(
                          ctx.estimatedTotalTokens,
                        );
                        final maxShort = formatContextWindowShort(
                          ctx.contextWindowTokens,
                        );
                        final availShort = formatContextWindowShort(
                          ctx.availableTokens,
                        );
                        return Tooltip(
                          message:
                              'Context used: $usedShort of $maxShort ($pct%) · Available: $availShort'
                              '${ctx.highWatermarkTokens > 0 ? ' · Auto-compact at ${formatContextWindowShort(ctx.highWatermarkTokens)}' : ''}',
                          child: Container(
                            key: Key('studio-subtask-context-${st.id}'),
                            padding: const EdgeInsets.symmetric(
                              horizontal: 6,
                              vertical: 2,
                            ),
                            decoration: BoxDecoration(
                              color: colors.tintFill(accent),
                              borderRadius: AppRadii.radiusXs,
                              border: Border.all(
                                color: colors.tintBorder(accent),
                              ),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                SizedBox(
                                  width: 24,
                                  height: 4,
                                  child: ClipRRect(
                                    borderRadius: AppRadii.radiusFull,
                                    child: LinearProgressIndicator(
                                      value: ctx.usedRatio,
                                      backgroundColor: colors.secondary,
                                      valueColor: AlwaysStoppedAnimation<Color>(
                                        accent,
                                      ),
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 5),
                                Text(
                                  '$usedShort / $maxShort ($availShort free)',
                                  style: AppTypography.monoStyle(
                                    12.0,
                                    height: 1.2,
                                    color: colors.toneTextColor(tone),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
                  if (st.costUsd > 0)
                    StatusBadge(label: '\$${st.costUsd.toStringAsFixed(2)}'),
                  if (st.completedAtMs != null && st.completedAtMs! > 0)
                    Text(
                      'Completed ${_formatBoardDateTimeShort(st.completedAtMs!)}',
                      style: TextStyle(
                        fontSize: 12.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 8),
              Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  Expanded(
                    child: Text(
                      st.title,
                      style: TextStyle(
                        fontSize: 15.5,
                        fontWeight: FontWeight.w600,
                        height: 1.3,
                        color: colors.foregroundStrong,
                      ),
                    ),
                  ),
                  if (headerActions.isNotEmpty) ...[
                    const SizedBox(width: 12),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: headerActions,
                    ),
                  ],
                ],
              ),
            ],
          ),
        ),
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
          decoration: BoxDecoration(
            color: colors.card,
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Row(
            children: [
              Expanded(
                child: Wrap(
                  spacing: 4,
                  runSpacing: 4,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    tabButton(
                      key: const Key('studio-subtask-modal-tab-summary'),
                      tab: _SubtaskModalTab.notes,
                      label: 'Summary',
                      icon: Icons.article_outlined,
                    ),
                    if (hasPrompt)
                      tabButton(
                        key: const Key('studio-subtask-modal-tab-prompt'),
                        tab: _SubtaskModalTab.prompt,
                        label: 'Instructions',
                        icon: Icons.description_outlined,
                      ),
                    tabButton(
                      key: const Key('studio-subtask-modal-tab-logs'),
                      tab: _SubtaskModalTab.logs,
                      label: 'Run Log',
                      icon: Icons.receipt_long_outlined,
                      badgeCount: subtaskLogs.length,
                      errorBadge: subtaskErrors > 0,
                    ),
                  ],
                ),
              ),
              if (blockedDeps.isNotEmpty && st.status == 'pending')
                StatusBadge(
                  label: 'Blocked (${blockedDeps.length})',
                  tone: AppTone.warning,
                )
              else if (subtaskChannel?.durationMs != null)
                Text(
                  _formatBoardDuration(subtaskChannel!.durationMs!),
                  style: AppTypography.monoStyle(
                    12.5,
                    color: colors.mutedForeground,
                  ),
                ),
            ],
          ),
        ),
        Expanded(
          child: effectiveTab == _SubtaskModalTab.logs
              ? _CrLogEntriesPane(
                  key: ValueKey('logs-pane-subtask-${st.id}'),
                  entries: subtaskLogs,
                  loading: snap.loading,
                  emptyMessage: 'No logs recorded for this subtask.',
                  activeJob: runningJob,
                  trailingMeta: subtaskChannel?.durationMs != null
                      ? Text(
                          _formatBoardDuration(subtaskChannel!.durationMs!),
                          style: AppTypography.monoStyle(
                            12.5,
                            color: colors.mutedForeground,
                          ),
                        )
                      : null,
                )
              : AppSelectionArea(
                  child: effectiveTab == _SubtaskModalTab.prompt && hasPrompt
                      ? _buildPromptTab(colors, st)
                      : SingleChildScrollView(
                          padding: const EdgeInsets.all(18),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              if (!isApplied &&
                                  st.status == 'pending' &&
                                  blockedDeps.isNotEmpty) ...[
                                Container(
                                  padding: const EdgeInsets.all(12),
                                  margin: const EdgeInsets.only(bottom: 16),
                                  decoration: BoxDecoration(
                                    color: colors.tintFill(colors.warning),
                                    borderRadius: AppRadii.radiusMd,
                                    border: Border(
                                      left: BorderSide(
                                        color: colors.warning,
                                        width: 3,
                                      ),
                                    ),
                                  ),
                                  child: Column(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.stretch,
                                    children: [
                                      Text(
                                        'Blocked by dependencies',
                                        style: TextStyle(
                                          fontSize: 13.5,
                                          fontWeight: FontWeight.w600,
                                          color: colors.foregroundStrong,
                                        ),
                                      ),
                                      const SizedBox(height: 6),
                                      Wrap(
                                        spacing: 6,
                                        runSpacing: 6,
                                        children: [
                                          for (final depId in blockedDeps)
                                            Builder(
                                              builder: (_) {
                                                final dep = subtaskById[depId];
                                                final depNum =
                                                    subtaskNumberById[depId];
                                                final label = dep != null
                                                    ? '${depNum != null ? '#$depNum ' : ''}${dep.title} (${subtaskMiniStatusLabel(dep.status)})'
                                                    : 'Missing: $depId';
                                                return TapSurface(
                                                  borderRadius:
                                                      AppRadii.radiusSm,
                                                  color: colors.background,
                                                  onTap:
                                                      dep != null &&
                                                          widget.onSelectSubtask !=
                                                              null
                                                      ? () =>
                                                            widget
                                                                .onSelectSubtask!(
                                                              dep.id,
                                                            )
                                                      : null,
                                                  child: Container(
                                                    padding:
                                                        const EdgeInsets.symmetric(
                                                          horizontal: 8,
                                                          vertical: 4,
                                                        ),
                                                    decoration: BoxDecoration(
                                                      borderRadius:
                                                          AppRadii.radiusSm,
                                                      border: Border.all(
                                                        color: colors.hairline,
                                                      ),
                                                    ),
                                                    child: Text(
                                                      label,
                                                      style: TextStyle(
                                                        fontSize: 12.5,
                                                        color:
                                                            colors.foreground,
                                                      ),
                                                    ),
                                                  ),
                                                );
                                              },
                                            ),
                                        ],
                                      ),
                                    ],
                                  ),
                                ),
                              ],
                              if (!isApplied && (isFailed || isResumable)) ...[
                                Builder(
                                  builder: (_) {
                                    final cardAccent = isFailed
                                        ? colors.destructive
                                        : (isPaused
                                              ? colors.warning
                                              : colors.mutedForeground);
                                    final cardBg = isFailed
                                        ? colors.tintFill(colors.destructive)
                                        : (isPaused
                                              ? colors.tintFill(colors.warning)
                                              : colors.surfaceElevated);
                                    final heading = isFailed
                                        ? 'Subtask failed'
                                        : (isPaused
                                              ? 'Subtask paused · Session & partial work preserved'
                                              : (hasSession
                                                    ? 'Subtask stopped · Session preserved'
                                                    : 'Subtask stopped'));
                                    final hint = isFailed
                                        ? 'Optional guidance before retrying…'
                                        : 'Optional guidance before continuing…';
                                    final primaryLabel = isFailed
                                        ? 'Retry'
                                        : (hasSession ? 'Continue' : 'Start');
                                    final primaryIcon = isFailed
                                        ? Icons.refresh
                                        : Icons.play_arrow_rounded;
                                    return Container(
                                      padding: const EdgeInsets.all(12),
                                      margin: const EdgeInsets.only(bottom: 18),
                                      decoration: BoxDecoration(
                                        color: cardBg,
                                        borderRadius: AppRadii.radiusMd,
                                        border: Border(
                                          left: BorderSide(
                                            color: cardAccent,
                                            width: 3,
                                          ),
                                        ),
                                      ),
                                      child: Column(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.stretch,
                                        children: [
                                          Text(
                                            heading,
                                            style: TextStyle(
                                              fontSize: 13.5,
                                              fontWeight: FontWeight.w600,
                                              color: colors.foregroundStrong,
                                            ),
                                          ),
                                          const SizedBox(height: 8),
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
                                              hintText: hint,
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
                                                style:
                                                    AppButtonStyles.compactFilled(
                                                      context,
                                                    ),
                                                onPressed: snap.busy
                                                    ? null
                                                    : () {
                                                        final note =
                                                            _guidanceCtrl.text
                                                                .trim();
                                                        unawaited(
                                                          isFailed
                                                              ? widget.onRetrySubtask(
                                                                  snap.cr,
                                                                  st,
                                                                  prompt:
                                                                      note.isEmpty
                                                                      ? null
                                                                      : note,
                                                                )
                                                              : triggerResume(
                                                                  prompt:
                                                                      note.isEmpty
                                                                      ? null
                                                                      : note,
                                                                  freshSession:
                                                                      !hasSession,
                                                                ),
                                                        );
                                                        _guidanceCtrl.clear();
                                                      },
                                                icon: Icon(
                                                  primaryIcon,
                                                  size: 14,
                                                ),
                                                label: Text(primaryLabel),
                                              ),
                                              if (isFailed ||
                                                  isPaused ||
                                                  hasSession)
                                                OutlinedButton.icon(
                                                  style:
                                                      AppButtonStyles.compactOutlined(
                                                        context,
                                                      ),
                                                  onPressed: snap.busy
                                                      ? null
                                                      : () {
                                                          final note =
                                                              _guidanceCtrl.text
                                                                  .trim();
                                                          unawaited(
                                                            isFailed
                                                                ? widget.onRetrySubtask(
                                                                    snap.cr,
                                                                    st,
                                                                    prompt:
                                                                        note.isEmpty
                                                                        ? null
                                                                        : note,
                                                                    freshSession:
                                                                        true,
                                                                  )
                                                                : triggerResume(
                                                                    prompt:
                                                                        note.isEmpty
                                                                        ? null
                                                                        : note,
                                                                    freshSession:
                                                                        true,
                                                                  ),
                                                          );
                                                          _guidanceCtrl.clear();
                                                        },
                                                  icon: const Icon(
                                                    Icons.restart_alt,
                                                    size: 14,
                                                  ),
                                                  label: const Text(
                                                    'Start Fresh',
                                                  ),
                                                ),
                                            ],
                                          ),
                                        ],
                                      ),
                                    );
                                  },
                                ),
                              ],
                              if (hasHandoffNote) ...[
                                _buildNotesCard(colors, st, isFailed),
                                const SizedBox(height: 18),
                              ] else ...[
                                Container(
                                  padding: const EdgeInsets.all(14),
                                  decoration: BoxDecoration(
                                    color: colors.surfaceElevated,
                                    borderRadius: AppRadii.radiusMd,
                                    border: Border.all(color: colors.hairline),
                                  ),
                                  child: Row(
                                    children: [
                                      Icon(
                                        st.status == 'running'
                                            ? Icons.timelapse
                                            : Icons.notes_outlined,
                                        size: 16,
                                        color: st.status == 'running'
                                            ? colors.info
                                            : colors.mutedForeground,
                                      ),
                                      const SizedBox(width: 10),
                                      Expanded(
                                        child: st.status == 'running'
                                            ? Builder(
                                                builder: (_) {
                                                  final act =
                                                      runningJob?.activity;
                                                  final label = act != null
                                                      ? (act.detail != null &&
                                                                act.detail!
                                                                    .trim()
                                                                    .isNotEmpty
                                                            ? '${act.label}: ${act.detail!.trim()}'
                                                            : act.label)
                                                      : 'Worker ${st.roleId} is running…';
                                                  return LiveActivityLine(
                                                    label: label,
                                                    step: act?.step ?? 0,
                                                    retries:
                                                        act?.llmRetries ?? 0,
                                                    startedAtMs:
                                                        act != null &&
                                                            act.phaseStartedAtMs >
                                                                0
                                                        ? act.phaseStartedAtMs
                                                        : runningJob
                                                              ?.createdAtMs,
                                                    dotColor:
                                                        act?.phase ==
                                                            'llm_retrying'
                                                        ? colors.warning
                                                        : colors.info,
                                                    textColor: colors.info,
                                                    fontSize: 13.0,
                                                  );
                                                },
                                              )
                                            : Text(
                                                'No result notes recorded yet.',
                                                style: TextStyle(
                                                  fontSize: 13.5,
                                                  color: colors.mutedForeground,
                                                ),
                                              ),
                                      ),
                                      if (subtaskLogs.isNotEmpty)
                                        TextButton(
                                          style: AppButtonStyles.compactText(
                                            context,
                                          ),
                                          onPressed: () => widget.onTabChanged(
                                            _SubtaskModalTab.logs,
                                          ),
                                          child: Text(
                                            'Logs (${subtaskLogs.length})',
                                          ),
                                        ),
                                    ],
                                  ),
                                ),
                                const SizedBox(height: 16),
                              ],
                              if (!hasHandoffNote &&
                                  briefPreview.trim().isNotEmpty) ...[
                                Container(
                                  padding: const EdgeInsets.all(14),
                                  decoration: BoxDecoration(
                                    color: colors.surfaceElevated,
                                    borderRadius: AppRadii.radiusMd,
                                    border: Border.all(color: colors.hairline),
                                  ),
                                  child: Column(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.stretch,
                                    children: [
                                      Row(
                                        children: [
                                          Icon(
                                            Icons.subject,
                                            size: 14,
                                            color: colors.mutedForeground,
                                          ),
                                          const SizedBox(width: 6),
                                          Expanded(
                                            child: Text(
                                              'Task Brief',
                                              style: TextStyle(
                                                fontSize: 13.0,
                                                fontWeight: FontWeight.w600,
                                                color: colors.foregroundStrong,
                                              ),
                                            ),
                                          ),
                                          TextButton.icon(
                                            style: AppButtonStyles.compactText(
                                              context,
                                            ),
                                            onPressed: () =>
                                                widget.onTabChanged(
                                                  _SubtaskModalTab.prompt,
                                                ),
                                            icon: const Icon(
                                              Icons.arrow_forward,
                                              size: 13,
                                            ),
                                            label: const Text(
                                              'View full prompt',
                                            ),
                                          ),
                                        ],
                                      ),
                                      const SizedBox(height: 6),
                                      Text(
                                        _plainNotePreview(briefPreview),
                                        maxLines: 5,
                                        overflow: TextOverflow.ellipsis,
                                        style: TextStyle(
                                          fontSize: 13.5,
                                          height: 1.5,
                                          color: colors.foreground,
                                        ),
                                      ),
                                    ],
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
                                    border: Border.all(color: colors.hairline),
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
                                                      : colors.mutedForeground,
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
                                  padding: const EdgeInsets.all(6),
                                  decoration: BoxDecoration(
                                    color: colors.surfaceElevated,
                                    borderRadius: BorderRadius.circular(8),
                                    border: Border.all(color: colors.hairline),
                                  ),
                                  child: Column(
                                    children: [
                                      for (final depId in st.dependsOn)
                                        Builder(
                                          builder: (context) {
                                            final dep = subtaskById[depId];
                                            final depNum =
                                                subtaskNumberById[depId];
                                            final done = completedIds.contains(
                                              depId,
                                            );
                                            final isDepFailed =
                                                dep?.status == 'failed';
                                            final row = Padding(
                                              padding:
                                                  const EdgeInsets.symmetric(
                                                    horizontal: 6,
                                                    vertical: 5,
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
                                                      dep != null
                                                          ? '${depNum != null ? '#$depNum · ' : ''}${dep.title}'
                                                          : 'Missing dependency: $depId',
                                                      style: TextStyle(
                                                        fontSize: 13.5,
                                                        color: dep == null
                                                            ? colors.toneTextColor(
                                                                AppTone
                                                                    .destructive,
                                                              )
                                                            : done
                                                            ? colors
                                                                  .mutedForeground
                                                            : colors.foreground,
                                                      ),
                                                    ),
                                                  ),
                                                  if (dep != null) ...[
                                                    const SizedBox(width: 8),
                                                    Text(
                                                      '${dep.roleId} · ${dep.status}',
                                                      style: TextStyle(
                                                        fontSize: 12.0,
                                                        color: isDepFailed
                                                            ? colors.toneTextColor(
                                                                AppTone
                                                                    .destructive,
                                                              )
                                                            : colors
                                                                  .mutedForeground,
                                                      ),
                                                    ),
                                                  ],
                                                ],
                                              ),
                                            );
                                            if (dep != null &&
                                                widget.onSelectSubtask !=
                                                    null) {
                                              return TapSurface(
                                                borderRadius: AppRadii.radiusSm,
                                                onTap: () =>
                                                    widget.onSelectSubtask!(
                                                      dep.id,
                                                    ),
                                                child: row,
                                              );
                                            }
                                            return row;
                                          },
                                        ),
                                    ],
                                  ),
                                ),
                                const SizedBox(height: 18),
                              ],
                              if (hasHandoffNote && hasPrompt)
                                Align(
                                  alignment: Alignment.centerLeft,
                                  child: OutlinedButton.icon(
                                    style: AppButtonStyles.compactOutlined(
                                      context,
                                    ),
                                    onPressed: () => widget.onTabChanged(
                                      _SubtaskModalTab.prompt,
                                    ),
                                    icon: const Icon(
                                      Icons.assignment_outlined,
                                      size: 14,
                                    ),
                                    label: const Text('Inspect Prompt'),
                                  ),
                                ),
                            ],
                          ),
                        ),
                ),
        ),
      ],
    );
  }
}

class _CrReviewReportDialog extends StatefulWidget {
  const _CrReviewReportDialog({
    required this.cr,
    required this.busy,
    required this.onShowDiff,
    required this.onApplyCommit,
    required this.onApplyOnly,
    required this.onRerunReview,
    this.onSendBackToInProgress,
  });

  final StudioChangeRequestInfo cr;
  final bool busy;
  final Future<void> Function() onShowDiff;
  final Future<void> Function() onApplyCommit;
  final Future<void> Function() onApplyOnly;
  final Future<void> Function() onRerunReview;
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

  Future<void> _run(Future<void> Function() action) async {
    if (_submitting || widget.busy) return;
    setState(() => _submitting = true);
    try {
      await action();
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
    final isWorktree = cr.executionMode == 'git_worktree';
    final commitLabel = isWorktree ? 'Apply & Commit' : 'Commit';
    final applyOnlyLabel = isWorktree
        ? 'Apply (No Commit)'
        : 'Mark Done (No Commit)';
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
        constraints: const BoxConstraints(maxWidth: 860, maxHeight: 760),
        child: SizedBox(
          width: 860,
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
                      child: AppSelectionArea(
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
                    if (canSendBack) ...[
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
                            hintText: 'Optional guidance before sending back to In Progress…',
                            contentPadding: const EdgeInsets.symmetric(
                              horizontal: 10,
                              vertical: 8,
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(height: 10),
                    ],
                    Wrap(
                      spacing: 8,
                      runSpacing: 8,
                      alignment: WrapAlignment.end,
                      children: [
                        OutlinedButton.icon(
                          key: Key('studio-cr-review-report-diff-${cr.id}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _submitting
                              ? null
                              : () => unawaited(_run(widget.onShowDiff)),
                          icon: const Icon(Icons.difference_outlined, size: 14),
                          label: const Text('Inspect Diff'),
                        ),
                        OutlinedButton.icon(
                          key: Key('studio-cr-review-report-rerun-${cr.id}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _submitting
                              ? null
                              : () => unawaited(_run(widget.onRerunReview)),
                          icon: const Icon(
                            Icons.auto_awesome_outlined,
                            size: 14,
                          ),
                          label: Text(
                            verdict == null
                                ? 'Run AI Review'
                                : 'Re-run AI Review',
                          ),
                        ),
                        OutlinedButton.icon(
                          key: Key('studio-cr-review-report-apply-${cr.id}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _submitting
                              ? null
                              : () => unawaited(_run(widget.onApplyOnly)),
                          icon: const Icon(Icons.check, size: 14),
                          label: Text(applyOnlyLabel),
                        ),
                        if (canSendBack)
                          FilledButton.icon(
                            key: Key(
                              'studio-cr-review-report-back-in-progress-${cr.id}',
                            ),
                            style: AppButtonStyles.compactFilled(context),
                            onPressed: (_submitting || widget.busy)
                                ? null
                                : () => unawaited(_sendBack()),
                            icon: const Icon(Icons.replay, size: 14),
                            label: Text(
                              _submitting ? 'Sending…' : 'Back to In Progress',
                            ),
                          )
                        else
                          FilledButton.icon(
                            key: Key(
                              'studio-cr-review-report-commit-${cr.id}',
                            ),
                            style: AppButtonStyles.compactFilled(context),
                            onPressed: (_submitting || widget.busy)
                                ? null
                                : () => unawaited(_run(widget.onApplyCommit)),
                            icon: const Icon(Icons.commit, size: 14),
                            label: Text(commitLabel),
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
    this.initiatives = const [],
    this.epics = const [],
    required this.availableAgents,
    required this.fallbackIssueKey,
    required this.onShowDiff,
    required this.onApply,
    required this.onStop,
    required this.onContinue,
    required this.onRevert,
    required this.onRetrySubtask,
    this.onStartSubtask,
    this.onResumeSubtask,
    this.onStopSubtask,
    this.onResetSubtask,
    required this.onRequestChanges,
    required this.onMoveToColumn,
    required this.onChanged,
    this.refreshListenable,
    this.initialSubtaskId,
    this.initialSubtaskTab,
    this.allChangeRequests = const [],
    this.onOpenRelatedCr,
  });

  final StudioApiClient client;
  final String projectId;
  final StudioChangeRequestInfo initialCr;
  final List<StudioBoardColumnInfo> columns;
  final List<StudioInitiativeInfo> initiatives;
  final List<StudioEpicInfo> epics;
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
  final Future<bool> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
  })?
  onStartSubtask;
  final Future<bool> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession,
  })?
  onResumeSubtask;
  final Future<bool> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    bool pause,
  })?
  onStopSubtask;
  final Future<bool> Function(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  )?
  onResetSubtask;
  final Future<void> Function(StudioChangeRequestInfo cr) onRequestChanges;
  final Future<void> Function(
    StudioChangeRequestInfo cr,
    StudioBoardColumnInfo targetCol,
  )
  onMoveToColumn;
  final VoidCallback onChanged;
  final Listenable? refreshListenable;
  final String? initialSubtaskId;
  final String? initialSubtaskTab;
  final List<StudioChangeRequestInfo> allChangeRequests;
  final Future<void> Function(StudioChangeRequestInfo cr)? onOpenRelatedCr;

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
  final _dragAutoScroll = DragAutoScrollController();

  late final ValueNotifier<_CrDetailSnapshot> _detailNotifier;

  StudioChangeRequestDetailInfo? _detail;
  List<StudioCrLogEntryInfo> _olderLogs = const [];
  _LogPaginationState _logPagination = _LogPaginationState.complete;
  int _totalLogCount = 0;
  bool _loading = true;
  final CoalescedRefresh _detailRefresh = CoalescedRefresh();
  bool _busy = false;
  bool _editingTitle = false;
  bool _editingBrief = false;
  bool _copiedIssueKey = false;
  String? _copiedCommitSha;
  String? _editingSubtaskId;
  String? _error;
  Timer? _pollTimer;
  Timer? _liveRefreshDebounce;

  List<StudioCrLogEntryInfo> _mergedLogs(List<StudioCrLogEntryInfo> latest) {
    if (_olderLogs.isEmpty) return latest;
    final map = <String, StudioCrLogEntryInfo>{};
    for (final e in [..._olderLogs, ...latest]) {
      final key = e.id > 0
          ? 'id:${e.id}'
          : '${e.timestampMs}:${e.level}:${e.source}:${e.message}';
      map[key] = e;
    }
    final merged = map.values.toList()
      ..sort((a, b) {
        final cmp = a.timestampMs.compareTo(b.timestampMs);
        if (cmp != 0) return cmp;
        return a.id.compareTo(b.id);
      });
    return merged;
  }

  _CrDetailSnapshot _buildSnapshot() {
    final cr = _detail?.changeRequest ?? widget.initialCr;
    final subtasks = _detail?.subtasks ?? cr.subtasks;
    final jobs = _detail?.jobs ?? const <StudioJobInfo>[];
    final logs = _mergedLogs(_detail?.logs ?? const <StudioCrLogEntryInfo>[]);
    final history = _detail?.history ?? const <StudioTicketHistoryEntryInfo>[];
    return _CrDetailSnapshot(
      cr: cr,
      subtasks: subtasks,
      jobs: jobs,
      logs: logs,
      logPagination: _logPagination,
      totalLogCount: _totalLogCount,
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
    if (widget.initialSubtaskId != null &&
        widget.initialSubtaskId!.trim().isNotEmpty) {
      final targetId = widget.initialSubtaskId!.trim();
      final targetTab = switch (widget.initialSubtaskTab) {
        'prompt' => _SubtaskModalTab.prompt,
        'logs' => _SubtaskModalTab.logs,
        _ => _SubtaskModalTab.notes,
      };
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          _openActivityLogsDialog(
            initialChannelId: 'subtask-$targetId',
            initialSubtaskTab: targetTab,
          );
        }
      });
    }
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
            detail.subtasks.any(
              (s) =>
                  s.status == 'running' ||
                  s.status == 'waiting_approval' ||
                  s.status == 'waiting_question',
            ));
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
        pCr.attentionReason != nCr.attentionReason ||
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

  Future<void> _loadDetail({bool silent = false}) {
    var currentSilent = silent;
    return _detailRefresh.trigger(
      () async {
        if (!mounted) return;
        final isSilent = currentSilent;
        currentSilent = true;
        if (!isSilent) {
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
              isSilent &&
              prev != null &&
              _boardVisibleStateChanged(prev, fetched);
          setState(() {
            _detail = fetched;
            if (_olderLogs.isEmpty && !_logPagination.isLoadingOlder) {
              _logPagination = fetched.hasMoreLogs
                  ? _LogPaginationState.moreAvailable
                  : _LogPaginationState.complete;
            }
            _totalLogCount = fetched.totalLogCount;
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
        }
      },
      shouldContinue: () => mounted,
    );
  }

  Future<void> _patchCr({
    String? initiativeId,
    String? epicId,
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
        initiativeId: initiativeId,
        epicId: epicId,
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
        _detail =
            (prev ?? StudioChangeRequestDetailInfo(changeRequest: updated))
                .copyWith(
                  changeRequest: updated,
                  subtasks: prev?.subtasks ?? updated.subtasks,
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
        _detail = (prev ?? StudioChangeRequestDetailInfo(changeRequest: baseCr))
            .copyWith(
              changeRequest: baseCr.copyWith(subtasks: nextSubtasks),
              subtasks: nextSubtasks,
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
        _detail = (prev ?? StudioChangeRequestDetailInfo(changeRequest: baseCr))
            .copyWith(
              changeRequest: baseCr.copyWith(subtasks: nextSubtasks),
              subtasks: nextSubtasks,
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
        _detail = (prev ?? StudioChangeRequestDetailInfo(changeRequest: baseCr))
            .copyWith(
              changeRequest: baseCr.copyWith(subtasks: nextSubtasks),
              subtasks: nextSubtasks,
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
    if (clamped == oldIdx) return;
    currentSubtasks.insert(clamped, moved);
    setState(() {
      final baseCr = prev?.changeRequest ?? widget.initialCr;
      _detail = (prev ?? StudioChangeRequestDetailInfo(changeRequest: baseCr))
          .copyWith(
            changeRequest: baseCr.copyWith(subtasks: currentSubtasks),
            subtasks: currentSubtasks,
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
      if (mounted) {
        setState(() => _error = err.toString());
        unawaited(_loadDetail(silent: true));
      }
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

  Future<void> _startOne(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  ) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final ok = widget.onStartSubtask != null
          ? await widget.onStartSubtask!(cr, st)
          : await widget.onRetrySubtask(cr, st, freshSession: true);
      if (ok) await _loadDetail(silent: true);
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _resumeOne(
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
      final ok = widget.onResumeSubtask != null
          ? await widget.onResumeSubtask!(
              cr,
              st,
              prompt: note.isEmpty ? null : note,
              freshSession: freshSession,
            )
          : await widget.onRetrySubtask(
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

  Future<void> _stopOne(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    bool pause = true,
  }) async {
    final cb = widget.onStopSubtask;
    if (_busy || cb == null) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final ok = await cb(cr, st, pause: pause);
      if (ok) await _loadDetail(silent: true);
    } finally {
      if (mounted) {
        setState(() => _busy = false);
        _syncDetailNotifier();
      }
    }
  }

  Future<void> _resetOne(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st,
  ) async {
    final cb = widget.onResetSubtask;
    if (_busy || cb == null) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    _syncDetailNotifier();
    try {
      final ok = await cb(cr, st);
      if (ok) await _loadDetail(silent: true);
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
        .where((s) => s.status == 'failed')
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

  Future<void> _moveToColumn(StudioChangeRequestInfo cr, String colId) async {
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

  Future<void> _loadOlderLogs() async {
    if (_logPagination != _LogPaginationState.moreAvailable) return;
    final current = _mergedLogs(_detail?.logs ?? const []);
    if (current.isEmpty) return;
    final earliest = current.first;
    setState(() => _logPagination = _LogPaginationState.loadingOlder);
    _syncDetailNotifier();
    try {
      final fetched = await widget.client.getChangeRequestDetail(
        widget.projectId,
        widget.initialCr.id,
        logLimit: 400,
        logBefore: '${earliest.timestampMs}:${earliest.id}',
      );
      if (!mounted) return;
      setState(() {
        _olderLogs = [...fetched.logs, ..._olderLogs];
        _logPagination = fetched.hasMoreLogs
            ? _LogPaginationState.moreAvailable
            : _LogPaginationState.complete;
        _totalLogCount = fetched.totalLogCount;
      });
      _syncDetailNotifier();
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _logPagination = _LogPaginationState.moreAvailable;
      });
      _syncDetailNotifier();
    }
  }

  void _openActivityLogsDialog({
    String initialChannelId = 'all',
    _SubtaskModalTab initialSubtaskTab = _SubtaskModalTab.logs,
  }) {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _CrLogsDialog(
          detailListenable: _detailNotifier,
          initialChannelId: initialChannelId,
          initialSubtaskTab: initialSubtaskTab,
          onStartSubtask: _startOne,
          onResumeSubtask: _resumeOne,
          onRetrySubtask: _retryOne,
          onUpdateSubtask: _updateSubtask,
          onStopSubtask: widget.onStopSubtask != null ? _stopOne : null,
          onResetSubtask: widget.onResetSubtask != null ? _resetOne : null,
          onLoadOlderLogs: _loadOlderLogs,
          onSearchAllLogs: (query) => widget.client.searchHistory(
            widget.projectId,
            query,
            crId: widget.initialCr.id,
            limit: 50,
          ),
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

  Future<void> _showAddRequirementBlockerDialog() async {
    final titleCtrl = TextEditingController();
    final detailCtrl = TextEditingController();
    final actionCtrl = TextEditingController();
    var kind = 'information';
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setDialogState) => DialogShell(
          title: 'Add Requirement Blocker',
          icon: Icons.block_outlined,
          maxWidth: 480,
          footer: Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              TextButton(
                onPressed: () => Navigator.of(ctx).pop(false),
                child: const Text('Cancel'),
              ),
              const SizedBox(width: AppSpacing.sm),
              FilledButton(
                onPressed: () => Navigator.of(ctx).pop(true),
                child: const Text('Block Ticket'),
              ),
            ],
          ),
          child: Padding(
            padding: AppInsets.dialogContent,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Field(
                  label: 'Category',
                  child: Select<String>(
                    value: kind,
                    options: const [
                      SelectOption(
                        value: 'information',
                        label: 'Information / Spec',
                      ),
                      SelectOption(value: 'mcp', label: 'MCP Server'),
                      SelectOption(value: 'tool', label: 'Tool / Binary'),
                      SelectOption(value: 'asset', label: 'Asset / Media'),
                      SelectOption(
                        value: 'connection',
                        label: 'Connection / Network',
                      ),
                      SelectOption(
                        value: 'media_provider',
                        label: 'Media Provider',
                      ),
                      SelectOption(value: 'decision', label: 'Decision'),
                      SelectOption(value: 'other', label: 'Other'),
                    ],
                    onChanged: (v) {
                      if (v != null) setDialogState(() => kind = v);
                    },
                  ),
                ),
                const SizedBox(height: AppSpacing.md),
                Field(
                  label: 'Title',
                  child: TextField(controller: titleCtrl),
                ),
                const SizedBox(height: AppSpacing.md),
                Field(
                  label: 'Detail',
                  child: TextField(controller: detailCtrl, maxLines: 2),
                ),
                const SizedBox(height: AppSpacing.md),
                Field(
                  label: 'Suggested action (optional)',
                  child: TextField(controller: actionCtrl),
                ),
              ],
            ),
          ),
        ),
      ),
    );
    final title = titleCtrl.text.trim();
    final detail = detailCtrl.text.trim();
    final action = actionCtrl.text.trim();
    titleCtrl.dispose();
    detailCtrl.dispose();
    actionCtrl.dispose();
    if (confirmed != true || title.isEmpty || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final updated = await widget.client.addRequirementBlocker(
        widget.projectId,
        widget.initialCr.id,
        kind: kind,
        title: title,
        detail: detail,
        suggestedAction: action.isEmpty ? null : action,
      );
      if (!mounted) return;
      setState(() {
        final prev = _detail;
        _detail =
            (prev ?? StudioChangeRequestDetailInfo(changeRequest: updated))
                .copyWith(
                  changeRequest: updated,
                  subtasks: prev?.subtasks ?? updated.subtasks,
                );
      });
      _syncDetailNotifier();
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _showResolveRequirementBlockerDialog(
    StudioRequirementBlockerInfo blocker,
  ) async {
    final noteCtrl = TextEditingController();
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => DialogShell(
        title: 'Resolve: ${blocker.title}',
        icon: Icons.check_circle_outline,
        maxWidth: 460,
        footer: Row(
          mainAxisAlignment: MainAxisAlignment.end,
          children: [
            TextButton(
              onPressed: () => Navigator.of(ctx).pop(false),
              child: const Text('Cancel'),
            ),
            const SizedBox(width: AppSpacing.sm),
            FilledButton(
              onPressed: () => Navigator.of(ctx).pop(true),
              child: const Text('Mark Resolved'),
            ),
          ],
        ),
        child: Padding(
          padding: AppInsets.dialogContent,
          child: Field(
            label: 'Resolution note',
            child: TextField(
              controller: noteCtrl,
              maxLines: 3,
              decoration: const InputDecoration(
                hintText: 'Describe the information, MCP, tool, asset, or connection provided…',
              ),
            ),
          ),
        ),
      ),
    );
    final note = noteCtrl.text.trim();
    noteCtrl.dispose();
    if (confirmed != true || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final updated = await widget.client.resolveRequirementBlocker(
        widget.projectId,
        widget.initialCr.id,
        blocker.id,
        resolutionNote: note.isEmpty ? null : note,
      );
      if (!mounted) return;
      setState(() {
        final prev = _detail;
        _detail =
            (prev ?? StudioChangeRequestDetailInfo(changeRequest: updated))
                .copyWith(
                  changeRequest: updated,
                  subtasks: prev?.subtasks ?? updated.subtasks,
                );
      });
      _syncDetailNotifier();
      widget.onChanged();
      await _loadDetail(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  void _openScopeModal(StudioChangeRequestInfo cr) {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _CrScopeDialog(
          client: widget.client,
          projectId: widget.projectId,
          cr: cr,
          allChangeRequests: widget.allChangeRequests,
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
              _detail =
                  (prev ??
                          StudioChangeRequestDetailInfo(changeRequest: updated))
                      .copyWith(
                        changeRequest: updated,
                        subtasks: prev?.subtasks ?? updated.subtasks,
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

    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _CrReviewReportDialog(
          cr: cr,
          busy: _busy,
          onShowDiff: () async {
            await widget.onShowDiff(cr);
          },
          onApplyCommit: applyAndCommit,
          onApplyOnly: () async {
            await widget.onApply(cr);
            await _loadDetail(silent: true);
          },
          onRerunReview: triggerAiReview,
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
                      if (badge != null) ...[const SizedBox(width: 6), badge],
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
            Icon(Icons.chevron_right, size: 16, color: colors.mutedForeground),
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
    String guidanceHint = 'Optional guidance before resuming…';
    String reviewSummaryPreview = '';

    if (cr.status == 'in_progress') {
      final pausedCount = subtasks.where((s) => s.status == 'paused').length;
      final stoppedCount = subtasks
          .where((s) => s.status == 'cancelled')
          .length;
      tint = hasFailedSubtask ? colors.destructive : colors.info;
      icon = hasFailedSubtask ? Icons.error_outline : Icons.smart_toy_outlined;
      heading = hasFailedSubtask
          ? 'Agent step failed — review or retry'
          : 'Agents running';
      subtitle = subtasks.isEmpty
          ? 'Working in ${cr.executionMode == 'git_worktree' ? 'isolated worktree' : 'project workspace'}'
          : '$doneCount/${subtasks.length} steps completed'
                '${pausedCount > 0 ? ' · $pausedCount paused' : ''}'
                '${stoppedCount > 0 ? ' · $stoppedCount stopped' : ''}'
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
          label: const Text('Pause', style: TextStyle(fontSize: 13.5)),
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
        OutlinedButton.icon(
          key: Key('studio-cr-detail-pause-${cr.id}'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: _busy
              ? null
              : () async {
                  await widget.onStop(cr);
                  await _loadDetail(silent: true);
                },
          icon: const Icon(Icons.pause_outlined, size: 14),
          label: const Text('Pause', style: TextStyle(fontSize: 13.5)),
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
    } else if (cr.status == 'paused' || cr.status == 'changes_requested') {
      tint = colors.warning;
      icon = cr.status == 'paused'
          ? Icons.pause_circle_outline
          : Icons.rate_review_outlined;
      heading = cr.status == 'paused'
          ? (cr.attentionReason == 'interrupted'
                ? 'Stopped while working · Session preserved'
                : 'Paused · Session & partial work preserved')
          : 'Changes requested';
      subtitle = cr.status == 'paused' && cr.attentionReason == 'interrupted'
          ? 'App stopped while working — add optional guidance below, then click Continue.'
          : 'Add optional guidance below, then click Continue.';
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
      guidanceHint = 'Optional guidance before continuing…';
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
            label: const Text('Pause', style: TextStyle(fontSize: 13.5)),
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
        final hasPausedReview = subtasks.any(
          (s) => s.kind == 'review' && s.status == 'paused',
        );
        final isReviewInterrupted =
            verdict == null &&
            (cr.attentionReason == 'interrupted' || hasPausedReview);
        final needsFixes =
            !isReviewInterrupted &&
            (verdict == 'escalated' || verdict == 'changes_requested');
        final isApproved = verdict == 'approved';
        reviewSummaryPreview = cr.lastReviewSummary?.trim() ?? '';
        tint = isReviewInterrupted
            ? colors.warning
            : switch (verdict) {
                'approved' => colors.success,
                'changes_requested' => colors.warning,
                'escalated' => colors.destructive,
                _ => colors.primary,
              };
        icon = isReviewInterrupted
            ? Icons.pause_circle_outline
            : (verdict == 'escalated'
                  ? Icons.report_gmailerrorred_outlined
                  : Icons.verified_outlined);
        heading = isReviewInterrupted
            ? (cr.attentionReason == 'interrupted'
                  ? 'AI review stopped · Session preserved'
                  : 'AI review paused · Session preserved')
            : switch (verdict) {
                'approved' => 'AI review approved',
                'changes_requested' => 'AI review requested changes',
                'escalated' => 'Escalated for human review',
                _ =>
                  cr.reviewQueuePosition != null
                      ? 'Review queue #${cr.reviewQueuePosition}'
                      : 'Ready for your review',
              };
        subtitle = isReviewInterrupted
            ? (cr.attentionReason == 'interrupted'
                  ? 'App stopped while AI review was running — click Continue to resume from the preserved session.'
                  : 'AI review is paused — click Continue to resume from the preserved session.')
            : switch (verdict) {
                'escalated' =>
                  cr.reviewRound == 0
                      ? 'Worker escalated a blocker — inspect details, fix the missing tool or asset, or send back to In Progress.'
                      : 'Escalated for human review — inspect findings, resolve any blocker, or send back to In Progress.',
                'changes_requested' => 'Review requested fixes — inspect findings or send back to In Progress.',
                'approved' =>
                  isWorktree
                      ? 'Automated review passed — inspect diff or apply to workspace.'
                      : 'Automated review passed — inspect diff or commit changes.',
                _ =>
                  cr.reviewQueuePosition != null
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
                case 'back_in_progress':
                  unawaited(() async {
                    final note = _guidanceCtrl.text.trim();
                    await widget.onContinue(
                      cr,
                      prompt: note.isEmpty ? null : note,
                    );
                    _guidanceCtrl.clear();
                    await _loadDetail(silent: true);
                  }());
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

        final isApplyFailed = cr.attentionReason == 'apply_failed';
        if (isReviewInterrupted) {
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
              label: const Text('Continue'),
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
            ]),
          );
          showGuidance = true;
          guidanceHint = 'Optional guidance before continuing…';
        } else if (isApplyFailed) {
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
                value: 'back_in_progress',
                label: 'Back to In Progress',
                icon: Icons.replay,
                itemKey: Key('studio-cr-detail-back-in-progress-${cr.id}'),
              ),
              MenuItem(
                value: 'ai_review',
                label: 'Re-run AI Review',
                icon: Icons.auto_awesome_outlined,
                itemKey: Key('studio-cr-detail-ai-review-${cr.id}'),
              ),
            ]),
          );
        } else if (needsFixes) {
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
            final lowerSummary = reviewSummaryPreview.toLowerCase();
            final hasNetworkEvidence =
                extractSuggestedNetworkPatternsFromText(
                  reviewSummaryPreview,
                ).isNotEmpty ||
                const [
                  'network',
                  'allowlist',
                  'url pattern',
                  'blocked host',
                  'http://',
                  'https://',
                ].any(lowerSummary.contains);
            if (hasNetworkEvidence) {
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
        OutlinedButton.icon(
          key: Key('studio-cr-detail-pause-${cr.id}'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: _busy
              ? null
              : () async {
                  await widget.onStop(cr);
                  await _loadDetail(silent: true);
                },
          icon: const Icon(Icons.pause_outlined, size: 14),
          label: const Text('Pause', style: TextStyle(fontSize: 13.5)),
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
                      child: AppSelectionArea(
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
                              AppSelectionArea(
                                child: Text(
                                  reviewSummaryPreview,
                                  maxLines: 3,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13.5,
                                    height: 1.48,
                                    color: colors.foreground,
                                  ),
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
                        Wrap(spacing: 8, runSpacing: 6, children: controls),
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
                                  hintText: 'Steer active agent mid-turn (e.g. keep existing API shape)…',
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
            'in_progress' || 'paused' || 'changes_requested' => 'in_progress',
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
            if (widget.initiatives.isNotEmpty ||
                (cr.initiativeId != null && cr.initiativeId!.isNotEmpty))
              _sidebarMetaRow(
                colors,
                'Initiative',
                Select<String>(
                  dropdownKey: Key('studio-detail-initiative-select-${cr.id}'),
                  dense: true,
                  enabled: !_busy,
                  value: widget.initiatives.any((m) => m.id == cr.initiativeId)
                      ? (cr.initiativeId ?? '')
                      : '',
                  options: [
                    const SelectOption<String>(
                      value: '',
                      label: 'No Initiative',
                      leading: Icon(Icons.flag_outlined, size: 14),
                    ),
                    for (final ms in widget.initiatives)
                      SelectOption<String>(
                        value: ms.id,
                        label: ms.title,
                        leading: const Icon(Icons.flag_outlined, size: 14),
                      ),
                  ],
                  onChanged: (value) {
                    final current = cr.initiativeId ?? '';
                    if (value == null || value == current) return;
                    unawaited(_patchCr(initiativeId: value));
                  },
                ),
              ),
            if (widget.epics.isNotEmpty ||
                (cr.epicId != null && cr.epicId!.isNotEmpty))
              _sidebarMetaRow(
                colors,
                'Epic',
                Select<String>(
                  dropdownKey: Key('studio-detail-epic-select-${cr.id}'),
                  dense: true,
                  enabled: !_busy,
                  value: widget.epics.any((e) => e.id == cr.epicId)
                      ? (cr.epicId ?? '')
                      : '',
                  options: [
                    const SelectOption<String>(
                      value: '',
                      label: 'No Epic',
                      leading: Icon(Icons.layers_outlined, size: 14),
                    ),
                    for (final epic in widget.epics)
                      SelectOption<String>(
                        value: epic.id,
                        label: epic.title,
                        leading: const Icon(Icons.layers_outlined, size: 14),
                      ),
                  ],
                  onChanged: (value) {
                    final current = cr.epicId ?? '';
                    if (value == null || value == current) return;
                    unawaited(_patchCr(epicId: value));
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
                cr.attentionLabel != null ||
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
                    if (cr.attentionLabel != null)
                      StatusBadge(
                        label: cr.attentionLabel!,
                        tone: AppTone.warning,
                      ),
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
                    for (final commit
                        in (cr.commits.isNotEmpty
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
            if (!isDone && cr.requirementBlockers.isEmpty)
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: SizedBox(
                  height: 32,
                  child: OutlinedButton.icon(
                    key: const Key('studio-cr-add-req-blocker-btn'),
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: _busy
                        ? null
                        : () => unawaited(_showAddRequirementBlockerDialog()),
                    icon: const Icon(Icons.block_outlined, size: 15),
                    label: const Text('Add Blocker'),
                  ),
                ),
              ),
            if (!isDone &&
                (cr.baseCheckpointId != null ||
                    cr.worktreePath != null ||
                    cr.status != 'planned' ||
                    subtasks.any(
                      (s) =>
                          s.status != 'pending' || s.kind != 'implementation',
                    )))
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
                  icon: const Icon(Icons.restart_alt, size: 15),
                  label: const Text('Reset Ticket'),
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
    final notesSubtasks = subtasks
        .where((s) => s.handoffNote != null && s.handoffNote!.trim().isNotEmpty)
        .toList(growable: false);
    final hasReviewSummary =
        cr.lastReviewSummary != null && cr.lastReviewSummary!.trim().isNotEmpty;

    final isBriefLong =
        cr.brief.length > 420 || '\n'.allMatches(cr.brief).length > 6;
    final latestLogPreview = allLogEntries.isEmpty
        ? 'No activity logs yet.'
        : '${allLogEntries.last.source}: ${allLogEntries.last.message}';
    final blocksTickets = widget.allChangeRequests
        .where(
          (other) =>
              other.id != cr.id &&
              other.dependsOn.any((d) => _crMatchesRef(cr, d)),
        )
        .toList(growable: false);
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
                border: Border.all(
                  color: colors.tintBorder(colors.destructive),
                ),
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
                  AppSelectionArea(
                    child: Text(
                      cr.brief,
                      maxLines: 6,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.5,
                        height: 1.55,
                        color: colors.foreground,
                      ),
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
          if (cr.requirementBlockers.isNotEmpty) ...[
            _sectionHeader(
              colors,
              Icons.fact_check_outlined,
              'Requirements & Feasibility${cr.openRequirementBlockers.isNotEmpty ? ' (${cr.openRequirementBlockers.length} blocking)' : ''}',
            ),
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: colors.surfaceElevated,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(
                  color: cr.isRequirementBlocked
                      ? colors.tintBorder(colors.destructive)
                      : colors.hairline,
                ),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    alignment: WrapAlignment.spaceBetween,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      Text(
                        cr.isRequirementBlocked
                            ? 'Isolated until missing requirements are resolved.'
                            : 'All requirement blockers resolved.',
                        style: TextStyle(
                          fontSize: 12.5,
                          color: cr.isRequirementBlocked
                              ? colors.destructive
                              : colors.mutedForeground,
                        ),
                      ),
                      TextButton.icon(
                        key: const Key('studio-cr-add-req-blocker-btn'),
                        onPressed: _busy
                            ? null
                            : () =>
                                  unawaited(_showAddRequirementBlockerDialog()),
                        icon: const Icon(Icons.add, size: 14),
                        label: const Text('Add Blocker'),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  AppSelectionArea(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        for (final b in cr.requirementBlockers)
                          Container(
                            margin: const EdgeInsets.only(bottom: 8),
                            padding: const EdgeInsets.all(10),
                            decoration: BoxDecoration(
                              color: colors.card,
                              borderRadius: BorderRadius.circular(6),
                              border: Border.all(
                                color: b.isOpen
                                    ? colors.tintBorder(colors.destructive)
                                    : colors.hairline,
                              ),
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
                                      ),
                                      child: Text(
                                        b.kind,
                                        style: AppTypography.monoStyle(
                                          11,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                    const SizedBox(width: 8),
                                    Expanded(
                                      child: Text(
                                        b.title,
                                        style: TextStyle(
                                          fontSize: 13,
                                          fontWeight: FontWeight.w600,
                                          color: colors.foregroundStrong,
                                        ),
                                      ),
                                    ),
                                    if (b.isOpen)
                                      FilledButton.tonal(
                                        key: Key('studio-req-resolve-${b.id}'),
                                        onPressed: _busy
                                            ? null
                                            : () => unawaited(
                                                _showResolveRequirementBlockerDialog(
                                                  b,
                                                ),
                                              ),
                                        child: const Text('Resolve'),
                                      )
                                    else
                                      Text(
                                        'Resolved',
                                        style: TextStyle(
                                          fontSize: 12,
                                          fontWeight: FontWeight.w600,
                                          color: colors.success,
                                        ),
                                      ),
                                  ],
                                ),
                                if (b.detail.isNotEmpty) ...[
                                  const SizedBox(height: 6),
                                  Text(
                                    b.detail,
                                    style: TextStyle(
                                      fontSize: 12.5,
                                      color: colors.foreground,
                                    ),
                                  ),
                                ],
                                if (b.suggestedAction != null &&
                                    b.suggestedAction!.isNotEmpty) ...[
                                  const SizedBox(height: 4),
                                  Text(
                                    'Suggested: ${b.suggestedAction}',
                                    style: TextStyle(
                                      fontSize: 12,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                ],
                                if (b.resolutionNote != null &&
                                    b.resolutionNote!.isNotEmpty) ...[
                                  const SizedBox(height: 4),
                                  Text(
                                    'Resolution: ${b.resolutionNote}',
                                    style: TextStyle(
                                      fontSize: 12,
                                      color: colors.success,
                                    ),
                                  ),
                                ],
                              ],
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
          if (cr.acceptanceCriteria.isNotEmpty) ...[
            () {
              final doneCount = List.generate(
                cr.acceptanceCriteria.length,
                cr.isAcceptanceCriterionDone,
              ).where((d) => d).length;
              return _sectionHeader(
                colors,
                Icons.checklist,
                doneCount > 0
                    ? 'Acceptance Criteria ($doneCount/${cr.acceptanceCriteria.length})'
                    : 'Acceptance Criteria (${cr.acceptanceCriteria.length})',
              );
            }(),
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
                  for (var i = 0; i < cr.acceptanceCriteria.length; i++)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 4),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Padding(
                            padding: const EdgeInsets.only(top: 3, right: 10),
                            child: Icon(
                              cr.isAcceptanceCriterionDone(i)
                                  ? Icons.check_box
                                  : Icons.check_box_outline_blank,
                              size: 14,
                              color: cr.isAcceptanceCriterionDone(i)
                                  ? colors.success
                                  : colors.mutedForeground,
                            ),
                          ),
                          Expanded(
                            child: _InlineFormattedText(
                              text: cr.acceptanceCriteria[i],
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
          Builder(
            builder: (context) {
              final subtaskById = <String, StudioCrSubtaskInfo>{
                for (final item in subtasks) item.id: item,
              };
              final subtaskNumberById = <String, int>{
                for (var idx = 0; idx < subtasks.length; idx++)
                  subtasks[idx].id: idx + 1,
              };
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (var i = 0; i < subtasks.length; i++)
                    ReorderDropTarget<String>(
                      key: Key(
                        'studio-detail-subtask-target-${subtasks[i].id}',
                      ),
                      padding: const EdgeInsets.symmetric(vertical: 3),
                      canAccept: (draggedId, placement) {
                        if (_busy || draggedId == subtasks[i].id) return false;
                        final oldIdx = subtasks.indexWhere(
                          (s) => s.id == draggedId,
                        );
                        if (oldIdx < 0) return false;
                        final targetIdx =
                            placement == ReorderDropPlacement.before
                            ? i
                            : i + 1;
                        return targetIdx != oldIdx && targetIdx != oldIdx + 1;
                      },
                      onAccept: (draggedId, placement) {
                        final targetIdx =
                            placement == ReorderDropPlacement.before
                            ? i
                            : i + 1;
                        unawaited(
                          _reorderSubtaskInDetail(draggedId, targetIdx),
                        );
                      },
                      child: _buildDetailSubtaskRow(
                        colors,
                        cr,
                        subtasks[i],
                        completedIds,
                        anyRunning,
                        stepNumber: i + 1,
                        subtaskById: subtaskById,
                        subtaskNumberById: subtaskNumberById,
                        logCount: logData.countBySubtaskId[subtasks[i].id] ?? 0,
                        errorCount:
                            logData.errorCountBySubtaskId[subtasks[i].id] ?? 0,
                      ),
                    ),
                  if (subtasks.isNotEmpty)
                    DragTarget<String>(
                      onWillAcceptWithDetails: (d) =>
                          !_busy && d.data != subtasks.last.id,
                      onAcceptWithDetails: (d) => unawaited(
                        _reorderSubtaskInDetail(d.data, subtasks.length),
                      ),
                      builder: (context, cand, _) {
                        final active = cand.isNotEmpty;
                        return SizedBox(
                          key: const Key('studio-detail-subtask-tail-drop'),
                          height: 24,
                          child: active
                              ? const Align(
                                  alignment: Alignment.topCenter,
                                  child: ReorderInsertionIndicator(),
                                )
                              : null,
                        );
                      },
                    ),
                ],
              );
            },
          ),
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
          if (hasReviewSummary || notesSubtasks.isNotEmpty) ...[
            Divider(height: 1, color: colors.hairline),
            const SizedBox(height: 16),
            _sectionHeader(
              colors,
              Icons.sticky_note_2_outlined,
              'Notes & Handoffs (${notesSubtasks.length + (hasReviewSummary ? 1 : 0)})',
            ),
            const SizedBox(height: 10),
            Container(
              decoration: BoxDecoration(
                color: colors.surfaceElevated,
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.hairline),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (hasReviewSummary)
                    TapSurface(
                      borderRadius: notesSubtasks.isEmpty
                          ? AppRadii.radiusMd
                          : const BorderRadius.vertical(
                              top: Radius.circular(8),
                            ),
                      onTap: () => _openReviewReportModal(cr),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 12,
                          vertical: 10,
                        ),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Padding(
                              padding: const EdgeInsets.only(top: 2, right: 8),
                              child: Icon(
                                Icons.auto_awesome_outlined,
                                size: 15,
                                color: switch (cr.lastReviewVerdict) {
                                  'approved' => colors.success,
                                  'changes_requested' => colors.warning,
                                  'escalated' => colors.destructive,
                                  _ => colors.info,
                                },
                              ),
                            ),
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Row(
                                    children: [
                                      Text(
                                        'AI Review Summary',
                                        style: TextStyle(
                                          fontSize: 13.0,
                                          fontWeight: FontWeight.w600,
                                          color: colors.foregroundStrong,
                                        ),
                                      ),
                                      if (cr.lastReviewVerdict != null) ...[
                                        const SizedBox(width: 6),
                                        StatusBadge(
                                          label: cr.lastReviewVerdict!
                                              .replaceAll('_', ' '),
                                          tone: switch (cr.lastReviewVerdict) {
                                            'approved' => AppTone.success,
                                            'changes_requested' =>
                                              AppTone.warning,
                                            'escalated' => AppTone.destructive,
                                            _ => AppTone.info,
                                          },
                                        ),
                                      ],
                                    ],
                                  ),
                                  const SizedBox(height: 3),
                                  AppSelectionArea(
                                    child: Text(
                                      _plainNotePreview(cr.lastReviewSummary!),
                                      maxLines: 2,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        fontSize: 13.0,
                                        height: 1.42,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(width: 6),
                            Icon(
                              Icons.chevron_right,
                              size: 16,
                              color: colors.mutedForeground,
                            ),
                          ],
                        ),
                      ),
                    ),
                  for (var i = 0; i < notesSubtasks.length; i++) ...[
                    if (i > 0 || hasReviewSummary)
                      Divider(height: 1, color: colors.hairline),
                    Builder(
                      builder: (context) {
                        final st = notesSubtasks[i];
                        final isFirst = i == 0 && !hasReviewSummary;
                        final isLast = i == notesSubtasks.length - 1;
                        return TapSurface(
                          borderRadius: BorderRadius.vertical(
                            top: isFirst
                                ? const Radius.circular(8)
                                : Radius.zero,
                            bottom: isLast
                                ? const Radius.circular(8)
                                : Radius.zero,
                          ),
                          onTap: () => _openActivityLogsDialog(
                            initialChannelId: 'subtask-${st.id}',
                            initialSubtaskTab: _SubtaskModalTab.notes,
                          ),
                          child: Padding(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 12,
                              vertical: 9,
                            ),
                            child: Row(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Padding(
                                  padding: const EdgeInsets.only(
                                    top: 2,
                                    right: 8,
                                  ),
                                  child: subtaskStatusIcon(
                                    colors,
                                    st.status,
                                    size: 14,
                                  ),
                                ),
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: [
                                      Row(
                                        children: [
                                          Flexible(
                                            child: Text(
                                              st.title,
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: TextStyle(
                                                fontSize: 13.0,
                                                fontWeight: FontWeight.w600,
                                                color: colors.foregroundStrong,
                                              ),
                                            ),
                                          ),
                                          const SizedBox(width: 6),
                                          Text(
                                            st.roleId,
                                            style: AppTypography.monoStyle(
                                              12.0,
                                              color: colors.mutedForeground,
                                            ),
                                          ),
                                        ],
                                      ),
                                      const SizedBox(height: 2),
                                      AppSelectionArea(
                                        child: Text(
                                          _plainNotePreview(st.handoffNote!),
                                          maxLines: 2,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 13.0,
                                            height: 1.4,
                                            color: st.status == 'failed'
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
                                const SizedBox(width: 6),
                                Icon(
                                  Icons.chevron_right,
                                  size: 16,
                                  color: colors.mutedForeground,
                                ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
                  ],
                ],
              ),
            ),
            const SizedBox(height: 18),
          ],
          _sectionHeader(
            colors,
            Icons.account_tree_outlined,
            'Dependencies & File Scope',
            trailing: OutlinedButton.icon(
              key: Key('studio-cr-open-scope-${cr.id}'),
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => _openScopeModal(cr),
              icon: const Icon(Icons.edit_outlined, size: 13.5),
              label: const Text('Edit'),
            ),
          ),
          const SizedBox(height: 8),
          Container(
            padding: const EdgeInsets.all(14),
            decoration: BoxDecoration(
              color: colors.surfaceElevated,
              borderRadius: AppRadii.radiusMd,
              border: Border.all(color: colors.hairline),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (cr.dependsOn.isEmpty &&
                    blocksTickets.isEmpty &&
                    cr.ownedPaths.isEmpty)
                  Text(
                    'No blockers or file scope configured yet. Use Edit to link tickets and paths.',
                    style: TextStyle(
                      fontSize: 13.0,
                      color: colors.mutedForeground,
                    ),
                  )
                else ...[
                  if (cr.dependsOn.isNotEmpty) ...[
                    Text(
                      'Blocked by (${cr.dependsOn.length})',
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 6),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final dep in cr.dependsOn)
                          Builder(
                            builder: (context) {
                              final linked = _resolveCrRef(
                                widget.allChangeRequests,
                                dep,
                              );
                              final unmet =
                                  linked != null && linked.status != 'applied';
                              final dotColor = linked == null
                                  ? colors.mutedForeground
                                  : _crStatusDotColor(colors, linked.status);
                              final keyLabel =
                                  linked != null && linked.issueKey.isNotEmpty
                                  ? linked.issueKey
                                  : dep;
                              return TapSurface(
                                borderRadius: AppRadii.radiusSm,
                                color: unmet
                                    ? colors.tintFill(colors.warning)
                                    : colors.background,
                                onTap:
                                    linked != null &&
                                        widget.onOpenRelatedCr != null
                                    ? () {
                                        Navigator.of(context).pop();
                                        unawaited(
                                          widget.onOpenRelatedCr!(linked),
                                        );
                                      }
                                    : () => _openScopeModal(cr),
                                child: Container(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 8,
                                    vertical: 5,
                                  ),
                                  decoration: BoxDecoration(
                                    borderRadius: AppRadii.radiusSm,
                                    border: Border.all(
                                      color: unmet
                                          ? colors.tintBorder(colors.warning)
                                          : colors.hairline,
                                    ),
                                  ),
                                  child: Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      Container(
                                        width: 6.5,
                                        height: 6.5,
                                        decoration: BoxDecoration(
                                          color: dotColor,
                                          shape: BoxShape.circle,
                                        ),
                                      ),
                                      const SizedBox(width: 6),
                                      Text(
                                        keyLabel,
                                        style: AppTypography.monoStyle(
                                          12.0,
                                          color: colors.foregroundStrong,
                                          fontWeight: FontWeight.w600,
                                        ),
                                      ),
                                      if (linked != null) ...[
                                        const SizedBox(width: 5),
                                        ConstrainedBox(
                                          constraints: const BoxConstraints(
                                            maxWidth: 220,
                                          ),
                                          child: Text(
                                            linked.title,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: TextStyle(
                                              fontSize: 12.0,
                                              color: colors.foreground,
                                            ),
                                          ),
                                        ),
                                      ],
                                      if (unmet) ...[
                                        const SizedBox(width: 6),
                                        Text(
                                          'Unmet',
                                          style: TextStyle(
                                            fontSize: 11.5,
                                            fontWeight: FontWeight.w600,
                                            color: colors.toneTextColor(
                                              AppTone.warning,
                                            ),
                                          ),
                                        ),
                                      ],
                                    ],
                                  ),
                                ),
                              );
                            },
                          ),
                      ],
                    ),
                    if (blocksTickets.isNotEmpty || cr.ownedPaths.isNotEmpty)
                      const SizedBox(height: 12),
                  ],
                  if (blocksTickets.isNotEmpty) ...[
                    Text(
                      'Blocks (${blocksTickets.length})',
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 6),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final downstream in blocksTickets)
                          TapSurface(
                            borderRadius: AppRadii.radiusSm,
                            color: colors.background,
                            onTap: widget.onOpenRelatedCr == null
                                ? null
                                : () {
                                    Navigator.of(context).pop();
                                    unawaited(
                                      widget.onOpenRelatedCr!(downstream),
                                    );
                                  },
                            child: Container(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 8,
                                vertical: 5,
                              ),
                              decoration: BoxDecoration(
                                borderRadius: AppRadii.radiusSm,
                                border: Border.all(color: colors.hairline),
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  Container(
                                    width: 6.5,
                                    height: 6.5,
                                    decoration: BoxDecoration(
                                      color: _crStatusDotColor(
                                        colors,
                                        downstream.status,
                                      ),
                                      shape: BoxShape.circle,
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  Text(
                                    downstream.issueKey.isNotEmpty
                                        ? downstream.issueKey
                                        : downstream.id,
                                    style: AppTypography.monoStyle(
                                      12.0,
                                      color: colors.foregroundStrong,
                                      fontWeight: FontWeight.w600,
                                    ),
                                  ),
                                  const SizedBox(width: 5),
                                  ConstrainedBox(
                                    constraints: const BoxConstraints(
                                      maxWidth: 220,
                                    ),
                                    child: Text(
                                      downstream.title,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        fontSize: 12.0,
                                        color: colors.foreground,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                      ],
                    ),
                    if (cr.ownedPaths.isNotEmpty) const SizedBox(height: 12),
                  ],
                  if (cr.ownedPaths.isNotEmpty) ...[
                    Text(
                      'Owned paths (${cr.ownedPaths.length})',
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w600,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 6),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final path in cr.ownedPaths)
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 4,
                            ),
                            decoration: BoxDecoration(
                              color: colors.secondary,
                              borderRadius: AppRadii.radiusSm,
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Icon(
                                  path.contains('*')
                                      ? Icons.folder_outlined
                                      : Icons.insert_drive_file_outlined,
                                  size: 12.5,
                                  color: colors.mutedForeground,
                                ),
                                const SizedBox(width: 5),
                                Text(
                                  path,
                                  style: AppTypography.monoStyle(
                                    12.0,
                                    color: colors.foreground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                      ],
                    ),
                  ],
                ],
              ],
            ),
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
            onTap: () => _openActivityLogsDialog(initialChannelId: 'all'),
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
          if ((cr.status == 'applied' || cr.status == 'cancelled') &&
              cr.issueKey.trim().isNotEmpty) ...[
            const SizedBox(height: 8),
            _buildLauncherRow(
              colors,
              key: Key('studio-detail-history-summary-btn-${cr.id}'),
              icon: Icons.article_outlined,
              title: 'History Summary',
              badge: Container(
                padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                decoration: BoxDecoration(
                  color: colors.secondary,
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Text(
                  cr.issueKey,
                  style: AppTypography.monoStyle(
                    12.0,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              preview: 'studio/history/${cr.issueKey}.md',
              onTap: () => unawaited(
                showStudioHistoryDocumentDialog(
                  context,
                  client: widget.client,
                  projectId: widget.projectId,
                  issueKey: cr.issueKey,
                ),
              ),
            ),
          ],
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
    int? stepNumber,
    Map<String, StudioCrSubtaskInfo> subtaskById = const {},
    Map<String, int> subtaskNumberById = const {},
    int logCount = 0,
    int errorCount = 0,
  }) {
    final blockedDeps = st.dependsOn
        .where((dep) => !completedIds.contains(dep))
        .toList(growable: false);
    final isApplied = cr.status == 'applied';
    final isRunning = st.status == 'running';
    final isPaused = st.status == 'paused';
    final isStopped = st.status == 'cancelled';
    final isFailed = st.status == 'failed';
    final isCompleted = st.status == 'completed';
    final isResumable = isSubtaskResumable(st);
    final hasSession = st.jobId != null && st.jobId!.trim().isNotEmpty;
    final canStartPending =
        st.status == 'pending' && blockedDeps.isEmpty && !isApplied;
    final canReset = canResetSubtask(cr, st) && widget.onResetSubtask != null;
    final isEditing = _editingSubtaskId == st.id;
    final hasHandoffNote =
        st.handoffNote != null && st.handoffNote!.trim().isNotEmpty;
    final hasPrompt = st.promptText.trim().isNotEmpty;
    final accentBorder = isFailed
        ? colors.destructive
        : (isPaused ? colors.warning : (isRunning ? colors.info : null));

    final menuItems = <MenuItem<String>>[
      const MenuItem(
        value: 'inspect',
        label: 'Inspect details',
        icon: Icons.open_in_new,
      ),
      if (!isApplied && (isRunning || isPaused) && widget.onStopSubtask != null)
        const MenuItem(
          value: 'stop',
          label: 'Stop',
          icon: Icons.stop_rounded,
        ),
      if (!isApplied && (isPaused || isFailed || (isStopped && hasSession)))
        const MenuItem(
          value: 'fresh',
          label: 'Start Fresh',
          icon: Icons.restart_alt,
        ),
      if (!isApplied && !isRunning)
        MenuItem(
          value: isCompleted ? 'reopen' : 'done',
          label: isCompleted ? 'Reopen' : 'Mark Done',
          icon: isCompleted ? Icons.undo_rounded : Icons.check_circle_outline,
        ),
      const MenuItem(
        value: 'rename',
        label: 'Rename',
        icon: Icons.edit_outlined,
      ),
      if (canReset)
        MenuItem(
          value: 'reset',
          label: 'Reset Subtask…',
          icon: Icons.restart_alt,
          destructive: true,
          itemKey: Key('studio-cr-subtask-reset-${st.id}'),
        ),
      MenuItem(
        value: 'delete',
        label: 'Delete Subtask',
        icon: Icons.delete_outline,
        destructive: true,
        itemKey: Key('studio-detail-subtask-delete-${st.id}'),
      ),
    ];

    final card = Container(
      key: Key('studio-cr-subtask-row-${st.id}'),
      decoration: BoxDecoration(
        color: accentBorder != null
            ? colors.tintFill(accentBorder).withValues(alpha: 0.32)
            : colors.surfaceElevated,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(
          color: accentBorder != null
              ? colors.tintBorder(accentBorder)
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
                  tooltip: isRunning
                      ? 'Running'
                      : (isCompleted ? 'Reopen subtask' : 'Mark done'),
                  onTap: _busy || isRunning
                      ? null
                      : () => unawaited(
                          _updateSubtask(
                            st,
                            status: isCompleted ? 'pending' : 'completed',
                          ),
                        ),
                  child: Padding(
                    padding: const EdgeInsets.all(2),
                    child: subtaskStatusIcon(colors, st.status, size: 16),
                  ),
                ),
                const SizedBox(width: 6),
                if (stepNumber != null) ...[
                  Text(
                    '#$stepNumber',
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(width: 6),
                ],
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
                          onTap: () => _openActivityLogsDialog(
                            initialChannelId: 'subtask-${st.id}',
                            initialSubtaskTab: _SubtaskModalTab.notes,
                          ),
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
                  if (!isApplied &&
                      isRunning &&
                      widget.onStopSubtask != null) ...[
                    OutlinedButton.icon(
                      key: Key('studio-cr-subtask-stop-${st.id}'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: _busy
                          ? null
                          : () => unawaited(_stopOne(cr, st, pause: true)),
                      icon: Icon(
                        Icons.pause_rounded,
                        size: 14,
                        color: colors.toneTextColor(AppTone.warning),
                      ),
                      label: const Text('Pause'),
                    ),
                    const SizedBox(width: 6),
                  ] else if (!isApplied && isResumable) ...[
                    FilledButton.tonalIcon(
                      key: Key('studio-cr-subtask-resume-${st.id}'),
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: _busy
                          ? null
                          : () => unawaited(
                              _resumeOne(
                                cr,
                                st,
                                freshSession: isStopped && !hasSession,
                              ),
                            ),
                      icon: const Icon(Icons.play_arrow_rounded, size: 14),
                      label: Text(
                        isStopped && !hasSession ? 'Start' : 'Continue',
                      ),
                    ),
                    const SizedBox(width: 6),
                  ] else if (!isApplied && isFailed) ...[
                    OutlinedButton.icon(
                      key: Key('studio-cr-subtask-retry-${st.id}'),
                      style: AppButtonStyles.compactDestructive(context),
                      onPressed: _busy
                          ? null
                          : () => unawaited(_retryOne(cr, st)),
                      icon: const Icon(Icons.refresh, size: 14),
                      label: const Text('Retry'),
                    ),
                    const SizedBox(width: 6),
                  ] else if (canStartPending) ...[
                    FilledButton.tonalIcon(
                      key: Key('studio-cr-subtask-run-${st.id}'),
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: _busy
                          ? null
                          : () => unawaited(_startOne(cr, st)),
                      icon: const Icon(Icons.play_arrow_rounded, size: 14),
                      label: const Text('Start'),
                    ),
                    const SizedBox(width: 6),
                  ],
                  StatusBadge(
                    label: subtaskMiniStatusLabel(st.status),
                    tone: toneForSubtaskStatus(st.status),
                  ),
                  const SizedBox(width: 4),
                  PopupMenu<String>(
                    key: Key('studio-detail-subtask-actions-${st.id}'),
                    tooltip: 'Subtask actions',
                    enabled: !_busy,
                    borderRadius: AppRadii.radiusSm,
                    items: menuItems,
                    onSelected: (choice) {
                      switch (choice) {
                        case 'inspect':
                          _openActivityLogsDialog(
                            initialChannelId: 'subtask-${st.id}',
                            initialSubtaskTab: _SubtaskModalTab.notes,
                          );
                        case 'stop':
                          unawaited(_stopOne(cr, st, pause: false));
                        case 'fresh':
                          unawaited(
                            isFailed
                                ? _retryOne(cr, st, freshSession: true)
                                : _resumeOne(cr, st, freshSession: true),
                          );
                        case 'done':
                          unawaited(_updateSubtask(st, status: 'completed'));
                        case 'reopen':
                          unawaited(_updateSubtask(st, status: 'pending'));
                        case 'rename':
                          _editSubtaskCtrl.text = st.title;
                          setState(() => _editingSubtaskId = st.id);
                        case 'reset':
                          unawaited(_resetOne(cr, st));
                        case 'delete':
                          unawaited(_deleteSubtask(st));
                      }
                    },
                    child: SizedBox(
                      width: 28,
                      height: 28,
                      child: Icon(
                        Icons.more_horiz,
                        size: 16,
                        color: colors.mutedForeground,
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
                  for (final depId in blockedDeps)
                    Builder(
                      builder: (context) {
                        final dep = subtaskById[depId];
                        final depNum = subtaskNumberById[depId];
                        if (dep != null) {
                          final isDepFailed = dep.status == 'failed';
                          final toneColor = isDepFailed
                              ? colors.destructive
                              : colors.warning;
                          final appTone = isDepFailed
                              ? AppTone.destructive
                              : AppTone.warning;
                          final prefix = depNum != null
                              ? 'Waiting on #$depNum: '
                              : 'Waiting on: ';
                          final statusSuffix = dep.status == 'failed'
                              ? ' (failed)'
                              : dep.status == 'paused'
                              ? ' (paused)'
                              : dep.status == 'cancelled'
                              ? ' (stopped)'
                              : '';
                          final label = '$prefix${dep.title}$statusSuffix';
                          final tooltip =
                              '${depNum != null ? '#$depNum · ' : ''}${dep.title} (${dep.status}) · ID: $depId';
                          return Tooltip(
                            message: tooltip,
                            child: TapSurface(
                              borderRadius: AppRadii.radiusSm,
                              onTap: () => _openActivityLogsDialog(
                                initialChannelId: 'subtask-${dep.id}',
                                initialSubtaskTab: _SubtaskModalTab.notes,
                              ),
                              child: Container(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 6,
                                  vertical: 2,
                                ),
                                decoration: BoxDecoration(
                                  color: colors.tintFill(toneColor),
                                  borderRadius: BorderRadius.circular(5),
                                  border: Border.all(
                                    color: colors.tintBorder(toneColor),
                                  ),
                                ),
                                child: Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    Icon(
                                      Icons.link,
                                      size: 11,
                                      color: colors.toneTextColor(appTone),
                                    ),
                                    const SizedBox(width: 4),
                                    ConstrainedBox(
                                      constraints: const BoxConstraints(
                                        maxWidth: 300,
                                      ),
                                      child: Text(
                                        label,
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: TextStyle(
                                          fontSize: 12.5,
                                          fontWeight: FontWeight.w500,
                                          color: colors.toneTextColor(appTone),
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                            ),
                          );
                        }
                        return Tooltip(
                          message:
                              'Dependency ID "$depId" does not match any subtask in this ticket.',
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 6,
                              vertical: 2,
                            ),
                            decoration: BoxDecoration(
                              color: colors.tintFill(colors.destructive),
                              borderRadius: BorderRadius.circular(5),
                              border: Border.all(
                                color: colors.tintBorder(colors.destructive),
                              ),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Icon(
                                  Icons.link_off,
                                  size: 11,
                                  color: colors.toneTextColor(
                                    AppTone.destructive,
                                  ),
                                ),
                                const SizedBox(width: 4),
                                Text(
                                  'Missing dep: $depId',
                                  style: TextStyle(
                                    fontSize: 12.5,
                                    fontWeight: FontWeight.w500,
                                    color: colors.toneTextColor(
                                      AppTone.destructive,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        );
                      },
                    ),
                  if (st.costUsd > 0)
                    StatusBadge(label: '\$${st.costUsd.toStringAsFixed(2)}'),
                  if (hasHandoffNote)
                    TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      color: isFailed
                          ? colors.tintFill(colors.destructive)
                          : colors.tintFill(
                              st.status == 'completed'
                                  ? colors.success
                                  : colors.info,
                            ),
                      onTap: () => _openActivityLogsDialog(
                        initialChannelId: 'subtask-${st.id}',
                        initialSubtaskTab: _SubtaskModalTab.notes,
                      ),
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
                                : colors.tintBorder(
                                    st.status == 'completed'
                                        ? colors.success
                                        : colors.info,
                                  ),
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
                                  : colors.toneTextColor(
                                      st.status == 'completed'
                                          ? AppTone.success
                                          : AppTone.info,
                                    ),
                            ),
                            const SizedBox(width: 3),
                            Text(
                              isFailed ? 'Error' : 'Notes',
                              style: TextStyle(
                                fontSize: 12.5,
                                fontWeight: FontWeight.w500,
                                color: isFailed
                                    ? colors.toneTextColor(AppTone.destructive)
                                    : colors.toneTextColor(
                                        st.status == 'completed'
                                            ? AppTone.success
                                            : AppTone.info,
                                      ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  if (hasPrompt)
                    TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      color: colors.background,
                      onTap: () => _openActivityLogsDialog(
                        initialChannelId: 'subtask-${st.id}',
                        initialSubtaskTab: _SubtaskModalTab.prompt,
                      ),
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
                              Icons.assignment_outlined,
                              size: 11,
                              color: colors.mutedForeground,
                            ),
                            const SizedBox(width: 3),
                            Text(
                              'Instructions',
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
                  if (st.outputPaths.isNotEmpty)
                    TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      color: colors.background,
                      onTap: () => _openActivityLogsDialog(
                        initialChannelId: 'subtask-${st.id}',
                        initialSubtaskTab: _SubtaskModalTab.notes,
                      ),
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
                      onTap: () => _openActivityLogsDialog(
                        initialChannelId: 'subtask-${st.id}',
                        initialSubtaskTab: _SubtaskModalTab.logs,
                      ),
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
            if (hasHandoffNote) ...[
              const SizedBox(height: 6),
              Padding(
                padding: const EdgeInsets.only(left: 46),
                child: TapSurface(
                  borderRadius: BorderRadius.circular(6),
                  color: isFailed
                      ? colors.tintFill(colors.destructive)
                      : colors.background,
                  onTap: () => _openActivityLogsDialog(
                    initialChannelId: 'subtask-${st.id}',
                    initialSubtaskTab: _SubtaskModalTab.notes,
                  ),
                  child: ClipRRect(
                    borderRadius: BorderRadius.circular(6),
                    child: IntrinsicHeight(
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Container(
                            width: 2.5,
                            color: isFailed
                                ? colors.destructive
                                : (st.status == 'completed'
                                      ? colors.success
                                      : colors.info),
                          ),
                          Expanded(
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 9,
                                vertical: 5,
                              ),
                              child: Text(
                                _plainNotePreview(st.handoffNote!),
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 12.5,
                                  height: 1.4,
                                  color: isFailed
                                      ? colors.toneTextColor(
                                          AppTone.destructive,
                                        )
                                      : colors.mutedForeground,
                                ),
                              ),
                            ),
                          ),
                        ],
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
      dragAnchorStrategy: pointerDragAnchorStrategy,
      maxSimultaneousDrags: (_busy || isEditing) ? 0 : 1,
      onDragStarted: () => _dragAutoScroll.startDrag(),
      onDragCompleted: () => _dragAutoScroll.stopDrag(),
      onDragEnd: (_) => _dragAutoScroll.stopDrag(),
      onDraggableCanceled: (_, _) => _dragAutoScroll.stopDrag(),
      feedback: Transform.translate(
        offset: const Offset(-18, -18),
        child: Material(
          color: Colors.transparent,
          child: Container(
            width: 360,
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: colors.info, width: 1.5),
              boxShadow: [
                BoxShadow(
                  color: colors.ambientShadow,
                  blurRadius: 16,
                  offset: const Offset(0, 6),
                ),
              ],
            ),
            child: Row(
              children: [
                subtaskStatusIcon(colors, st.status, size: 15),
                if (stepNumber != null) ...[
                  const SizedBox(width: 6),
                  Text(
                    '#$stepNumber',
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
                const SizedBox(width: 6),
                Expanded(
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
              ],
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
        cr.status == 'in_progress' ||
        subtasks.any((s) => s.status == 'running');
    final doneCount = subtasks.where((s) => s.status == 'completed').length;
    final issueKey = cr.issueKey.trim().isNotEmpty
        ? cr.issueKey.trim()
        : widget.fallbackIssueKey;
    final activeColId =
        cr.columnId != null && widget.columns.any((c) => c.id == cr.columnId)
        ? cr.columnId!
        : switch (cr.status) {
            'queued' => 'todo',
            'in_progress' || 'paused' || 'changes_requested' => 'in_progress',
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
                                  StatusBadge(label: 'Round ${cr.reviewRound}'),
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
                                  child: AppSelectionArea(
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
                              child: DragAutoScrollArea(
                                controller: _dragAutoScroll,
                                verticalController: _mainScrollCtrl,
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
                      : DragAutoScrollArea(
                          controller: _dragAutoScroll,
                          verticalController: _mainScrollCtrl,
                          child: Scrollbar(
                            controller: _mainScrollCtrl,
                            thumbVisibility: true,
                            child: SingleChildScrollView(
                              controller: _mainScrollCtrl,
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
                                  _buildSidebar(colors, cr, subtasks, isDone),
                                ],
                              ),
                            ),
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
