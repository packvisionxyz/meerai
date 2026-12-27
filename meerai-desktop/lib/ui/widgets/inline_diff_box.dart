import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'horizontal_scroll_box.dart';

class InlineDiffEntry {
  const InlineDiffEntry({required this.kind, required this.text});

  final String kind;
  final String text;
}

class InlineDiffBox extends StatefulWidget {
  const InlineDiffBox({
    super.key,
    required this.lines,
    this.scrollKey,
    this.maxLines = 120,
    this.maxHeight,
    this.fontSize = 11.5,
    this.backgroundColor,
    this.bordered = true,
    this.expandable = false,
  }) : entries = null;

  const InlineDiffBox.entries({
    super.key,
    required List<InlineDiffEntry> this.entries,
    this.scrollKey,
    this.maxLines = 120,
    this.maxHeight,
    this.fontSize = 13.0,
    this.backgroundColor,
    this.bordered = false,
    this.expandable = true,
  }) : lines = const [];

  final List<String> lines;
  final List<InlineDiffEntry>? entries;
  final Key? scrollKey;
  final int maxLines;
  final double? maxHeight;
  final double fontSize;
  final Color? backgroundColor;
  final bool bordered;
  final bool expandable;

  @override
  State<InlineDiffBox> createState() => _InlineDiffBoxState();
}

class _InlineDiffBoxState extends State<InlineDiffBox> {
  bool _showAll = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final total = widget.entries?.length ?? widget.lines.length;
    final truncated = !_showAll && total > widget.maxLines;
    final visibleCount = truncated ? widget.maxLines : total;

    Widget rows = IntrinsicWidth(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (var i = 0; i < visibleCount; i++)
            widget.entries != null
                ? _buildEntry(colors, widget.entries![i])
                : _buildRawLine(colors, widget.lines[i]),
          if (truncated && !widget.expandable)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
              child: Text(
                '… ${total - visibleCount} more lines',
                style: AppTypography.monoStyle(
                  widget.fontSize,
                  color: colors.mutedForeground,
                ),
              ),
            ),
        ],
      ),
    );

    if (widget.maxHeight != null) {
      rows = SingleChildScrollView(primary: false, child: rows);
    }

    Widget scrollBox = HorizontalScrollBox(
      scrollViewKey: widget.scrollKey,
      minWidthToParent: true,
      child: rows,
    );
    if (widget.maxHeight != null) {
      scrollBox = ConstrainedBox(
        constraints: BoxConstraints(maxHeight: widget.maxHeight!),
        child: scrollBox,
      );
    }

    return Container(
      decoration: widget.bordered
          ? BoxDecoration(
              color: widget.backgroundColor ?? colors.codeStage,
              borderRadius: AppRadii.radiusMd,
              border: Border.all(color: colors.hairline),
            )
          : BoxDecoration(color: widget.backgroundColor ?? colors.background),
      clipBehavior: widget.bordered ? Clip.antiAlias : Clip.none,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          scrollBox,
          if (widget.expandable && total > widget.maxLines)
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton(
                style: AppButtonStyles.compactText(context),
                onPressed: () => setState(() => _showAll = !_showAll),
                child: Text(
                  truncated ? 'Show all ($total lines)' : 'Show less',
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildEntry(AppColors colors, InlineDiffEntry entry) {
    final bg = switch (entry.kind) {
      'added' => colors.tintFill(colors.success),
      'removed' => colors.tintFill(colors.destructive),
      _ => Colors.transparent,
    };
    final fg = switch (entry.kind) {
      'added' => colors.successText,
      'removed' => colors.destructiveText,
      _ => colors.foreground,
    };
    return Container(
      color: bg,
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 1.5),
      child: Text(
        entry.text,
        softWrap: false,
        style: AppTypography.monoStyle(
          widget.fontSize,
          color: fg,
          height: 1.45,
        ),
      ),
    );
  }

  Widget _buildRawLine(AppColors colors, String line) {
    final isAdd = line.startsWith('+') && !line.startsWith('+++');
    final isDel = line.startsWith('-') && !line.startsWith('---');
    final isHunk = line.startsWith('@@');
    final bg = isAdd
        ? colors.tintFill(colors.success)
        : isDel
        ? colors.tintFill(colors.destructive)
        : Colors.transparent;
    final fg = isAdd
        ? colors.successText
        : isDel
        ? colors.destructiveText
        : isHunk
        ? colors.activeAccent
        : colors.codeStageForeground;
    return Container(
      color: bg,
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 1.5),
      child: Text(
        line.isEmpty ? ' ' : line,
        softWrap: false,
        style: AppTypography.monoStyle(
          widget.fontSize,
          color: fg,
          height: 1.45,
        ),
      ),
    );
  }
}
