import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiSectionHeader extends StatelessWidget {
  const MeeraiSectionHeader({
    super.key,
    required this.title,
    this.description,
    this.icon,
    this.iconTone = MeeraiTone.primary,
    this.trailing,
  });

  final String title;
  final String? description;
  final IconData? icon;
  final MeeraiTone iconTone;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = MeeraiColors.of(context);
    final (Color iconColor, _) = colors.toneColors(iconTone);

    return Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        if (icon != null) ...[
          Container(
            width: 32,
            height: 32,
            decoration: BoxDecoration(
              color: iconColor.withValues(alpha: 0.10),
              borderRadius: MeeraiRadii.radiusLg,
              border: Border.all(color: iconColor.withValues(alpha: 0.20)),
            ),
            child: Icon(icon, size: 16, color: iconColor),
          ),
          const SizedBox(width: MeeraiSpacing.md),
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
                const SizedBox(height: 2),
                Text(
                  description!,
                  style: theme.textTheme.bodySmall?.copyWith(
                    color: colors.mutedForeground,
                  ),
                ),
              ],
            ],
          ),
        ),
        if (trailing != null) ...[
          const SizedBox(width: 12),
          trailing!,
        ],
      ],
    );
  }
}
