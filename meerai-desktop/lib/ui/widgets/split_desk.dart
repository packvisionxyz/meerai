import 'package:material_ui/material_ui.dart';

import 'resizable_pane.dart';
import 'segmented_control.dart';

class SplitDesk extends StatelessWidget {
  const SplitDesk({
    super.key,
    this.splitKey,
    this.singlePaneKey,
    this.secondaryResizableKey,
    this.secondaryResizeHandleKey,
    this.breakpoint = 900,
    required this.primaryLabel,
    required this.secondaryLabel,
    required this.secondaryWidth,
    required this.onSecondaryWidthChanged,
    required this.narrowShowSecondary,
    required this.onNarrowShowSecondaryChanged,
    this.secondaryOnLeft = false,
    this.minSecondaryWidth = 300,
    this.defaultSecondaryWidth = 420,
    this.minPrimaryWidth = 320,
    this.maxSecondaryWidth = 760,
    required this.primary,
    required this.secondary,
  });

  final Key? splitKey;
  final Key? singlePaneKey;
  final Key? secondaryResizableKey;
  final Key? secondaryResizeHandleKey;
  final double breakpoint;
  final String primaryLabel;
  final String secondaryLabel;
  final double secondaryWidth;
  final ValueChanged<double> onSecondaryWidthChanged;
  final bool narrowShowSecondary;
  final ValueChanged<bool> onNarrowShowSecondaryChanged;
  final bool secondaryOnLeft;
  final double minSecondaryWidth;
  final double defaultSecondaryWidth;
  final double minPrimaryWidth;
  final double maxSecondaryWidth;
  final Widget primary;
  final Widget secondary;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        if (constraints.maxWidth >= breakpoint) {
          final clampedMax = (constraints.maxWidth - minPrimaryWidth).clamp(
            minSecondaryWidth,
            maxSecondaryWidth,
          );
          final clampedWidth = secondaryWidth.clamp(
            minSecondaryWidth,
            clampedMax,
          );
          final secondaryPane = ResizablePane(
            key: secondaryResizableKey,
            handleKey: secondaryResizeHandleKey,
            width: clampedWidth,
            minWidth: minSecondaryWidth,
            maxWidth: clampedMax,
            defaultWidth: defaultSecondaryWidth,
            edge: secondaryOnLeft ? PaneEdge.left : PaneEdge.right,
            showDivider: true,
            onWidthChanged: onSecondaryWidthChanged,
            child: secondary,
          );
          return Row(
            key: splitKey,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: secondaryOnLeft
                ? [secondaryPane, Expanded(child: primary)]
                : [Expanded(child: primary), secondaryPane],
          );
        }
        return Column(
          key: singlePaneKey,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
              child: SegmentedControl<bool>(
                expand: true,
                value: narrowShowSecondary,
                onChanged: onNarrowShowSecondaryChanged,
                options: [
                  SegmentOption(value: false, label: primaryLabel),
                  SegmentOption(value: true, label: secondaryLabel),
                ],
              ),
            ),
            Expanded(child: narrowShowSecondary ? secondary : primary),
          ],
        );
      },
    );
  }
}
