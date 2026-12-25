import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/empty_state.dart';

class StudioReviewDrawerTab extends StatefulWidget {
  const StudioReviewDrawerTab({
    super.key,
    required this.client,
    required this.projectId,
    this.refreshRevision = 0,
    this.onNeedsReviewChanged,
  });

  final StudioApiClient? client;
  final String projectId;
  final int refreshRevision;
  final ValueChanged<StudioNeedsReviewInfo>? onNeedsReviewChanged;

  @override
  State<StudioReviewDrawerTab> createState() => _StudioReviewDrawerTabState();
}

class _StudioReviewDrawerTabState extends State<StudioReviewDrawerTab> {
  StudioNeedsReviewInfo _needsReview = const StudioNeedsReviewInfo();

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
      unawaited(_load());
    }
  }

  Future<void> _load() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final nr = await client.fetchNeedsReview(widget.projectId);
      if (!mounted) return;
      setState(() => _needsReview = nr);
      widget.onNeedsReviewChanged?.call(nr);
    } catch (_) {}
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

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (_needsReview.totalCount == 0) {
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
        if (_needsReview.changeRequestsInReview.isNotEmpty)
          Text(
            '${_needsReview.changeRequestsInReview.length} change request(s) in review',
            style: TextStyle(fontSize: 11.5, color: colors.mutedForeground),
          ),
      ],
    );
  }
}
