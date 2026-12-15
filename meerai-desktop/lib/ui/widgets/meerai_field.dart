import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiField extends StatelessWidget {
  const MeeraiField({
    super.key,
    required this.label,
    this.helperText,
    required this.child,
    this.trailing,
  });

  final String label;
  final String? helperText;
  final Widget child;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          label,
          style: TextStyle(
            fontSize: 12,
            fontWeight: FontWeight.w500,
            color: colors.foreground,
          ),
        ),
        const SizedBox(height: 6),
        Row(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            Expanded(child: child),
            if (trailing != null) ...[
              const SizedBox(width: MeeraiSpacing.sm),
              trailing!,
            ],
          ],
        ),
        if (helperText != null) ...[
          const SizedBox(height: 6),
          Text(
            helperText!,
            style: TextStyle(
              fontSize: 11.5,
              height: 1.35,
              color: colors.mutedForeground,
            ),
          ),
        ],
      ],
    );
  }
}
