import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

abstract interface class DragAutoScrollHandle {
  void startDrag([Offset? globalPosition]);
  void updateDrag(Offset globalPosition);
  void stopDrag();
}

class DragAutoScrollController implements DragAutoScrollHandle {
  _DragAutoScrollAreaState? _state;

  void _attach(_DragAutoScrollAreaState state) {
    _state = state;
  }

  void _detach(_DragAutoScrollAreaState state) {
    if (identical(_state, state)) {
      _state = null;
    }
  }

  @override
  void startDrag([Offset? globalPosition]) => _state?.startDrag(globalPosition);

  @override
  void updateDrag(Offset globalPosition) => _state?.updateDrag(globalPosition);

  @override
  void stopDrag() => _state?.stopDrag();
}

class _DragAutoScrollScope extends InheritedWidget {
  const _DragAutoScrollScope({required this.handle, required super.child});

  final DragAutoScrollHandle handle;

  @override
  bool updateShouldNotify(_DragAutoScrollScope oldWidget) =>
      !identical(handle, oldWidget.handle);
}

@immutable
class _DragAutoScrollEdges {
  const _DragAutoScrollEdges({
    this.top = false,
    this.bottom = false,
    this.left = false,
    this.right = false,
  });

  final bool top;
  final bool bottom;
  final bool left;
  final bool right;

  static const none = _DragAutoScrollEdges();

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is _DragAutoScrollEdges &&
          other.top == top &&
          other.bottom == bottom &&
          other.left == left &&
          other.right == right;

  @override
  int get hashCode => Object.hash(top, bottom, left, right);
}

class DragAutoScrollArea extends StatefulWidget {
  const DragAutoScrollArea({
    super.key,
    this.controller,
    this.verticalController,
    this.horizontalController,
    this.edgeExtent = 68.0,
    this.minSpeed = 110.0,
    this.maxSpeed = 960.0,
    this.crossAxisOvershoot = 120.0,
    required this.child,
  });

  final DragAutoScrollController? controller;
  final ScrollController? verticalController;
  final ScrollController? horizontalController;
  final double edgeExtent;
  final double minSpeed;
  final double maxSpeed;
  final double crossAxisOvershoot;
  final Widget child;

  static DragAutoScrollHandle? maybeOf(BuildContext context) {
    return context
        .getInheritedWidgetOfExactType<_DragAutoScrollScope>()
        ?.handle;
  }

  @override
  State<DragAutoScrollArea> createState() => _DragAutoScrollAreaState();
}

class _DragAutoScrollAreaState extends State<DragAutoScrollArea>
    with SingleTickerProviderStateMixin
    implements DragAutoScrollHandle {
  late final Ticker _ticker;
  final ValueNotifier<_DragAutoScrollEdges> _activeEdges =
      ValueNotifier<_DragAutoScrollEdges>(_DragAutoScrollEdges.none);

  bool _dragging = false;
  bool _routeRegistered = false;
  Offset? _pointerPosition;
  Offset? _lastKnownPointer;
  Duration? _lastElapsed;

  @override
  void initState() {
    super.initState();
    _ticker = createTicker(_onTick);
    widget.controller?._attach(this);
  }

  @override
  void didUpdateWidget(covariant DragAutoScrollArea oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.controller, widget.controller)) {
      oldWidget.controller?._detach(this);
      widget.controller?._attach(this);
    }
  }

  @override
  void dispose() {
    _unregisterGlobalRoute();
    widget.controller?._detach(this);
    _ticker.dispose();
    _activeEdges.dispose();
    super.dispose();
  }

  void _registerGlobalRoute() {
    if (_routeRegistered) return;
    _routeRegistered = true;
    GestureBinding.instance.pointerRouter.addGlobalRoute(
      _handleGlobalPointerEvent,
    );
  }

  void _unregisterGlobalRoute() {
    if (!_routeRegistered) return;
    _routeRegistered = false;
    GestureBinding.instance.pointerRouter.removeGlobalRoute(
      _handleGlobalPointerEvent,
    );
  }

  void _handleGlobalPointerEvent(PointerEvent event) {
    if (event is PointerMoveEvent) {
      _lastKnownPointer = event.position;
      if (_dragging) {
        updateDrag(event.position);
      }
    } else if (event is PointerUpEvent || event is PointerCancelEvent) {
      _lastKnownPointer = null;
      if (_dragging) {
        stopDrag();
      }
    }
  }

  @override
  void startDrag([Offset? globalPosition]) {
    if (!mounted) return;
    _dragging = true;
    _registerGlobalRoute();
    final effectivePos = globalPosition ?? _lastKnownPointer;
    if (effectivePos != null) {
      _pointerPosition = effectivePos;
      _ensureTicker();
    }
  }

  @override
  void updateDrag(Offset globalPosition) {
    if (!mounted) return;
    if (!_dragging) {
      _dragging = true;
      _registerGlobalRoute();
    }
    _pointerPosition = globalPosition;
    _ensureTicker();
  }

  @override
  void stopDrag() {
    _dragging = false;
    _pointerPosition = null;
    _lastElapsed = null;
    _unregisterGlobalRoute();
    if (_ticker.isActive) {
      _ticker.stop();
    }
    if (_activeEdges.value != _DragAutoScrollEdges.none) {
      _activeEdges.value = _DragAutoScrollEdges.none;
    }
  }

  Rect? _viewportRect() {
    if (!mounted) return null;
    final renderObject = context.findRenderObject();
    if (renderObject is! RenderBox ||
        !renderObject.attached ||
        !renderObject.hasSize) {
      return null;
    }
    final topLeft = renderObject.localToGlobal(Offset.zero);
    return topLeft & renderObject.size;
  }

  double _axisVelocity(
    double pointer,
    double start,
    double end, {
    required double crossPointer,
    required double crossStart,
    required double crossEnd,
  }) {
    if (end <= start) return 0.0;
    if (crossPointer < crossStart - widget.crossAxisOvershoot ||
        crossPointer > crossEnd + widget.crossAxisOvershoot) {
      return 0.0;
    }
    final hotZone = math.min(widget.edgeExtent, (end - start) * 0.28);
    if (hotZone <= 0) return 0.0;
    if (pointer < start + hotZone) {
      final raw = ((start + hotZone) - pointer) / hotZone;
      final t = raw.clamp(0.0, 1.35);
      final normalized = t <= 1.0 ? t * t : 1.0 + (t - 1.0);
      return -(widget.minSpeed +
          (widget.maxSpeed - widget.minSpeed) * normalized);
    }
    if (pointer > end - hotZone) {
      final raw = (pointer - (end - hotZone)) / hotZone;
      final t = raw.clamp(0.0, 1.35);
      final normalized = t <= 1.0 ? t * t : 1.0 + (t - 1.0);
      return widget.minSpeed + (widget.maxSpeed - widget.minSpeed) * normalized;
    }
    return 0.0;
  }

  bool _canScroll(ScrollController? ctrl, double velocity) {
    if (velocity == 0 || ctrl == null || !ctrl.hasClients) return false;
    if (ctrl.positions.length != 1) return false;
    final pos = ctrl.position;
    if (pos.maxScrollExtent <= pos.minScrollExtent) return false;
    if (velocity < 0) return pos.pixels > pos.minScrollExtent + 0.01;
    return pos.pixels < pos.maxScrollExtent - 0.01;
  }

  bool _scrollBy(ScrollController? ctrl, double delta) {
    if (delta == 0 || ctrl == null || !ctrl.hasClients) return false;
    if (ctrl.positions.length != 1) return false;
    final pos = ctrl.position;
    if (pos.maxScrollExtent <= pos.minScrollExtent) return false;
    final next = (pos.pixels + delta).clamp(
      pos.minScrollExtent,
      pos.maxScrollExtent,
    );
    if ((next - pos.pixels).abs() < 0.01) return false;
    ctrl.jumpTo(next);
    return true;
  }

  void _ensureTicker() {
    final pointer = _pointerPosition;
    final rect = _viewportRect();
    if (!_dragging || pointer == null || rect == null) {
      _stopIdleTicker();
      return;
    }
    final vy = _axisVelocity(
      pointer.dy,
      rect.top,
      rect.bottom,
      crossPointer: pointer.dx,
      crossStart: rect.left,
      crossEnd: rect.right,
    );
    final vx = _axisVelocity(
      pointer.dx,
      rect.left,
      rect.right,
      crossPointer: pointer.dy,
      crossStart: rect.top,
      crossEnd: rect.bottom,
    );
    final shouldScroll =
        _canScroll(widget.verticalController, vy) ||
        _canScroll(widget.horizontalController, vx);
    if (shouldScroll) {
      if (!_ticker.isActive) {
        _lastElapsed = null;
        _ticker.start();
      }
    } else {
      _stopIdleTicker();
    }
  }

  void _stopIdleTicker() {
    _lastElapsed = null;
    if (_ticker.isActive) {
      _ticker.stop();
    }
    if (_activeEdges.value != _DragAutoScrollEdges.none) {
      _activeEdges.value = _DragAutoScrollEdges.none;
    }
  }

  void _onTick(Duration elapsed) {
    final pointer = _pointerPosition;
    final rect = _viewportRect();
    if (!_dragging || pointer == null || rect == null) {
      _stopIdleTicker();
      return;
    }
    final prev = _lastElapsed;
    _lastElapsed = elapsed;
    if (prev == null) return;
    final dt = ((elapsed - prev).inMicroseconds / 1000000.0).clamp(0.0, 0.05);
    if (dt <= 0) return;

    final vy = _axisVelocity(
      pointer.dy,
      rect.top,
      rect.bottom,
      crossPointer: pointer.dx,
      crossStart: rect.left,
      crossEnd: rect.right,
    );
    final vx = _axisVelocity(
      pointer.dx,
      rect.left,
      rect.right,
      crossPointer: pointer.dy,
      crossStart: rect.top,
      crossEnd: rect.bottom,
    );
    final movedY = _canScroll(widget.verticalController, vy)
        ? _scrollBy(widget.verticalController, vy * dt)
        : false;
    final movedX = _canScroll(widget.horizontalController, vx)
        ? _scrollBy(widget.horizontalController, vx * dt)
        : false;

    final nextEdges = _DragAutoScrollEdges(
      top: movedY && vy < 0,
      bottom: movedY && vy > 0,
      left: movedX && vx < 0,
      right: movedX && vx > 0,
    );
    if (_activeEdges.value != nextEdges) {
      _activeEdges.value = nextEdges;
    }
    if (!movedY && !movedX) {
      _stopIdleTicker();
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final tint = colors.info.withValues(alpha: 0.14);
    return _DragAutoScrollScope(
      handle: this,
      child: Stack(
        children: [
          Listener(
            behavior: HitTestBehavior.translucent,
            onPointerDown: (event) => _lastKnownPointer = event.position,
            onPointerMove: (event) {
              _lastKnownPointer = event.position;
              if (_dragging) {
                updateDrag(event.position);
              }
            },
            onPointerUp: (_) => _lastKnownPointer = null,
            onPointerCancel: (_) => _lastKnownPointer = null,
            child: widget.child,
          ),
          Positioned.fill(
            child: IgnorePointer(
              child: ValueListenableBuilder<_DragAutoScrollEdges>(
                valueListenable: _activeEdges,
                builder: (context, edges, _) {
                  if (edges == _DragAutoScrollEdges.none) {
                    return const SizedBox.shrink();
                  }
                  return Stack(
                    children: [
                      if (edges.top)
                        Positioned(
                          top: 0,
                          left: 0,
                          right: 0,
                          height: 24,
                          child: DecoratedBox(
                            decoration: BoxDecoration(
                              gradient: LinearGradient(
                                begin: Alignment.topCenter,
                                end: Alignment.bottomCenter,
                                colors: [tint, tint.withValues(alpha: 0.0)],
                              ),
                            ),
                          ),
                        ),
                      if (edges.bottom)
                        Positioned(
                          bottom: 0,
                          left: 0,
                          right: 0,
                          height: 24,
                          child: DecoratedBox(
                            decoration: BoxDecoration(
                              gradient: LinearGradient(
                                begin: Alignment.bottomCenter,
                                end: Alignment.topCenter,
                                colors: [tint, tint.withValues(alpha: 0.0)],
                              ),
                            ),
                          ),
                        ),
                      if (edges.left)
                        Positioned(
                          top: 0,
                          bottom: 0,
                          left: 0,
                          width: 24,
                          child: DecoratedBox(
                            decoration: BoxDecoration(
                              gradient: LinearGradient(
                                begin: Alignment.centerLeft,
                                end: Alignment.centerRight,
                                colors: [tint, tint.withValues(alpha: 0.0)],
                              ),
                            ),
                          ),
                        ),
                      if (edges.right)
                        Positioned(
                          top: 0,
                          bottom: 0,
                          right: 0,
                          width: 24,
                          child: DecoratedBox(
                            decoration: BoxDecoration(
                              gradient: LinearGradient(
                                begin: Alignment.centerRight,
                                end: Alignment.centerLeft,
                                colors: [tint, tint.withValues(alpha: 0.0)],
                              ),
                            ),
                          ),
                        ),
                    ],
                  );
                },
              ),
            ),
          ),
        ],
      ),
    );
  }
}

enum ReorderDropPlacement { before, after }

class ReorderInsertionIndicator extends StatelessWidget {
  const ReorderInsertionIndicator({super.key, this.color});

  final Color? color;

  @override
  Widget build(BuildContext context) {
    final effectiveColor = color ?? AppColors.of(context).info;
    return SizedBox(
      height: 7,
      child: Row(
        children: [
          Container(
            width: 7,
            height: 7,
            decoration: BoxDecoration(
              color: effectiveColor,
              shape: BoxShape.circle,
            ),
          ),
          Expanded(
            child: Container(
              height: 2.5,
              decoration: BoxDecoration(
                color: effectiveColor,
                borderRadius: BorderRadius.circular(2),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class ReorderDropTarget<T extends Object> extends StatefulWidget {
  const ReorderDropTarget({
    super.key,
    required this.canAccept,
    required this.onAccept,
    this.padding = EdgeInsets.zero,
    this.indicatorColor,
    this.indicatorOffset = 0.0,
    required this.child,
  });

  final bool Function(T data, ReorderDropPlacement placement) canAccept;
  final void Function(T data, ReorderDropPlacement placement) onAccept;
  final EdgeInsetsGeometry padding;
  final Color? indicatorColor;
  final double indicatorOffset;
  final Widget child;

  @override
  State<ReorderDropTarget<T>> createState() => _ReorderDropTargetState<T>();
}

class _ReorderDropTargetState<T extends Object>
    extends State<ReorderDropTarget<T>> {
  ReorderDropPlacement? _activePlacement;

  ReorderDropPlacement _placementForOffset(Offset globalOffset) {
    final renderObject = context.findRenderObject();
    if (renderObject is! RenderBox || !renderObject.hasSize) {
      return ReorderDropPlacement.before;
    }
    final local = renderObject.globalToLocal(globalOffset);
    return local.dy < renderObject.size.height / 2
        ? ReorderDropPlacement.before
        : ReorderDropPlacement.after;
  }

  void _updatePlacement(T data, Offset globalOffset) {
    final placement = _placementForOffset(globalOffset);
    final next = widget.canAccept(data, placement) ? placement : null;
    if (_activePlacement != next && mounted) {
      setState(() => _activePlacement = next);
    }
  }

  @override
  Widget build(BuildContext context) {
    return DragTarget<T>(
      onWillAcceptWithDetails: (details) {
        final acceptsAny =
            widget.canAccept(details.data, ReorderDropPlacement.before) ||
            widget.canAccept(details.data, ReorderDropPlacement.after);
        if (!acceptsAny) {
          if (_activePlacement != null && mounted) {
            setState(() => _activePlacement = null);
          }
          return false;
        }
        _updatePlacement(details.data, details.offset);
        return true;
      },
      onMove: (details) {
        _updatePlacement(details.data, details.offset);
      },
      onLeave: (_) {
        if (_activePlacement != null && mounted) {
          setState(() => _activePlacement = null);
        }
      },
      onAcceptWithDetails: (details) {
        final placement = _placementForOffset(details.offset);
        if (_activePlacement != null && mounted) {
          setState(() => _activePlacement = null);
        }
        if (widget.canAccept(details.data, placement)) {
          widget.onAccept(details.data, placement);
        }
      },
      builder: (context, _, _) {
        final placement = _activePlacement;
        final edgeOffset = widget.indicatorOffset - 3.5;
        return Stack(
          clipBehavior: Clip.none,
          children: [
            Padding(padding: widget.padding, child: widget.child),
            if (placement != null)
              Positioned(
                left: 0,
                right: 0,
                top: placement == ReorderDropPlacement.before
                    ? edgeOffset
                    : null,
                bottom: placement == ReorderDropPlacement.after
                    ? edgeOffset
                    : null,
                child: IgnorePointer(
                  child: ReorderInsertionIndicator(
                    color: widget.indicatorColor,
                  ),
                ),
              ),
          ],
        );
      },
    );
  }
}
