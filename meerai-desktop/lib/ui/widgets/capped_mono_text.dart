import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'horizontal_scroll_box.dart';

class CappedMonoText extends StatefulWidget {
  const CappedMonoText({
    super.key,
    required this.text,
    this.maxLines = 20,
    this.maxChars,
    this.fontSize = 12.0,
    this.lineHeight = 1.48,
    this.color,
    this.style,
    this.linkColor,
    this.wrapHorizontally = false,
    this.maxHeight,
    this.scrollViewKey,
    this.contentPadding,
    this.expandLabel = 'Show all',
    this.collapseLabel = 'Show less',
    this.padding = EdgeInsets.zero,
  });

  final String text;
  final int maxLines;
  final int? maxChars;
  final double fontSize;
  final double lineHeight;
  final Color? color;
  final TextStyle? style;
  final Color? linkColor;
  final bool wrapHorizontally;
  final double? maxHeight;
  final Key? scrollViewKey;
  final EdgeInsetsGeometry? contentPadding;
  final String expandLabel;
  final String collapseLabel;
  final EdgeInsetsGeometry padding;

  @override
  State<CappedMonoText> createState() => _CappedMonoTextState();
}

class _CappedMonoTextState extends State<CappedMonoText> {
  bool _expanded = false;

  @override
  void didUpdateWidget(covariant CappedMonoText oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_expanded) {
      final charCap = widget.maxChars;
      if (charCap != null && widget.text.length <= charCap) {
        _expanded = false;
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final effectiveStyle =
        widget.style ??
        AppTypography.monoStyle(
          widget.fontSize,
          color: widget.color ?? colors.codeStageForeground,
          height: widget.lineHeight,
        );
    final charCap = widget.maxChars;
    final bool needsCap;
    final String shownText;
    final String countLabel;
    if (charCap != null) {
      needsCap = widget.text.length > charCap;
      shownText = (!_expanded && needsCap)
          ? '${widget.text.substring(0, charCap)}\n…'
          : widget.text;
      countLabel = '${widget.text.length} chars';
    } else {
      final lines = widget.text.split('\n');
      needsCap = lines.length > widget.maxLines;
      shownText = (!_expanded && needsCap)
          ? lines.take(widget.maxLines).join('\n')
          : widget.text;
      countLabel = '${lines.length} lines';
    }

    Widget content;
    if (widget.wrapHorizontally) {
      Widget body = Text(shownText, softWrap: false, style: effectiveStyle);
      if (widget.maxHeight != null) {
        body = SingleChildScrollView(
          primary: false,
          padding: widget.contentPadding,
          child: body,
        );
      }
      content = HorizontalScrollBox(
        scrollViewKey: widget.scrollViewKey,
        padding: widget.maxHeight == null ? widget.contentPadding : null,
        minWidthToParent: true,
        child: body,
      );
      if (widget.maxHeight != null) {
        content = ConstrainedBox(
          constraints: BoxConstraints(maxHeight: widget.maxHeight!),
          child: content,
        );
      }
    } else {
      content = charCap != null
          ? Text(shownText, style: effectiveStyle)
          : SelectableText(shownText, style: effectiveStyle);
      if (widget.contentPadding != null) {
        content = Padding(padding: widget.contentPadding!, child: content);
      }
      if (widget.maxHeight != null) {
        content = ConstrainedBox(
          constraints: BoxConstraints(maxHeight: widget.maxHeight!),
          child: SingleChildScrollView(primary: false, child: content),
        );
      }
    }

    final toggleStyle = widget.linkColor == null
        ? AppButtonStyles.compactText(context)
        : AppButtonStyles.compactText(context).copyWith(
            foregroundColor: WidgetStatePropertyAll<Color>(widget.linkColor!),
          );

    return Padding(
      padding: widget.padding,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          content,
          if (needsCap)
            SelectionContainer.disabled(
              child: Align(
                alignment: Alignment.centerLeft,
                child: TextButton(
                  style: toggleStyle,
                  onPressed: () => setState(() => _expanded = !_expanded),
                  child: Text(
                    _expanded
                        ? widget.collapseLabel
                        : '${widget.expandLabel} ($countLabel)',
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}
