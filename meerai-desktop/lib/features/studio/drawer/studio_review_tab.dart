import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/network_policy_editor.dart'
    show
        extractSuggestedNetworkPatternsFromText,
        mergeNetworkAllowlistPatterns,
        showAddNetworkUrlDialog,
        suggestNetworkUrlPattern;
import '../../../ui/widgets/app_banner.dart';
import '../../../ui/widgets/approval_card.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/inline_diff_box.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../ui/widgets/question_prompt_card.dart';
import '../../../ui/widgets/review_card.dart';
import '../../../ui/widgets/segmented_control.dart';
import '../../../ui/widgets/status_badge.dart';
import '../viewports/studio_board_widgets.dart'
    show BackToInProgressDialog, RequestChangesDialog;

enum _StudioReviewFilter { all, changes, approvals, access, questions }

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
  _StudioReviewFilter _filter = _StudioReviewFilter.all;
  final Map<String, StudioCrDiffInfo> _loadedDiffs = {};
  final Set<String> _expandedDiffIds = {};
  final Set<String> _busyCrIds = {};
  String? _copiedCrId;
  String? _error;

  void _copyCrSummary(String crId, String text) {
    unawaited(Clipboard.setData(ClipboardData(text: text)));
    if (!mounted) return;
    setState(() => _copiedCrId = crId);
    Future<void>.delayed(const Duration(seconds: 2), () {
      if (mounted && _copiedCrId == crId) {
        setState(() => _copiedCrId = null);
      }
    });
  }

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
    bool approve, {
    String? target,
  }) async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.decidePermissionRequest(
        widget.projectId,
        item.id,
        approve: approve,
        target: target,
      );
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _addUrlPatternForCr(
    StudioNeedsReviewChangeRequestInfo cr,
    String summary,
  ) async {
    final client = widget.client;
    if (client == null || _busyCrIds.contains(cr.id)) return;
    final pendingNet = _needsReview.permissionRequests
        .where((p) => p.kind == 'network')
        .toList(growable: false);
    final suggested = <String>[];
    for (final p in pendingNet) {
      final pat = suggestNetworkUrlPattern(p.target);
      if (pat.isNotEmpty && !suggested.contains(pat)) suggested.add(pat);
    }
    for (final pat in extractSuggestedNetworkPatternsFromText(summary)) {
      if (!suggested.contains(pat)) suggested.add(pat);
    }
    final result = await showAddNetworkUrlDialog(
      context,
      initialPatterns: suggested.join('\n'),
      showResumeOption: true,
    );
    if (result == null || result.patterns.isEmpty || !mounted) return;
    await _runCrAction(cr.id, (c) async {
      final policy = await c.getProjectNetworkPolicy(widget.projectId);
      final nextMode = policy.mode == 'deny' ? 'allowlist' : policy.mode;
      final merged = mergeNetworkAllowlistPatterns(
        policy.allowlist,
        result.patterns,
      );
      await c.updateProjectNetworkPolicy(
        widget.projectId,
        mode: nextMode,
        allowlist: merged,
      );
      for (final p in pendingNet) {
        final pat = suggestNetworkUrlPattern(p.target);
        if (result.patterns.contains(pat) ||
            result.patterns.contains(p.target)) {
          await c.decidePermissionRequest(
            widget.projectId,
            p.id,
            approve: true,
            target: result.patterns.contains(pat) ? pat : p.target,
          );
        }
      }
      if (result.resumeAfterAdd) {
        await c.continueChangeRequest(
          widget.projectId,
          cr.id,
          prompt:
              'Added URL pattern(s) to network allowlist: ${result.patterns.join(', ')}',
        );
      }
    });
  }

  Future<void> _decideApproval(
    StudioNeedsReviewApprovalInfo item,
    String decision, {
    String? scope,
    String? reason,
  }) async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.approveSession(
        widget.projectId,
        item.sessionId,
        requestId: item.requestId,
        decision: decision,
        scope: scope,
        reason: reason,
      );
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _answerQuestion(
    StudioNeedsReviewQuestionInfo item,
    List<Map<String, dynamic>> answers, {
    bool cancel = false,
  }) async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.answerSessionQuestion(
        widget.projectId,
        item.sessionId,
        requestId: item.requestId,
        answers: answers
            .map(
              (a) => StudioQuestionAnswerItem(
                header: (a['header'] as String?) ?? '',
                selected: (a['selected'] as List?)?.cast<String>() ?? const [],
              ),
            )
            .toList(growable: false),
        cancel: cancel,
      );
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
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

  Future<void> _backToInProgress(String crId) async {
    final note = await showDialog<String>(
      context: context,
      builder: (_) => const BackToInProgressDialog(),
    );
    if (note == null || !mounted) return;
    await _runCrAction(
      crId,
      (client) => client.continueChangeRequest(
        widget.projectId,
        crId,
        prompt: note.isEmpty ? null : note,
      ),
    );
  }

  bool _looksLikeNetworkBlock(String summary) {
    final lower = summary.toLowerCase();
    return const [
      'network',
      'allowlist',
      'url pattern',
      'blocked host',
      'http://',
      'https://',
    ].any(lower.contains);
  }

  (String, AppTone) _verdictBadge(StudioNeedsReviewChangeRequestInfo cr) {
    if (cr.reviewerRunning) {
      return ('AI Reviewing', AppTone.info);
    }
    if (cr.attentionReason == 'interrupted') {
      return ('Interrupted', AppTone.warning);
    }
    if (cr.attentionReason == 'apply_failed') {
      return ('Apply Conflict', AppTone.destructive);
    }
    return switch (cr.lastReviewVerdict) {
      'approved' => ('AI Approved', AppTone.success),
      'changes_requested' => ('Changes Requested', AppTone.warning),
      'escalated' => ('Escalated', AppTone.destructive),
      _ => ('In Review', AppTone.primary),
    };
  }

  Widget _buildCrDiffBody(AppColors colors, StudioCrDiffInfo? diff) {
    return Container(
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(
        color: colors.background.withValues(alpha: 0.65),
        borderRadius: AppRadii.radiusSm,
        border: Border.all(color: colors.hairline),
      ),
      child: diff == null
          ? Text(
              'Loading diff…',
              style: AppTypography.caption(colors.mutedForeground),
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (diff.files.isEmpty)
                  Text(
                    'No changed files reported.',
                    style: AppTypography.caption(colors.mutedForeground),
                  )
                else
                  for (final f in diff.files.take(20))
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 1),
                      child: Text(
                        '${f.kind.toUpperCase()}  ${f.path}',
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.foreground,
                        ),
                      ),
                    ),
                if (diff.patch != null && diff.patch!.trim().isNotEmpty) ...[
                  const SizedBox(height: 8),
                  InlineDiffBox(
                    lines: diff.patch!.split('\n'),
                    maxHeight: 180,
                    fontSize: 12.5,
                  ),
                ],
              ],
            ),
    );
  }

  Widget _buildMoreTrigger(AppColors colors, bool enabled) {
    final fg = enabled ? colors.foreground : colors.mutedForeground;
    return Container(
      height: 30,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            'More',
            style: TextStyle(
              fontSize: 13.5,
              fontWeight: FontWeight.w500,
              color: fg,
            ),
          ),
          const SizedBox(width: 2),
          Icon(Icons.expand_more, size: 15, color: fg),
        ],
      ),
    );
  }

  Widget _buildCrCard(AppColors colors, StudioNeedsReviewChangeRequestInfo cr) {
    final (badgeLabel, tone) = _verdictBadge(cr);
    final busy = _busyCrIds.contains(cr.id) || cr.reviewerRunning;
    final expanded = _expandedDiffIds.contains(cr.id);
    final diff = _loadedDiffs[cr.id];
    final heading = cr.issueKey.isNotEmpty
        ? '${cr.issueKey} · ${cr.title}'
        : cr.title;
    final summary = cr.reviewerRunning
        ? ''
        : (cr.lastReviewSummary?.trim() ?? '');
    final isWorktree = cr.executionMode == 'git_worktree';
    final modeLabel = switch (cr.executionMode) {
      'git_worktree' => 'Git Worktree',
      'checkpoint_direct' => 'Checkpoint',
      _ => 'Auto',
    };
    final commitLabel = isWorktree ? 'Apply & Commit' : 'Commit';
    final doneNoCommitLabel = isWorktree
        ? 'Apply (No Commit)'
        : 'Mark Done (No Commit)';
    final isInterrupted =
        !cr.reviewerRunning && cr.attentionReason == 'interrupted';
    final effectiveSummary = summary.isNotEmpty
        ? summary
        : (isInterrupted
              ? 'Stopped while AI review was running. Click Continue to resume from the preserved session.'
              : '');
    final isApplyFailed = cr.attentionReason == 'apply_failed';
    final needsFixes =
        !isInterrupted &&
        !isApplyFailed &&
        (cr.lastReviewVerdict == 'escalated' ||
            cr.lastReviewVerdict == 'changes_requested');
    final isApproved = cr.lastReviewVerdict == 'approved';
    final hasNetworkEvidence =
        _needsReview.permissionRequests.any((p) => p.kind == 'network') ||
        extractSuggestedNetworkPatternsFromText(summary).isNotEmpty ||
        _looksLikeNetworkBlock(summary);
    final hasBody = effectiveSummary.isNotEmpty || expanded;

    final actions = <ReviewCardAction>[];
    final moreItems = <MenuItem<String>>[];

    final diffAction = ReviewCardAction(
      key: Key('studio-needs-review-cr-diff-${cr.id}'),
      label: expanded ? 'Hide Diff' : 'Inspect Diff',
      style: ReviewCardActionStyle.secondary,
      allowWhileBusy: true,
      onPressed: () => unawaited(_toggleDiff(cr.id)),
    );

    if (isInterrupted) {
      actions.add(
        ReviewCardAction(
          key: Key('studio-needs-review-cr-continue-${cr.id}'),
          label: 'Continue',
          style: ReviewCardActionStyle.primary,
          onPressed: () => unawaited(
            _runCrAction(
              cr.id,
              (c) => c.continueChangeRequest(widget.projectId, cr.id),
            ),
          ),
        ),
      );
      actions.add(diffAction);
      moreItems.addAll([
        MenuItem(
          value: 'commit',
          label: commitLabel,
          icon: Icons.commit,
          itemKey: Key('studio-needs-review-cr-apply-commit-${cr.id}'),
        ),
        MenuItem(
          value: 'apply_only',
          label: doneNoCommitLabel,
          icon: Icons.check,
          itemKey: Key('studio-needs-review-cr-apply-${cr.id}'),
        ),
        MenuItem(
          value: 'request_changes',
          label: 'Request Changes',
          icon: Icons.rate_review_outlined,
          itemKey: Key('studio-needs-review-cr-changes-${cr.id}'),
        ),
      ]);
    } else if (isApplyFailed) {
      actions.add(
        ReviewCardAction(
          key: Key('studio-needs-review-cr-apply-commit-${cr.id}'),
          label: commitLabel,
          style: ReviewCardActionStyle.primary,
          onPressed: () => unawaited(
            _runCrAction(
              cr.id,
              (c) =>
                  c.applyChangeRequest(widget.projectId, cr.id, commit: true),
            ),
          ),
        ),
      );
      actions.add(diffAction);
      moreItems.addAll([
        MenuItem(
          value: 'apply_only',
          label: doneNoCommitLabel,
          icon: Icons.check,
          itemKey: Key('studio-needs-review-cr-apply-${cr.id}'),
        ),
        MenuItem(
          value: 'back_in_progress',
          label: 'Back to In Progress',
          icon: Icons.replay,
          itemKey: Key('studio-needs-review-cr-back-in-progress-${cr.id}'),
        ),
        MenuItem(
          value: 'ai_review',
          label: 'Re-run AI Review',
          icon: Icons.auto_awesome_outlined,
          itemKey: Key('studio-needs-review-cr-review-${cr.id}'),
        ),
      ]);
    } else if (needsFixes) {
      actions.add(
        ReviewCardAction(
          key: Key('studio-needs-review-cr-back-in-progress-${cr.id}'),
          label: 'Back to In Progress',
          style: ReviewCardActionStyle.primary,
          onPressed: () => unawaited(_backToInProgress(cr.id)),
        ),
      );
      if (cr.lastReviewVerdict == 'escalated' && hasNetworkEvidence) {
        actions.add(
          ReviewCardAction(
            key: Key('studio-needs-review-cr-add-url-${cr.id}'),
            label: 'Add URL pattern',
            icon: Icons.public_outlined,
            style: ReviewCardActionStyle.secondary,
            onPressed: () => unawaited(_addUrlPatternForCr(cr, summary)),
          ),
        );
      }
      actions.add(diffAction);
      moreItems.addAll([
        MenuItem(
          value: 'commit',
          label: commitLabel,
          icon: Icons.commit,
          itemKey: Key('studio-needs-review-cr-apply-commit-${cr.id}'),
        ),
        MenuItem(
          value: 'apply_only',
          label: doneNoCommitLabel,
          icon: Icons.check,
          itemKey: Key('studio-needs-review-cr-apply-${cr.id}'),
        ),
        MenuItem(
          value: 'ai_review',
          label: 'Re-run AI Review',
          icon: Icons.auto_awesome_outlined,
          itemKey: Key('studio-needs-review-cr-review-${cr.id}'),
        ),
      ]);
    } else if (isApproved) {
      actions.add(
        ReviewCardAction(
          key: Key('studio-needs-review-cr-apply-commit-${cr.id}'),
          label: commitLabel,
          style: ReviewCardActionStyle.primary,
          onPressed: () => unawaited(
            _runCrAction(
              cr.id,
              (c) =>
                  c.applyChangeRequest(widget.projectId, cr.id, commit: true),
            ),
          ),
        ),
      );
      actions.add(diffAction);
      actions.add(
        ReviewCardAction(
          key: Key('studio-needs-review-cr-changes-${cr.id}'),
          label: 'Request Changes',
          style: ReviewCardActionStyle.secondary,
          onPressed: () => unawaited(_requestChanges(cr.id)),
        ),
      );
      moreItems.addAll([
        MenuItem(
          value: 'apply_only',
          label: doneNoCommitLabel,
          icon: Icons.check,
          itemKey: Key('studio-needs-review-cr-apply-${cr.id}'),
        ),
        MenuItem(
          value: 'ai_review',
          label: 'Re-run AI Review',
          icon: Icons.auto_awesome_outlined,
          itemKey: Key('studio-needs-review-cr-review-${cr.id}'),
        ),
      ]);
    } else {
      actions.add(
        ReviewCardAction(
          key: Key('studio-needs-review-cr-apply-commit-${cr.id}'),
          label: commitLabel,
          style: ReviewCardActionStyle.primary,
          onPressed: () => unawaited(
            _runCrAction(
              cr.id,
              (c) =>
                  c.applyChangeRequest(widget.projectId, cr.id, commit: true),
            ),
          ),
        ),
      );
      actions.add(
        ReviewCardAction(
          key: Key('studio-needs-review-cr-review-${cr.id}'),
          label: 'AI Review',
          style: ReviewCardActionStyle.secondary,
          onPressed: () => unawaited(
            _runCrAction(
              cr.id,
              (c) => c.triggerChangeRequestReview(widget.projectId, cr.id),
            ),
          ),
        ),
      );
      actions.add(diffAction);
      moreItems.addAll([
        MenuItem(
          value: 'apply_only',
          label: doneNoCommitLabel,
          icon: Icons.check,
          itemKey: Key('studio-needs-review-cr-apply-${cr.id}'),
        ),
        MenuItem(
          value: 'request_changes',
          label: 'Request Changes',
          icon: Icons.rate_review_outlined,
          itemKey: Key('studio-needs-review-cr-changes-${cr.id}'),
        ),
      ]);
    }

    final trailingActions = <Widget>[
      if (moreItems.isNotEmpty)
        PopupMenu<String>(
          key: Key('studio-needs-review-cr-more-${cr.id}'),
          enabled: !busy,
          tooltip: 'More actions',
          borderRadius: AppRadii.radiusMd,
          items: moreItems,
          onSelected: (choice) {
            switch (choice) {
              case 'commit':
                unawaited(
                  _runCrAction(
                    cr.id,
                    (c) => c.applyChangeRequest(
                      widget.projectId,
                      cr.id,
                      commit: true,
                    ),
                  ),
                );
              case 'apply_only':
                unawaited(
                  _runCrAction(
                    cr.id,
                    (c) => c.applyChangeRequest(
                      widget.projectId,
                      cr.id,
                      commit: false,
                    ),
                  ),
                );
              case 'ai_review':
                unawaited(
                  _runCrAction(
                    cr.id,
                    (c) =>
                        c.triggerChangeRequestReview(widget.projectId, cr.id),
                  ),
                );
              case 'request_changes':
                unawaited(_requestChanges(cr.id));
              case 'back_in_progress':
                unawaited(_backToInProgress(cr.id));
            }
          },
          child: _buildMoreTrigger(colors, !busy),
        ),
      if (summary.isNotEmpty)
        IconButton(
          key: Key('studio-needs-review-cr-copy-${cr.id}'),
          tooltip: _copiedCrId == cr.id ? 'Copied' : 'Copy summary',
          visualDensity: VisualDensity.compact,
          constraints: const BoxConstraints.tightFor(width: 28, height: 28),
          padding: EdgeInsets.zero,
          onPressed: () => _copyCrSummary(cr.id, summary),
          icon: Icon(
            _copiedCrId == cr.id ? Icons.check : Icons.copy_outlined,
            size: 14.5,
            color: _copiedCrId == cr.id
                ? colors.success
                : colors.mutedForeground,
          ),
        ),
      if (widget.onOpenBoard != null)
        TextButton(
          key: Key('studio-needs-review-cr-board-${cr.id}'),
          style: AppButtonStyles.compactText(context),
          onPressed: widget.onOpenBoard,
          child: const Text('Open on Board'),
        ),
    ];

    return Padding(
      padding: const EdgeInsets.only(bottom: AppSpacing.sm),
      child: ReviewCard(
        cardKey: Key('studio-needs-review-cr-${cr.id}'),
        tone: tone,
        icon: isInterrupted
            ? Icons.pause_circle_outline
            : (cr.lastReviewVerdict == 'approved'
                  ? Icons.verified_outlined
                  : Icons.difference_outlined),
        busy: busy,
        title: heading,
        subtitle:
            '${cr.filesChanged} file(s) · ${cr.subtasksCompleted}/${cr.subtasksTotal} subtasks'
            '${cr.reviewRound > 0 ? ' · Round ${cr.reviewRound}/${cr.maxReviewRounds}' : ''}'
            ' · $modeLabel',
        headerTrailing: StatusBadge(
          label: badgeLabel,
          tone: tone,
          pulse: cr.reviewerRunning,
        ),
        body: hasBody
            ? Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (effectiveSummary.isNotEmpty)
                    Text(
                      effectiveSummary,
                      style: AppTypography.bodySecondary(colors.foreground),
                    ),
                  if (expanded) ...[
                    if (effectiveSummary.isNotEmpty) const SizedBox(height: 8),
                    _buildCrDiffBody(colors, diff),
                  ],
                ],
              )
            : null,
        actions: actions,
        trailingActions: trailingActions,
      ),
    );
  }

  Widget _buildPermissionCard(StudioPermissionRequestInfo req) {
    final isNetwork = req.kind == 'network';
    final suggestedPattern = isNetwork
        ? suggestNetworkUrlPattern(req.target)
        : '';
    final (title, approveLabel) = switch (req.kind) {
      'network' => ('Allow URL pattern: $suggestedPattern', 'Add URL pattern'),
      'mcp' => ('Trust & enable MCP: ${req.target}', 'Trust & Enable'),
      'hooks' => ('Trust project hooks: ${req.target}', 'Trust Hooks'),
      'binary' => ('Install binary: ${req.target}', 'Install'),
      _ => (
        req.target.isNotEmpty ? req.target : '${req.kind} permission',
        'Approve & Apply',
      ),
    };
    return Padding(
      padding: const EdgeInsets.only(bottom: AppSpacing.sm),
      child: PermissionReviewCard(
        cardKey: Key('studio-needs-review-perm-${req.id}'),
        approveKey: Key('studio-needs-review-perm-approve-${req.id}'),
        denyKey: Key('studio-needs-review-perm-deny-${req.id}'),
        tone: AppTone.info,
        kind: req.kind,
        title: title,
        kindBadge: req.kind.toUpperCase(),
        actorLabel: req.roleId,
        reason: req.reason,
        approveLabel: approveLabel,
        denyLabel: 'Deny',
        editableTarget: isNetwork ? suggestedPattern : null,
        editableTargetLabel: isNetwork ? 'URL pattern to whitelist' : null,
        onApproveWithTarget: isNetwork
            ? (pattern) => _decidePermission(req, true, target: pattern)
            : null,
        onApprove: () => _decidePermission(req, true),
        onDeny: () => _decidePermission(req, false),
      ),
    );
  }

  Widget _buildApprovalCard(StudioNeedsReviewApprovalInfo item) {
    final outsidePath = extractOutsideWorkspacePath(item.summary);
    return Padding(
      padding: const EdgeInsets.only(bottom: AppSpacing.sm),
      child: SessionToolApprovalCard(
        keys: SessionApprovalKeys(
          cardKey: Key('studio-needs-review-approval-${item.requestId}'),
          onceKey: Key('studio-needs-review-approval-once-${item.requestId}'),
          turnKey: Key('studio-needs-review-approval-turn-${item.requestId}'),
          sessionKey: Key(
            'studio-needs-review-approval-session-${item.requestId}',
          ),
          denyKey: Key('studio-needs-review-approval-deny-${item.requestId}'),
          reasonKey: Key(
            'studio-needs-review-approval-reason-${item.requestId}',
          ),
          denyInputKey: const Key('studio-review-deny-reason-input'),
          denySubmitKey: const Key('studio-review-deny-reason-submit'),
        ),
        title: item.toolName,
        detail: item.summary,
        effect: item.effect,
        headerTrailing: StatusBadge(label: item.roleId, tone: AppTone.neutral),
        extraDenyPresets: [
          DenyReasonPreset(
            label: 'Escalate instead',
            reason: outsidePath != null
                ? 'Do not access $outsidePath. Stay inside the workspace and call studio-escalate for operator-only settings.'
                : 'Do not run this action. Call studio-escalate for operator-only settings.',
          ),
        ],
        onAllowOnce: () => _decideApproval(item, 'accept'),
        onAllowTurn: () => _decideApproval(item, 'accept', scope: 'turn'),
        onAllowSession: () =>
            _decideApproval(item, 'accept_for_session', scope: 'session'),
        onDecline: () => _decideApproval(item, 'decline'),
        onDeclineWithReason: (reason) =>
            _decideApproval(item, 'decline_with_reason', reason: reason),
        onCancelTurn: null,
      ),
    );
  }

  Widget _buildQuestionCard(StudioNeedsReviewQuestionInfo q) {
    final specs = q.questions.isNotEmpty
        ? [
            for (final p in q.questions)
              QuestionPromptSpec(
                header: p.header,
                question: p.question,
                multiSelect: p.multiSelect,
                inputKey: Key(
                  'studio-needs-review-question-input-${q.requestId}-${p.header}',
                ),
                options: [
                  for (final o in p.options)
                    QuestionOptionSpec(
                      label: o.label,
                      description: o.description.isEmpty ? null : o.description,
                    ),
                ],
              ),
          ]
        : [
            QuestionPromptSpec(
              header: q.roleId,
              question: 'Question waiting',
              inputKey: Key(
                'studio-needs-review-question-input-${q.requestId}',
              ),
            ),
          ];

    return Padding(
      padding: const EdgeInsets.only(bottom: AppSpacing.sm),
      child: InteractiveQuestionCard(
        cardKey: Key('studio-needs-review-question-${q.requestId}'),
        title: 'Worker needs input',
        headerTrailing: StatusBadge(label: q.roleId, tone: AppTone.neutral),
        submitLabel: 'Submit answer',
        submitKey: Key('studio-needs-review-question-submit-${q.requestId}'),
        cancelKey: Key('studio-needs-review-question-cancel-${q.requestId}'),
        questions: specs,
        onSubmit: (answers) => _answerQuestion(q, answers),
        onCancel: () => _answerQuestion(q, const [], cancel: true),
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

    final showChanges =
        _filter == _StudioReviewFilter.all ||
        _filter == _StudioReviewFilter.changes;
    final showApprovals =
        _filter == _StudioReviewFilter.all ||
        _filter == _StudioReviewFilter.approvals;
    final showAccess =
        _filter == _StudioReviewFilter.all ||
        _filter == _StudioReviewFilter.access;
    final showQuestions =
        _filter == _StudioReviewFilter.all ||
        _filter == _StudioReviewFilter.questions;

    final crCount = _needsReview.changeRequests.isNotEmpty
        ? _needsReview.changeRequests.length
        : _needsReview.changeRequestsInReview.length;
    final visibleCount =
        (showChanges ? crCount : 0) +
        (showApprovals ? _needsReview.approvals.length : 0) +
        (showAccess ? _needsReview.permissionRequests.length : 0) +
        (showQuestions ? _needsReview.questions.length : 0);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  'Needs Review (${_needsReview.totalCount})',
                  style: TextStyle(
                    fontSize: 13.5,
                    fontWeight: FontWeight.w600,
                    color: colors.foregroundStrong,
                  ),
                ),
              ),
              IconButton(
                tooltip: 'Refresh Needs Review',
                onPressed: widget.client == null
                    ? null
                    : () => unawaited(_load()),
                icon: const Icon(Icons.refresh, size: 15),
                constraints: const BoxConstraints.tightFor(
                  width: 26,
                  height: 26,
                ),
                padding: EdgeInsets.zero,
              ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 4, 12, 4),
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: SegmentedControl<_StudioReviewFilter>(
              key: const Key('studio-review-filter'),
              value: _filter,
              onChanged: (next) => setState(() => _filter = next),
              options: const [
                SegmentOption(value: _StudioReviewFilter.all, label: 'All'),
                SegmentOption(
                  value: _StudioReviewFilter.changes,
                  label: 'Changes',
                ),
                SegmentOption(
                  value: _StudioReviewFilter.approvals,
                  label: 'Approvals',
                ),
                SegmentOption(
                  value: _StudioReviewFilter.access,
                  label: 'Access',
                ),
                SegmentOption(
                  value: _StudioReviewFilter.questions,
                  label: 'Questions',
                ),
              ],
            ),
          ),
        ),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(AppSpacing.md),
            children: [
              if (_error != null) ...[
                AppBanner(
                  message: _error!,
                  tone: AppTone.destructive,
                  trailing: IconButton(
                    tooltip: 'Dismiss',
                    icon: const Icon(Icons.close, size: 14),
                    constraints: const BoxConstraints.tightFor(
                      width: 24,
                      height: 24,
                    ),
                    padding: EdgeInsets.zero,
                    onPressed: () => setState(() => _error = null),
                  ),
                ),
                const SizedBox(height: AppSpacing.sm),
              ],
              if (visibleCount == 0 && _needsReview.totalCount > 0)
                const SidebarEmptyState(
                  expand: false,
                  icon: Icons.check_circle_outline,
                  title: 'All caught up',
                  description: 'Nothing needs your review in this category.',
                ),
              if (showAccess)
                for (final req in _needsReview.permissionRequests)
                  _buildPermissionCard(req),
              if (showApprovals)
                for (final item in _needsReview.approvals)
                  _buildApprovalCard(item),
              if (showQuestions)
                for (final q in _needsReview.questions) _buildQuestionCard(q),
              if (showChanges) ...[
                for (final cr in _needsReview.changeRequests)
                  _buildCrCard(colors, cr),
                if (_needsReview.changeRequests.isEmpty &&
                    _needsReview.changeRequestsInReview.isNotEmpty)
                  ReviewCard(
                    tone: AppTone.primary,
                    icon: Icons.difference_outlined,
                    title:
                        '${_needsReview.changeRequestsInReview.length} change request(s) in review',
                    actions: [
                      if (widget.onOpenBoard != null)
                        ReviewCardAction(
                          label: 'Open on Board',
                          style: ReviewCardActionStyle.text,
                          onPressed: widget.onOpenBoard,
                        ),
                    ],
                  ),
              ],
            ],
          ),
        ),
      ],
    );
  }
}
