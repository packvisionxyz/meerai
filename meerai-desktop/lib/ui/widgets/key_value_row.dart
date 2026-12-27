import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class KeyValueRow extends StatelessWidget {
  const KeyValueRow({
    super.key,
    required this.label,
    required this.value,
    this.monospace = false,
    this.labelWidth = 168,
    this.showDivider = false,
  });

  final String label;
  final String value;
  final bool monospace;
  final double labelWidth;
  final bool showDivider;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);

    return Container(
      padding: const EdgeInsets.symmetric(vertical: 7),
      decoration: showDivider
          ? BoxDecoration(
              border: Border(
                bottom: BorderSide(color: colors.hairline),
              ),
            )
          : null,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: labelWidth,
            child: Text(
              label,
              style: TextStyle(
                fontSize: 13.5,
                color: colors.mutedForeground,
              ),
            ),
          ),
          Expanded(
            child: SelectableText(
              value,
              style: monospace
                  ? AppTypography.monoStyle(13.5, color: colors.foreground)
                  : TextStyle(
                      fontSize: 13.5,
                      color: colors.foreground,
                      fontFeatures: AppTypography.tabularFeatures,
                    ),
            ),
          ),
        ],
      ),
    );
  }
}
