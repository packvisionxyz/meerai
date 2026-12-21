import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class Field extends StatelessWidget {
  const Field({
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
    final colors = AppColors.of(context);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          label,
          style: TextStyle(
            fontSize: 13.5,
            fontWeight: FontWeight.w500,
            color: colors.mutedForeground,
          ),
        ),
        const SizedBox(height: 6),
        Row(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            Expanded(child: child),
            if (trailing != null) ...[
              const SizedBox(width: AppSpacing.sm),
              trailing!,
            ],
          ],
        ),
        if (helperText != null) ...[
          const SizedBox(height: 6),
          Text(
            helperText!,
            style: TextStyle(
              fontSize: 12.5,
              height: 1.35,
              color: colors.mutedForeground,
            ),
          ),
        ],
      ],
    );
  }
}
