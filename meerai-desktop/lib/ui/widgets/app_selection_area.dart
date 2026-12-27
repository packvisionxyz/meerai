import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

class AppSelectionArea extends StatelessWidget {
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
  Widget build(BuildContext context) {
    if (onSelectionChanged == null &&
        contextMenuBuilder == null &&
        SelectionContainer.maybeOf(context) != null) {
      return child;
    }
    return SelectionArea(
      key: selectionKey,
      onSelectionChanged: onSelectionChanged,
      contextMenuBuilder: contextMenuBuilder,
      child: child,
    );
  }
}
