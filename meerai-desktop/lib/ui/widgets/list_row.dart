import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_icons.dart';
import 'status_badge.dart';
import 'tap_surface.dart';

class ListRowBadge {
  const ListRowBadge({
    required this.label,
    this.tone = AppTone.neutral,
    this.pulse = false,
    this.width,
  });

  final String label;
  final AppTone tone;
  final bool pulse;
  final double? width;
}

class ListRow extends StatefulWidget {
  const ListRow({
    super.key,
    required this.title,
    this.subtitle,
    this.meta,
    this.leading,
    this.badge,
    this.trailing,
    this.trailingWidth,
    this.onTap,
    this.selected = false,
    this.dense = false,
    this.elevated = false,
  });

  final String title;
  final String? subtitle;
  final String? meta;
  final Widget? leading;
  final ListRowBadge? badge;
  final Widget? trailing;
  final double? trailingWidth;
  final VoidCallback? onTap;
  final bool selected;
  final bool dense;
  final bool elevated;

  @override
  State<ListRow> createState() => _ListRowState();
}

class _ListRowState extends State<ListRow> {
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final theme = Theme.of(context);
    final badge = widget.badge;
    final hasRightControls = badge != null || widget.trailing != null;
    final stackBreakpoint =
        (badge != null && widget.trailing != null) ? 540.0 : 460.0;

    final mainText = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          widget.title,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: TextStyle(
            fontSize: widget.dense ? 13.0 : 13.5,
            fontWeight: FontWeight.w600,
            letterSpacing: -0.1,
            color: colors.foreground,
          ),
        ),
        if (widget.subtitle != null && widget.subtitle!.isNotEmpty) ...[
          const SizedBox(height: 3),
          Text(
            widget.subtitle!,
            maxLines: 3,
            overflow: TextOverflow.ellipsis,
            style: theme.textTheme.bodySmall,
          ),
        ],
        if (widget.meta != null && widget.meta!.isNotEmpty) ...[
          const SizedBox(height: 4),
          Text(
            widget.meta!,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: AppTypography.monoStyle(
              12.5,
              color: colors.mutedForeground,
            ),
          ),
        ],
      ],
    );

    final badgePill = badge == null
        ? null
        : StatusBadge(
            label: badge.label,
            tone: badge.tone,
            pulse: badge.pulse,
          );

    final wideBadge = badge == null
        ? null
        : badge.width != null
            ? SizedBox(
                width: badge.width,
                child: Align(
                  alignment: widget.trailing != null
                      ? Alignment.centerLeft
                      : Alignment.centerRight,
                  child: badgePill,
                ),
              )
            : badgePill;

    final wideTrailing = widget.trailing == null
        ? null
        : widget.trailingWidth != null
            ? SizedBox(
                width: widget.trailingWidth,
                child: Align(
                  alignment: Alignment.centerRight,
                  child: widget.trailing!,
                ),
              )
            : widget.trailing!;

    final content = LayoutBuilder(
      builder: (context, constraints) {
        final stackControls =
            hasRightControls && constraints.maxWidth < stackBreakpoint;
        return Container(
          padding: EdgeInsets.symmetric(
            horizontal: AppSpacing.md + 2,
            vertical: widget.dense ? 9 : AppSpacing.md,
          ),
          decoration: BoxDecoration(
            color: widget.selected
                ? colors.accent
                : (widget.elevated ? colors.surfaceElevated : colors.card),
            borderRadius: AppRadii.radiusMd,
            border: _focused
                ? Border.all(color: colors.focusRing, width: 1.5)
                : Border.all(color: Colors.transparent, width: 1.5),
          ),
          child: stackControls
              ? Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        if (widget.leading != null) ...[
                          widget.leading!,
                          const SizedBox(width: AppSpacing.md),
                        ],
                        Expanded(child: mainText),
                      ],
                    ),
                    const SizedBox(height: AppSpacing.sm),
                    if (badgePill != null && widget.trailing != null)
                      Row(
                        crossAxisAlignment: CrossAxisAlignment.center,
                        children: [
                          badgePill,
                          const Spacer(),
                          Flexible(
                            child: SingleChildScrollView(
                              scrollDirection: Axis.horizontal,
                              child: widget.trailing!,
                            ),
                          ),
                        ],
                      )
                    else if (widget.trailing != null)
                      Align(
                        alignment: Alignment.centerRight,
                        child: SingleChildScrollView(
                          scrollDirection: Axis.horizontal,
                          child: widget.trailing!,
                        ),
                      )
                    else if (badgePill != null)
                      Align(
                        alignment: Alignment.centerLeft,
                        child: badgePill,
                      ),
                  ],
                )
              : Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (widget.leading != null) ...[
                      widget.leading!,
                      const SizedBox(width: AppSpacing.md),
                    ],
                    Expanded(child: mainText),
                    if (hasRightControls) ...[
                      const SizedBox(width: AppSpacing.md),
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.center,
                        children: [
                          ?wideBadge,
                          if (wideBadge != null && wideTrailing != null)
                            const SizedBox(width: AppSpacing.sm),
                          ?wideTrailing,
                        ],
                      ),
                    ],
                  ],
                ),
        );
      },
    );

    if (widget.onTap == null) return content;
    return Semantics(
      button: true,
      selected: widget.selected,
      label: widget.title,
      child: FocusableActionDetector(
        onShowFocusHighlight: (focused) {
          if (_focused != focused) setState(() => _focused = focused);
        },
        actions: <Type, Action<Intent>>{
          ActivateIntent: CallbackAction<ActivateIntent>(
            onInvoke: (_) {
              widget.onTap?.call();
              return null;
            },
          ),
        },
        child: Material(
          color: Colors.transparent,
          borderRadius: AppRadii.radiusMd,
          child: InkWell(
            borderRadius: AppRadii.radiusMd,
            canRequestFocus: false,
            hoverColor: colors.hoverSurface,
            onTap: widget.onTap,
            child: content,
          ),
        ),
      ),
    );
  }
}

class RailRow extends StatefulWidget {
  const RailRow({
    super.key,
    required this.title,
    this.subtitle,
    this.icon,
    this.leading,
    this.selected = false,
    this.onTap,
    this.trailing,
    this.metaText,
    this.metaWidget,
    this.revealTrailingOnHover = false,
    this.overlayTrailingOnHover = false,
    this.forceShowTrailing = false,
    this.showBorderOnHighlight = false,
    this.onHoverChanged,
  });

  final String title;
  final String? subtitle;
  final IconData? icon;
  final Widget? leading;
  final bool selected;
  final VoidCallback? onTap;
  final Widget? trailing;
  final String? metaText;
  final Widget? metaWidget;
  final bool revealTrailingOnHover;
  final bool overlayTrailingOnHover;
  final bool forceShowTrailing;
  final bool showBorderOnHighlight;
  final ValueChanged<bool>? onHoverChanged;

  @override
  State<RailRow> createState() => _RailRowState();
}

class _RailRowState extends State<RailRow> {
  bool _hovered = false;
  bool _focused = false;
  bool _trailingHasFocus = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final selected = widget.selected;
    final hasMetaText = widget.metaText != null && widget.metaText!.isNotEmpty;
    final Widget? metaContent = widget.metaWidget ??
        (hasMetaText
            ? Text(
                widget.metaText!,
                style: AppTypography.monoStyle(
                  11.5,
                  color: colors.mutedForeground,
                  height: 1.0,
                ),
              )
            : null);
    final showTrailing =
        widget.forceShowTrailing || _hovered || _focused || _trailingHasFocus;
    final highlightBorder = widget.showBorderOnHighlight &&
        (selected || _hovered || widget.forceShowTrailing);

    final trailingWidget = widget.trailing == null
        ? null
        : Focus(
            skipTraversal: true,
            canRequestFocus: false,
            onFocusChange: (hasFocus) {
              if (_trailingHasFocus != hasFocus) {
                setState(() => _trailingHasFocus = hasFocus);
              }
            },
            child: widget.trailing!,
          );

    Widget buildTitleColumn({required bool fadeForTrailing}) {
      final column = Column(
        mainAxisAlignment: MainAxisAlignment.center,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            widget.title,
            maxLines: 1,
            overflow:
                fadeForTrailing ? TextOverflow.clip : TextOverflow.ellipsis,
            softWrap: false,
            style: TextStyle(
              fontSize: 13.0,
              fontWeight: selected ? FontWeight.w500 : FontWeight.w400,
              color: selected
                  ? colors.sidebarAccentForeground
                  : colors.sidebarForeground,
            ),
          ),
          if (widget.subtitle != null)
            Text(
              widget.subtitle!,
              maxLines: 1,
              overflow:
                  fadeForTrailing ? TextOverflow.clip : TextOverflow.ellipsis,
              softWrap: false,
              style: TextStyle(
                fontSize: 12,
                color: colors.mutedForeground,
              ),
            ),
        ],
      );
      if (!fadeForTrailing) return column;
      return ShaderMask(
        blendMode: BlendMode.dstIn,
        shaderCallback: (bounds) {
          final width = bounds.width;
          if (width <= 0) {
            return const LinearGradient(
              colors: [Colors.white, Colors.white],
            ).createShader(bounds);
          }
          final fadeStart = ((width - 76.0) / width).clamp(0.0, 1.0);
          final fadeEnd = ((width - 46.0) / width).clamp(fadeStart, 1.0);
          return LinearGradient(
            begin: Alignment.centerLeft,
            end: Alignment.centerRight,
            colors: const [
              Colors.white,
              Colors.white,
              Colors.transparent,
              Colors.transparent,
            ],
            stops: [0.0, fadeStart, fadeEnd, 1.0],
          ).createShader(bounds);
        },
        child: column,
      );
    }

    Widget content;
    if (widget.overlayTrailingOnHover) {
      final fadeTitle = showTrailing && trailingWidget != null;
      content = Stack(
        alignment: Alignment.centerLeft,
        children: [
          Container(
            height: widget.subtitle == null ? 30 : 42,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: highlightBorder
                ? BoxDecoration(
                    borderRadius: AppRadii.radiusMd,
                    border: Border.all(
                      color: colors.border.withValues(
                        alpha: selected ? 0.85 : 0.65,
                      ),
                    ),
                  )
                : null,
            child: Row(
              children: [
                if (widget.leading != null) ...[
                  widget.leading!,
                  const SizedBox(width: 8),
                ] else if (widget.icon != null) ...[
                  Icon(
                    widget.icon,
                    size: 15,
                    color: selected ? colors.foreground : colors.mutedForeground,
                  ),
                  const SizedBox(width: 8),
                ],
                Expanded(child: buildTitleColumn(fadeForTrailing: fadeTitle)),
                if (metaContent != null) ...[
                  const SizedBox(width: 6),
                  AnimatedOpacity(
                    opacity: showTrailing ? 0.0 : 1.0,
                    duration: const Duration(milliseconds: 120),
                    child: IgnorePointer(
                      ignoring: showTrailing,
                      child: metaContent,
                    ),
                  ),
                ],
              ],
            ),
          ),
          if (trailingWidget != null)
            Positioned(
              right: 10,
              top: 0,
              bottom: 0,
              child: Center(
                child: AnimatedOpacity(
                  opacity: showTrailing ? 1.0 : 0.0,
                  duration: const Duration(milliseconds: 120),
                  child: trailingWidget,
                ),
              ),
            ),
        ],
      );
    } else {
      Widget? rightSlot;
      if (metaContent != null &&
          trailingWidget != null &&
          widget.revealTrailingOnHover) {
        rightSlot = Stack(
          alignment: Alignment.centerRight,
          children: [
            AnimatedOpacity(
              opacity: showTrailing ? 0.0 : 1.0,
              duration: const Duration(milliseconds: 120),
              child: IgnorePointer(ignoring: showTrailing, child: metaContent),
            ),
            AnimatedOpacity(
              opacity: showTrailing ? 1.0 : 0.0,
              duration: const Duration(milliseconds: 120),
              child: trailingWidget,
            ),
          ],
        );
      } else if (widget.metaWidget != null && trailingWidget != null) {
        rightSlot = Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            widget.metaWidget!,
            const SizedBox(width: 4),
            trailingWidget,
          ],
        );
      } else if (trailingWidget != null) {
        rightSlot = widget.revealTrailingOnHover
            ? AnimatedOpacity(
                opacity: showTrailing ? 1.0 : 0.0,
                duration: const Duration(milliseconds: 120),
                child: trailingWidget,
              )
            : trailingWidget;
      } else if (metaContent != null) {
        rightSlot = metaContent;
      }

      content = Container(
        height: widget.subtitle == null ? 30 : 42,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        decoration: highlightBorder
            ? BoxDecoration(
                borderRadius: AppRadii.radiusMd,
                border: Border.all(
                  color: colors.border.withValues(
                    alpha: selected ? 0.85 : 0.65,
                  ),
                ),
              )
            : null,
        child: Row(
          children: [
            if (widget.leading != null) ...[
              widget.leading!,
              const SizedBox(width: 8),
            ] else if (widget.icon != null) ...[
              Icon(
                widget.icon,
                size: 15,
                color: selected ? colors.foreground : colors.mutedForeground,
              ),
              const SizedBox(width: 8),
            ],
            Expanded(child: buildTitleColumn(fadeForTrailing: false)),
            if (rightSlot != null) ...[const SizedBox(width: 6), rightSlot],
          ],
        ),
      );
    }

    return TapSurface(
      semanticLabel: widget.title,
      semanticHint: widget.subtitle,
      selected: selected,
      selectedColor: colors.sidebarAccent,
      onTap: widget.onTap,
      onHoverChanged: (hovered) {
        if (_hovered != hovered) setState(() => _hovered = hovered);
        widget.onHoverChanged?.call(hovered);
      },
      onFocusChanged: (focused) {
        if (_focused != focused) setState(() => _focused = focused);
      },
      child: content,
    );
  }
}

const int kRailVisibleLimit = 5;

class RailPrimaryAction extends StatelessWidget {
  const RailPrimaryAction({
    super.key,
    required this.label,
    required this.icon,
    required this.onTap,
    this.tooltip,
    this.height = 34,
  });

  final String label;
  final IconData icon;
  final VoidCallback? onTap;
  final String? tooltip;
  final double height;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final enabled = onTap != null;
    return TapSurface(
      tooltip: tooltip,
      semanticLabel: label,
      onTap: onTap,
      color: enabled ? colors.surfaceElevated : null,
      child: Container(
        height: height,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        decoration: BoxDecoration(
          borderRadius: AppRadii.radiusMd,
          border: Border.all(color: colors.border),
        ),
        child: Row(
          children: [
            Icon(
              icon,
              size: 15,
              color: enabled ? colors.foreground : colors.mutedForeground,
            ),
            const SizedBox(width: 8),
            Flexible(
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.0,
                  fontWeight: FontWeight.w500,
                  color: enabled ? colors.foreground : colors.mutedForeground,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

List<T> applySessionOrder<T>(
  List<T> items, {
  required String Function(T) idOf,
  required List<String>? savedOrder,
}) {
  if (savedOrder == null || savedOrder.isEmpty || items.length <= 1) {
    return items;
  }
  final rankById = <String, int>{};
  for (var i = 0; i < savedOrder.length; i++) {
    rankById.putIfAbsent(savedOrder[i], () => i);
  }
  final unranked = <T>[];
  final ranked = <T>[];
  for (final item in items) {
    if (rankById.containsKey(idOf(item))) {
      ranked.add(item);
    } else {
      unranked.add(item);
    }
  }
  ranked.sort((a, b) => rankById[idOf(a)]!.compareTo(rankById[idOf(b)]!));
  return <T>[...unranked, ...ranked];
}

List<String> computeReorderedSessionIds(
  List<String> currentIds,
  String draggedId,
  String targetId,
) {
  final oldIndex = currentIds.indexOf(draggedId);
  final newIndex = currentIds.indexOf(targetId);
  if (oldIndex < 0 || newIndex < 0 || oldIndex == newIndex) {
    return currentIds;
  }
  final next = List<String>.from(currentIds);
  final moved = next.removeAt(oldIndex);
  next.insert(newIndex, moved);
  return next;
}

class _DraggedRailItem {
  const _DraggedRailItem({
    required this.groupKey,
    required this.itemId,
    required this.index,
  });

  final String groupKey;
  final String itemId;
  final int index;
}

class DraggableSessionRow extends StatelessWidget {
  const DraggableSessionRow({
    super.key,
    required this.groupKey,
    required this.itemId,
    required this.index,
    required this.dragLabel,
    required this.enabled,
    required this.onReorder,
    required this.child,
  });

  final String groupKey;
  final String itemId;
  final int index;
  final String dragLabel;
  final bool enabled;
  final void Function(String draggedId, String targetId) onReorder;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (!enabled) return child;
    final colors = AppColors.of(context);
    final payload = _DraggedRailItem(
      groupKey: groupKey,
      itemId: itemId,
      index: index,
    );

    return DragTarget<_DraggedRailItem>(
      onWillAcceptWithDetails: (details) =>
          details.data.groupKey == groupKey && details.data.itemId != itemId,
      onAcceptWithDetails: (details) => onReorder(details.data.itemId, itemId),
      builder: (context, candidateData, rejectedData) {
        final activeDrag = candidateData.isNotEmpty
            ? candidateData.first
            : null;
        final insertBefore = activeDrag != null && activeDrag.index > index;
        final insertAfter = activeDrag != null && activeDrag.index < index;

        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (insertBefore)
              Container(
                height: 2,
                margin: const EdgeInsets.only(left: 10, bottom: 2),
                decoration: BoxDecoration(
                  color: colors.activeAccent,
                  borderRadius: AppRadii.radiusFull,
                ),
              ),
            Draggable<_DraggedRailItem>(
              data: payload,
              axis: Axis.vertical,
              maxSimultaneousDrags: 1,
              feedback: Material(
                type: MaterialType.transparency,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 210),
                  child: Container(
                    height: 30,
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    alignment: Alignment.centerLeft,
                    decoration: BoxDecoration(
                      color: colors.popover,
                      borderRadius: AppRadii.radiusMd,
                      border: Border.all(
                        color: colors.activeAccent.withValues(alpha: 0.6),
                      ),
                      boxShadow: [
                        BoxShadow(
                          color: colors.ambientShadow,
                          blurRadius: 10,
                          offset: const Offset(0, 4),
                        ),
                      ],
                    ),
                    child: Text(
                      dragLabel,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.0,
                        fontWeight: FontWeight.w500,
                        color: colors.foreground,
                      ),
                    ),
                  ),
                ),
              ),
              childWhenDragging: Opacity(opacity: 0.35, child: child),
              child: child,
            ),
            if (insertAfter)
              Container(
                height: 2,
                margin: const EdgeInsets.only(left: 10, top: 2),
                decoration: BoxDecoration(
                  color: colors.activeAccent,
                  borderRadius: AppRadii.radiusFull,
                ),
              ),
          ],
        );
      },
    );
  }
}

class CollapsibleOverflow extends StatelessWidget {
  const CollapsibleOverflow({
    super.key,
    this.toggleKey,
    required this.expanded,
    required this.hiddenCount,
    required this.onToggle,
    this.hasActiveHidden = false,
    required this.children,
  });

  final Key? toggleKey;
  final bool expanded;
  final int hiddenCount;
  final VoidCallback onToggle;
  final bool hasActiveHidden;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (expanded) ...children,
        InkWell(
          key: toggleKey,
          borderRadius: AppRadii.radiusMd,
          splashFactory: NoSplash.splashFactory,
          hoverColor: colors.hoverSurface,
          onTap: onToggle,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(16, 4, 10, 4),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                ChevronIcon(
                  direction:
                      expanded ? ChevronDirection.up : ChevronDirection.down,
                  size: 14,
                  color: colors.mutedForeground,
                ),
                const SizedBox(width: 4),
                Text(
                  expanded ? 'Show less' : 'Show $hiddenCount more',
                  style: TextStyle(
                    fontSize: 12.0,
                    color: colors.mutedForeground,
                  ),
                ),
                if (!expanded && hasActiveHidden) ...[
                  const SizedBox(width: 6),
                  Container(
                    width: 5,
                    height: 5,
                    decoration: BoxDecoration(
                      color: colors.info,
                      shape: BoxShape.circle,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }
}
