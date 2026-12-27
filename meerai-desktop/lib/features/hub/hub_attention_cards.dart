import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/network_policy_editor.dart'
    show suggestNetworkUrlPattern;
import '../../ui/widgets/approval_card.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/question_prompt_card.dart';
import '../../ui/widgets/review_card.dart';
import '../../ui/widgets/status_badge.dart';
import 'hub_controller.dart';

class InlineApprovalCard extends StatelessWidget {
  const InlineApprovalCard({
    super.key,
    required this.item,
    required this.controller,
  });

  final HubInboxItem item;
  final HubController controller;

  @override
  Widget build(BuildContext context) {
    final heading = item.title.trim().isNotEmpty
        ? item.title
        : (item.isQuestion
              ? 'Question from ${item.agentName}'
              : 'Approval needed');
    final agentBadge = item.agentName.isNotEmpty
        ? StatusBadge(label: item.agentName, tone: AppTone.neutral)
        : null;
    final extraBadges = <Widget>[
      if (item.interrupted)
        const StatusBadge(
          label: 'Interrupted · resume to retry',
          tone: AppTone.warning,
        ),
      if (item.stale)
        const StatusBadge(label: 'May be outdated', tone: AppTone.neutral),
    ];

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
        headerTrailing: agentBadge,
        metaBadges: extraBadges,
        questions: specs,
        submitLabel: item.interrupted ? 'Resume & Reply' : 'Reply',
        cancelLabel: 'Cancel',
        requireAllAnswers: true,
        onSubmit: (answers) => controller.answerQuestion(
          item,
          answers,
          rerun: item.interrupted,
        ),
        onCancel: () => controller.answerQuestion(item, null),
      );
    }

    return SessionToolApprovalCard(
      keys: SessionApprovalKeys(
        cardKey: Key('inbox-card-${item.requestId}'),
        onceKey: Key('approve-${item.requestId}'),
        denyKey: Key('decline-${item.requestId}'),
      ),
      title: heading,
      detail: item.detail,
      headerTrailing: agentBadge,
      extraBody: extraBadges.isEmpty
          ? null
          : Wrap(spacing: 6, runSpacing: 6, children: extraBadges),
      allowOnceLabel: item.interrupted ? 'Approve & Resume' : 'Approve',
      allowTurnLabel: 'Allow for turn',
      allowSessionLabel: 'Allow for this chat',
      declineLabel: 'Decline',
      declineWithReasonLabel: 'Decline with reason…',
      denyDialogTitle: 'Decline approval',
      denyDialogHint: 'Optional reason for declining…',
      denyDialogConfirmLabel: 'Decline',
      onAllowOnce: () =>
          controller.decideApproval(item, 'accept', rerun: item.interrupted),
      onAllowTurn: () => controller.decideApproval(
        item,
        'accept_for_session',
        scope: 'turn',
        rerun: item.interrupted,
      ),
      onAllowSession: () => controller.decideApproval(
        item,
        'accept_for_session',
        rerun: item.interrupted,
      ),
      onDecline: () =>
          controller.decideApproval(item, 'decline', rerun: item.interrupted),
      onDeclineWithReason: (reason) => controller.decideApproval(
        item,
        'decline_with_reason',
        reason: reason,
        rerun: item.interrupted,
      ),
      onCancelTurn: null,
    );
  }
}

class InlinePermissionCard extends StatelessWidget {
  const InlinePermissionCard({
    super.key,
    required this.request,
    required this.controller,
  });

  final HubPermissionRequest request;
  final HubController controller;

  @override
  Widget build(BuildContext context) {
    final isBinary = request.kind == 'binary';
    final isNetworkPattern =
        request.kind == 'network' && request.requestedLevel != 'allow_all';
    final suggestedPattern = isNetworkPattern
        ? suggestNetworkUrlPattern(request.target)
        : '';
    return PermissionReviewCard(
      cardKey: Key('permission-card-${request.id}'),
      kind: request.kind,
      title: isBinary
          ? 'Install standalone binary: ${request.target}'
          : isNetworkPattern
          ? 'Allow URL pattern: $suggestedPattern'
          : 'Extra access requested: ${request.target} (${request.requestedLevel})',
      reason: request.reason,
      actorLabel: request.workerName,
      approveLabel: isBinary
          ? 'Install'
          : isNetworkPattern
          ? 'Add URL pattern'
          : 'Allow',
      busyApproveLabel: isBinary ? 'Installing…' : null,
      denyLabel: 'Deny',
      editableTarget: isNetworkPattern ? suggestedPattern : null,
      editableTargetLabel: isNetworkPattern ? 'URL pattern to whitelist' : null,
      onApproveWithTarget: isNetworkPattern
          ? (pattern) =>
                controller.decidePermission(request, approve: true, target: pattern)
          : null,
      onApprove: () async {
        if (request.kind == 'network' &&
            request.requestedLevel == 'allow_all') {
          final confirmed = await showConfirmDialog(
            context,
            title: 'Allow full network access?',
            message:
                'Allow "${request.workerName.isNotEmpty ? request.workerName : "this helper"}" to reach any external host?',
            confirmLabel: 'Allow all',
          );
          if (!confirmed || !context.mounted) return;
        }
        await controller.decidePermission(request, approve: true);
      },
      onDeny: () => controller.decidePermission(request, approve: false),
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
    final req = widget.request;
    final isAccessRequest = req.kind == 'request_access';
    final hasValue = _valueController.text.trim().isNotEmpty;
    return ReviewCard(
      cardKey: Key('env-card-${req.id}'),
      tone: AppTone.info,
      icon: Icons.vpn_key_outlined,
      busy: _submitting,
      title: isAccessRequest
          ? 'Secret access requested: ${req.key}'
          : 'Information needed: ${req.key}',
      subtitle: req.description.isNotEmpty ? req.description : null,
      headerTrailing: req.workerName.isNotEmpty
          ? StatusBadge(label: req.workerName, tone: AppTone.neutral)
          : null,
      actions: isAccessRequest
          ? [
              ReviewCardAction(
                label: 'Allow access',
                style: ReviewCardActionStyle.primary,
                onPressed: () => unawaited(_allowAccess()),
              ),
              ReviewCardAction(
                label: 'Deny',
                style: ReviewCardActionStyle.destructive,
                onPressed: () => unawaited(_decline()),
              ),
            ]
          : const [],
      body: isAccessRequest
          ? null
          : LayoutBuilder(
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
                            tooltip: _reveal ? 'Hide value' : 'Reveal value',
                            onPressed: () => setState(() => _reveal = !_reveal),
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
                  onPressed: (_submitting || !hasValue) ? null : _provide,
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
    );
  }
}
