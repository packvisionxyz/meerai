import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/approval_card.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/question_prompt_card.dart';
import '../../ui/widgets/status_badge.dart';
import 'hub_controller.dart';

class InlineApprovalCard extends StatefulWidget {
  const InlineApprovalCard({
    super.key,
    required this.item,
    required this.controller,
  });

  final HubInboxItem item;
  final HubController controller;

  @override
  State<InlineApprovalCard> createState() => _InlineApprovalCardState();
}

class _InlineApprovalCardState extends State<InlineApprovalCard> {
  bool _submitting = false;

  Future<void> _decide(
    String decisionType, {
    String? scope,
    String? reason,
  }) async {
    if (_submitting) return;
    setState(() => _submitting = true);
    try {
      await widget.controller.decideApproval(
        widget.item,
        decisionType,
        reason: reason,
        scope: scope,
        rerun: widget.item.interrupted,
      );
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  Future<void> _declineWithReason() async {
    if (_submitting) return;
    final reason = await showDenyReasonDialog(
      context,
      title: 'Decline approval',
      hintText: 'Optional reason for declining…',
      confirmLabel: 'Decline',
    );
    if (reason == null || !mounted) return;
    final trimmed = reason.trim();
    if (trimmed.isEmpty) {
      await _decide('decline');
    } else {
      await _decide('decline_with_reason', reason: trimmed);
    }
  }

  Future<void> _submitQuestion(List<Map<String, dynamic>> answers) async {
    if (_submitting) return;
    setState(() => _submitting = true);
    try {
      await widget.controller.answerQuestion(
        widget.item,
        answers,
        rerun: widget.item.interrupted,
      );
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  Future<void> _cancelQuestion() async {
    if (_submitting) return;
    setState(() => _submitting = true);
    try {
      await widget.controller.answerQuestion(widget.item, null);
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final item = widget.item;
    final heading = item.title.trim().isNotEmpty
        ? item.title
        : (item.isQuestion
              ? 'Question from ${item.agentName}'
              : 'Approval needed');

    if (item.isQuestion) {
      final specs = item.questions.isNotEmpty
          ? [
              for (final q in item.questions)
                QuestionPromptSpec(
                  header: q.header,
                  question: q.question,
                  multiSelect: q.multiple,
                  options: [
                    for (final opt in q.options)
                      QuestionOptionSpec(
                        label: opt.label,
                        description: opt.description,
                      ),
                  ],
                ),
            ]
          : [
              QuestionPromptSpec(
                header: heading,
                question: item.detail.isNotEmpty ? item.detail : heading,
              ),
            ];
      return InteractiveQuestionCard(
        cardKey: Key('inbox-card-${item.requestId}'),
        title: heading,
        questions: specs,
        submitLabel: item.interrupted ? 'Resume & Reply' : 'Reply',
        cancelLabel: 'Cancel',
        externalBusy: _submitting,
        requireAllAnswers: true,
        onSubmit: _submitQuestion,
        onCancel: _cancelQuestion,
      );
    }

    final extraBadges = <Widget>[
      if (item.interrupted)
        const StatusBadge(
          label: 'Interrupted · resume to retry',
          tone: AppTone.warning,
        ),
      if (item.stale)
        const StatusBadge(label: 'May be outdated', tone: AppTone.neutral),
    ];

    return ToolApprovalCard(
      cardKey: Key('inbox-card-${item.requestId}'),
      title: heading,
      detail: item.detail,
      busy: _submitting,
      headerTrailing: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 160),
        child: StatusBadge(label: item.agentName, tone: AppTone.neutral),
      ),
      extraBody: extraBadges.isEmpty
          ? null
          : Wrap(spacing: 6, runSpacing: 6, children: extraBadges),
      actions: [
        ApprovalCardAction(
          key: Key('approve-${item.requestId}'),
          label: item.interrupted ? 'Approve & Resume' : 'Approve',
          style: ApprovalActionStyle.primary,
          onPressed: () => unawaited(_decide('accept')),
        ),
        ApprovalCardAction(
          label: 'Allow for turn',
          style: ApprovalActionStyle.secondary,
          onPressed: () =>
              unawaited(_decide('accept_for_session', scope: 'turn')),
        ),
        ApprovalCardAction(
          label: 'Allow for this chat',
          style: ApprovalActionStyle.secondary,
          onPressed: () => unawaited(_decide('accept_for_session')),
        ),
        ApprovalCardAction(
          key: Key('decline-${item.requestId}'),
          label: 'Decline',
          style: ApprovalActionStyle.destructive,
          onPressed: () => unawaited(_decide('decline')),
        ),
        ApprovalCardAction(
          label: 'Decline with reason…',
          style: ApprovalActionStyle.secondary,
          onPressed: () => unawaited(_declineWithReason()),
        ),
      ],
    );
  }
}

class InlinePermissionCard extends StatefulWidget {
  const InlinePermissionCard({
    super.key,
    required this.request,
    required this.controller,
  });

  final HubPermissionRequest request;
  final HubController controller;

  @override
  State<InlinePermissionCard> createState() => _InlinePermissionCardState();
}

class _InlinePermissionCardState extends State<InlinePermissionCard> {
  bool _submitting = false;

  Future<void> _decide({required bool approve}) async {
    if (_submitting) return;
    final request = widget.request;
    if (approve &&
        request.kind == 'network' &&
        request.requestedLevel == 'allow_all') {
      final confirmed = await showConfirmDialog(
        context,
        title: 'Allow full network access?',
        message:
            'Allow "${request.workerName.isNotEmpty ? request.workerName : "this helper"}" to reach any external host?',
        confirmLabel: 'Allow all',
      );
      if (!confirmed || !mounted) return;
    }
    setState(() => _submitting = true);
    try {
      await widget.controller.decidePermission(request, approve: approve);
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final request = widget.request;
    final isBinary = request.kind == 'binary';
    return Container(
      key: Key('permission-card-${request.id}'),
      decoration: BoxDecoration(
        color: colors.tintFill(colors.warning),
        borderRadius: AppRadii.radiusLg,
      ),
      clipBehavior: Clip.antiAlias,
      child: IntrinsicHeight(
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(width: 3, color: colors.warning),
            Expanded(
              child: Padding(
                padding: const EdgeInsets.all(AppSpacing.md + 2),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Icon(
                          isBinary
                              ? Icons.download_outlined
                              : Icons.shield_outlined,
                          size: 15,
                          color: colors.warning,
                        ),
                        const SizedBox(width: 7),
                        Expanded(
                          child: Text(
                            isBinary
                                ? 'Install standalone binary: ${request.target}'
                                : 'Extra access requested: ${request.target} (${request.requestedLevel})',
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                              fontSize: 13.5,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ),
                        if (request.workerName.isNotEmpty) ...[
                          const SizedBox(width: 8),
                          ConstrainedBox(
                            constraints: const BoxConstraints(maxWidth: 160),
                            child: StatusBadge(
                              label: request.workerName,
                              tone: AppTone.neutral,
                            ),
                          ),
                        ],
                      ],
                    ),
                    if (request.reason.isNotEmpty) ...[
                      const SizedBox(height: 5),
                      Text(
                        request.reason,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ],
                    const SizedBox(height: 10),
                    Wrap(
                      spacing: 8,
                      runSpacing: 6,
                      children: [
                        FilledButton(
                          style: AppButtonStyles.compactFilled(context),
                          onPressed:
                              _submitting ? null : () => _decide(approve: true),
                          child: Text(
                            isBinary
                                ? (_submitting ? 'Installing…' : 'Install')
                                : 'Allow',
                          ),
                        ),
                        OutlinedButton(
                          style: AppButtonStyles.compactDestructive(context),
                          onPressed: _submitting
                              ? null
                              : () => _decide(approve: false),
                          child: const Text('Deny'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class InlineEnvCard extends StatefulWidget {
  const InlineEnvCard({
    super.key,
    required this.request,
    required this.controller,
  });

  final HubEnvRequest request;
  final HubController controller;

  @override
  State<InlineEnvCard> createState() => _InlineEnvCardState();
}

class _InlineEnvCardState extends State<InlineEnvCard> {
  final TextEditingController _valueController = TextEditingController();
  bool _reveal = false;
  bool _submitting = false;

  @override
  void dispose() {
    _valueController.dispose();
    super.dispose();
  }

  Future<void> _provide() async {
    final val = _valueController.text.trim();
    if (_submitting || val.isEmpty) return;
    setState(() => _submitting = true);
    try {
      await widget.controller.provideEnv(
        widget.request,
        val,
        isSecret: widget.request.isSecret,
      );
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  Future<void> _decline() async {
    if (_submitting) return;
    setState(() => _submitting = true);
    try {
      await widget.controller.declineEnv(widget.request);
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  Future<void> _allowAccess() async {
    if (_submitting) return;
    setState(() => _submitting = true);
    try {
      await widget.controller.approveEnvAccess(widget.request);
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final req = widget.request;
    final isAccessRequest = req.kind == 'request_access';
    final hasValue = _valueController.text.trim().isNotEmpty;
    return Container(
      key: Key('env-card-${req.id}'),
      decoration: BoxDecoration(
        color: colors.tintFill(colors.info),
        borderRadius: AppRadii.radiusLg,
      ),
      clipBehavior: Clip.antiAlias,
      child: IntrinsicHeight(
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(width: 3, color: colors.info),
            Expanded(
              child: Padding(
                padding: const EdgeInsets.all(AppSpacing.md + 2),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Icon(
                          Icons.vpn_key_outlined,
                          size: 15,
                          color: colors.info,
                        ),
                        const SizedBox(width: 7),
                        Expanded(
                          child: Text(
                            isAccessRequest
                                ? 'Secret access requested: ${req.key}'
                                : 'Information needed: ${req.key}',
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                              fontSize: 13.5,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ),
                        if (req.workerName.isNotEmpty) ...[
                          const SizedBox(width: 8),
                          ConstrainedBox(
                            constraints: const BoxConstraints(maxWidth: 160),
                            child: StatusBadge(
                              label: req.workerName,
                              tone: AppTone.neutral,
                            ),
                          ),
                        ],
                      ],
                    ),
                    if (req.description.isNotEmpty) ...[
                      const SizedBox(height: 5),
                      Text(
                        req.description,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ],
                    const SizedBox(height: 10),
                    if (isAccessRequest)
                      Wrap(
                        spacing: 8,
                        runSpacing: 6,
                        children: [
                          FilledButton(
                            style: AppButtonStyles.compactFilled(context),
                            onPressed: _submitting ? null : _allowAccess,
                            child: const Text('Allow access'),
                          ),
                          OutlinedButton(
                            style: AppButtonStyles.compactDestructive(context),
                            onPressed: _submitting ? null : _decline,
                            child: const Text('Deny'),
                          ),
                        ],
                      )
                    else
                      LayoutBuilder(
                        builder: (context, constraints) {
                          final stacked = constraints.maxWidth < 340;
                          final field = TextField(
                            controller: _valueController,
                            onChanged: (_) => setState(() {}),
                            obscureText: req.isSecret && !_reveal,
                            decoration: InputDecoration(
                              hintText: 'Enter value for ${req.key}',
                              suffixIcon: req.isSecret
                                  ? IconButton(
                                      tooltip: _reveal
                                          ? 'Hide value'
                                          : 'Reveal value',
                                      onPressed: () =>
                                          setState(() => _reveal = !_reveal),
                                      icon: Icon(
                                        _reveal
                                            ? Icons.visibility_off_outlined
                                            : Icons.visibility_outlined,
                                        size: 15,
                                      ),
                                    )
                                  : null,
                            ),
                          );
                          final saveBtn = FilledButton(
                            style: AppButtonStyles.compactFilled(context),
                            onPressed:
                                (_submitting || !hasValue) ? null : _provide,
                            child: const Text('Save'),
                          );
                          final skipBtn = OutlinedButton(
                            style: AppButtonStyles.compactOutlined(context),
                            onPressed: _submitting ? null : _decline,
                            child: const Text('Skip'),
                          );
                          if (stacked) {
                            return Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                field,
                                const SizedBox(height: 8),
                                Row(
                                  mainAxisAlignment: MainAxisAlignment.end,
                                  children: [
                                    saveBtn,
                                    const SizedBox(width: 6),
                                    skipBtn,
                                  ],
                                ),
                              ],
                            );
                          }
                          return Row(
                            children: [
                              Expanded(child: field),
                              const SizedBox(width: 8),
                              saveBtn,
                              const SizedBox(width: 6),
                              skipBtn,
                            ],
                          );
                        },
                      ),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
