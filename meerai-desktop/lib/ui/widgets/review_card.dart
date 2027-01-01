import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_selection_area.dart';
import 'status_badge.dart';

enum ReviewCardActionStyle { primary, secondary, destructive, text }

class ReviewCardAction {
  const ReviewCardAction({
    this.key,
    required this.label,
    required this.style,
    this.icon,
    required this.onPressed,
    this.allowWhileBusy = false,
  });

  final Key? key;
  final String label;
  final ReviewCardActionStyle style;
  final IconData? icon;
  final VoidCallback? onPressed;
  final bool allowWhileBusy;
}

class ReviewCard extends StatelessWidget {
  const ReviewCard({
    super.key,
    this.cardKey,
    this.tone = AppTone.warning,
    this.icon,
    this.busy = false,
    this.title,
    this.subtitle,
    this.headerTrailing,
    this.metaBadges = const [],
    this.detail,
    this.body,
    this.actions = const [],
    this.trailingActions = const [],
    this.footer,
  });

  final Key? cardKey;
  final AppTone tone;
  final IconData? icon;
  final bool busy;
  final String? title;
  final String? subtitle;
  final Widget? headerTrailing;
  final List<Widget> metaBadges;
  final String? detail;
  final Widget? body;
  final List<ReviewCardAction> actions;
  final List<Widget> trailingActions;
  final Widget? footer;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final (accent, _) = colors.toneColors(tone);
    final isNeutral = tone == AppTone.neutral;
    final hasTitle = title != null && title!.isNotEmpty;
    final hasSubtitle = subtitle != null && subtitle!.isNotEmpty;
    final hasHeader = hasTitle || hasSubtitle || headerTrailing != null;
    final hasDetail = detail != null && detail!.isNotEmpty;
    final children = <Widget>[];

    if (hasHeader) {
      children.add(
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (icon != null) ...[
              Container(
                width: 24,
                height: 24,
                decoration: BoxDecoration(
                  color: accent.withValues(
                    alpha: colors.brightness == Brightness.dark ? 0.16 : 0.12,
                  ),
                  borderRadius: AppRadii.radiusSm,
                ),
                alignment: Alignment.center,
                child: Icon(
                  icon,
                  size: 14.5,
                  color: isNeutral
                      ? colors.mutedForeground
                      : colors.toneTextColor(tone),
                ),
              ),
              const SizedBox(width: 8),
            ],
            Expanded(
              child: AppSelectionArea(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (hasTitle)
                      Text(
                        title!,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13.5,
                          height: 1.3,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                    if (hasSubtitle) ...[
                      if (hasTitle) const SizedBox(height: 2),
                      Text(
                        subtitle!,
                        style: AppTypography.bodySecondary(
                          colors.mutedForeground,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
            if (headerTrailing != null) ...[
              const SizedBox(width: 8),
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 180),
                child: headerTrailing!,
              ),
            ],
          ],
        ),
      );
    }

    if (metaBadges.isNotEmpty) {
      if (children.isNotEmpty) children.add(const SizedBox(height: 8));
      children.add(Wrap(spacing: 6, runSpacing: 6, children: metaBadges));
    }

    if (hasDetail) {
      if (children.isNotEmpty) children.add(const SizedBox(height: 8));
      children.add(
        Container(
          width: double.infinity,
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
          decoration: BoxDecoration(
            color: colors.background.withValues(alpha: 0.65),
            borderRadius: AppRadii.radiusSm,
            border: Border.all(color: colors.hairline),
          ),
          child: SelectableText(
            detail!,
            style: AppTypography.monoStyle(13.5, color: colors.foreground),
          ),
        ),
      );
    }

    if (body != null) {
      if (children.isNotEmpty) children.add(const SizedBox(height: 8));
      children.add(AppSelectionArea(child: body!));
    }

    if (actions.isNotEmpty || trailingActions.isNotEmpty) {
      if (children.isNotEmpty) children.add(const SizedBox(height: 10));
      children.add(
        Wrap(
          spacing: 6,
          runSpacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            for (final action in actions) _buildAction(context, action),
            ...trailingActions,
          ],
        ),
      );
    }

    if (footer != null) {
      if (children.isNotEmpty) children.add(const SizedBox(height: 10));
      children.add(footer!);
    }

    return Container(
      key: cardKey,
      decoration: BoxDecoration(
        color: isNeutral ? colors.card : colors.tintFill(accent),
        borderRadius: AppRadii.radiusLg,
        border: Border.all(
          color: isNeutral ? colors.border : colors.tintBorder(accent),
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Stack(
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(
              AppSpacing.md + 5,
              AppSpacing.md + 2,
              AppSpacing.md + 2,
              AppSpacing.md + 2,
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: children,
            ),
          ),
          Positioned(
            left: 0,
            top: 0,
            bottom: 0,
            width: 3,
            child: ColoredBox(color: accent),
          ),
        ],
      ),
    );
  }

  Widget _buildAction(BuildContext context, ReviewCardAction action) {
    final enabled =
        action.onPressed != null && (!busy || action.allowWhileBusy);
    final callback = enabled ? action.onPressed : null;
    final label = Text(action.label);
    final iconWidget = action.icon != null ? Icon(action.icon, size: 14) : null;

    return switch (action.style) {
      ReviewCardActionStyle.primary =>
        iconWidget != null
            ? FilledButton.icon(
                key: action.key,
                style: AppButtonStyles.compactFilled(context),
                onPressed: callback,
                icon: iconWidget,
                label: label,
              )
            : FilledButton(
                key: action.key,
                style: AppButtonStyles.compactFilled(context),
                onPressed: callback,
                child: label,
              ),
      ReviewCardActionStyle.secondary =>
        iconWidget != null
            ? OutlinedButton.icon(
                key: action.key,
                style: AppButtonStyles.compactOutlined(context),
                onPressed: callback,
                icon: iconWidget,
                label: label,
              )
            : OutlinedButton(
                key: action.key,
                style: AppButtonStyles.compactOutlined(context),
                onPressed: callback,
                child: label,
              ),
      ReviewCardActionStyle.destructive =>
        iconWidget != null
            ? OutlinedButton.icon(
                key: action.key,
                style: AppButtonStyles.compactDestructive(context),
                onPressed: callback,
                icon: iconWidget,
                label: label,
              )
            : OutlinedButton(
                key: action.key,
                style: AppButtonStyles.compactDestructive(context),
                onPressed: callback,
                child: label,
              ),
      ReviewCardActionStyle.text =>
        iconWidget != null
            ? TextButton.icon(
                key: action.key,
                style: AppButtonStyles.compactText(context),
                onPressed: callback,
                icon: iconWidget,
                label: label,
              )
            : TextButton(
                key: action.key,
                style: AppButtonStyles.compactText(context),
                onPressed: callback,
                child: label,
              ),
    };
  }
}

class PermissionReviewCard extends StatefulWidget {
  const PermissionReviewCard({
    super.key,
    this.cardKey,
    this.approveKey,
    this.denyKey,
    this.tone = AppTone.warning,
    this.kind = 'network',
    required this.title,
    this.detail,
    this.reason,
    this.actorLabel,
    this.kindBadge,
    this.approveLabel = 'Allow',
    this.busyApproveLabel,
    this.denyLabel = 'Deny',
    this.editableTarget,
    this.editableTargetLabel,
    this.editableTargetHint,
    this.onApproveWithTarget,
    required this.onApprove,
    required this.onDeny,
  });

  final Key? cardKey;
  final Key? approveKey;
  final Key? denyKey;
  final AppTone tone;
  final String kind;
  final String title;
  final String? detail;
  final String? reason;
  final String? actorLabel;
  final String? kindBadge;
  final String approveLabel;
  final String? busyApproveLabel;
  final String denyLabel;
  final String? editableTarget;
  final String? editableTargetLabel;
  final String? editableTargetHint;
  final Future<void> Function(String target)? onApproveWithTarget;
  final Future<void> Function() onApprove;
  final Future<void> Function() onDeny;

  @override
  State<PermissionReviewCard> createState() => _PermissionReviewCardState();
}

class _PermissionReviewCardState extends State<PermissionReviewCard> {
  bool _busy = false;
  bool _approving = false;
  TextEditingController? _targetCtrl;

  bool get _usesEditableTarget =>
      widget.editableTarget != null && widget.onApproveWithTarget != null;

  @override
  void initState() {
    super.initState();
    if (_usesEditableTarget) {
      _targetCtrl = TextEditingController(text: widget.editableTarget);
    }
  }

  @override
  void didUpdateWidget(covariant PermissionReviewCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_usesEditableTarget) {
      if (_targetCtrl == null) {
        _targetCtrl = TextEditingController(text: widget.editableTarget);
      } else if (oldWidget.editableTarget != widget.editableTarget &&
          _targetCtrl!.text == (oldWidget.editableTarget ?? '')) {
        _targetCtrl!.text = widget.editableTarget!;
      }
    } else if (_targetCtrl != null) {
      _targetCtrl!.dispose();
      _targetCtrl = null;
    }
  }

  @override
  void dispose() {
    _targetCtrl?.dispose();
    super.dispose();
  }

  Future<void> _run(
    Future<void> Function() fn, {
    required bool approving,
  }) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _approving = approving;
    });
    try {
      await fn();
    } finally {
      if (mounted) {
        setState(() {
          _busy = false;
          _approving = false;
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final icon = switch (widget.kind) {
      'binary' => Icons.download_outlined,
      'network' => Icons.public_outlined,
      _ => Icons.shield_outlined,
    };
    final actorLabel = widget.actorLabel;
    final kindBadge = widget.kindBadge;
    final reason = widget.reason;
    final targetText = _targetCtrl?.text.trim() ?? '';
    final canApprove = !_usesEditableTarget || targetText.isNotEmpty;

    return ReviewCard(
      cardKey: widget.cardKey,
      tone: widget.tone,
      icon: icon,
      busy: _busy,
      title: widget.title,
      subtitle: (reason != null && reason.isNotEmpty) ? reason : null,
      headerTrailing: (actorLabel != null && actorLabel.isNotEmpty)
          ? StatusBadge(label: actorLabel, tone: AppTone.neutral)
          : null,
      metaBadges: [
        if (kindBadge != null && kindBadge.isNotEmpty)
          StatusBadge(label: kindBadge, tone: widget.tone),
      ],
      detail: widget.detail,
      body: _usesEditableTarget
          ? Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(
                  widget.editableTargetLabel ?? 'URL pattern',
                  style: AppTypography.caption(colors.mutedForeground),
                ),
                const SizedBox(height: 4),
                TextField(
                  controller: _targetCtrl,
                  onChanged: (_) => setState(() {}),
                  style: AppTypography.monoStyle(13.0),
                  decoration: InputDecoration(
                    hintText: widget.editableTargetHint ?? '*.example.com',
                  ),
                ),
              ],
            )
          : null,
      actions: [
        ReviewCardAction(
          key: widget.approveKey,
          label: (_busy && _approving && widget.busyApproveLabel != null)
              ? widget.busyApproveLabel!
              : widget.approveLabel,
          style: ReviewCardActionStyle.primary,
          onPressed: canApprove
              ? () => unawaited(
                  _run(
                    () => _usesEditableTarget
                        ? widget.onApproveWithTarget!(targetText)
                        : widget.onApprove(),
                    approving: true,
                  ),
                )
              : null,
        ),
        ReviewCardAction(
          key: widget.denyKey,
          label: widget.denyLabel,
          style: ReviewCardActionStyle.destructive,
          onPressed: () => unawaited(_run(widget.onDeny, approving: false)),
        ),
      ],
    );
  }
}
