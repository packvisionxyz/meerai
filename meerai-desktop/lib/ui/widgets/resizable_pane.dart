import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../config/pane_size_store.dart';
import '../../theme/app_theme.dart';

enum PaneEdge { left, right }

class PaneSizeScope extends InheritedWidget {
  const PaneSizeScope({super.key, required this.store, required super.child});

  final PaneSizeStore store;

  static PaneSizeStore? maybeOf(BuildContext context) {
    return context.dependOnInheritedWidgetOfExactType<PaneSizeScope>()?.store;
  }

  @override
  bool updateShouldNotify(covariant PaneSizeScope oldWidget) {
    return !identical(oldWidget.store, store);
  }
}

class _PaneWidthCap extends InheritedWidget {
  const _PaneWidthCap({required this.maxWidth, required super.child});

  final double maxWidth;

  static double? maybeOf(BuildContext context) {
    return context
        .dependOnInheritedWidgetOfExactType<_PaneWidthCap>()
        ?.maxWidth;
  }

  @override
  bool updateShouldNotify(covariant _PaneWidthCap oldWidget) {
    return oldWidget.maxWidth != maxWidth;
  }
}

class ResizablePane extends StatefulWidget {
  const ResizablePane({
    super.key,
    this.width,
    required this.minWidth,
    required this.maxWidth,
    required this.defaultWidth,
    required this.edge,
    this.onWidthChanged,
    this.persistenceKey,
    this.handleKey,
    this.showDivider = false,
    required this.child,
  }) : assert(width != null || persistenceKey != null),
       assert(onWidthChanged != null || persistenceKey != null);

  final double? width;
  final double minWidth;
  final double maxWidth;
  final double defaultWidth;
  final PaneEdge edge;
  final ValueChanged<double>? onWidthChanged;
  final String? persistenceKey;
  final Key? handleKey;
  final bool showDivider;
  final Widget child;

  @override
  State<ResizablePane> createState() => _ResizablePaneState();
}

class _ResizablePaneState extends State<ResizablePane> {
  bool _hovered = false;
  bool _dragging = false;
  double? _managedWidth;
  String? _loadedKey;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final key = widget.persistenceKey;
    if (key != null && widget.width == null && _loadedKey != key) {
      _loadedKey = key;
      _managedWidth =
          PaneSizeScope.maybeOf(context)?.read(key, widget.defaultWidth) ??
          widget.defaultWidth;
    }
  }

  @override
  void didUpdateWidget(covariant ResizablePane oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.persistenceKey != oldWidget.persistenceKey &&
        widget.width == null) {
      _loadedKey = widget.persistenceKey;
      final key = widget.persistenceKey;
      _managedWidth = key != null
          ? (PaneSizeScope.maybeOf(context)?.read(key, widget.defaultWidth) ??
                widget.defaultWidth)
          : null;
    }
  }

  double get _currentWidth =>
      widget.width ?? _managedWidth ?? widget.defaultWidth;

  void _applyWidth(double next) {
    final key = widget.persistenceKey;
    if (key != null) {
      PaneSizeScope.maybeOf(context)?.write(key, next);
    }
    if (widget.width == null && _managedWidth != next) {
      setState(() => _managedWidth = next);
    }
    widget.onWidthChanged?.call(next);
  }

  double _effectiveMaxFor(BuildContext context) {
    final cap = _PaneWidthCap.maybeOf(context);
    final rawMax = cap != null
        ? math.min(widget.maxWidth, cap)
        : widget.maxWidth;
    return rawMax < widget.minWidth ? widget.minWidth : rawMax;
  }

  double _clamped(double value, double effectiveMax) =>
      value.clamp(widget.minWidth, effectiveMax);

  void _onDragUpdate(DragUpdateDetails details, double effectiveMax) {
    final current = _clamped(_currentWidth, effectiveMax);
    final delta = widget.edge == PaneEdge.left
        ? details.delta.dx
        : -details.delta.dx;
    final next = _clamped(current + delta, effectiveMax);
    if (next != current) {
      _applyWidth(next);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final active = _hovered || _dragging;
    final isLeft = widget.edge == PaneEdge.left;
    final effectiveMax = _effectiveMaxFor(context);

    final handle = Semantics(
      label: 'Resize pane',
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeColumn,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          key: widget.handleKey,
          behavior: HitTestBehavior.opaque,
          onDoubleTap: () =>
              _applyWidth(_clamped(widget.defaultWidth, effectiveMax)),
          onHorizontalDragStart: (_) => setState(() => _dragging = true),
          onHorizontalDragUpdate: (details) =>
              _onDragUpdate(details, effectiveMax),
          onHorizontalDragEnd: (_) => setState(() => _dragging = false),
          onHorizontalDragCancel: () => setState(() => _dragging = false),
          child: SizedBox(
            width: 8,
            height: double.infinity,
            child: Stack(
              alignment: Alignment.center,
              children: [
                if (widget.showDivider)
                  Positioned(
                    top: 0,
                    bottom: 0,
                    left: isLeft ? null : 0,
                    right: isLeft ? 0 : null,
                    child: ColoredBox(
                      color: active ? Colors.transparent : colors.hairline,
                      child: const SizedBox(width: 1),
                    ),
                  ),
                AnimatedContainer(
                  duration: const Duration(milliseconds: 140),
                  width: active ? 2.5 : 0,
                  height: active ? 48 : 0,
                  decoration: BoxDecoration(
                    color: active ? colors.focusRing : Colors.transparent,
                    borderRadius: AppRadii.radiusFull,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );

    return SizedBox(
      width: _clamped(_currentWidth, effectiveMax),
      child: Stack(
        fit: StackFit.expand,
        children: [
          Container(color: Colors.transparent, child: widget.child),
          Positioned(
            top: 0,
            bottom: 0,
            left: isLeft ? null : 0,
            right: isLeft ? 0 : null,
            child: handle,
          ),
        ],
      ),
    );
  }
}

class AdaptiveWorkbench extends StatelessWidget {
  const AdaptiveWorkbench({
    super.key,
    required this.center,
    this.leftPane,
    this.leftOpen = false,
    this.rightPane,
    this.rightOpen = false,
    this.onDismissRightOverlay,
    this.overlayBreakpoint = 1040,
  });

  final Widget center;
  final Widget? leftPane;
  final bool leftOpen;
  final Widget? rightPane;
  final bool rightOpen;
  final VoidCallback? onDismissRightOverlay;
  final double overlayBreakpoint;

  double _paneWidthOf(Widget? pane, {required bool open}) {
    if (!open || pane == null) return 0;
    if (pane is ResizablePane) {
      final effMax = pane.maxWidth < pane.minWidth
          ? pane.minWidth
          : pane.maxWidth;
      return (pane.width ?? pane.defaultWidth).clamp(pane.minWidth, effMax);
    }
    return 0;
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isLight = colors.brightness == Brightness.light;
    const minCenterWidth = 320.0;

    return LayoutBuilder(
      builder: (context, constraints) {
        final useOverlay = constraints.maxWidth < overlayBreakpoint;
        final dockedRight = !useOverlay && rightOpen && rightPane != null;

        final rawLeftWidth = _paneWidthOf(leftPane, open: leftOpen);
        final rawRightWidth = _paneWidthOf(rightPane, open: dockedRight);
        final maxLeftWidth =
            (constraints.maxWidth - minCenterWidth - rawRightWidth).clamp(
              200.0,
              480.0,
            );
        final effectiveLeftWidth = leftOpen && leftPane != null
            ? math.min(rawLeftWidth, maxLeftWidth)
            : 0.0;
        final maxRightWidth =
            (constraints.maxWidth - minCenterWidth - effectiveLeftWidth).clamp(
              320.0,
              1400.0,
            );

        final row = ColoredBox(
          color: colors.sidebar,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (leftOpen && leftPane != null)
                ColoredBox(
                  color: colors.sidebar,
                  child: _PaneWidthCap(
                    maxWidth: maxLeftWidth,
                    child: leftPane!,
                  ),
                ),
              Expanded(
                child: Container(
                  key: const Key('workbench-chat-surface'),
                  margin: const EdgeInsets.only(bottom: 6),
                  decoration: BoxDecoration(
                    color: colors.chatSurface,
                    borderRadius: AppRadii.radiusLg,
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: center,
                ),
              ),
              if (!useOverlay && rightPane != null)
                Offstage(
                  offstage: !dockedRight,
                  child: TickerMode(
                    enabled: dockedRight,
                    child: ColoredBox(
                      color: colors.sidebar,
                      child: _PaneWidthCap(
                        maxWidth: maxRightWidth,
                        child: rightPane!,
                      ),
                    ),
                  ),
                ),
            ],
          ),
        );

        if (!useOverlay || rightPane == null) {
          return row;
        }

        if (!rightOpen) {
          return Stack(
            fit: StackFit.expand,
            children: [
              row,
              Offstage(
                offstage: true,
                child: TickerMode(enabled: false, child: rightPane!),
              ),
            ],
          );
        }

        final overlayMaxWidth = (constraints.maxWidth - 24).clamp(320.0, 960.0);

        return Stack(
          fit: StackFit.expand,
          children: [
            row,
            Positioned.fill(
              child: ExcludeSemantics(
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: onDismissRightOverlay,
                  child: ColoredBox(
                    color: Colors.black.withValues(
                      alpha: isLight ? 0.16 : 0.42,
                    ),
                  ),
                ),
              ),
            ),
            Positioned(
              top: 8,
              bottom: 8,
              right: 8,
              child: FocusScope(
                autofocus: true,
                child: CallbackShortcuts(
                  bindings: <ShortcutActivator, VoidCallback>{
                    const SingleActivator(LogicalKeyboardKey.escape): () =>
                        onDismissRightOverlay?.call(),
                  },
                  child: ConstrainedBox(
                    constraints: BoxConstraints(maxWidth: overlayMaxWidth),
                    child: Container(
                      decoration: BoxDecoration(
                        color: colors.sidebar,
                        borderRadius: AppRadii.radiusLg,
                        border: Border.all(color: colors.modalEdge),
                        boxShadow: [
                          BoxShadow(
                            blurRadius: 24,
                            offset: const Offset(0, 8),
                            color: colors.ambientShadow,
                          ),
                        ],
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: _PaneWidthCap(
                        maxWidth: overlayMaxWidth,
                        child: rightPane!,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}
