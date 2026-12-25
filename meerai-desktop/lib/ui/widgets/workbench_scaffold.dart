import 'package:material_ui/material_ui.dart';

import 'resizable_pane.dart';

class WorkbenchScaffold extends StatelessWidget {
  const WorkbenchScaffold({
    super.key,
    required this.leftOpen,
    required this.leftWidth,
    required this.onLeftWidthChanged,
    required this.leftHandleKey,
    required this.leftPane,
    required this.center,
    required this.rightOpen,
    required this.rightWidth,
    required this.onRightWidthChanged,
    required this.rightHandleKey,
    this.rightPane,
    this.onDismissRightOverlay,
    this.leftMinWidth = 200,
    this.leftMaxWidth = 420,
    this.leftDefaultWidth = 240,
    this.rightMinWidth = 320,
    this.rightMaxWidth = 1400,
    this.rightDefaultWidth = 520,
  });

  final bool leftOpen;
  final double leftWidth;
  final ValueChanged<double> onLeftWidthChanged;
  final Key leftHandleKey;
  final Widget leftPane;
  final Widget center;
  final bool rightOpen;
  final double rightWidth;
  final ValueChanged<double> onRightWidthChanged;
  final Key rightHandleKey;
  final Widget? rightPane;
  final VoidCallback? onDismissRightOverlay;
  final double leftMinWidth;
  final double leftMaxWidth;
  final double leftDefaultWidth;
  final double rightMinWidth;
  final double rightMaxWidth;
  final double rightDefaultWidth;

  @override
  Widget build(BuildContext context) {
    final effectiveRight = rightPane;
    return AdaptiveWorkbench(
      leftOpen: leftOpen,
      leftPane: ResizablePane(
        handleKey: leftHandleKey,
        width: leftWidth,
        minWidth: leftMinWidth,
        maxWidth: leftMaxWidth,
        defaultWidth: leftDefaultWidth,
        edge: PaneEdge.left,
        onWidthChanged: onLeftWidthChanged,
        child: leftPane,
      ),
      center: center,
      rightOpen: rightOpen,
      onDismissRightOverlay: onDismissRightOverlay,
      rightPane: effectiveRight == null
          ? null
          : ResizablePane(
              handleKey: rightHandleKey,
              width: rightWidth,
              minWidth: rightMinWidth,
              maxWidth: rightMaxWidth,
              defaultWidth: rightDefaultWidth,
              edge: PaneEdge.right,
              onWidthChanged: onRightWidthChanged,
              child: effectiveRight,
            ),
    );
  }
}
