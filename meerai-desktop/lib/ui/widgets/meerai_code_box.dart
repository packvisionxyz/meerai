import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiLogBox extends StatelessWidget {
  const MeeraiLogBox({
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
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);
    final box = Container(
      width: double.infinity,
      constraints: maxHeight == null
          ? null
          : BoxConstraints(maxHeight: maxHeight!),
      padding: padding,
      decoration: BoxDecoration(
        color: colors.codeStage,
        borderRadius: MeeraiRadii.radiusLg,
        border: Border.all(color: colors.border),
      ),
      child: lines.isEmpty
          ? Center(
              child: Text(
                emptyText,
                style: TextStyle(
                  fontSize: 12.5,
                  color: colors.codeStageForeground.withValues(alpha: 0.65),
                ),
              ),
            )
          : SelectableRegion(
              selectionControls: materialTextSelectionControls,
              child: ListView.builder(
                controller: scrollController,
                shrinkWrap: maxHeight != null,
                itemCount: lines.length,
                itemBuilder: (context, index) {
                  return Text(
                    lines[index],
                    style: MeeraiTypography.monoStyle(
                      12,
                      color: colors.codeStageForeground,
                    ),
                  );
                },
              ),
            ),
    );
    return box;
  }
}

class MeeraiSnippetCard extends StatelessWidget {
  const MeeraiSnippetCard({
    super.key,
    required this.title,
    required this.code,
    required this.onCopy,
  });

  final String title;
  final String code;
  final VoidCallback onCopy;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = MeeraiColors.of(context);

    return Material(
      color: colors.card,
      elevation: 0,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: MeeraiRadii.radiusXl,
        side: BorderSide(color: colors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
            decoration: BoxDecoration(
              color: colors.bandHeader,
              border: Border(bottom: BorderSide(color: colors.border)),
            ),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    title,
                    style: theme.textTheme.labelMedium?.copyWith(
                      fontWeight: FontWeight.w600,
                      color: colors.foreground,
                    ),
                  ),
                ),
                TextButton.icon(
                  style: MeeraiButtonStyles.compactText(context),
                  onPressed: onCopy,
                  icon: const Icon(Icons.copy, size: 13),
                  label: const Text('Copy'),
                ),
              ],
            ),
          ),
          Container(
            width: double.infinity,
            padding: const EdgeInsets.all(14),
            color: colors.codeStage,
            child: SelectableText(
              code,
              style: MeeraiTypography.monoStyle(
                12,
                color: colors.codeStageForeground,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
