import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

class AppSelectionArea extends StatefulWidget {
  const AppSelectionArea({
    super.key,
    required this.child,
    this.selectionKey,
    this.onSelectionChanged,
    this.contextMenuBuilder,
  });

  final Widget child;
  final Key? selectionKey;
  final ValueChanged<SelectedContent?>? onSelectionChanged;
  final SelectableRegionContextMenuBuilder? contextMenuBuilder;

  @override
  State<AppSelectionArea> createState() => _AppSelectionAreaState();
}

class _AppSelectionScope extends InheritedWidget {
  const _AppSelectionScope({required super.child});

  static bool hasAncestor(BuildContext context) {
    return context.getInheritedWidgetOfExactType<_AppSelectionScope>() != null;
  }

  @override
  bool updateShouldNotify(_AppSelectionScope oldWidget) => false;
}

class _AppSelectionAreaState extends State<AppSelectionArea> {
  StaticSelectionContainerDelegate? _gateDelegate;
  bool _tickerEnabled = true;
  bool _skippedFromLayout = false;
  bool _syncScheduled = false;

  StaticSelectionContainerDelegate _ensureGateDelegate() {
    return _gateDelegate ??= StaticSelectionContainerDelegate();
  }

  bool _isAncestorSkippedFromLayout() {
    var skipped = false;
    context.visitAncestorElements((element) {
      final renderObject = element.renderObject;
      if (renderObject == null) return true;
      final parentData = renderObject.parentData;
      if (parentData is KeepAliveParentDataMixin && parentData.keptAlive) {
        skipped = true;
        return false;
      }
      if (renderObject is RenderOffstage && renderObject.offstage) {
        skipped = true;
        return false;
      }
      return true;
    });
    return skipped;
  }

  void _scheduleLayoutVisibilitySync() {
    if (_syncScheduled || !mounted) return;
    _syncScheduled = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _syncScheduled = false;
      if (!mounted) return;
      final next = !_tickerEnabled || _isAncestorSkippedFromLayout();
      if (next != _skippedFromLayout) {
        setState(() => _skippedFromLayout = next);
      }
    });
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _tickerEnabled = TickerMode.valuesOf(context).enabled;
  }

  @override
  void dispose() {
    _gateDelegate?.dispose();
    _gateDelegate = null;
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    _tickerEnabled = TickerMode.valuesOf(context).enabled;
    if (widget.onSelectionChanged == null &&
        widget.contextMenuBuilder == null &&
        (_AppSelectionScope.hasAncestor(context) ||
            SelectionContainer.maybeOf(context) != null)) {
      return widget.child;
    }
    final skipped = !_tickerEnabled || _isAncestorSkippedFromLayout();
    _skippedFromLayout = skipped;
    final gatedChild = skipped
        ? SelectionContainer.disabled(child: widget.child)
        : SelectionContainer(
            delegate: _ensureGateDelegate(),
            child: widget.child,
          );
    final selectionArea = widget.contextMenuBuilder == null
        ? SelectionArea(
            key: widget.selectionKey,
            onSelectionChanged: widget.onSelectionChanged,
            child: gatedChild,
          )
        : SelectionArea(
            key: widget.selectionKey,
            onSelectionChanged: widget.onSelectionChanged,
            contextMenuBuilder: widget.contextMenuBuilder,
            child: gatedChild,
          );
    return _LayoutTrackedBox(
      onAttach: _scheduleLayoutVisibilitySync,
      onPerformLayout: () {
        if (_skippedFromLayout) {
          _scheduleLayoutVisibilitySync();
        }
      },
      child: _AppSelectionScope(child: selectionArea),
    );
  }
}

class _LayoutTrackedBox extends SingleChildRenderObjectWidget {
  const _LayoutTrackedBox({
    required this.onAttach,
    required this.onPerformLayout,
    required super.child,
  });

  final VoidCallback onAttach;
  final VoidCallback onPerformLayout;

  @override
  RenderObject createRenderObject(BuildContext context) {
    return _RenderLayoutTrackedBox(
      onAttach: onAttach,
      onPerformLayout: onPerformLayout,
    );
  }

  @override
  void updateRenderObject(
    BuildContext context,
    covariant _RenderLayoutTrackedBox renderObject,
  ) {
    renderObject
      ..onAttach = onAttach
      ..onPerformLayout = onPerformLayout;
  }
}

class _RenderLayoutTrackedBox extends RenderProxyBox {
  _RenderLayoutTrackedBox({
    required this.onAttach,
    required this.onPerformLayout,
  });

  VoidCallback onAttach;
  VoidCallback onPerformLayout;

  bool _isInOrEnteringKeepAliveBucket() {
    RenderObject? node = this;
    while (node != null) {
      final pd = node.parentData;
      final parent = node.parent;
      if (pd is KeepAliveParentDataMixin) {
        if (pd.keptAlive) return true;
        if (pd.keepAlive &&
            parent is RenderSliverMultiBoxAdaptor &&
            node is RenderBox &&
            pd is SliverMultiBoxAdaptorParentData &&
            parent.firstChild != node &&
            pd.previousSibling == null &&
            pd.nextSibling == null) {
          return true;
        }
      }
      node = parent;
    }
    return false;
  }

  @override
  void attach(PipelineOwner owner) {
    super.attach(owner);
    if (hasSize && child != null && _isInOrEnteringKeepAliveBucket()) {
      layout(constraints, parentUsesSize: true);
    }
    onAttach();
  }

  @override
  void performLayout() {
    super.performLayout();
    onPerformLayout();
  }
}
