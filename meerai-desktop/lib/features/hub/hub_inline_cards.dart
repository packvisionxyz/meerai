import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/markdown_view.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/transcript.dart';
import 'hub_controller.dart';

String friendlyWorkerRole(String? raw) {
  final value = (raw ?? '').trim();
  if (value.isEmpty) return 'Helper';
  return value
      .split(RegExp(r'[_-]+'))
      .where((p) => p.isNotEmpty)
      .map((p) => '${p[0].toUpperCase()}${p.substring(1)}')
      .join(' ');
}

(String label, AppTone tone, bool pulse) friendlyWorkerStatus(String raw) {
  return switch (raw.toLowerCase()) {
    'running' || 'queued' => ('Working\u2026', AppTone.info, true),
    'parked' => ('Waiting for you', AppTone.warning, false),
    'done' => ('Done', AppTone.success, false),
    'terminated' || 'cancelled' => ('Stopped', AppTone.neutral, false),
    'failed' || 'interrupted' => ('Failed', AppTone.destructive, false),
    'paused' => ('Paused', AppTone.warning, false),
    _ => ('Ready', AppTone.neutral, false),
  };
}

class InlineWorkerCard extends StatefulWidget {
  const InlineWorkerCard({
    super.key,
    required this.worker,
    required this.controller,
    this.run,
    this.bridge,
    this.flat = false,
  });

  final HubAgent worker;
  final HubRun? run;
  final HubController controller;
  final MeeraiRustBridge? bridge;
  final bool flat;

  @override
  State<InlineWorkerCard> createState() => _InlineWorkerCardState();
}

class _InlineWorkerCardState extends State<InlineWorkerCard> {
  bool _expanded = false;
  bool _acting = false;

  @override
  void didUpdateWidget(covariant InlineWorkerCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    final oldSid = oldWidget.run?.sessionId;
    final newSid = widget.run?.sessionId;
    if (_expanded &&
        newSid != null &&
        newSid.isNotEmpty &&
        newSid != oldSid) {
      widget.controller.loadWorkerTranscript(newSid);
    }
  }

  void _toggleExpanded() {
    final next = !_expanded;
    setState(() => _expanded = next);
    final sid = widget.run?.sessionId;
    if (next && sid != null && sid.isNotEmpty) {
      widget.controller.loadWorkerTranscript(sid);
    }
  }

  Future<void> _confirmStop(BuildContext context) async {
    final ok = await showConfirmDialog(
      context,
      title: 'Stop helper?',
      message: 'Stop "${widget.worker.name}" and end its current task?',
      confirmLabel: 'Stop',
    );
    if (ok && mounted) {
      await widget.controller.terminateWorker(widget.worker.id);
    }
  }

  Future<void> _continueRun(BuildContext context, HubRun run) async {
    if (_acting) return;
    setState(() => _acting = true);
    try {
      await widget.controller.continueRun(run.id);
    } finally {
      if (mounted) setState(() => _acting = false);
    }
  }

  Future<void> _amendSteer(BuildContext context, HubRun run) async {
    final ctrl = TextEditingController();
    final msg = await showDialog<String>(
      context: context,
      builder: (dialogCtx) => AlertDialog(
        title: const Text('Steer helper'),
        content: TextField(
          controller: ctrl,
          autofocus: true,
          decoration: const InputDecoration(
            hintText: 'Guidance or correction…',
          ),
          onSubmitted: (v) => Navigator.of(dialogCtx).pop(v.trim()),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogCtx).pop(),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogCtx).pop(ctrl.text.trim()),
            child: const Text('Send'),
          ),
        ],
      ),
    );
    ctrl.dispose();
    if (msg == null || msg.isEmpty || !mounted) return;
    setState(() => _acting = true);
    try {
      await widget.controller.amendRun(run.id, steer: msg);
    } finally {
      if (mounted) setState(() => _acting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final worker = widget.worker;
    final run = widget.run;
    final roleLabel = friendlyWorkerRole(worker.workerType);
    final rawStatus = worker.isTerminated
        ? 'terminated'
        : (run?.state ?? worker.state);
    final (statusLabel, tone, pulse) = friendlyWorkerStatus(rawStatus);

    final sid = run?.sessionId;
    final transcript = sid != null
        ? widget.controller.workerTranscript(sid)
        : null;
    final isLoading =
        sid != null && widget.controller.isWorkerTranscriptLoading(sid);

    return Container(
      key: Key('worker-card-${worker.id}'),
      decoration: widget.flat
          ? const BoxDecoration(color: Colors.transparent)
          : BoxDecoration(
              color: colors.surfaceElevated,
              borderRadius: AppRadii.radiusLg,
              border: Border.all(color: colors.border),
            ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: InkWell(
              key: Key('worker-card-toggle-${worker.id}'),
              hoverColor: colors.hoverSurface,
              onTap: _toggleExpanded,
              child: Padding(
                padding: EdgeInsets.symmetric(
                  horizontal: widget.flat ? 2 : AppSpacing.md,
                  vertical: widget.flat ? 9 : 10,
                ),
                child: Row(
                  children: [
                    ChevronIcon.disclosure(
                      expanded: _expanded,
                      size: 16,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 6),
                    if (widget.flat) ...[
                      Text(
                        roleLabel,
                        style: TextStyle(
                          fontSize: 13,
                          fontWeight: FontWeight.w500,
                          color: colors.mutedForeground,
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 6),
                        child: Text(
                          '·',
                          style: TextStyle(color: colors.mutedForeground),
                        ),
                      ),
                    ] else ...[
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 7,
                          vertical: 2.5,
                        ),
                        decoration: BoxDecoration(
                          color: colors.secondary,
                          borderRadius: AppRadii.radiusSm,
                        ),
                        child: Text(
                          roleLabel,
                          style: TextStyle(
                            fontSize: 12,
                            fontWeight: FontWeight.w500,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                    ],
                    Expanded(
                      child: Text(
                        worker.name,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    StatusBadge(
                      label: statusLabel,
                      tone: tone,
                      pulse: pulse,
                    ),
                    if (!worker.isTerminated &&
                        run != null &&
                        run.isActive) ...[
                      const SizedBox(width: 6),
                      TextButton(
                        style: AppButtonStyles.compactText(context),
                        onPressed: _acting
                            ? null
                            : () => _amendSteer(context, run),
                        child: const Text('Steer'),
                      ),
                    ],
                    if (!worker.isTerminated &&
                        run != null &&
                        (run.state == 'failed' ||
                            run.state == 'cancelled' ||
                            run.state == 'interrupted')) ...[
                      const SizedBox(width: 6),
                      OutlinedButton(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: _acting
                            ? null
                            : () => _continueRun(context, run),
                        child: const Text('Continue'),
                      ),
                    ],
                    if (!worker.isTerminated) ...[
                      const SizedBox(width: 8),
                      if (widget.flat)
                        TextButton(
                          key: Key('worker-terminate-${worker.id}'),
                          style: AppButtonStyles.compactText(context).copyWith(
                            foregroundColor: WidgetStatePropertyAll<Color>(
                              colors.destructive,
                            ),
                          ),
                          onPressed: () => _confirmStop(context),
                          child: const Text('Stop'),
                        )
                      else
                        OutlinedButton(
                          key: Key('worker-terminate-${worker.id}'),
                          style: AppButtonStyles.compactDestructive(context),
                          onPressed: () => _confirmStop(context),
                          child: const Text('Stop'),
                        ),
                    ],
                  ],
                ),
              ),
            ),
          ),
          if (_expanded)
            Container(
              padding: const EdgeInsets.all(AppSpacing.md),
              color: colors.muted.withValues(alpha: 0.4),
              child: isLoading
                  ? const Center(
                      child: SizedBox(
                        width: 18,
                        height: 18,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      ),
                    )
                  : transcript == null || transcript.entries.isEmpty
                  ? Text(
                      run?.prompt ?? 'No activity details yet.',
                      style: Theme.of(context).textTheme.bodySmall,
                    )
                  : Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        for (final entry in transcript.entries)
                          Padding(
                            padding: const EdgeInsets.only(bottom: 8),
                            child: _WorkerTranscriptLine(
                              entry: entry,
                              bridge: widget.bridge,
                            ),
                          ),
                      ],
                    ),
            ),
        ],
      ),
    );
  }
}

class _WorkerTranscriptLine extends StatelessWidget {
  const _WorkerTranscriptLine({required this.entry, this.bridge});

  final HubTranscriptEntry entry;
  final MeeraiRustBridge? bridge;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (entry.type == 'toolCall') {
      return ToolCallCard(
        name: entry.name ?? 'tool',
        status: entry.status ?? 'done',
        args: entry.args,
        output: entry.output,
        editDiff: entry.editDiff,
      );
    }
    if (entry.type == 'error') {
      return ErrorCard(text: entry.text);
    }
    if (entry.type == 'subagent') {
      return SystemNoticeCard(
        text: entry.text.isNotEmpty
            ? entry.text
            : (entry.name ?? 'Subagent activity'),
        kind: 'subagent',
      );
    }
    if (entry.type == 'question') {
      return SystemNoticeCard(text: entry.text, kind: 'question');
    }
    return MarkdownView(
      source: entry.text,
      bridge: bridge,
      textStyle: AppTypography.proseStyle(colors.foreground).copyWith(
        fontSize: 13.0,
      ),
    );
  }
}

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
  final TextEditingController _answerController = TextEditingController();
  final Map<String, TextEditingController> _questionControllers = {};
  final Map<String, Set<String>> _selectedOptions = {};
  bool _submitting = false;

  TextEditingController _controllerFor(String header) {
    return _questionControllers.putIfAbsent(header, TextEditingController.new);
  }

  @override
  void dispose() {
    _answerController.dispose();
    for (final ctrl in _questionControllers.values) {
      ctrl.dispose();
    }
    super.dispose();
  }

  bool get _canSubmitQuestion {
    if (widget.item.questions.isNotEmpty) {
      for (final q in widget.item.questions) {
        final selected = _selectedOptions[q.header];
        final typed = _questionControllers[q.header]?.text.trim() ?? '';
        if ((selected == null || selected.isEmpty) && typed.isEmpty) {
          return false;
        }
      }
      return true;
    }
    return _answerController.text.trim().isNotEmpty;
  }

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
    final reason = await showDialog<String>(
      context: context,
      builder: (_) => const _DeclineReasonDialog(),
    );
    if (reason == null || !mounted) return;
    if (reason.isEmpty) {
      await _decide('decline');
    } else {
      await _decide('decline_with_reason', reason: reason);
    }
  }

  Future<void> _submitQuestion() async {
    if (_submitting || !_canSubmitQuestion) return;
    setState(() => _submitting = true);
    try {
      final answers = <Map<String, dynamic>>[];
      if (widget.item.questions.isNotEmpty) {
        for (final q in widget.item.questions) {
          final chosen = _selectedOptions[q.header]?.toList() ?? <String>[];
          final typed = _questionControllers[q.header]?.text.trim() ?? '';
          if (typed.isNotEmpty && !chosen.contains(typed)) {
            chosen.add(typed);
          }
          answers.add({'header': q.header, 'selected': chosen});
        }
      } else if (_answerController.text.trim().isNotEmpty) {
        answers.add({
          'header': widget.item.title,
          'selected': [_answerController.text.trim()],
        });
      }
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
    final colors = AppColors.of(context);
    final item = widget.item;
    final accent = item.isQuestion ? colors.info : colors.warning;
    final heading = item.title.trim().isNotEmpty
        ? item.title
        : (item.isQuestion
              ? 'Question from ${item.agentName}'
              : 'Approval needed');

    return Container(
      key: Key('inbox-card-${item.requestId}'),
      decoration: BoxDecoration(
        color: colors.tintFill(accent),
        borderRadius: AppRadii.radiusLg,
      ),
      clipBehavior: Clip.antiAlias,
      child: IntrinsicHeight(
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(width: 3, color: accent),
            Expanded(
              child: Padding(
                padding: const EdgeInsets.all(AppSpacing.md + 2),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Icon(
                          item.isQuestion
                              ? Icons.help_outline
                              : Icons.gpp_maybe_outlined,
                          size: 16,
                          color: accent,
                        ),
                        const SizedBox(width: 7),
                        Expanded(
                          child: Text(
                            heading,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 13.5,
                              fontWeight: FontWeight.w600,
                              color: colors.foreground,
                            ),
                          ),
                        ),
                        const SizedBox(width: 8),
                        ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: 160),
                          child: StatusBadge(
                            label: item.agentName,
                            tone: AppTone.neutral,
                          ),
                        ),
                      ],
                    ),
                    if (item.detail.isNotEmpty) ...[
                      const SizedBox(height: 8),
                      Container(
                        width: double.infinity,
                        padding: const EdgeInsets.all(10),
                        decoration: BoxDecoration(
                          color: colors.background.withValues(alpha: 0.55),
                          borderRadius: AppRadii.radiusSm,
                        ),
                        child: Text(
                          item.detail,
                          style: AppTypography.monoStyle(
                            12,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                    ],
                    if (item.interrupted) ...[
                      const SizedBox(height: 6),
                      StatusBadge(
                        label: 'Interrupted · resume to retry',
                        tone: AppTone.warning,
                      ),
                    ],
                    if (item.stale) ...[
                      const SizedBox(height: 6),
                      StatusBadge(
                        label: 'May be outdated',
                        tone: AppTone.neutral,
                      ),
                    ],
                    const SizedBox(height: 10),
                    if (item.isQuestion) ...[
                      if (item.questions.isNotEmpty)
                        for (final q in item.questions) ...[
                          if (q.header.trim().isNotEmpty) ...[
                            Text(
                              q.header.trim(),
                              style: TextStyle(
                                fontSize: 11.5,
                                fontWeight: FontWeight.w600,
                                color: colors.mutedForeground,
                              ),
                            ),
                            const SizedBox(height: 2),
                          ],
                          Text(
                            q.question,
                            style: const TextStyle(
                              fontSize: 13.5,
                              fontWeight: FontWeight.w500,
                            ),
                          ),
                          const SizedBox(height: 6),
                          if (q.options.isNotEmpty) ...[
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
                                          _selectedOptions[q.header]?.contains(
                                            opt.label,
                                          ) ==
                                          true,
                                      onSelected: _submitting
                                          ? null
                                          : (selected) {
                                              setState(() {
                                                final set = _selectedOptions
                                                    .putIfAbsent(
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
                          ],
                          TextField(
                            controller: _controllerFor(q.header),
                            onChanged: (_) => setState(() {}),
                            decoration: const InputDecoration(
                              hintText: 'Or type your answer…',
                            ),
                          ),
                          const SizedBox(height: 10),
                        ]
                      else ...[
                        TextField(
                          controller: _answerController,
                          onChanged: (_) => setState(() {}),
                          decoration: const InputDecoration(
                            hintText: 'Type your answer…',
                          ),
                        ),
                        const SizedBox(height: 8),
                      ],
                      Row(
                        mainAxisAlignment: MainAxisAlignment.end,
                        children: [
                          OutlinedButton(
                            style: AppButtonStyles.compactOutlined(context),
                            onPressed: _submitting ? null : _cancelQuestion,
                            child: const Text('Cancel'),
                          ),
                          const SizedBox(width: 8),
                          FilledButton(
                            style: AppButtonStyles.compactFilled(context),
                            onPressed: (_submitting || !_canSubmitQuestion)
                                ? null
                                : _submitQuestion,
                            child: Text(item.interrupted ? 'Resume & Reply' : 'Reply'),
                          ),
                        ],
                      ),
                    ] else
                      Wrap(
                        spacing: 8,
                        runSpacing: 6,
                        children: [
                          FilledButton(
                            key: Key('approve-${item.requestId}'),
                            style: AppButtonStyles.compactFilled(context),
                            onPressed: _submitting
                                ? null
                                : () => _decide('accept'),
                            child: Text(
                              item.interrupted ? 'Approve & Resume' : 'Approve',
                            ),
                          ),
                          OutlinedButton(
                            style: AppButtonStyles.compactOutlined(context),
                            onPressed: _submitting
                                ? null
                                : () => _decide('accept_for_session', scope: 'turn'),
                            child: const Text('Allow for turn'),
                          ),
                          OutlinedButton(
                            style: AppButtonStyles.compactOutlined(context),
                            onPressed: _submitting
                                ? null
                                : () => _decide('accept_for_session'),
                            child: const Text('Allow for this chat'),
                          ),
                          OutlinedButton(
                            key: Key('decline-${item.requestId}'),
                            style: AppButtonStyles.compactDestructive(
                              context,
                            ),
                            onPressed: _submitting
                                ? null
                                : () => _decide('decline'),
                            child: const Text('Decline'),
                          ),
                          TextButton(
                            style: AppButtonStyles.compactText(context),
                            onPressed: _submitting ? null : _declineWithReason,
                            child: const Text('Decline with reason…'),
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
                          Icons.shield_outlined,
                          size: 15,
                          color: colors.warning,
                        ),
                        const SizedBox(width: 7),
                        Expanded(
                          child: Text(
                            'Extra access requested: ${request.target} (${request.requestedLevel})',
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
                          child: const Text('Allow'),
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

class _DeclineReasonDialog extends StatefulWidget {
  const _DeclineReasonDialog();

  @override
  State<_DeclineReasonDialog> createState() => _DeclineReasonDialogState();
}

class _DeclineReasonDialogState extends State<_DeclineReasonDialog> {
  final TextEditingController _ctrl = TextEditingController();

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Decline approval'),
      content: TextField(
        controller: _ctrl,
        autofocus: true,
        decoration: const InputDecoration(
          hintText: 'Optional reason for declining…',
        ),
        onSubmitted: (v) => Navigator.of(context).pop(v.trim()),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(_ctrl.text.trim()),
          child: const Text('Decline'),
        ),
      ],
    );
  }
}
