import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/status_badge.dart';
import 'agent_controller.dart';

class AgentApprovalCard extends StatefulWidget {
  const AgentApprovalCard({
    super.key,
    required this.request,
    required this.controller,
  });

  final AgentApprovalRequest request;
  final AgentController controller;

  @override
  State<AgentApprovalCard> createState() => _AgentApprovalCardState();
}

class _AgentApprovalCardState extends State<AgentApprovalCard> {
  bool _busy = false;

  Future<void> _decide(
    String decisionType, {
    String? scope,
    String? reason,
  }) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await widget.controller.decideApproval(
        widget.request,
        decisionType,
        scope: scope,
        reason: reason,
      );
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _cancelTurn() async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await widget.controller.cancelActive();
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _denyWithReason() async {
    if (_busy) return;
    final reason = await showDialog<String>(
      context: context,
      builder: (_) => const _DenyReasonDialog(),
    );
    if (reason == null || !mounted) return;
    final trimmed = reason.trim();
    if (trimmed.isEmpty) {
      await _decide('decline');
    } else {
      await _decide('declineWithReason', reason: trimmed);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final request = widget.request;
    return Container(
      key: Key('agent-approval-${request.requestId}'),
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
                          Icons.gpp_maybe_outlined,
                          size: 16,
                          color: colors.warning,
                        ),
                        const SizedBox(width: 7),
                        Expanded(
                          child: Text(
                            request.title,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                              fontSize: 13.5,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ),
                        if (request.effect != null &&
                            request.effect!.isNotEmpty) ...[
                          const SizedBox(width: 8),
                          StatusBadge(
                            label: request.effect!,
                            tone: AppTone.warning,
                          ),
                        ],
                      ],
                    ),
                    if (request.detail.isNotEmpty) ...[
                      const SizedBox(height: 8),
                      Container(
                        width: double.infinity,
                        padding: const EdgeInsets.all(10),
                        decoration: BoxDecoration(
                          color: colors.background.withValues(alpha: 0.55),
                          borderRadius: AppRadii.radiusSm,
                        ),
                        child: Text(
                          request.detail,
                          style: AppTypography.monoStyle(12.5),
                        ),
                      ),
                    ],
                    const SizedBox(height: 10),
                    Wrap(
                      spacing: 8,
                      runSpacing: 6,
                      children: [
                        FilledButton(
                          key: Key('agent-approve-y-${request.requestId}'),
                          style: AppButtonStyles.compactFilled(context),
                          onPressed: _busy ? null : () => _decide('accept'),
                          child: const Text('Allow once (y)'),
                        ),
                        OutlinedButton(
                          key: Key('agent-approve-t-${request.requestId}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _busy
                              ? null
                              : () => _decide('accept', scope: 'turn'),
                          child: const Text('Allow turn (t)'),
                        ),
                        OutlinedButton(
                          key: Key('agent-approve-a-${request.requestId}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _busy
                              ? null
                              : () => _decide(
                                  'acceptForSession',
                                  scope: 'session',
                                ),
                          child: const Text('Allow session (a)'),
                        ),
                        OutlinedButton(
                          key: Key('agent-approve-n-${request.requestId}'),
                          style: AppButtonStyles.compactDestructive(context),
                          onPressed: _busy ? null : () => _decide('decline'),
                          child: const Text('Decline (n)'),
                        ),
                        OutlinedButton(
                          key: Key('agent-approve-reason-${request.requestId}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _busy ? null : _denyWithReason,
                          child: const Text('Deny with reason…'),
                        ),
                        OutlinedButton(
                          key: Key('agent-approve-cancel-${request.requestId}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _busy ? null : _cancelTurn,
                          child: const Text('Cancel turn'),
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

class _DenyReasonDialog extends StatefulWidget {
  const _DenyReasonDialog();

  @override
  State<_DenyReasonDialog> createState() => _DenyReasonDialogState();
}

class _DenyReasonDialogState extends State<_DenyReasonDialog> {
  final TextEditingController _ctrl = TextEditingController();

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: 'Deny with reason',
      icon: Icons.block_outlined,
      iconTone: AppTone.destructive,
      maxWidth: 420,
      body: TextField(
        key: const Key('agent-deny-reason-input'),
        controller: _ctrl,
        autofocus: true,
        maxLines: 3,
        minLines: 1,
        decoration: const InputDecoration(
          hintText: 'Explain why this action should not run…',
        ),
        onSubmitted: (val) => Navigator.of(context).pop(val),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('agent-deny-reason-submit'),
          onPressed: () => Navigator.of(context).pop(_ctrl.text),
          child: const Text('Deny'),
        ),
      ],
    );
  }
}

class AgentQuestionCard extends StatefulWidget {
  const AgentQuestionCard({
    super.key,
    required this.request,
    required this.controller,
  });

  final AgentQuestionRequest request;
  final AgentController controller;

  @override
  State<AgentQuestionCard> createState() => _AgentQuestionCardState();
}

class _AgentQuestionCardState extends State<AgentQuestionCard> {
  final Map<String, TextEditingController> _otherCtrls = {};
  final Map<String, Set<String>> _selected = {};
  bool _busy = false;
  String? _validationError;

  TextEditingController _ctrlFor(String header) {
    return _otherCtrls.putIfAbsent(header, () => TextEditingController());
  }

  @override
  void dispose() {
    for (final ctrl in _otherCtrls.values) {
      ctrl.dispose();
    }
    super.dispose();
  }

  Future<void> _submit() async {
    if (_busy) return;
    final req = widget.request;
    final answers = <Map<String, dynamic>>[];
    for (final q in req.questions) {
      final chosen = <String>[...?_selected[q.header]];
      final other = _otherCtrls[q.header]?.text.trim() ?? '';
      if (other.isNotEmpty && !chosen.contains(other)) {
        chosen.add(other);
      }
      if (chosen.isNotEmpty) {
        answers.add({
          'header': q.header,
          'selected': chosen,
        });
      }
    }
    if (answers.isEmpty) {
      setState(() => _validationError = 'Select an option or enter a reply.');
      return;
    }
    setState(() {
      _busy = true;
      _validationError = null;
    });
    try {
      await widget.controller.answerQuestion(req, answers);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _cancel() async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _validationError = null;
    });
    try {
      await widget.controller.answerQuestion(
        widget.request,
        const [],
        cancel: true,
      );
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final req = widget.request;
    return Container(
      key: Key('agent-question-${req.requestId}'),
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
                    for (final q in req.questions) ...[
                      Text(
                        q.question,
                        style: const TextStyle(
                          fontSize: 14,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                      const SizedBox(height: 6),
                      Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        children: [
                          for (final opt in q.options)
                            Tooltip(
                              message: opt.description ?? '',
                              child: FilterChip(
                                label: Text(opt.label),
                                selected:
                                    _selected[q.header]?.contains(opt.label) ==
                                    true,
                                onSelected: _busy
                                    ? null
                                    : (selected) {
                                        setState(() {
                                          _validationError = null;
                                          final set = _selected.putIfAbsent(
                                            q.header,
                                            () => <String>{},
                                          );
                                          if (!q.multiple) set.clear();
                                          if (selected) {
                                            set.add(opt.label);
                                          } else {
                                            set.remove(opt.label);
                                          }
                                        });
                                      },
                              ),
                            ),
                        ],
                      ),
                      const SizedBox(height: 6),
                      TextField(
                        controller: _ctrlFor(q.header),
                        enabled: !_busy,
                        onChanged: (_) {
                          if (_validationError != null) {
                            setState(() => _validationError = null);
                          }
                        },
                        decoration: const InputDecoration(
                          hintText: 'Other (optional)…',
                        ),
                      ),
                      const SizedBox(height: 10),
                    ],
                    if (_validationError != null) ...[
                      Text(
                        _validationError!,
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.destructive,
                        ),
                      ),
                      const SizedBox(height: 8),
                    ],
                    Row(
                      mainAxisAlignment: MainAxisAlignment.end,
                      children: [
                        OutlinedButton(
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _busy ? null : _cancel,
                          child: const Text('Cancel'),
                        ),
                        const SizedBox(width: 8),
                        FilledButton(
                          style: AppButtonStyles.compactFilled(context),
                          onPressed: _busy ? null : _submit,
                          child: const Text('Submit'),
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
