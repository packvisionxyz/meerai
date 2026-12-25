import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'fade_menu.dart';

class MenuItem<T> {
  const MenuItem({
    required this.value,
    required this.label,
    this.subtitle,
    this.shortcut,
    this.icon,
    this.enabled = true,
    this.destructive = false,
    this.selected = false,
    this.itemKey,
    this.dividerBefore = false,
  });

  final T value;
  final String label;
  final String? subtitle;
  final String? shortcut;
  final IconData? icon;
  final bool enabled;
  final bool destructive;
  final bool selected;
  final Key? itemKey;
  final bool dividerBefore;
}

Future<T?> showPopupMenuAt<T>({
  required BuildContext context,
  required Rect anchorRect,
  required List<MenuItem<T>> items,
  Offset offset = const Offset(0, 6),
  double? minWidth,
  double? maxWidth,
  double? fixedWidth,
  double maxHeight = 480,
}) async {
  if (items.isEmpty) return null;
  final result = await showFadeMenu<T>(
    context: context,
    anchorRect: anchorRect,
    offset: offset,
    minWidth: minWidth,
    maxWidth: maxWidth,
    fixedWidth: fixedWidth,
    maxHeight: maxHeight,
    builder: (menuContext) {
      final colors = AppColors.of(menuContext);
      final expandMainAxis = fixedWidth != null || minWidth != null;
      final rows = <Widget>[];
      for (final item in items) {
        if (item.dividerBefore && rows.isNotEmpty) {
          rows.add(
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 4),
              child: Divider(height: 1, thickness: 1, color: colors.hairline),
            ),
          );
        }
        final hasSubtitle = item.subtitle != null && item.subtitle!.isNotEmpty;
        final hasShortcut = item.shortcut != null && item.shortcut!.isNotEmpty;
        final fg = item.destructive
            ? colors.destructive
            : (item.enabled
                  ? colors.foreground
                  : colors.mutedForeground.withValues(alpha: 0.45));
        final iconColor = item.destructive
            ? colors.destructive
            : (item.selected
                  ? colors.foreground
                  : colors.mutedForeground.withValues(
                      alpha: item.enabled ? 1.0 : 0.45,
                    ));
        rows.add(
          Material(
            color: Colors.transparent,
            child: InkWell(
              key: item.itemKey,
              hoverColor: colors.hoverSurface,
              onTap: item.enabled
                  ? () => Navigator.of(
                      menuContext,
                    ).pop(MenuResult<T>(item.value))
                  : null,
              child: Container(
                constraints: BoxConstraints(
                  minHeight: hasSubtitle ? 52 : 34,
                ),
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 6,
                ),
                alignment: Alignment.centerLeft,
                child: Row(
                  mainAxisSize:
                      expandMainAxis ? MainAxisSize.max : MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    if (item.icon != null) ...[
                      Icon(item.icon, size: 15, color: iconColor),
                      const SizedBox(width: 9),
                    ],
                    if (hasSubtitle)
                      Flexible(
                        fit: expandMainAxis ? FlexFit.tight : FlexFit.loose,
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(
                              item.label,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 13.5,
                                fontWeight: FontWeight.w600,
                                color: fg,
                              ),
                            ),
                            const SizedBox(height: 1),
                            Text(
                              item.subtitle!,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: AppTypography.caption(
                                colors.mutedForeground,
                              ),
                            ),
                          ],
                        ),
                      )
                    else
                      Flexible(
                        fit: expandMainAxis ? FlexFit.tight : FlexFit.loose,
                        child: Text(
                          item.label,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.controlLabel(
                            fg,
                            fontWeight: FontWeight.w400,
                          ),
                        ),
                      ),
                    if (hasShortcut) ...[
                      const SizedBox(width: 16),
                      Text(
                        item.shortcut!,
                        style: AppTypography.monoStyle(
                          11,
                          color: colors.mutedForeground.withValues(
                            alpha: item.enabled ? 0.78 : 0.4,
                          ),
                          height: 1.0,
                        ),
                      ),
                    ],
                    if (item.selected) ...[
                      const SizedBox(width: 8),
                      Icon(Icons.check, size: 15, color: colors.foreground),
                    ],
                  ],
                ),
              ),
            ),
          ),
        );
      }
      return Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: rows,
      );
    },
  );
  return result?.value;
}

class PopupMenu<T> extends StatefulWidget {
  const PopupMenu({
    super.key,
    required this.items,
    required this.onSelected,
    this.tooltip,
    this.offset = const Offset(0, 6),
    this.enabled = true,
    this.position = PopupMenuPosition.under,
    this.menuWidth,
    this.borderRadius,
    this.hoverColor,
    this.onOpened,
    this.onCanceled,
    this.child,
  });

  final List<MenuItem<T>> items;
  final ValueChanged<T> onSelected;
  final String? tooltip;
  final Offset offset;
  final bool enabled;
  final PopupMenuPosition position;
  final double? menuWidth;
  final BorderRadius? borderRadius;
  final Color? hoverColor;
  final VoidCallback? onOpened;
  final VoidCallback? onCanceled;
  final Widget? child;

  @override
  State<PopupMenu<T>> createState() => _PopupMenuState<T>();
}

class _PopupMenuState<T> extends State<PopupMenu<T>> {
  bool _hovered = false;
  bool _open = false;

  Future<void> _openMenu(BuildContext context) async {
    if (!widget.enabled || widget.items.isEmpty) return;
    final anchorRect = anchorRectForContext(context);
    if (anchorRect == null) return;
    if (mounted) setState(() => _open = true);
    widget.onOpened?.call();
    final value = await showPopupMenuAt<T>(
      context: context,
      anchorRect: anchorRect,
      offset: widget.offset,
      fixedWidth: widget.menuWidth,
      items: widget.items,
    );
    if (mounted) setState(() => _open = false);
    if (value != null) {
      widget.onSelected(value);
    } else {
      widget.onCanceled?.call();
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final effectiveRadius = widget.borderRadius ?? AppRadii.radiusMd;
    final effectiveHover = widget.hoverColor ?? colors.hoverSurface;
    final triggerChild =
        widget.child ??
        SizedBox(
          width: 24,
          height: 24,
          child: Icon(
            Icons.more_horiz,
            size: 16,
            color: colors.mutedForeground,
          ),
        );

    final trigger = Builder(
      builder: (btnContext) => MouseRegion(
        cursor:
            widget.enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
        onEnter: (_) {
          if (!_hovered) setState(() => _hovered = true);
        },
        onExit: (_) {
          if (_hovered) setState(() => _hovered = false);
        },
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: widget.enabled ? () => unawaited(_openMenu(btnContext)) : null,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 120),
            curve: Curves.easeOut,
            decoration: const BoxDecoration(color: Colors.transparent),
            foregroundDecoration: BoxDecoration(
              color: (_hovered || _open) && widget.enabled
                  ? effectiveHover
                  : Colors.transparent,
              borderRadius: effectiveRadius,
            ),
            child: triggerChild,
          ),
        ),
      ),
    );

    if (widget.tooltip != null && widget.tooltip!.isNotEmpty) {
      return Tooltip(
        message: widget.tooltip!,
        waitDuration: const Duration(milliseconds: 400),
        child: trigger,
      );
    }
    return trigger;
  }
}
