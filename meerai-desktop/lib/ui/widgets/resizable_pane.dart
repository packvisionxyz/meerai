import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

enum PaneEdge { left, right }

class ResizablePane extends StatefulWidget {
  const ResizablePane({
    super.key,
    required this.width,
    required this.minWidth,
    required this.maxWidth,
    required this.defaultWidth,
    required this.edge,
    required this.onWidthChanged,
    required this.child,
  });

  final double width;
  final double minWidth;
  final double maxWidth;
  final double defaultWidth;
  final PaneEdge edge;
  final ValueChanged<double> onWidthChanged;
  final Widget child;

  @override
  State<ResizablePane> createState() => _ResizablePaneState();
}

class _ResizablePaneState extends State<ResizablePane> {
  bool _hovered = false;
  bool _dragging = false;

  double get _effectiveMax =>
      widget.maxWidth < widget.minWidth ? widget.minWidth : widget.maxWidth;

  double _clamped(double value) => value.clamp(widget.minWidth, _effectiveMax);

  void _onDragUpdate(DragUpdateDetails details) {
    final current = _clamped(widget.width);
    final delta = widget.edge == PaneEdge.left
        ? details.delta.dx
        : -details.delta.dx;
    final next = _clamped(current + delta);
    if (next != current) {
      widget.onWidthChanged(next);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final active = _hovered || _dragging;
    final isLeft = widget.edge == PaneEdge.left;

    final handle = Semantics(
      label: 'Resize pane',
      child: MouseRegion(
        cursor: SystemMouseCursors.resizeColumn,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onDoubleTap: () => widget.onWidthChanged(_clamped(widget.defaultWidth)),
          onHorizontalDragStart: (_) => setState(() => _dragging = true),
          onHorizontalDragUpdate: _onDragUpdate,
          onHorizontalDragEnd: (_) => setState(() => _dragging = false),
          onHorizontalDragCancel: () => setState(() => _dragging = false),
          child: SizedBox(
            width: 8,
            height: double.infinity,
            child: Center(
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 140),
                width: active ? 2.5 : 0,
                height: active ? 48 : 0,
                decoration: BoxDecoration(
                  color: active ? colors.focusRing : Colors.transparent,
                  borderRadius: AppRadii.radiusFull,
                ),
              ),
            ),
          ),
        ),
      ),
    );

    return SizedBox(
      width: _clamped(widget.width),
      child: Stack(
        fit: StackFit.expand,
        children: [
          Container(
            color: Colors.transparent,
            child: widget.child,
          ),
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

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isLight = colors.brightness == Brightness.light;

    return LayoutBuilder(
      builder: (context, constraints) {
        final useOverlay = constraints.maxWidth < overlayBreakpoint;
        final dockedRight = !useOverlay && rightOpen && rightPane != null;

        final row = ColoredBox(
          color: colors.sidebar,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (leftOpen && leftPane != null)
                ColoredBox(color: colors.sidebar, child: leftPane!),
              Expanded(
                child: Container(
                  key: const Key('workbench-chat-surface'),
                  margin: const EdgeInsets.all(6),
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
                    child: ColoredBox(color: colors.sidebar, child: rightPane!),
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
                child: TickerMode(
                  enabled: false,
                  child: rightPane!,
                ),
              ),
            ],
          );
        }

        final overlayMaxWidth = (constraints.maxWidth - 40).clamp(260.0, 460.0);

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
                    color: Colors.black.withValues(alpha: isLight ? 0.16 : 0.42),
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
                      child: rightPane!,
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
