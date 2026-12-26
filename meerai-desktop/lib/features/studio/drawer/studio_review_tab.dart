import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/empty_state.dart';
import '../viewports/studio_board_widgets.dart' show RequestChangesDialog;

class StudioReviewDrawerTab extends StatefulWidget {
  const StudioReviewDrawerTab({
    super.key,
    required this.client,
    required this.projectId,
    this.refreshRevision = 0,
    this.onNeedsReviewChanged,
    this.onOpenBoard,
  });

  final StudioApiClient? client;
  final String projectId;
  final int refreshRevision;
  final ValueChanged<StudioNeedsReviewInfo>? onNeedsReviewChanged;
  final VoidCallback? onOpenBoard;

  @override
  State<StudioReviewDrawerTab> createState() => _StudioReviewDrawerTabState();
}

class _StudioReviewDrawerTabState extends State<StudioReviewDrawerTab> {
  StudioNeedsReviewInfo _needsReview = const StudioNeedsReviewInfo();
  final Map<String, StudioCrDiffInfo> _loadedDiffs = {};
  final Set<String> _expandedDiffIds = {};
  final Set<String> _busyCrIds = {};
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void didUpdateWidget(covariant StudioReviewDrawerTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId ||
        oldWidget.client != widget.client ||
        oldWidget.refreshRevision != widget.refreshRevision) {
      if (oldWidget.projectId != widget.projectId) {
        _loadedDiffs.clear();
        _expandedDiffIds.clear();
      }
      unawaited(_load());
    }
  }

  Future<void> _load() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final nr = await client.fetchNeedsReview(widget.projectId);
      if (!mounted) return;
      setState(() {
        _needsReview = nr;
        _error = null;
      });
      widget.onNeedsReviewChanged?.call(nr);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _decidePermission(
    StudioPermissionRequestInfo item,
    bool approve,
  ) async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.decidePermissionRequest(
        widget.projectId,
        item.id,
        approve: approve,
      );
      await _load();
    } catch (_) {}
  }

  Future<void> _decideApproval(
    StudioNeedsReviewApprovalInfo item,
    String decision,
  ) async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.approveSession(
        widget.projectId,
        item.sessionId,
        requestId: item.requestId,
        decision: decision,
      );
      await _load();
    } catch (_) {}
  }

  Future<void> _toggleDiff(String crId) async {
    if (_expandedDiffIds.contains(crId)) {
      setState(() => _expandedDiffIds.remove(crId));
      return;
    }
    setState(() => _expandedDiffIds.add(crId));
    if (_loadedDiffs.containsKey(crId)) return;
    final client = widget.client;
    if (client == null) return;
    try {
      final diff = await client.diffChangeRequest(widget.projectId, crId);
      if (!mounted) return;
      setState(() => _loadedDiffs[crId] = diff);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _runCrAction(
    String crId,
    Future<void> Function(StudioApiClient client) action,
  ) async {
    final client = widget.client;
    if (client == null || _busyCrIds.contains(crId)) return;
    setState(() {
      _busyCrIds.add(crId);
      _error = null;
    });
    try {
      await action(client);
      _loadedDiffs.remove(crId);
      _expandedDiffIds.remove(crId);
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busyCrIds.remove(crId));
    }
  }

  Future<void> _requestChanges(String crId) async {
    final feedback = await showDialog<String>(
      context: context,
      builder: (_) => const RequestChangesDialog(),
    );
    if (feedback == null || feedback.trim().isEmpty || !mounted) return;
    await _runCrAction(
      crId,
      (client) => client.requestChangesOnCr(
        widget.projectId,
        crId,
        feedback: feedback.trim(),
      ),
    );
  }

  (String, Color) _verdictBadge(
    AppColors colors,
    StudioNeedsReviewChangeRequestInfo cr,
  ) {
    if (cr.reviewerRunning) {
      return ('AI Reviewing', colors.info);
    }
    return switch (cr.lastReviewVerdict) {
      'approved' => ('AI Approved', colors.success),
      'changes_requested' => ('Changes Requested', colors.warning),
      'escalated' => ('Escalated', colors.destructive),
      _ => ('In Review', colors.primary),
    };
  }

  Widget _buildCrCard(
    BuildContext context,
    AppColors colors,
    StudioNeedsReviewChangeRequestInfo cr,
  ) {
    final (badgeLabel, badgeColor) = _verdictBadge(colors, cr);
    final busy = _busyCrIds.contains(cr.id) || cr.reviewerRunning;
    final expanded = _expandedDiffIds.contains(cr.id);
    final diff = _loadedDiffs[cr.id];
    final heading = cr.issueKey.isNotEmpty
        ? '${cr.issueKey} · ${cr.title}'
        : cr.title;

    return Container(
      key: Key('studio-needs-review-cr-${cr.id}'),
      margin: const EdgeInsets.only(bottom: 10),
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: colors.tintBorder(badgeColor)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  heading,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                    color: colors.foregroundStrong,
                  ),
                ),
              ),
              const SizedBox(width: 6),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                decoration: BoxDecoration(
                  color: colors.tintFill(badgeColor),
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Text(
                  badgeLabel,
                  style: TextStyle(
                    fontSize: 10,
                    fontWeight: FontWeight.w600,
                    color: badgeColor,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 4),
          Text(
            '${cr.filesChanged} file(s) · ${cr.subtasksCompleted}/${cr.subtasksTotal} subtasks'
            '${cr.reviewRound > 0 ? ' · Round ${cr.reviewRound}/${cr.maxReviewRounds}' : ''}'
            ' · ${cr.executionMode}',
            style: TextStyle(fontSize: 10.5, color: colors.mutedForeground),
          ),
          if (cr.lastReviewSummary != null &&
              cr.lastReviewSummary!.trim().isNotEmpty) ...[
            const SizedBox(height: 6),
            Text(
              cr.lastReviewSummary!.trim(),
              style: TextStyle(
                fontSize: 11,
                color: colors.foreground,
                height: 1.35,
              ),
            ),
          ],
          if (expanded) ...[
            const SizedBox(height: 8),
            Container(
              padding: const EdgeInsets.all(8),
              decoration: BoxDecoration(
                color: colors.background,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: colors.hairline),
              ),
              child: diff == null
                  ? Text(
                      'Loading diff…',
                      style: TextStyle(
                        fontSize: 11,
                        color: colors.mutedForeground,
                      ),
                    )
                  : Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        if (diff.files.isEmpty)
                          Text(
                            'No changed files reported.',
                            style: TextStyle(
                              fontSize: 11,
                              color: colors.mutedForeground,
                            ),
                          )
                        else
                          for (final f in diff.files.take(20))
                            Text(
                              '${f.kind.toUpperCase()}  ${f.path}',
                              style: AppTypography.monoStyle(
                                10.5,
                                color: colors.foreground,
                              ),
                            ),
                        if (diff.patch != null && diff.patch!.trim().isNotEmpty)
                          Padding(
                            padding: const EdgeInsets.only(top: 6),
                            child: ConstrainedBox(
                              constraints: const BoxConstraints(maxHeight: 160),
                              child: SingleChildScrollView(
                                child: SelectableText(
                                  diff.patch!,
                                  style: AppTypography.monoStyle(
                                    10,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                              ),
                            ),
                          ),
                      ],
                    ),
            ),
          ],
          const SizedBox(height: 8),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              FilledButton(
                key: Key('studio-needs-review-cr-apply-commit-${cr.id}'),
                onPressed: busy
                    ? null
                    : () => unawaited(
                        _runCrAction(
                          cr.id,
                          (c) => c.applyChangeRequest(
                            widget.projectId,
                            cr.id,
                            commit: true,
                          ),
                        ),
                      ),
                child: const Text('Apply & Commit'),
              ),
              OutlinedButton(
                key: Key('studio-needs-review-cr-apply-${cr.id}'),
                onPressed: busy
                    ? null
                    : () => unawaited(
                        _runCrAction(
                          cr.id,
                          (c) => c.applyChangeRequest(
                            widget.projectId,
                            cr.id,
                            commit: false,
                          ),
                        ),
                      ),
                child: const Text('Apply'),
              ),
              OutlinedButton(
                key: Key('studio-needs-review-cr-diff-${cr.id}'),
                onPressed: () => unawaited(_toggleDiff(cr.id)),
                child: Text(expanded ? 'Hide Diff' : 'Inspect Diff'),
              ),
              OutlinedButton(
                key: Key('studio-needs-review-cr-review-${cr.id}'),
                onPressed: busy
                    ? null
                    : () => unawaited(
                        _runCrAction(
                          cr.id,
                          (c) => c.triggerChangeRequestReview(
                            widget.projectId,
                            cr.id,
                          ),
                        ),
                      ),
                child: const Text('AI Review'),
              ),
              OutlinedButton(
                key: Key('studio-needs-review-cr-changes-${cr.id}'),
                onPressed: busy ? null : () => unawaited(_requestChanges(cr.id)),
                child: const Text('Request Changes'),
              ),
              if (widget.onOpenBoard != null)
                TextButton(
                  key: Key('studio-needs-review-cr-board-${cr.id}'),
                  onPressed: widget.onOpenBoard,
                  child: const Text('Open on Board'),
                ),
            ],
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (_needsReview.totalCount == 0 && _error == null) {
      return const SidebarEmptyState(
        icon: Icons.check_circle_outline,
        title: 'All caught up',
        description: 'Nothing needs your review right now.',
      );
    }
    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                'Needs Review (${_needsReview.totalCount})',
                style: TextStyle(
                  fontSize: 12,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            IconButton(
              tooltip: 'Refresh Needs Review',
              onPressed: widget.client == null ? null : () => unawaited(_load()),
              icon: const Icon(Icons.refresh, size: 15),
              constraints: const BoxConstraints.tightFor(width: 26, height: 26),
              padding: EdgeInsets.zero,
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(
            _error!,
            style: TextStyle(fontSize: 11, color: colors.destructive),
          ),
        ],
        const SizedBox(height: 8),
        for (final req in _needsReview.permissionRequests)
          Container(
            key: Key('studio-needs-review-perm-${req.id}'),
            margin: const EdgeInsets.only(bottom: 8),
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: colors.tintBorder(colors.info)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(
                  '${req.roleId} · ${req.kind.toUpperCase()} · ${req.target}',
                  style: const TextStyle(
                    fontSize: 11.5,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                if (req.reason.isNotEmpty) ...[
                  const SizedBox(height: 2),
                  Text(
                    req.reason,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 11,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
                const SizedBox(height: 6),
                Row(
                  children: [
                    FilledButton(
                      key: Key('studio-needs-review-perm-approve-${req.id}'),
                      onPressed: () => unawaited(_decidePermission(req, true)),
                      child: const Text('Approve & Apply'),
                    ),
                    const SizedBox(width: 6),
                    OutlinedButton(
                      key: Key('studio-needs-review-perm-deny-${req.id}'),
                      onPressed: () => unawaited(_decidePermission(req, false)),
                      child: const Text('Deny'),
                    ),
                  ],
                ),
              ],
            ),
          ),
        for (final item in _needsReview.approvals)
          Container(
            key: Key('studio-needs-review-approval-${item.requestId}'),
            margin: const EdgeInsets.only(bottom: 8),
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: colors.tintBorder(colors.warning)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(
                  '${item.roleId} · ${item.toolName}',
                  style: const TextStyle(
                    fontSize: 11.5,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const SizedBox(height: 2),
                Text(
                  item.summary,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11,
                    color: colors.mutedForeground,
                  ),
                ),
                const SizedBox(height: 6),
                Row(
                  children: [
                    FilledButton(
                      onPressed: () =>
                          unawaited(_decideApproval(item, 'accept')),
                      child: const Text('Allow'),
                    ),
                    const SizedBox(width: 6),
                    OutlinedButton(
                      onPressed: () =>
                          unawaited(_decideApproval(item, 'decline')),
                      child: const Text('Deny'),
                    ),
                  ],
                ),
              ],
            ),
          ),
        for (final q in _needsReview.questions)
          Container(
            key: Key('studio-needs-review-question-${q.requestId}'),
            margin: const EdgeInsets.only(bottom: 8),
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: colors.tintBorder(colors.accent)),
            ),
            child: Text(
              '${q.roleId}: ${q.questions.isNotEmpty ? q.questions.first.question : 'Question waiting'}',
              style: const TextStyle(fontSize: 11.5),
            ),
          ),
        for (final cr in _needsReview.changeRequests)
          _buildCrCard(context, colors, cr),
        if (_needsReview.changeRequests.isEmpty &&
            _needsReview.changeRequestsInReview.isNotEmpty)
          Text(
            '${_needsReview.changeRequestsInReview.length} change request(s) in review',
            style: TextStyle(fontSize: 11.5, color: colors.mutedForeground),
          ),
      ],
    );
  }
}
