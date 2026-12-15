import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiKeyValueRow extends StatelessWidget {
  const MeeraiKeyValueRow({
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
    final colors = MeeraiColors.of(context);

    return Container(
      padding: const EdgeInsets.symmetric(vertical: 7),
      decoration: showDivider
          ? BoxDecoration(
              border: Border(
                bottom: BorderSide(color: colors.border.withValues(alpha: 0.6)),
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
                fontSize: 12,
                color: colors.mutedForeground,
              ),
            ),
          ),
          Expanded(
            child: SelectableText(
              value,
              style: monospace
                  ? MeeraiTypography.monoStyle(12, color: colors.foreground)
                  : TextStyle(
                      fontSize: 12,
                      color: colors.foreground,
                      fontFeatures: MeeraiTypography.tabularFeatures,
                    ),
            ),
          ),
        ],
      ),
    );
  }
}
