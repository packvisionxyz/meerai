import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'copy_button.dart';

class LogBox extends StatefulWidget {
  const LogBox({
    super.key,
    required this.lines,
    this.scrollController,
    this.emptyText = 'No logs captured yet.',
    this.maxHeight,
    this.padding = const EdgeInsets.all(12),
  });

  final List<String> lines;
  final ScrollController? scrollController;
  final String emptyText;
  final double? maxHeight;
  final EdgeInsetsGeometry padding;

  @override
  State<LogBox> createState() => _LogBoxState();
}

class _LogBoxState extends State<LogBox> {
  static const int _initialLineCap = 500;
  bool _showAll = false;

  @override
  void didUpdateWidget(covariant LogBox oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.lines.length <= _initialLineCap && _showAll) {
      _showAll = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final truncated = !_showAll && widget.lines.length > _initialLineCap;
    final visibleCount = truncated ? _initialLineCap : widget.lines.length;

    return Container(
      width: double.infinity,
      constraints: widget.maxHeight == null
          ? null
          : BoxConstraints(maxHeight: widget.maxHeight!),
      padding: widget.padding,
      decoration: BoxDecoration(
        color: colors.codeStage,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.border),
      ),
      child: widget.lines.isEmpty
          ? Center(
              child: Text(
                widget.emptyText,
                style: TextStyle(
                  fontSize: 13.5,
                  color: colors.codeStageForeground.withValues(alpha: 0.65),
                ),
              ),
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Expanded(
                  child: SelectableRegion(
                    selectionControls: materialTextSelectionControls,
                    child: ListView.builder(
                      controller: widget.scrollController,
                      shrinkWrap: false,
                      itemCount: visibleCount,
                      itemBuilder: (context, index) {
                        return Text(
                          widget.lines[index],
                          style: AppTypography.monoStyle(
                            13,
                            color: colors.codeStageForeground,
                          ),
                        );
                      },
                    ),
                  ),
                ),
                if (truncated)
                  Padding(
                    padding: const EdgeInsets.only(top: 6),
                    child: Align(
                      alignment: Alignment.centerLeft,
                      child: TextButton(
                        style: AppButtonStyles.compactText(context).copyWith(
                          foregroundColor: WidgetStatePropertyAll<Color>(
                            colors.codeStageLink,
                          ),
                        ),
                        onPressed: () => setState(() => _showAll = true),
                        child: Text('Show all ${widget.lines.length} lines'),
                      ),
                    ),
                  ),
              ],
            ),
    );
  }
}

class SnippetCard extends StatefulWidget {
  const SnippetCard({
    super.key,
    required this.title,
    required this.code,
    required this.onCopy,
  });

  final String title;
  final String code;
  final VoidCallback onCopy;

  @override
  State<SnippetCard> createState() => _SnippetCardState();
}

class _SnippetCardState extends State<SnippetCard> {
  static const int _initialCharCap = 8000;
  bool _showAll = false;

  @override
  void didUpdateWidget(covariant SnippetCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.code != oldWidget.code) {
      _showAll = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = AppColors.of(context);
    final truncated = !_showAll && widget.code.length > _initialCharCap;
    final shownCode = truncated
        ? '${widget.code.substring(0, _initialCharCap)}\n…'
        : widget.code;

    return Container(
      decoration: BoxDecoration(
        color: colors.codeStage,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.border),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 7),
            color: Colors.white.withValues(alpha: 0.05),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    widget.title,
                    style: theme.textTheme.labelMedium?.copyWith(
                      fontWeight: FontWeight.w600,
                      color: colors.codeStageForeground.withValues(alpha: 0.85),
                    ),
                  ),
                ),
                CopyButton(
                  text: widget.code,
                  compactLabel: 'Copy',
                  iconSize: 12.5,
                  color: colors.codeStageIcon,
                  copiedColor: colors.codeStageSuccess,
                  onCopied: widget.onCopy,
                ),
              ],
            ),
          ),
          Container(
            width: double.infinity,
            padding: const EdgeInsets.all(14),
            color: colors.codeStage,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                SelectableRegion(
                  selectionControls: materialTextSelectionControls,
                  child: Text(
                    shownCode,
                    style: AppTypography.monoStyle(
                      13.5,
                      color: colors.codeStageForeground,
                    ),
                  ),
                ),
                if (widget.code.length > _initialCharCap)
                  Align(
                    alignment: Alignment.centerLeft,
                    child: TextButton(
                      style: AppButtonStyles.compactText(context).copyWith(
                        foregroundColor: WidgetStatePropertyAll<Color>(
                          colors.codeStageLink,
                        ),
                      ),
                      onPressed: () => setState(() => _showAll = !_showAll),
                      child: Text(
                        truncated
                            ? 'Show all (${widget.code.length} chars)'
                            : 'Show less',
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
