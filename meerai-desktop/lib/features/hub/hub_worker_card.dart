import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/markdown_view.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';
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
      builder: (dialogCtx) => FormDialog(
        title: 'Steer helper',
        icon: Icons.directions_outlined,
        maxWidth: 420,
        body: TextField(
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
            child: TapSurface(
              key: Key('worker-card-toggle-${worker.id}'),
              borderRadius:
                  widget.flat ? AppRadii.radiusSm : BorderRadius.zero,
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
                          fontSize: 13.5,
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
                            fontSize: 13.0,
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
                        !worker.isPaused &&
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
        fontSize: 13.5,
      ),
    );
  }
}

