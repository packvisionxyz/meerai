import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

class HorizontalScrollBox extends StatefulWidget {
  const HorizontalScrollBox({
    super.key,
    required this.child,
    this.scrollViewKey,
    this.padding,
    this.minWidthToParent = false,
    this.thumbVisibility = true,
  });

  final Widget child;
  final Key? scrollViewKey;
  final EdgeInsetsGeometry? padding;
  final bool minWidthToParent;
  final bool thumbVisibility;

  @override
  State<HorizontalScrollBox> createState() => _HorizontalScrollBoxState();
}

class _HorizontalScrollBoxState extends State<HorizontalScrollBox> {
  final ScrollController _controller = ScrollController();

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  Widget _buildScroller(Widget content) {
    return Scrollbar(
      controller: _controller,
      thumbVisibility: widget.thumbVisibility,
      child: SingleChildScrollView(
        key: widget.scrollViewKey,
        controller: _controller,
        primary: false,
        scrollDirection: Axis.horizontal,
        padding: widget.padding,
        child: content,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    if (!widget.minWidthToParent) {
      return _buildScroller(widget.child);
    }
    return LayoutBuilder(
      builder: (context, constraints) {
        final horizontalPadding =
            widget.padding?.resolve(Directionality.of(context)).horizontal ??
            0.0;
        final minWidth = constraints.hasBoundedWidth
            ? math.max(0.0, constraints.maxWidth - horizontalPadding)
            : 0.0;
        return _buildScroller(
          ConstrainedBox(
            constraints: BoxConstraints(minWidth: minWidth),
            child: widget.child,
          ),
        );
      },
    );
  }
}
