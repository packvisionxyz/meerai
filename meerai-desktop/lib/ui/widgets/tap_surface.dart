import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class TapSurface extends StatefulWidget {
  const TapSurface({
    super.key,
    required this.child,
    this.onTap,
    this.onDoubleTap,
    this.onLongPress,
    this.onSecondaryTapUp,
    this.tooltip,
    this.borderRadius,
    this.color,
    this.selected = false,
    this.selectedColor,
    this.hoverColor,
    this.foregroundHover = false,
    this.bleedHorizontal = 0.0,
    this.semanticLabel,
    this.semanticHint,
    this.focusRingRadius,
    this.onHoverChanged,
    this.onFocusChanged,
  });

  final Widget child;
  final VoidCallback? onTap;
  final VoidCallback? onDoubleTap;
  final VoidCallback? onLongPress;
  final GestureTapUpCallback? onSecondaryTapUp;
  final String? tooltip;
  final BorderRadius? borderRadius;
  final Color? color;
  final bool selected;
  final Color? selectedColor;
  final Color? hoverColor;
  final bool foregroundHover;
  final double bleedHorizontal;
  final String? semanticLabel;
  final String? semanticHint;
  final BorderRadius? focusRingRadius;
  final ValueChanged<bool>? onHoverChanged;
  final ValueChanged<bool>? onFocusChanged;

  @override
  State<TapSurface> createState() => _TapSurfaceState();
}

class _TapSurfaceState extends State<TapSurface> {
  bool _focused = false;
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final radius = widget.borderRadius ?? AppRadii.radiusMd;
    final enabled =
        widget.onTap != null ||
        widget.onDoubleTap != null ||
        widget.onLongPress != null ||
        widget.onSecondaryTapUp != null;
    final useBleed = widget.bleedHorizontal > 0;

    Widget surface;
    if (useBleed) {
      final effectiveBg = widget.selected
          ? (widget.selectedColor ?? colors.sidebarAccent)
          : (_hovered && enabled
                ? (widget.hoverColor ?? colors.hoverSurface)
                : (widget.color ?? Colors.transparent));
      surface = MouseRegion(
        cursor: enabled ? SystemMouseCursors.click : MouseCursor.defer,
        onEnter: (_) {
          if (mounted && !_hovered) setState(() => _hovered = true);
          widget.onHoverChanged?.call(true);
        },
        onExit: (_) {
          if (mounted && _hovered) setState(() => _hovered = false);
          widget.onHoverChanged?.call(false);
        },
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: widget.onTap,
          onDoubleTap: widget.onDoubleTap,
          onLongPress: widget.onLongPress,
          onSecondaryTapUp: widget.onSecondaryTapUp,
          child: Stack(
            clipBehavior: Clip.none,
            children: [
              Positioned(
                left: -widget.bleedHorizontal,
                right: -widget.bleedHorizontal,
                top: 0,
                bottom: 0,
                child: IgnorePointer(
                  child: AnimatedContainer(
                    duration: const Duration(milliseconds: 120),
                    curve: Curves.easeOut,
                    decoration: BoxDecoration(
                      color: effectiveBg,
                      borderRadius: radius,
                      border: _focused
                          ? Border.all(color: colors.focusRing, width: 1.5)
                          : null,
                    ),
                  ),
                ),
              ),
              widget.child,
            ],
          ),
        ),
      );
    } else {
      final baseBg = widget.selected
          ? (widget.selectedColor ?? colors.sidebarAccent)
          : (widget.color ?? Colors.transparent);
      final showHover = _hovered && enabled && !widget.selected;
      final effectiveBg = (!widget.foregroundHover && showHover)
          ? Color.alphaBlend(widget.hoverColor ?? colors.hoverSurface, baseBg)
          : baseBg;
      surface = MouseRegion(
        onEnter: (_) {
          if (mounted && !_hovered) setState(() => _hovered = true);
          widget.onHoverChanged?.call(true);
        },
        onExit: (_) {
          if (mounted && _hovered) setState(() => _hovered = false);
          widget.onHoverChanged?.call(false);
        },
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          curve: Curves.easeOut,
          decoration: BoxDecoration(color: effectiveBg, borderRadius: radius),
          foregroundDecoration: widget.foregroundHover
              ? BoxDecoration(
                  color: showHover
                      ? (widget.hoverColor ?? colors.hoverSurface)
                      : Colors.transparent,
                  borderRadius: radius,
                )
              : null,
          child: Material(
            color: Colors.transparent,
            borderRadius: radius,
            child: InkWell(
              borderRadius: radius,
              canRequestFocus: false,
              hoverColor: Colors.transparent,
              onTap: widget.onTap,
              onDoubleTap: widget.onDoubleTap,
              onLongPress: widget.onLongPress,
              onSecondaryTapUp: widget.onSecondaryTapUp,
              child: widget.child,
            ),
          ),
        ),
      );
    }

    if (enabled) {
      final detector = FocusableActionDetector(
        onShowFocusHighlight: (focused) {
          if (mounted && _focused != focused) {
            setState(() => _focused = focused);
          }
          widget.onFocusChanged?.call(focused);
        },
        actions: <Type, Action<Intent>>{
          ActivateIntent: CallbackAction<ActivateIntent>(
            onInvoke: (_) {
              widget.onTap?.call();
              return null;
            },
          ),
        },
        child: useBleed
            ? surface
            : DecoratedBox(
                position: DecorationPosition.foreground,
                decoration: _focused
                    ? BoxDecoration(
                        borderRadius: widget.focusRingRadius ?? radius,
                        border: Border.all(color: colors.focusRing, width: 1.5),
                      )
                    : const BoxDecoration(),
                child: surface,
              ),
      );
      surface = detector;
    }

    if (widget.semanticLabel != null) {
      surface = Semantics(
        button: enabled,
        selected: widget.selected,
        label: widget.semanticLabel,
        hint: widget.semanticHint,
        child: surface,
      );
    }

    if (widget.tooltip != null) {
      surface = Tooltip(message: widget.tooltip!, child: surface);
    }

    return surface;
  }
}
