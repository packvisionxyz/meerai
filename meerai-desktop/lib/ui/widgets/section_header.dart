import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class SectionHeader extends StatelessWidget {
  const SectionHeader({
    super.key,
    required this.title,
    this.description,
    this.icon,
    this.iconTone = AppTone.neutral,
    this.trailing,
  });

  final String title;
  final String? description;
  final IconData? icon;
  final AppTone iconTone;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = AppColors.of(context);
    final isNeutral = iconTone == AppTone.neutral;
    final (Color iconColor, _) = colors.toneColors(iconTone);

    return Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (icon != null) ...[
          Container(
            width: 34,
            height: 34,
            decoration: BoxDecoration(
              color: isNeutral ? colors.card : colors.tintFill(iconColor),
              borderRadius: AppRadii.radiusMd,
              border: Border.all(
                color: isNeutral ? colors.border : colors.tintBorder(iconColor),
              ),
            ),
            child: Icon(
              icon,
              size: 17,
              color: isNeutral ? colors.foreground : iconColor,
            ),
          ),
          const SizedBox(width: AppSpacing.md),
        ],
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                title,
                style: theme.textTheme.titleLarge?.copyWith(
                  color: colors.foreground,
                ),
              ),
              if (description != null) ...[
                const SizedBox(height: 3),
                Text(
                  description!,
                  style: TextStyle(
                    fontSize: 12.5,
                    height: 1.42,
                    color: colors.mutedForeground,
                  ),
                ),
              ],
            ],
          ),
        ),
        if (trailing != null) ...[const SizedBox(width: 12), trailing!],
      ],
    );
  }
}
