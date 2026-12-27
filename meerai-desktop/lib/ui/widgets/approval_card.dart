import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'form_dialog.dart';
import 'review_card.dart';
import 'status_badge.dart';

enum ApprovalActionStyle { primary, secondary, destructive }

enum ApprovalActionShortcuts { none, keyboard }

class SessionApprovalKeys {
  const SessionApprovalKeys({
    this.cardKey,
    this.onceKey,
    this.turnKey,
    this.sessionKey,
    this.denyKey,
    this.reasonKey,
    this.cancelKey,
    this.denyInputKey,
    this.denySubmitKey,
  });

  final Key? cardKey;
  final Key? onceKey;
  final Key? turnKey;
  final Key? sessionKey;
  final Key? denyKey;
  final Key? reasonKey;
  final Key? cancelKey;
  final Key? denyInputKey;
  final Key? denySubmitKey;
}

class ApprovalCardAction {
  const ApprovalCardAction({
    this.key,
    required this.label,
    required this.style,
    required this.onPressed,
  });

  final Key? key;
  final String label;
  final ApprovalActionStyle style;
  final VoidCallback? onPressed;
}

class ToolApprovalCard extends StatelessWidget {
  const ToolApprovalCard({
    super.key,
    this.cardKey,
    required this.title,
    this.detail = '',
    this.effect,
    this.headerTrailing,
    this.extraBody,
    this.actions = const [],
    this.busy = false,
  });

  final Key? cardKey;
  final String title;
  final String detail;
  final String? effect;
  final Widget? headerTrailing;
  final Widget? extraBody;
  final List<ApprovalCardAction> actions;
  final bool busy;

  @override
  Widget build(BuildContext context) {
    final hasEffect = effect != null && effect!.isNotEmpty;
    return ReviewCard(
      cardKey: cardKey,
      tone: AppTone.warning,
      icon: Icons.gpp_maybe_outlined,
      busy: busy,
      title: title,
      headerTrailing:
          headerTrailing ??
          (hasEffect
              ? StatusBadge(label: effect!, tone: AppTone.warning)
              : null),
      metaBadges: [
        if (headerTrailing != null && hasEffect)
          StatusBadge(label: effect!, tone: AppTone.warning),
      ],
      detail: detail.isNotEmpty ? detail : null,
      body: extraBody,
      actions: [
        for (final action in actions)
          ReviewCardAction(
            key: action.key,
            label: action.label,
            style: switch (action.style) {
              ApprovalActionStyle.primary => ReviewCardActionStyle.primary,
              ApprovalActionStyle.secondary => ReviewCardActionStyle.secondary,
              ApprovalActionStyle.destructive =>
                ReviewCardActionStyle.destructive,
            },
            onPressed: action.onPressed,
          ),
      ],
    );
  }
}

Future<String?> showDenyReasonDialog(
  BuildContext context, {
  Key? inputKey,
  Key? submitKey,
  String title = 'Deny with reason',
  String hintText = 'Explain why this action should not run…',
  String confirmLabel = 'Deny',
}) {
  return showDialog<String>(
    context: context,
    builder: (_) => _DenyReasonFormDialog(
      inputKey: inputKey,
      submitKey: submitKey,
      title: title,
      hintText: hintText,
      confirmLabel: confirmLabel,
    ),
  );
}

class _DenyReasonFormDialog extends StatefulWidget {
  const _DenyReasonFormDialog({
    this.inputKey,
    this.submitKey,
    required this.title,
    required this.hintText,
    required this.confirmLabel,
  });

  final Key? inputKey;
  final Key? submitKey;
  final String title;
  final String hintText;
  final String confirmLabel;

  @override
  State<_DenyReasonFormDialog> createState() => _DenyReasonFormDialogState();
}

class _DenyReasonFormDialogState extends State<_DenyReasonFormDialog> {
  final TextEditingController _ctrl = TextEditingController();

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: widget.title,
      icon: Icons.block_outlined,
      iconTone: AppTone.destructive,
      maxWidth: 420,
      body: TextField(
        key: widget.inputKey,
        controller: _ctrl,
        autofocus: true,
        maxLines: 3,
        minLines: 1,
        decoration: InputDecoration(hintText: widget.hintText),
        onSubmitted: (val) => Navigator.of(context).pop(val),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: widget.submitKey,
          onPressed: () => Navigator.of(context).pop(_ctrl.text),
          child: Text(widget.confirmLabel),
        ),
      ],
    );
  }
}

class SessionToolApprovalCard extends StatefulWidget {
  const SessionToolApprovalCard({
    super.key,
    this.keys = const SessionApprovalKeys(),
    required this.title,
    this.detail = '',
    this.effect,
    this.headerTrailing,
    this.extraBody,
    this.shortcuts = ApprovalActionShortcuts.none,
    this.externalBusy = false,
    this.allowOnceLabel,
    this.allowTurnLabel,
    this.allowSessionLabel,
    this.declineLabel,
    this.declineWithReasonLabel,
    this.denyDialogTitle = 'Deny with reason',
    this.denyDialogHint = 'Explain why this action should not run…',
    this.denyDialogConfirmLabel = 'Deny',
    required this.onAllowOnce,
    required this.onAllowTurn,
    required this.onAllowSession,
    required this.onDecline,
    required this.onDeclineWithReason,
    this.onCancelTurn,
  });

  final SessionApprovalKeys keys;
  final String title;
  final String detail;
  final String? effect;
  final Widget? headerTrailing;
  final Widget? extraBody;
  final ApprovalActionShortcuts shortcuts;
  final bool externalBusy;
  final String? allowOnceLabel;
  final String? allowTurnLabel;
  final String? allowSessionLabel;
  final String? declineLabel;
  final String? declineWithReasonLabel;
  final String denyDialogTitle;
  final String denyDialogHint;
  final String denyDialogConfirmLabel;
  final Future<void> Function() onAllowOnce;
  final Future<void> Function() onAllowTurn;
  final Future<void> Function() onAllowSession;
  final Future<void> Function() onDecline;
  final Future<void> Function(String reason) onDeclineWithReason;
  final Future<void> Function()? onCancelTurn;

  @override
  State<SessionToolApprovalCard> createState() =>
      _SessionToolApprovalCardState();
}

class _SessionToolApprovalCardState extends State<SessionToolApprovalCard> {
  bool _busy = false;

  bool get _isBusy => _busy || widget.externalBusy;

  Future<void> _run(Future<void> Function() action) async {
    if (_isBusy) return;
    setState(() => _busy = true);
    try {
      await action();
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _denyWithReason() async {
    if (_isBusy) return;
    final reason = await showDenyReasonDialog(
      context,
      inputKey: widget.keys.denyInputKey,
      submitKey: widget.keys.denySubmitKey,
      title: widget.denyDialogTitle,
      hintText: widget.denyDialogHint,
      confirmLabel: widget.denyDialogConfirmLabel,
    );
    if (reason == null || !mounted) return;
    final trimmed = reason.trim();
    if (trimmed.isEmpty) {
      await _run(widget.onDecline);
    } else {
      await _run(() => widget.onDeclineWithReason(trimmed));
    }
  }

  @override
  Widget build(BuildContext context) {
    final keys = widget.keys;
    final withKeys = widget.shortcuts == ApprovalActionShortcuts.keyboard;
    final onCancelTurn = widget.onCancelTurn;
    return ToolApprovalCard(
      cardKey: keys.cardKey,
      title: widget.title,
      detail: widget.detail,
      effect: widget.effect,
      headerTrailing: widget.headerTrailing,
      extraBody: widget.extraBody,
      busy: _isBusy,
      actions: [
        ApprovalCardAction(
          key: keys.onceKey,
          label:
              widget.allowOnceLabel ??
              (withKeys ? 'Allow once (y)' : 'Allow once'),
          style: ApprovalActionStyle.primary,
          onPressed: () => unawaited(_run(widget.onAllowOnce)),
        ),
        ApprovalCardAction(
          key: keys.turnKey,
          label:
              widget.allowTurnLabel ??
              (withKeys ? 'Allow turn (t)' : 'Allow turn'),
          style: ApprovalActionStyle.secondary,
          onPressed: () => unawaited(_run(widget.onAllowTurn)),
        ),
        ApprovalCardAction(
          key: keys.sessionKey,
          label:
              widget.allowSessionLabel ??
              (withKeys ? 'Allow session (a)' : 'Allow session'),
          style: ApprovalActionStyle.secondary,
          onPressed: () => unawaited(_run(widget.onAllowSession)),
        ),
        ApprovalCardAction(
          key: keys.denyKey,
          label: widget.declineLabel ?? (withKeys ? 'Decline (n)' : 'Decline'),
          style: ApprovalActionStyle.destructive,
          onPressed: () => unawaited(_run(widget.onDecline)),
        ),
        ApprovalCardAction(
          key: keys.reasonKey,
          label: widget.declineWithReasonLabel ?? 'Deny with reason…',
          style: ApprovalActionStyle.secondary,
          onPressed: () => unawaited(_denyWithReason()),
        ),
        if (onCancelTurn != null)
          ApprovalCardAction(
            key: keys.cancelKey,
            label: 'Cancel turn',
            style: ApprovalActionStyle.secondary,
            onPressed: () => unawaited(_run(onCancelTurn)),
          ),
      ],
    );
  }
}
