import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/hub_api_client.dart';
import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../format/relative_time.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_toast.dart';
import '../widgets/app_divider.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/field.dart';
import '../widgets/form_dialog.dart';
import '../widgets/settings_group.dart';
import '../widgets/status_badge.dart';

class WorkspaceCheckpointsAdapter {
  const WorkspaceCheckpointsAdapter({
    required this.scopeKey,
    required this.scopeLabel,
    required this.description,
    required this.loadCheckpoints,
    required this.createCheckpoint,
    required this.diffCheckpoint,
    required this.restoreCheckpoint,
    this.loadWorktrees,
    this.diffWorktree,
    this.applyWorktree,
    this.discardWorktree,
  });

  factory WorkspaceCheckpointsAdapter.hub(
    HubApiClient client,
    String workspacePath,
  ) {
    return WorkspaceCheckpointsAdapter(
      scopeKey: 'hub:$workspacePath',
      scopeLabel: 'Workspace Checkpoints',
      description: 'Isolated shadow-git snapshots of this workspace. Project git HEAD and index are never mutated.',
      loadCheckpoints: ({int limit = 50}) =>
          client.fetchWorkspaceCheckpoints(workspacePath, limit: limit),
      createCheckpoint:
          ({
            required String label,
            String? reason,
            String? snapshotId,
            List<String> tags = const [],
          }) => client.createWorkspaceCheckpoint(
            workspacePath,
            label: label,
            reason: reason,
            snapshotId: snapshotId,
            tags: tags,
          ),
      diffCheckpoint:
          (String fromRef, {String? toRef, bool includePatch = true}) =>
              client.diffWorkspaceCheckpoint(
                workspacePath,
                fromRef,
                toRef: toRef,
                includePatch: includePatch,
              ),
      restoreCheckpoint:
          (
            String checkpointId, {
            List<String>? paths,
            String? reason,
            bool force = false,
          }) => client.restoreWorkspaceCheckpoint(
            workspacePath,
            checkpointId,
            paths: paths,
            reason: reason,
            force: force,
          ),
      loadWorktrees: () => client.fetchWorkspaceWorktrees(workspacePath),
      diffWorktree: (String id, {bool includePatch = true}) =>
          client.diffAgentWorktree(id, includePatch: includePatch),
      applyWorktree: (String id, {bool removeAfter = true}) =>
          client.applyAgentWorktree(id, removeAfter: removeAfter),
      discardWorktree: (String id) => client.discardAgentWorktree(id),
    );
  }

  factory WorkspaceCheckpointsAdapter.studio(
    StudioApiClient client,
    String projectId, {
    String? repo,
  }) {
    final normalizedRepo =
        (repo != null && repo.trim().isNotEmpty && repo.trim() != 'primary')
        ? repo.trim()
        : null;
    return WorkspaceCheckpointsAdapter(
      scopeKey: normalizedRepo == null
          ? 'studio:$projectId'
          : 'studio:$projectId:$normalizedRepo',
      scopeLabel: normalizedRepo == null
          ? 'Project Checkpoints'
          : 'Checkpoints ($normalizedRepo)',
      description: 'Isolated shadow-git snapshots of this Studio project. Large render and proxy caches are excluded automatically.',
      loadCheckpoints: ({int limit = 50}) => client.fetchProjectCheckpoints(
        projectId,
        limit: limit,
        repo: normalizedRepo,
      ),
      createCheckpoint:
          ({
            required String label,
            String? reason,
            String? snapshotId,
            List<String> tags = const [],
          }) => client.createProjectCheckpoint(
            projectId,
            label: label,
            reason: reason,
            snapshotId: snapshotId,
            tags: tags,
            repo: normalizedRepo,
          ),
      diffCheckpoint:
          (String fromRef, {String? toRef, bool includePatch = true}) =>
              client.diffProjectCheckpoint(
                projectId,
                fromRef,
                toRef: toRef,
                includePatch: includePatch,
                repo: normalizedRepo,
              ),
      restoreCheckpoint:
          (
            String checkpointId, {
            List<String>? paths,
            String? reason,
            bool force = false,
          }) => client.restoreProjectCheckpoint(
            projectId,
            checkpointId,
            paths: paths,
            reason: reason,
            force: force,
            repo: normalizedRepo,
          ),
    );
  }

  final String scopeKey;
  final String scopeLabel;
  final String description;
  final Future<List<WorkspaceCheckpointSummary>> Function({int limit})
  loadCheckpoints;
  final Future<WorkspaceCheckpointSummary> Function({
    required String label,
    String? reason,
    String? snapshotId,
    List<String> tags,
  })
  createCheckpoint;
  final Future<WorkspaceCheckpointDiff> Function(
    String fromRef, {
    String? toRef,
    bool includePatch,
  })
  diffCheckpoint;
  final Future<WorkspaceCheckpointRestoreReport> Function(
    String checkpointId, {
    List<String>? paths,
    String? reason,
    bool force,
  })
  restoreCheckpoint;
  final Future<List<WorkspaceWorktreeItem>> Function()? loadWorktrees;
  final Future<WorkspaceWorktreeDiff> Function(String id, {bool includePatch})?
  diffWorktree;
  final Future<WorkspaceWorktreeApplyReport> Function(
    String id, {
    bool removeAfter,
  })?
  applyWorktree;
  final Future<void> Function(String id)? discardWorktree;
}

class WorkspaceCheckpointsPanel extends StatefulWidget {
  const WorkspaceCheckpointsPanel({
    super.key,
    required this.adapter,
    this.embedded = false,
    this.refreshRevision = 0,
  });

  final WorkspaceCheckpointsAdapter adapter;
  final bool embedded;
  final int refreshRevision;

  @override
  State<WorkspaceCheckpointsPanel> createState() =>
      _WorkspaceCheckpointsPanelState();
}

class _WorkspaceCheckpointsPanelState extends State<WorkspaceCheckpointsPanel> {
  List<WorkspaceCheckpointSummary> _checkpoints = const [];
  List<WorkspaceWorktreeItem> _worktrees = const [];
  final Map<String, WorkspaceCheckpointDiff> _checkpointDiffs = {};
  final Map<String, WorkspaceWorktreeDiff> _worktreeDiffs = {};
  final Set<String> _expandedCheckpoints = {};
  final Set<String> _expandedWorktrees = {};
  bool _loading = false;
  bool _busy = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_reload());
  }

  @override
  void didUpdateWidget(covariant WorkspaceCheckpointsPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.adapter.scopeKey != widget.adapter.scopeKey) {
      _checkpointDiffs.clear();
      _worktreeDiffs.clear();
      _expandedCheckpoints.clear();
      _expandedWorktrees.clear();
      unawaited(_reload());
    } else if (oldWidget.refreshRevision != widget.refreshRevision) {
      unawaited(_reload());
    }
  }

  Future<void> _reload() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final cps = await widget.adapter.loadCheckpoints(limit: 50);
      List<WorkspaceWorktreeItem> wts = const [];
      if (widget.adapter.loadWorktrees != null) {
        wts = await widget.adapter.loadWorktrees!();
      }
      if (!mounted) return;
      setState(() {
        _checkpoints = cps;
        _worktrees = wts;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _promptCreateCheckpoint() async {
    final result = await showDialog<(String, String?)>(
      context: context,
      builder: (_) => const _CreateCheckpointDialog(),
    );
    if (result == null || !mounted) return;

    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final created = await widget.adapter.createCheckpoint(
        label: result.$1,
        reason: result.$2,
      );
      if (!mounted) return;
      AppToast.success(
        context,
        'Created checkpoint "${created.label}" (${created.id}).',
      );
      await _reload();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _toggleCheckpointDiff(String checkpointId) async {
    if (_expandedCheckpoints.contains(checkpointId)) {
      setState(() => _expandedCheckpoints.remove(checkpointId));
      return;
    }
    setState(() {
      _expandedCheckpoints.add(checkpointId);
      _error = null;
    });
    try {
      final diff = await widget.adapter.diffCheckpoint(
        checkpointId,
        includePatch: true,
      );
      if (!mounted) return;
      setState(() => _checkpointDiffs[checkpointId] = diff);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _expandedCheckpoints.remove(checkpointId);
        _error = err.toString();
      });
    }
  }

  Future<void> _confirmRestore(WorkspaceCheckpointSummary cp) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Restore checkpoint?',
      message:
          'Restore workspace files to "${cp.label}" (${cp.id}). An auto-pre-restore safety checkpoint is saved first so you can undo.',
      confirmLabel: 'Restore',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    await _runRestore(cp, force: false);
  }

  Future<void> _runRestore(
    WorkspaceCheckpointSummary cp, {
    required bool force,
  }) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final report = await widget.adapter.restoreCheckpoint(
        cp.id,
        reason: 'Restored from desktop UI',
        force: force,
      );
      if (!mounted) return;
      setState(() {
        _checkpointDiffs.clear();
        _expandedCheckpoints.clear();
      });
      AppToast.success(
        context,
        'Restored ${report.filesRestored} file(s), deleted ${report.filesDeleted}. Safety checkpoint: ${report.safetyCheckpoint.id}.',
      );
      await _reload();
    } catch (err) {
      if (!mounted) return;
      final text = err.toString();
      if (!force && text.contains('409')) {
        setState(() => _busy = false);
        final forceOk = await showConfirmDialog(
          context,
          title: 'Active work detected',
          message: 'Runs or jobs are still active in this workspace. Force restoring may conflict with in-progress edits. Force restore anyway?',
          confirmLabel: 'Force Restore',
          destructive: true,
        );
        if (forceOk && mounted) {
          await _runRestore(cp, force: true);
        }
        return;
      }
      setState(() => _error = text);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _toggleWorktreeDiff(String id) async {
    if (widget.adapter.diffWorktree == null) return;
    if (_expandedWorktrees.contains(id)) {
      setState(() => _expandedWorktrees.remove(id));
      return;
    }
    setState(() {
      _expandedWorktrees.add(id);
      _error = null;
    });
    try {
      final diff = await widget.adapter.diffWorktree!(id, includePatch: true);
      if (!mounted) return;
      setState(() => _worktreeDiffs[id] = diff);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _expandedWorktrees.remove(id);
        _error = err.toString();
      });
    }
  }

  Future<void> _confirmApplyWorktree(WorkspaceWorktreeItem wt) async {
    if (widget.adapter.applyWorktree == null) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Apply worktree changes?',
      message:
          'Copy ${wt.changedFiles.length} change(s) from "${wt.label}" into the main workspace. A safety checkpoint is created first, and conflicting local edits are refused.',
      confirmLabel: 'Apply Changes',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final report = await widget.adapter.applyWorktree!(
        wt.id,
        removeAfter: true,
      );
      if (!mounted) return;
      setState(() {
        _worktreeDiffs.remove(wt.id);
        _expandedWorktrees.remove(wt.id);
      });
      AppToast.success(
        context,
        'Applied ${report.filesApplied} file(s), deleted ${report.filesDeleted} from "${wt.label}".',
      );
      await _reload();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _confirmDiscardWorktree(WorkspaceWorktreeItem wt) async {
    if (widget.adapter.discardWorktree == null) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Discard worktree?',
      message:
          'Delete the isolated worktree for "${wt.label}" and discard its uncommitted changes. This cannot be undone.',
      confirmLabel: 'Discard',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.adapter.discardWorktree!(wt.id);
      if (!mounted) return;
      setState(() {
        _worktreeDiffs.remove(wt.id);
        _expandedWorktrees.remove(wt.id);
      });
      AppToast.info(context, 'Discarded worktree for "${wt.label}".');
      await _reload();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final header = SettingsPageHeader(
      title: widget.adapter.scopeLabel,
      subtitle: widget.adapter.description,
      trailing: Wrap(
        spacing: 8,
        runSpacing: 6,
        children: [
          IconButton(
            key: const Key('checkpoints-refresh-btn'),
            tooltip: 'Refresh checkpoints',
            iconSize: 16,
            onPressed: _loading || _busy ? null : () => unawaited(_reload()),
            icon: const Icon(Icons.refresh),
          ),
          FilledButton.icon(
            key: const Key('checkpoints-new-btn'),
            style: AppButtonStyles.compactFilled(context),
            onPressed: _busy
                ? null
                : () => unawaited(_promptCreateCheckpoint()),
            icon: const Icon(Icons.add, size: 14),
            label: const Text('New Checkpoint'),
          ),
        ],
      ),
    );

    final body = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        header,
        const SizedBox(height: 16),
        if (_error != null) ...[
          AppBanner(tone: AppTone.destructive, message: _error!),
          const SizedBox(height: 12),
        ],
        if (_loading && _checkpoints.isEmpty)
          const Padding(
            padding: EdgeInsets.symmetric(vertical: 32),
            child: Center(child: CircularProgressIndicator()),
          )
        else if (_checkpoints.isEmpty)
          SettingsGroup(
            title: 'History',
            children: [
              Padding(
                padding: const EdgeInsets.all(20),
                child: Text(
                  'No checkpoints saved yet. Create one before large edits or worker runs.',
                  style: TextStyle(
                    fontSize: 13.5,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            ],
          )
        else
          SettingsGroup(
            title: 'History (${_checkpoints.length})',
            children: [
              for (var i = 0; i < _checkpoints.length; i++) ...[
                if (i > 0) const AppDivider(),
                _CheckpointRow(
                  checkpoint: _checkpoints[i],
                  expanded: _expandedCheckpoints.contains(_checkpoints[i].id),
                  diff: _checkpointDiffs[_checkpoints[i].id],
                  busy: _busy,
                  onToggleDiff: () =>
                      unawaited(_toggleCheckpointDiff(_checkpoints[i].id)),
                  onRestore: () => unawaited(_confirmRestore(_checkpoints[i])),
                ),
              ],
            ],
          ),
        if (widget.adapter.loadWorktrees != null) ...[
          const SizedBox(height: 20),
          if (_worktrees.isEmpty)
            SettingsGroup(
              title: 'Isolated Worktrees',
              children: [
                Padding(
                  padding: const EdgeInsets.all(16),
                  child: Text(
                    'No git_worktree workers configured in this workspace.',
                    style: TextStyle(
                      fontSize: 13.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
              ],
            )
          else
            SettingsGroup(
              title: 'Isolated Worktrees (${_worktrees.length})',
              children: [
                for (var i = 0; i < _worktrees.length; i++) ...[
                  if (i > 0) const AppDivider(),
                  _WorktreeRow(
                    item: _worktrees[i],
                    expanded: _expandedWorktrees.contains(_worktrees[i].id),
                    diff: _worktreeDiffs[_worktrees[i].id],
                    busy: _busy,
                    onToggleDiff: () =>
                        unawaited(_toggleWorktreeDiff(_worktrees[i].id)),
                    onApply: () =>
                        unawaited(_confirmApplyWorktree(_worktrees[i])),
                    onDiscard: () =>
                        unawaited(_confirmDiscardWorktree(_worktrees[i])),
                  ),
                ],
              ],
            ),
        ],
      ],
    );

    if (widget.embedded) return body;
    return SingleChildScrollView(child: body);
  }
}

class _CheckpointRow extends StatelessWidget {
  const _CheckpointRow({
    required this.checkpoint,
    required this.expanded,
    required this.diff,
    required this.busy,
    required this.onToggleDiff,
    required this.onRestore,
  });

  final WorkspaceCheckpointSummary checkpoint;
  final bool expanded;
  final WorkspaceCheckpointDiff? diff;
  final bool busy;
  final VoidCallback onToggleDiff;
  final VoidCallback onRestore;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final relTime = checkpoint.createdAtMs > 0
        ? formatRelativeTime(checkpoint.createdAtMs)
        : '';
    return Padding(
      key: Key('checkpoint-row-${checkpoint.id}'),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 11),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Wrap(
                      spacing: 6,
                      runSpacing: 4,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Text(
                          checkpoint.label,
                          style: TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                        StatusBadge(label: checkpoint.id),
                        if (checkpoint.snapshotId != null &&
                            checkpoint.snapshotId!.isNotEmpty)
                          StatusBadge(
                            label: 'Snap ${checkpoint.snapshotId}',
                            tone: AppTone.info,
                          ),
                        for (final tag in checkpoint.tags)
                          StatusBadge(label: tag),
                      ],
                    ),
                    const SizedBox(height: 3),
                    Text(
                      [
                        if (relTime.isNotEmpty) relTime,
                        'by ${checkpoint.createdBy}',
                        '${checkpoint.filesTracked} tracked',
                        '${checkpoint.filesChanged} changed',
                      ].join(' · '),
                      style: TextStyle(
                        fontSize: 12.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                    if (checkpoint.reason != null &&
                        checkpoint.reason!.isNotEmpty) ...[
                      const SizedBox(height: 2),
                      Text(
                        checkpoint.reason!,
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
              const SizedBox(width: 8),
              OutlinedButton(
                key: Key('checkpoint-diff-${checkpoint.id}'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: onToggleDiff,
                child: Text(expanded ? 'Hide Diff' : 'Diff'),
              ),
              const SizedBox(width: 6),
              OutlinedButton(
                key: Key('checkpoint-restore-${checkpoint.id}'),
                style: AppButtonStyles.compactDestructive(context),
                onPressed: busy ? null : onRestore,
                child: const Text('Restore'),
              ),
            ],
          ),
          if (expanded) ...[
            const SizedBox(height: 10),
            if (diff == null)
              const Padding(
                padding: EdgeInsets.all(8),
                child: SizedBox(
                  height: 16,
                  width: 16,
                  child: CircularProgressIndicator(strokeWidth: 2),
                ),
              )
            else
              _DiffDetailsBlock(
                files: diff!.files,
                patch: diff!.patch,
                patchTruncated: diff!.patchTruncated,
                emptyMessage: 'No changes compared to working tree.',
              ),
          ],
        ],
      ),
    );
  }
}

class _WorktreeRow extends StatelessWidget {
  const _WorktreeRow({
    required this.item,
    required this.expanded,
    required this.diff,
    required this.busy,
    required this.onToggleDiff,
    required this.onApply,
    required this.onDiscard,
  });

  final WorkspaceWorktreeItem item;
  final bool expanded;
  final WorkspaceWorktreeDiff? diff;
  final bool busy;
  final VoidCallback onToggleDiff;
  final VoidCallback onApply;
  final VoidCallback onDiscard;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      key: Key('worktree-row-${item.id}'),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 11),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: 8,
            runSpacing: 8,
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              ConstrainedBox(
                constraints: const BoxConstraints(minWidth: 220, maxWidth: 460),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Wrap(
                      spacing: 6,
                      runSpacing: 4,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Text(
                          item.label,
                          style: TextStyle(
                            fontSize: 13.5,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                        StatusBadge(label: item.role),
                        StatusBadge(
                          label: !item.exists
                              ? 'Not created'
                              : item.dirty
                              ? '${item.changedFiles.length} changed'
                              : 'Clean',
                          tone: !item.exists
                              ? AppTone.neutral
                              : item.dirty
                              ? AppTone.warning
                              : AppTone.success,
                        ),
                      ],
                    ),
                    const SizedBox(height: 3),
                    Text(
                      item.path,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.monoStyle(
                        12.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
              if (item.exists)
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    OutlinedButton(
                      key: Key('worktree-diff-${item.id}'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: onToggleDiff,
                      child: Text(expanded ? 'Hide Diff' : 'Diff'),
                    ),
                    if (item.dirty)
                      FilledButton(
                        key: Key('worktree-apply-${item.id}'),
                        style: AppButtonStyles.compactFilled(context),
                        onPressed: busy ? null : onApply,
                        child: const Text('Apply'),
                      ),
                    OutlinedButton(
                      key: Key('worktree-discard-${item.id}'),
                      style: AppButtonStyles.compactDestructive(context),
                      onPressed: busy ? null : onDiscard,
                      child: const Text('Discard'),
                    ),
                  ],
                ),
            ],
          ),
          if (expanded) ...[
            const SizedBox(height: 10),
            if (diff == null)
              const Padding(
                padding: EdgeInsets.all(8),
                child: SizedBox(
                  height: 16,
                  width: 16,
                  child: CircularProgressIndicator(strokeWidth: 2),
                ),
              )
            else
              _DiffDetailsBlock(
                files: diff!.files,
                patch: diff!.patch,
                patchTruncated: diff!.patchTruncated,
                emptyMessage: 'Worktree has no uncommitted changes.',
              ),
          ],
        ],
      ),
    );
  }
}

class _DiffDetailsBlock extends StatelessWidget {
  const _DiffDetailsBlock({
    required this.files,
    this.patch,
    required this.patchTruncated,
    required this.emptyMessage,
  });

  final List<WorkspaceCheckpointDiffEntry> files;
  final String? patch;
  final bool patchTruncated;
  final String emptyMessage;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (files.isEmpty) {
      return Text(
        emptyMessage,
        style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
      );
    }
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: colors.codeStage,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.hairline),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final file in files)
            Padding(
              padding: const EdgeInsets.only(bottom: 3),
              child: Row(
                children: [
                  SizedBox(
                    width: 18,
                    child: Text(
                      switch (file.kind) {
                        'added' => 'A',
                        'deleted' => 'D',
                        'type_changed' => 'T',
                        _ => 'M',
                      },
                      style: AppTypography.monoStyle(
                        12.0,
                        color: switch (file.kind) {
                          'added' => colors.success,
                          'deleted' => colors.destructive,
                          _ => colors.warning,
                        },
                      ),
                    ),
                  ),
                  Expanded(
                    child: Text(
                      file.path,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppTypography.monoStyle(
                        12.5,
                        color: colors.foreground,
                      ),
                    ),
                  ),
                  if (file.addedLines != null || file.deletedLines != null)
                    Text(
                      '+${file.addedLines ?? 0} -${file.deletedLines ?? 0}',
                      style: AppTypography.monoStyle(
                        12.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                ],
              ),
            ),
          if (patch != null && patch!.isNotEmpty) ...[
            const SizedBox(height: 8),
            const AppDivider(),
            const SizedBox(height: 8),
            SelectableText(
              patch!,
              style: AppTypography.monoStyle(12.0, color: colors.foreground),
            ),
            if (patchTruncated) ...[
              const SizedBox(height: 4),
              Text(
                'Patch output truncated at 24 KiB.',
                style: TextStyle(fontSize: 12.0, color: colors.warning),
              ),
            ],
          ],
        ],
      ),
    );
  }
}

class _CreateCheckpointDialog extends StatefulWidget {
  const _CreateCheckpointDialog();

  @override
  State<_CreateCheckpointDialog> createState() =>
      _CreateCheckpointDialogState();
}

class _CreateCheckpointDialogState extends State<_CreateCheckpointDialog> {
  final TextEditingController _labelCtrl = TextEditingController();
  final TextEditingController _reasonCtrl = TextEditingController();

  @override
  void dispose() {
    _labelCtrl.dispose();
    _reasonCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: 'New Checkpoint',
      subtitle: 'Save a shadow-git snapshot of the current workspace files.',
      icon: Icons.history_outlined,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Field(
            label: 'Label',
            child: TextField(
              key: const Key('checkpoint-label-input'),
              controller: _labelCtrl,
              autofocus: true,
              decoration: const InputDecoration(hintText: 'Before UI revamp'),
            ),
          ),
          const SizedBox(height: 12),
          Field(
            label: 'Reason (optional)',
            child: TextField(
              key: const Key('checkpoint-reason-input'),
              controller: _reasonCtrl,
              decoration: const InputDecoration(
                hintText: 'Safe restore point before refactor',
              ),
            ),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('checkpoint-create-submit'),
          onPressed: () {
            final label = _labelCtrl.text.trim();
            if (label.isEmpty) return;
            final reason = _reasonCtrl.text.trim();
            Navigator.of(context).pop((label, reason.isEmpty ? null : reason));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}
