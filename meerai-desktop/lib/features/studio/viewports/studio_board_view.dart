import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_ai_edit_dialog.dart';

enum _BoardColumn {
  backlog('backlog', 'Backlog'),
  todo('todo', 'To Do'),
  inProgress('in_progress', 'In Progress'),
  inReview('in_review', 'In Review'),
  done('done', 'Done');

  const _BoardColumn(this.id, this.label);
  final String id;
  final String label;
}

class StudioBoardView extends StatefulWidget {
  const StudioBoardView({
    super.key,
    required this.client,
    required this.projectId,
    this.refreshRevision = 0,
    this.onRequestAiEdit,
  });

  final StudioApiClient? client;
  final String projectId;
  final int refreshRevision;
  final void Function(String prompt, {String? roleId, String? contextLabel})?
  onRequestAiEdit;

  @override
  State<StudioBoardView> createState() => _StudioBoardViewState();
}

class _StudioBoardViewState extends State<StudioBoardView> {
  List<StudioMilestoneInfo> _milestones = const [];
  List<StudioChangeRequestInfo> _changeRequests = const [];
  String? _selectedMilestoneId;
  bool _loading = false;
  bool _fetching = false;
  bool _reloadPending = false;
  final Set<String> _startingCrIds = <String>{};
  String? _error;
  String? _notice;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void didUpdateWidget(covariant StudioBoardView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId) {
      _selectedMilestoneId = null;
      unawaited(_load());
    } else if (oldWidget.refreshRevision != widget.refreshRevision ||
        !identical(oldWidget.client, widget.client)) {
      unawaited(_load(silent: true));
    }
  }

  Future<void> _load({bool silent = false}) async {
    final client = widget.client;
    if (client == null) return;
    if (_fetching) {
      _reloadPending = true;
      return;
    }
    _fetching = true;
    final showSpinner =
        !silent || (_milestones.isEmpty && _changeRequests.isEmpty);
    if (showSpinner) {
      setState(() {
        _loading = true;
        _error = null;
      });
    }
    final requestedProjectId = widget.projectId;
    final requestedMilestoneId = _selectedMilestoneId;
    try {
      final milestones = await client.listMilestones(requestedProjectId);
      final effectiveMilestoneId =
          requestedMilestoneId != null &&
              milestones.any((m) => m.id == requestedMilestoneId)
          ? requestedMilestoneId
          : null;
      final crs = await client.listChangeRequests(
        requestedProjectId,
        milestoneId: effectiveMilestoneId,
      );
      if (!mounted || widget.projectId != requestedProjectId) return;
      setState(() {
        _milestones = milestones;
        _selectedMilestoneId = effectiveMilestoneId;
        _changeRequests = crs;
        _loading = false;
        _error = null;
      });
    } catch (err) {
      if (!mounted || widget.projectId != requestedProjectId) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    } finally {
      _fetching = false;
      if (_reloadPending && mounted) {
        _reloadPending = false;
        unawaited(_load(silent: true));
      }
    }
  }

  Future<void> _newMilestoneDialog() async {
    final client = widget.client;
    if (client == null) return;
    final created = await showDialog<bool>(
      context: context,
      builder: (_) => _CreateMilestoneDialog(
        client: client,
        projectId: widget.projectId,
      ),
    );
    if (created == true && mounted) {
      await _load();
    }
  }

  Future<void> _newCrDialog() async {
    final client = widget.client;
    if (client == null) return;
    final created = await showDialog<bool>(
      context: context,
      builder: (_) => _CreateCrDialog(
        client: client,
        projectId: widget.projectId,
        milestones: _milestones,
        initialMilestoneId: _selectedMilestoneId,
      ),
    );
    if (created == true && mounted) {
      await _load();
    }
  }

  Future<void> _executeCr(
    StudioChangeRequestInfo cr, {
    String? schedule,
  }) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      final updated = await client.executeChangeRequest(
        widget.projectId,
        cr.id,
        executionMode: cr.executionMode,
        schedule: schedule,
      );
      if (!mounted) return;
      setState(() {
        _notice = updated.status == 'queued'
            ? 'Queued "${updated.title}" in To Do — will start after ongoing ticket completes'
            : 'Started "${updated.title}" (${updated.executionMode == 'git_worktree' ? 'worktree' : 'checkpoint'})';
      });
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _stopCr(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      final updated = await client.stopChangeRequest(widget.projectId, cr.id);
      if (!mounted) return;
      setState(
        () => _notice =
            'Paused "${updated.title}" — partial work and session preserved',
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _continueCr(
    StudioChangeRequestInfo cr, {
    String? prompt,
  }) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      final updated = await client.continueChangeRequest(
        widget.projectId,
        cr.id,
        prompt: prompt,
      );
      if (!mounted) return;
      setState(
        () => _notice = updated.status == 'queued'
            ? 'Queued "${updated.title}" to continue after ongoing work'
            : 'Continuing "${updated.title}" from preserved session',
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<bool> _confirmAndRevertCr(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return false;
    final usesWorktree =
        cr.executionMode == 'git_worktree' &&
        cr.worktreePath != null &&
        cr.status != 'applied';
    final confirmed = await showConfirmDialog(
      context,
      title: 'Revert Change Request?',
      message: usesWorktree
          ? 'This cancels any running work for "${cr.title}", deletes its isolated Git worktree, and moves it back to Backlog.'
          : 'This cancels any running work for "${cr.title}", restores the project to its pre-execution base checkpoint (saving a safety checkpoint first), and moves it back to Backlog.',
      confirmLabel: 'Revert',
      confirmKey: const Key('studio-cr-revert-confirm-btn'),
      destructive: true,
    );
    if (!confirmed || !mounted) return false;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      final updated = await client.revertChangeRequest(widget.projectId, cr.id);
      if (!mounted) return false;
      setState(
        () => _notice = 'Reverted "${updated.title}" to pre-execution baseline',
      );
      await _load(silent: true);
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<bool> _retrySubtask(
    StudioChangeRequestInfo cr,
    StudioCrSubtaskInfo st, {
    String? prompt,
    bool freshSession = false,
  }) async {
    final client = widget.client;
    if (client == null) return false;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      await client.retryChangeRequestSubtask(
        widget.projectId,
        cr.id,
        st.id,
        prompt: prompt,
        freshSession: freshSession,
      );
      if (!mounted) return true;
      setState(() => _notice = 'Retrying "${st.title}" (${st.roleId})');
      await _load(silent: true);
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<void> _retryFailedSubtasks(StudioChangeRequestInfo cr) async {
    final failed = cr.subtasks
        .where((s) => s.status == 'failed' || s.status == 'cancelled')
        .toList(growable: false);
    if (failed.isEmpty) return;
    for (final st in failed) {
      final ok = await _retrySubtask(cr, st);
      if (!ok) break;
    }
  }

  Future<void> _showDetail(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    await showDialog<void>(
      context: context,
      builder: (_) => _CrDetailDialog(
        client: client,
        projectId: widget.projectId,
        initialCr: cr,
        onShowDiff: _showDiff,
        onApply: _applyCr,
        onStop: _stopCr,
        onContinue: _continueCr,
        onRevert: _confirmAndRevertCr,
        onRetrySubtask: _retrySubtask,
        onRequestChanges: _requestChanges,
        onChanged: () => unawaited(_load(silent: true)),
      ),
    );
  }

  Future<void> _applyCr(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      final updated = await client.applyChangeRequest(widget.projectId, cr.id);
      if (!mounted) return;
      setState(() => _notice = 'Applied "${updated.title}"');
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _showDiff(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    try {
      final diff = await client.diffChangeRequest(widget.projectId, cr.id);
      if (!mounted) return;
      await showDialog<void>(
        context: context,
        builder: (context) => _CrDiffDialog(cr: cr, diff: diff),
      );
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _requestChanges(StudioChangeRequestInfo cr) async {
    final client = widget.client;
    if (client == null) return;
    final feedback = await showDialog<String>(
      context: context,
      builder: (_) => const _RequestChangesDialog(),
    );
    if (feedback == null || feedback.trim().isEmpty || !mounted) return;
    try {
      await client.requestChangesOnCr(
        widget.projectId,
        cr.id,
        feedback: feedback.trim(),
      );
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  _BoardColumn _columnForCr(StudioChangeRequestInfo cr) {
    if (_startingCrIds.contains(cr.id)) return _BoardColumn.todo;
    return switch (cr.status) {
      'queued' || 'paused' => _BoardColumn.todo,
      'in_progress' => _BoardColumn.inProgress,
      'in_review' => _BoardColumn.inReview,
      'applied' || 'cancelled' => _BoardColumn.done,
      _ => _BoardColumn.backlog,
    };
  }

  Color _dotColorForColumn(AppColors colors, _BoardColumn col) =>
      switch (col) {
        _BoardColumn.backlog => colors.mutedForeground,
        _BoardColumn.todo => colors.info,
        _BoardColumn.inProgress => colors.warning,
        _BoardColumn.inReview => colors.accent,
        _BoardColumn.done => colors.success,
      };

  String _emptyHintForColumn(_BoardColumn col) => switch (col) {
    _BoardColumn.backlog => 'No backlog items yet',
    _BoardColumn.todo => 'Drop a card here to auto-start',
    _ => 'Drop here',
  };

  Future<void> _updateCrStatus(StudioChangeRequestInfo cr, String status) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      await client.updateChangeRequest(
        widget.projectId,
        cr.id,
        status: status,
      );
      await _load(silent: true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _reorderIntoColumn(
    StudioChangeRequestInfo dragged,
    _BoardColumn targetCol,
    int insertIndex,
  ) async {
    final client = widget.client;
    if (client == null) return;
    final colItems = _changeRequests
        .where((c) => _columnForCr(c) == targetCol && c.id != dragged.id)
        .toList();
    final clampedIndex = insertIndex.clamp(0, colItems.length);
    colItems.insert(clampedIndex, dragged);

    final rebuilt = <StudioChangeRequestInfo>[];
    for (final col in _BoardColumn.values) {
      if (col == targetCol) {
        rebuilt.addAll(colItems);
      } else {
        rebuilt.addAll(
          _changeRequests.where(
            (c) => _columnForCr(c) == col && c.id != dragged.id,
          ),
        );
      }
    }
    final orderedIds = rebuilt.map((c) => c.id).toList(growable: false);
    setState(() => _changeRequests = rebuilt);
    try {
      await client.reorderChangeRequests(widget.projectId, orderedIds);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
    if (_columnForCr(dragged) != targetCol) {
      await _onDropToColumn(dragged, targetCol);
    }
  }

  Future<void> _onDropToColumn(
    StudioChangeRequestInfo cr,
    _BoardColumn targetCol,
  ) async {
    if (widget.client == null) return;
    if (_columnForCr(cr) == targetCol) return;
    switch (targetCol) {
      case _BoardColumn.todo:
        if (cr.status != 'in_progress' &&
            cr.status != 'queued' &&
            cr.status != 'paused') {
          setState(() => _startingCrIds.add(cr.id));
          try {
            await _executeCr(cr, schedule: 'auto');
          } finally {
            if (mounted && _startingCrIds.contains(cr.id)) {
              setState(() => _startingCrIds.remove(cr.id));
            } else {
              _startingCrIds.remove(cr.id);
            }
          }
        }
      case _BoardColumn.inProgress:
        if (cr.status != 'in_progress') {
          await _executeCr(cr, schedule: 'parallel');
        }
      case _BoardColumn.inReview:
        await _updateCrStatus(cr, 'in_review');
      case _BoardColumn.done:
        if (cr.status != 'applied') {
          await _applyCr(cr);
        }
      case _BoardColumn.backlog:
        if (cr.status != 'planned' && cr.status != 'draft') {
          await _updateCrStatus(cr, 'planned');
        }
    }
  }

  Widget _buildCrCardBody(
    BuildContext context,
    StudioChangeRequestInfo cr, {
    required bool interactive,
  }) {
    final colors = AppColors.of(context);
    final isStarting = _startingCrIds.contains(cr.id);
    final isDone = cr.status == 'applied' || cr.status == 'cancelled';
    final isRunning = cr.status == 'in_progress';
    final isInReview = cr.status == 'in_review';
    final hasDiffSource =
        isRunning ||
        isInReview ||
        cr.status == 'applied' ||
        cr.baseCheckpointId != null ||
        cr.headCheckpointId != null ||
        cr.worktreePath != null;

    final subtasks = cr.subtasks;
    final doneCount = subtasks.where((s) => s.status == 'completed').length;
    final failedCount = subtasks.where((s) => s.status == 'failed').length;
    final runningSubtaskCount = subtasks
        .where((s) => s.status == 'running')
        .length;
    final hasFailedSubtask = failedCount > 0;
    final progress = subtasks.isEmpty ? 0.0 : doneCount / subtasks.length;
    final progressColor = hasFailedSubtask
        ? colors.destructive
        : (subtasks.isNotEmpty && doneCount == subtasks.length
              ? colors.success
              : (runningSubtaskCount > 0 || isRunning
                    ? colors.info
                    : colors.mutedForeground));

    final diffButton = OutlinedButton(
      key: Key('studio-cr-diff-${cr.id}'),
      style: OutlinedButton.styleFrom(
        visualDensity: VisualDensity.compact,
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
        minimumSize: Size.zero,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      onPressed: interactive ? () => unawaited(_showDiff(cr)) : null,
      child: const Text('Diff', style: TextStyle(fontSize: 11.5)),
    );

    final actions = <Widget>[];
    if (interactive) {
      if (!isDone && !isRunning && !isInReview) {
        final canContinue =
            cr.status == 'paused' || cr.status == 'changes_requested';
        actions.add(
          Tooltip(
            message: canContinue
                ? 'Resume from preserved session and workspace state'
                : 'Save base checkpoint and dispatch subtasks to workers',
            child: FilledButton(
              key: Key(
                canContinue
                    ? 'studio-cr-continue-${cr.id}'
                    : 'studio-cr-execute-${cr.id}',
              ),
              style: FilledButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                minimumSize: Size.zero,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              onPressed: isStarting
                  ? null
                  : () => unawaited(
                      canContinue ? _continueCr(cr) : _executeCr(cr),
                    ),
              child: Text(
                isStarting
                    ? 'Starting…'
                    : (canContinue ? 'Continue' : 'Execute'),
                style: const TextStyle(fontSize: 11.5),
              ),
            ),
          ),
        );
        if (hasDiffSource) {
          actions.add(
            Tooltip(
              message:
                  'Inspect changes from this CR base checkpoint or worktree',
              child: diffButton,
            ),
          );
        }
        if (canContinue && hasDiffSource) {
          actions.add(
            Tooltip(
              message: 'Revert to pre-execution baseline',
              child: TextButton(
                key: Key('studio-cr-revert-${cr.id}'),
                style: TextButton.styleFrom(
                  visualDensity: VisualDensity.compact,
                  padding: const EdgeInsets.symmetric(
                    horizontal: 8,
                    vertical: 6,
                  ),
                  minimumSize: Size.zero,
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
                onPressed: () => unawaited(_confirmAndRevertCr(cr)),
                child: const Text('Revert', style: TextStyle(fontSize: 11.5)),
              ),
            ),
          );
        }
      } else if (isRunning) {
        if (hasFailedSubtask) {
          actions.add(
            Tooltip(
              message: 'Retry all failed subtasks on this ticket',
              child: FilledButton(
                key: Key('studio-cr-retry-failed-${cr.id}'),
                style: FilledButton.styleFrom(
                  visualDensity: VisualDensity.compact,
                  backgroundColor: colors.destructive,
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 6,
                  ),
                  minimumSize: Size.zero,
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
                onPressed: () => unawaited(_retryFailedSubtasks(cr)),
                child: const Text(
                  'Retry Failed',
                  style: TextStyle(fontSize: 11.5),
                ),
              ),
            ),
          );
        }
        actions.addAll([
          Tooltip(
            message:
                'Cancel active turn, snapshot partial work, and keep session for Continue',
            child: OutlinedButton(
              key: Key('studio-cr-stop-${cr.id}'),
              style: OutlinedButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                minimumSize: Size.zero,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              onPressed: () => unawaited(_stopCr(cr)),
              child: const Text('Stop', style: TextStyle(fontSize: 11.5)),
            ),
          ),
          Tooltip(
            message: 'Inspect changes from this CR base checkpoint or worktree',
            child: diffButton,
          ),
          Tooltip(
            message:
                'Save applied checkpoint, merge worktree changes if isolated, and reindex',
            child: FilledButton.tonal(
              key: Key('studio-cr-apply-${cr.id}'),
              style: FilledButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                minimumSize: Size.zero,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              onPressed: () => unawaited(_applyCr(cr)),
              child: const Text('Apply', style: TextStyle(fontSize: 11.5)),
            ),
          ),
          Tooltip(
            message: 'Append feedback to the brief and mark Changes Requested',
            child: TextButton(
              key: Key('studio-cr-changes-${cr.id}'),
              style: TextButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                minimumSize: Size.zero,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              onPressed: () => unawaited(_requestChanges(cr)),
              child: const Text(
                'Request Changes',
                style: TextStyle(fontSize: 11.5),
              ),
            ),
          ),
        ]);
      } else if (isInReview) {
        actions.addAll([
          Tooltip(
            message:
                'Save applied checkpoint, merge worktree changes if isolated, and reindex',
            child: FilledButton(
              key: Key('studio-cr-apply-${cr.id}'),
              style: FilledButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                minimumSize: Size.zero,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              onPressed: () => unawaited(_applyCr(cr)),
              child: const Text('Apply', style: TextStyle(fontSize: 11.5)),
            ),
          ),
          Tooltip(
            message: 'Inspect changes from this CR base checkpoint or worktree',
            child: diffButton,
          ),
          Tooltip(
            message: 'Append feedback to the brief and mark Changes Requested',
            child: TextButton(
              key: Key('studio-cr-changes-${cr.id}'),
              style: TextButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                minimumSize: Size.zero,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              onPressed: () => unawaited(_requestChanges(cr)),
              child: const Text(
                'Request Changes',
                style: TextStyle(fontSize: 11.5),
              ),
            ),
          ),
          Tooltip(
            message: 'Revert to pre-execution baseline',
            child: TextButton(
              key: Key('studio-cr-revert-${cr.id}'),
              style: TextButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                minimumSize: Size.zero,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              onPressed: () => unawaited(_confirmAndRevertCr(cr)),
              child: const Text('Revert', style: TextStyle(fontSize: 11.5)),
            ),
          ),
        ]);
      } else if (hasDiffSource) {
        actions.addAll([
          Tooltip(
            message: 'Inspect changes from this CR base checkpoint or worktree',
            child: diffButton,
          ),
          Tooltip(
            message: 'Revert to pre-execution baseline',
            child: TextButton(
              key: Key('studio-cr-revert-${cr.id}'),
              style: TextButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                minimumSize: Size.zero,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              onPressed: () => unawaited(_confirmAndRevertCr(cr)),
              child: const Text('Revert', style: TextStyle(fontSize: 11.5)),
            ),
          ),
        ]);
      }
      actions.add(
        Tooltip(
          message: 'Inspect ticket status, subtasks, and live activity logs',
          child: TextButton(
            key: Key('studio-cr-logs-${cr.id}'),
            style: TextButton.styleFrom(
              visualDensity: VisualDensity.compact,
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
              minimumSize: Size.zero,
              tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            ),
            onPressed: () => unawaited(_showDetail(cr)),
            child: const Text('Logs', style: TextStyle(fontSize: 11.5)),
          ),
        ),
      );
    }

    final borderColor = hasFailedSubtask
        ? colors.tintBorder(colors.destructive)
        : (isRunning || runningSubtaskCount > 0
              ? colors.tintBorder(colors.info)
              : colors.hairline);

    final visibleSubtasks = subtasks.take(4).toList(growable: false);
    final hiddenSubtaskCount = subtasks.length - visibleSubtasks.length;

    return InkWell(
      borderRadius: BorderRadius.circular(10),
      onTap: interactive ? () => unawaited(_showDetail(cr)) : null,
      child: Container(
        padding: const EdgeInsets.all(11),
        decoration: BoxDecoration(
          color: colors.card,
          borderRadius: BorderRadius.circular(10),
          border: Border.all(color: borderColor),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            Wrap(
              spacing: 5,
              runSpacing: 4,
              children: [
                StatusBadge(
                  label: cr.executionMode == 'git_worktree'
                      ? 'Worktree'
                      : 'Checkpoint',
                ),
                if (isStarting)
                  const StatusBadge(
                    label: 'Starting…',
                    tone: AppTone.info,
                  )
                else if (cr.status == 'queued' ||
                    cr.status == 'paused' ||
                    cr.status == 'changes_requested' ||
                    cr.status == 'draft' ||
                    cr.status == 'cancelled' ||
                    cr.status == 'in_progress')
                  StatusBadge(
                    label: _statusLabel(cr.status),
                    tone: _toneForCrStatus(
                      cr.status,
                      hasFailedSubtask: hasFailedSubtask,
                    ),
                  ),
                if (hasFailedSubtask)
                  StatusBadge(
                    label: '$failedCount failed',
                    tone: AppTone.destructive,
                  ),
              ],
            ),
            const SizedBox(height: 8),
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(
                  padding: const EdgeInsets.only(top: 2, right: 4),
                  child: Icon(
                    Icons.drag_indicator,
                    size: 14,
                    color: colors.mutedForeground.withValues(alpha: 0.65),
                  ),
                ),
                Expanded(
                  child: Text(
                    cr.title,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13,
                      fontWeight: FontWeight.w600,
                      height: 1.3,
                      color: colors.foregroundStrong,
                    ),
                  ),
                ),
              ],
            ),
            if (cr.brief.isNotEmpty) ...[
              const SizedBox(height: 5),
              Text(
                cr.brief,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 11.5,
                  height: 1.35,
                  color: colors.mutedForeground,
                ),
              ),
            ],
            if (subtasks.isNotEmpty) ...[
              const SizedBox(height: 9),
              ClipRRect(
                borderRadius: BorderRadius.circular(3),
                child: LinearProgressIndicator(
                  value: progress,
                  minHeight: 4,
                  backgroundColor: colors.secondary,
                  valueColor: AlwaysStoppedAnimation<Color>(progressColor),
                ),
              ),
              const SizedBox(height: 6),
              for (final st in visibleSubtasks)
                Padding(
                  padding: const EdgeInsets.only(bottom: 3),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      _subtaskStatusIcon(colors, st.status),
                      const SizedBox(width: 5),
                      Expanded(
                        child: Text(
                          st.title,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 11.2,
                            color: st.status == 'failed'
                                ? colors.toneTextColor(AppTone.destructive)
                                : (st.status == 'completed'
                                      ? colors.mutedForeground
                                      : colors.foreground),
                            decoration: st.status == 'completed'
                                ? TextDecoration.lineThrough
                                : null,
                          ),
                        ),
                      ),
                      const SizedBox(width: 4),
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
                          st.roleId,
                          style: TextStyle(
                            fontSize: 9.5,
                            color: colors.mutedForeground,
                            fontWeight: FontWeight.w500,
                          ),
                        ),
                      ),
                      if (interactive &&
                          (st.status == 'failed' || st.status == 'cancelled'))
                        Padding(
                          padding: const EdgeInsets.only(left: 2),
                          child: Tooltip(
                            message: 'Retry failed subtask',
                            child: InkWell(
                              key: Key(
                                'studio-cr-card-subtask-retry-${cr.id}-${st.id}',
                              ),
                              borderRadius: BorderRadius.circular(4),
                              onTap: () => unawaited(_retrySubtask(cr, st)),
                              child: Padding(
                                padding: const EdgeInsets.all(2),
                                child: Icon(
                                  Icons.refresh,
                                  size: 13.5,
                                  color: colors.toneTextColor(
                                    AppTone.destructive,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              if (hiddenSubtaskCount > 0)
                Padding(
                  padding: const EdgeInsets.only(top: 1),
                  child: Text(
                    '+$hiddenSubtaskCount more subtasks',
                    style: TextStyle(
                      fontSize: 10.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
            ],
            if (subtasks.isNotEmpty ||
                cr.acceptanceCriteria.isNotEmpty ||
                cr.totalCostUsd > 0) ...[
              const SizedBox(height: 8),
              Wrap(
                spacing: 8,
                runSpacing: 4,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  if (subtasks.isNotEmpty)
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 2,
                      ),
                      decoration: BoxDecoration(
                        color: hasFailedSubtask
                            ? colors.tintFill(colors.destructive)
                            : (doneCount == subtasks.length
                                  ? colors.tintFill(colors.success)
                                  : colors.secondary),
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(
                            Icons.check_box_outlined,
                            size: 12,
                            color: hasFailedSubtask
                                ? colors.toneTextColor(AppTone.destructive)
                                : (doneCount == subtasks.length
                                      ? colors.toneTextColor(AppTone.success)
                                      : colors.mutedForeground),
                          ),
                          const SizedBox(width: 3),
                          Text(
                            '$doneCount/${subtasks.length}',
                            style: TextStyle(
                              fontSize: 10.5,
                              fontWeight: FontWeight.w600,
                              color: hasFailedSubtask
                                  ? colors.toneTextColor(AppTone.destructive)
                                  : (doneCount == subtasks.length
                                        ? colors.toneTextColor(AppTone.success)
                                        : colors.mutedForeground),
                            ),
                          ),
                        ],
                      ),
                    ),
                  if (cr.acceptanceCriteria.isNotEmpty)
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          Icons.checklist,
                          size: 12,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 3),
                        Text(
                          '${cr.acceptanceCriteria.length}',
                          style: TextStyle(
                            fontSize: 10.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ],
                    ),
                  if (cr.totalCostUsd > 0)
                    Text(
                      '\$${cr.totalCostUsd.toStringAsFixed(2)}',
                      style: TextStyle(
                        fontSize: 10.5,
                        fontWeight: FontWeight.w500,
                        color: colors.mutedForeground,
                      ),
                    ),
                ],
              ),
            ],
            if (actions.isNotEmpty) ...[
              const SizedBox(height: 8),
              Wrap(
                spacing: 6,
                runSpacing: 4,
                children: actions,
              ),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildBoardCard(BuildContext context, StudioChangeRequestInfo cr) {
    final card = KeyedSubtree(
      key: Key('studio-cr-card-${cr.id}'),
      child: _buildCrCardBody(context, cr, interactive: true),
    );
    if (widget.client == null) return card;
    return Draggable<StudioChangeRequestInfo>(
      data: cr,
      feedback: Material(
        color: Colors.transparent,
        elevation: 6,
        borderRadius: BorderRadius.circular(8),
        child: SizedBox(
          width: 240,
          child: _buildCrCardBody(context, cr, interactive: false),
        ),
      ),
      childWhenDragging: Opacity(opacity: 0.35, child: card),
      child: card,
    );
  }

  Widget _buildDropSlot(
    BuildContext context,
    _BoardColumn col,
    int insertIndex,
  ) {
    final colors = AppColors.of(context);
    return DragTarget<StudioChangeRequestInfo>(
      onWillAcceptWithDetails: (_) => widget.client != null,
      onAcceptWithDetails: (details) =>
          unawaited(_reorderIntoColumn(details.data, col, insertIndex)),
      builder: (context, candidateData, _) {
        final active = candidateData.isNotEmpty;
        return Container(
          key: Key('studio-board-slot-${col.id}-$insertIndex'),
          height: active ? 14 : 8,
          alignment: Alignment.center,
          child: active
              ? Container(
                  height: 3,
                  decoration: BoxDecoration(
                    color: colors.accent,
                    borderRadius: BorderRadius.circular(2),
                  ),
                )
              : null,
        );
      },
    );
  }

  Widget _buildKanbanColumn(
    BuildContext context,
    _BoardColumn col,
    List<StudioChangeRequestInfo> items,
    double width,
  ) {
    final colors = AppColors.of(context);
    final dotColor = _dotColorForColumn(colors, col);
    return DragTarget<StudioChangeRequestInfo>(
      onWillAcceptWithDetails: (details) =>
          widget.client != null && _columnForCr(details.data) != col,
      onAcceptWithDetails: (details) =>
          unawaited(_onDropToColumn(details.data, col)),
      builder: (context, candidateData, _) {
        final isHovered = candidateData.isNotEmpty;
        return Container(
          key: Key('studio-board-col-${col.id}'),
          width: width,
          padding: const EdgeInsets.all(9),
          decoration: BoxDecoration(
            color: isHovered
                ? colors.accent.withValues(alpha: 0.08)
                : colors.muted.withValues(alpha: 0.42),
            borderRadius: BorderRadius.circular(10),
            border: Border.all(
              color: isHovered ? colors.accent : colors.hairline,
            ),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(4, 2, 4, 8),
                child: Row(
                  children: [
                    Container(
                      width: 8,
                      height: 8,
                      decoration: BoxDecoration(
                        color: dotColor,
                        shape: BoxShape.circle,
                      ),
                    ),
                    const SizedBox(width: 6),
                    Expanded(
                      child: Text(
                        col.label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12.5,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                    ),
                    Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 1,
                      ),
                      decoration: BoxDecoration(
                        color: colors.secondary,
                        borderRadius: BorderRadius.circular(10),
                      ),
                      child: Text(
                        '${items.length}',
                        style: TextStyle(
                          fontSize: 11,
                          color: colors.mutedForeground,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              Expanded(
                child: items.isEmpty
                    ? Center(
                        child: Text(
                          _emptyHintForColumn(col),
                          textAlign: TextAlign.center,
                          style: TextStyle(
                            fontSize: 11.5,
                            color: isHovered
                                ? colors.accent
                                : colors.mutedForeground.withValues(alpha: 0.8),
                          ),
                        ),
                      )
                    : ListView(
                        children: [
                          for (var idx = 0; idx < items.length; idx++) ...[
                            _buildDropSlot(context, col, idx),
                            _buildBoardCard(context, items[idx]),
                          ],
                          _buildDropSlot(context, col, items.length),
                        ],
                      ),
              ),
              if (col == _BoardColumn.backlog && widget.client != null) ...[
                const SizedBox(height: 6),
                TextButton.icon(
                  key: const Key('studio-board-add-card-backlog'),
                  style: TextButton.styleFrom(
                    alignment: Alignment.centerLeft,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 8,
                    ),
                    foregroundColor: colors.mutedForeground,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(8),
                    ),
                  ),
                  onPressed: () => unawaited(_newCrDialog()),
                  icon: const Icon(Icons.add, size: 16),
                  label: const Text(
                    'Add a card',
                    style: TextStyle(fontSize: 12),
                  ),
                ),
              ],
            ],
          ),
        );
      },
    );
  }

  String _statusLabel(String status) {
    return switch (status) {
      'draft' => 'Draft',
      'planned' => 'Planned',
      'queued' => 'Queued',
      'paused' => 'Paused',
      'in_progress' => 'In Progress',
      'in_review' => 'In Review',
      'changes_requested' => 'Changes Requested',
      'applied' => 'Applied',
      'cancelled' => 'Cancelled',
      _ => status,
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          alignment: WrapAlignment.spaceBetween,
          children: [
            Wrap(
              spacing: 6,
              runSpacing: 6,
              children: [
                ChoiceChip(
                  label: const Text('All'),
                  selected: _selectedMilestoneId == null,
                  onSelected: (_) {
                    setState(() => _selectedMilestoneId = null);
                    unawaited(_load());
                  },
                ),
                for (final ms in _milestones)
                  ChoiceChip(
                    key: Key('studio-milestone-chip-${ms.id}'),
                    label: Text(ms.title),
                    selected: _selectedMilestoneId == ms.id,
                    onSelected: (_) {
                      setState(() => _selectedMilestoneId = ms.id);
                      unawaited(_load());
                    },
                  ),
              ],
            ),
            Wrap(
              spacing: 8,
              runSpacing: 6,
              children: [
                if (widget.onRequestAiEdit != null)
                  OutlinedButton.icon(
                    key: const Key('studio-plan-crs-ai-btn'),
                    onPressed: () async {
                      final activeMs = _selectedMilestoneId == null
                          ? null
                          : _milestones
                                .where((m) => m.id == _selectedMilestoneId)
                                .firstOrNull;
                      final targetLabel = activeMs?.title ?? 'Project board';
                      final instruction = await showStudioAiEditDialog(
                        context,
                        title: 'Plan Board with Product Manager',
                        hintText:
                            'Describe the goal for "$targetLabel" to break into milestones, CRs, and subtasks…',
                        roleId: 'product-manager',
                        targetPath: activeMs?.title,
                      );
                      if (instruction != null && mounted) {
                        widget.onRequestAiEdit!(
                          activeMs == null
                              ? 'As Product Manager, plan milestones and change requests for the board: $instruction'
                              : 'As Product Manager, plan change requests for milestone "${activeMs.title}" (id: ${activeMs.id}): $instruction',
                          roleId: 'product-manager',
                          contextLabel: 'Board · $targetLabel',
                        );
                      }
                    },
                    icon: const Icon(Icons.auto_awesome_outlined, size: 15),
                    label: const Text('Plan with Product Manager'),
                  ),
                OutlinedButton.icon(
                  key: const Key('studio-new-milestone-btn'),
                  onPressed: widget.client == null
                      ? null
                      : () => unawaited(_newMilestoneDialog()),
                  icon: const Icon(Icons.flag_outlined, size: 15),
                  label: const Text('New Milestone'),
                ),
                FilledButton.icon(
                  key: const Key('studio-new-cr-btn'),
                  onPressed: widget.client == null
                      ? null
                      : () => unawaited(_newCrDialog()),
                  icon: const Icon(Icons.add, size: 15),
                  label: const Text('New Change Request'),
                ),
                IconButton(
                  tooltip: 'Refresh board',
                  onPressed: widget.client == null || _loading
                      ? null
                      : () => unawaited(_load()),
                  icon: const Icon(Icons.refresh, size: 18),
                ),
              ],
            ),
          ],
        ),
        if (_notice != null) ...[
          const SizedBox(height: 8),
          Text(
            _notice!,
            style: TextStyle(fontSize: 12, color: colors.success),
          ),
        ],
        if (_error != null) ...[
          const SizedBox(height: 8),
          Text(
            _error!,
            style: TextStyle(fontSize: 12, color: colors.destructive),
          ),
        ],
        const SizedBox(height: 12),
        Expanded(
          child: _loading && _changeRequests.isEmpty
              ? Center(
                  child: Text(
                    'Loading board…',
                    style: TextStyle(
                      fontSize: 12.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                )
              : LayoutBuilder(
                  builder: (context, constraints) {
                    const gap = 10.0;
                    const minColWidth = 272.0;
                    final colCount = _BoardColumn.values.length;
                    final totalGaps = gap * (colCount - 1);
                    final computedWidth =
                        (constraints.maxWidth - totalGaps) / colCount;
                    final colWidth = computedWidth > minColWidth
                        ? computedWidth
                        : minColWidth;
                    return SingleChildScrollView(
                      scrollDirection: Axis.horizontal,
                      child: SizedBox(
                        width: colWidth * colCount + totalGaps,
                        height: constraints.maxHeight,
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            for (var i = 0; i < colCount; i++) ...[
                              if (i > 0) const SizedBox(width: gap),
                              _buildKanbanColumn(
                                context,
                                _BoardColumn.values[i],
                                _changeRequests
                                    .where(
                                      (cr) =>
                                          _columnForCr(cr) ==
                                          _BoardColumn.values[i],
                                    )
                                    .toList(growable: false),
                                colWidth,
                              ),
                            ],
                          ],
                        ),
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}

class _CreateMilestoneDialog extends StatefulWidget {
  const _CreateMilestoneDialog({
    required this.client,
    required this.projectId,
  });

  final StudioApiClient client;
  final String projectId;

  @override
  State<_CreateMilestoneDialog> createState() => _CreateMilestoneDialogState();
}

class _CreateMilestoneDialogState extends State<_CreateMilestoneDialog> {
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

class _CreateCrDialog extends StatefulWidget {
  const _CreateCrDialog({
    required this.client,
    required this.projectId,
    required this.milestones,
    this.initialMilestoneId,
  });

  final StudioApiClient client;
  final String projectId;
  final List<StudioMilestoneInfo> milestones;
  final String? initialMilestoneId;

  @override
  State<_CreateCrDialog> createState() => _CreateCrDialogState();
}

class _CreateCrDialogState extends State<_CreateCrDialog> {
  final _titleCtrl = TextEditingController();
  final _briefCtrl = TextEditingController();
  String _mode = 'checkpoint_direct';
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
    try {
      await widget.client.createChangeRequest(
        widget.projectId,
        title: title,
        brief: _briefCtrl.text.trim(),
        milestoneId: _milestoneId,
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
      title: const Text('New Change Request'),
      content: SizedBox(
        width: 460,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const Key('studio-cr-title-input'),
              controller: _titleCtrl,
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
                labelText: 'Brief / Goals',
                border: OutlineInputBorder(),
              ),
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

class _CrDiffDialog extends StatelessWidget {
  const _CrDiffDialog({required this.cr, required this.diff});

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

class _RequestChangesDialog extends StatefulWidget {
  const _RequestChangesDialog();

  @override
  State<_RequestChangesDialog> createState() => _RequestChangesDialogState();
}

class _RequestChangesDialogState extends State<_RequestChangesDialog> {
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

AppTone _toneForCrStatus(String status, {bool hasFailedSubtask = false}) {
  if (hasFailedSubtask) return AppTone.destructive;
  return switch (status) {
    'in_progress' => AppTone.info,
    'in_review' => AppTone.primary,
    'applied' => AppTone.success,
    'paused' || 'changes_requested' || 'queued' => AppTone.warning,
    _ => AppTone.neutral,
  };
}

AppTone _toneForSubtaskStatus(String status) {
  return switch (status) {
    'completed' => AppTone.success,
    'failed' => AppTone.destructive,
    'running' => AppTone.info,
    'cancelled' => AppTone.warning,
    _ => AppTone.neutral,
  };
}

AppTone _toneForLogLevel(String level) {
  return switch (level.toLowerCase()) {
    'error' => AppTone.destructive,
    'decision' => AppTone.warning,
    'tool' => AppTone.info,
    'output' => AppTone.success,
    _ => AppTone.neutral,
  };
}

Widget _subtaskStatusIcon(AppColors colors, String status, {double size = 14}) {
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

String _columnLabelForCrStatus(String status) {
  return switch (status) {
    'queued' || 'paused' => 'To Do',
    'in_progress' => 'In Progress',
    'in_review' => 'In Review',
    'applied' || 'cancelled' => 'Done',
    _ => 'Backlog',
  };
}

class _CrDetailDialog extends StatefulWidget {
  const _CrDetailDialog({
    required this.client,
    required this.projectId,
    required this.initialCr,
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
  State<_CrDetailDialog> createState() => _CrDetailDialogState();
}

class _CrDetailDialogState extends State<_CrDetailDialog> {
  final _steerCtrl = TextEditingController();
  final _guidanceCtrl = TextEditingController();
  StudioChangeRequestDetailInfo? _detail;
  bool _loading = true;
  bool _busy = false;
  String? _error;
  Timer? _pollTimer;

  @override
  void initState() {
    super.initState();
    unawaited(_loadDetail());
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _steerCtrl.dispose();
    _guidanceCtrl.dispose();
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

  Widget _sectionHeader(AppColors colors, IconData icon, String title, {Widget? trailing}) {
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
      padding: const EdgeInsets.only(bottom: 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            label,
            style: TextStyle(fontSize: 10.5, color: colors.mutedForeground),
          ),
          const SizedBox(height: 3),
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
          const SizedBox(height: 8),
          _sidebarMetaRow(
            colors,
            'Status',
            StatusBadge(
              label: cr.status.replaceAll('_', ' '),
              tone: _toneForCrStatus(
                cr.status,
                hasFailedSubtask: hasFailedSubtask,
              ),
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
          if (cr.brief.isNotEmpty) ...[
            _sectionHeader(colors, Icons.subject, 'Description'),
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: colors.muted.withValues(alpha: 0.35),
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: colors.hairline),
              ),
              child: SelectableText(
                cr.brief,
                style: TextStyle(
                  fontSize: 12.5,
                  height: 1.45,
                  color: colors.foreground,
                ),
              ),
            ),
            const SizedBox(height: 16),
          ],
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
          if (subtasks.isEmpty)
            Text(
              _loading
                  ? 'Loading subtasks…'
                  : 'No subtasks yet — executing this ticket creates a default Director task.',
              style: TextStyle(fontSize: 12, color: colors.mutedForeground),
            )
          else
            for (final st in subtasks) ...[
              () {
                final blockedDeps = st.dependsOn
                    .where((dep) => !completedIds.contains(dep))
                    .toList(growable: false);
                final canRetry =
                    st.status == 'failed' || st.status == 'cancelled';
                final canRunPending =
                    st.status == 'pending' &&
                    blockedDeps.isEmpty &&
                    !anyRunning &&
                    cr.status != 'applied';
                final isFailed = st.status == 'failed';
                return Container(
                  key: Key('studio-cr-subtask-row-${st.id}'),
                  margin: const EdgeInsets.only(bottom: 8),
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
                          _subtaskStatusIcon(colors, st.status, size: 16),
                          const SizedBox(width: 8),
                          Expanded(
                            child: Wrap(
                              spacing: 6,
                              runSpacing: 4,
                              crossAxisAlignment: WrapCrossAlignment.center,
                              children: [
                                Text(
                                  st.title,
                                  style: TextStyle(
                                    fontSize: 12.5,
                                    fontWeight: FontWeight.w600,
                                    color: colors.foregroundStrong,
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
                                StatusBadge(
                                  label: st.status.replaceAll('_', ' '),
                                  tone: _toneForSubtaskStatus(st.status),
                                ),
                                if (blockedDeps.isNotEmpty)
                                  StatusBadge(
                                    label:
                                        'Waiting on: ${blockedDeps.join(', ')}',
                                    tone: AppTone.warning,
                                  ),
                                if (st.costUsd > 0)
                                  StatusBadge(
                                    label: '\$${st.costUsd.toStringAsFixed(2)}',
                                  ),
                              ],
                            ),
                          ),
                          if (canRetry) ...[
                            const SizedBox(width: 8),
                            OutlinedButton.icon(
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
                            ),
                          ] else if (canRunPending) ...[
                            const SizedBox(width: 8),
                            OutlinedButton.icon(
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
                          ],
                        ],
                      ),
                      if (st.handoffNote != null &&
                          st.handoffNote!.trim().isNotEmpty) ...[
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
              }(),
            ],
          const SizedBox(height: 12),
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
                                    colors.toneColors(_toneForLogLevel(e.level)).$1,
                                  ),
                                  borderRadius: BorderRadius.circular(4),
                                ),
                                child: Text(
                                  e.level,
                                  style: AppTypography.monoStyle(
                                    10,
                                    color: colors.toneTextColor(
                                      _toneForLogLevel(e.level),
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

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final cr = _detail?.changeRequest ?? widget.initialCr;
    final subtasks = _detail?.subtasks ?? cr.subtasks;
    final logs = _detail?.logs ?? const [];
    final isDone = cr.status == 'applied' || cr.status == 'cancelled';
    final hasFailedSubtask = subtasks.any((s) => s.status == 'failed');

    return Dialog(
      insetPadding: const EdgeInsets.all(24),
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(12),
        side: BorderSide(color: colors.hairline),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 920, maxHeight: 680),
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
                    padding: const EdgeInsets.only(top: 2, right: 10),
                    child: Icon(
                      Icons.view_agenda_outlined,
                      size: 18,
                      color: colors.mutedForeground,
                    ),
                  ),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          cr.title,
                          style: TextStyle(
                            fontSize: 15.5,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                        const SizedBox(height: 5),
                        Wrap(
                          spacing: 6,
                          runSpacing: 4,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          children: [
                            Text(
                              'in ${_columnLabelForCrStatus(cr.status)}',
                              style: TextStyle(
                                fontSize: 11.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                            StatusBadge(
                              label: cr.status.replaceAll('_', ' '),
                              tone: _toneForCrStatus(
                                cr.status,
                                hasFailedSubtask: hasFailedSubtask,
                              ),
                            ),
                            StatusBadge(
                              label: cr.executionMode == 'git_worktree'
                                  ? 'Worktree'
                                  : 'Checkpoint',
                            ),
                            if (cr.totalCostUsd > 0)
                              StatusBadge(
                                label:
                                    '\$${cr.totalCostUsd.toStringAsFixed(2)}',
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
                        SizedBox(width: 216, child: sidebar),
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
