import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class AppCard extends StatelessWidget {
  const AppCard({
    super.key,
    this.title,
    this.subtitle,
    this.trailing,
    required this.child,
    this.footer,
    this.tone,
    this.padding = const EdgeInsets.all(AppSpacing.lg),
  });

  final String? title;
  final String? subtitle;
  final Widget? trailing;
  final Widget child;
  final Widget? footer;
  final AppTone? tone;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = AppColors.of(context);
    final isDestructive = tone == AppTone.destructive;
    final hasHeader = title != null || subtitle != null || trailing != null;

    return Container(
      decoration: BoxDecoration(
        color: isDestructive
            ? colors.tintFill(colors.destructive)
            : colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(
          color: isDestructive
              ? colors.tintBorder(colors.destructive)
              : colors.border,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          if (hasHeader)
            Padding(
              padding: const EdgeInsets.fromLTRB(18, 16, 18, 4),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        if (title != null)
                          Text(
                            title!,
                            style: theme.textTheme.titleSmall?.copyWith(
                              color: isDestructive
                                  ? colors.destructive
                                  : colors.foreground,
                            ),
                          ),
                        if (subtitle != null) ...[
                          const SizedBox(height: 2),
                          Text(
                            subtitle!,
                            style: TextStyle(
                              fontSize: 13.5,
                              height: 1.4,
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
              ),
            ),
          Padding(
            padding: hasHeader && padding == const EdgeInsets.all(AppSpacing.lg)
                ? const EdgeInsets.fromLTRB(18, 12, 18, 18)
                : padding,
            child: child,
          ),
          if (footer != null)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 11),
              color: colors.bandFooter,
              child: footer!,
            ),
        ],
      ),
    );
  }
}
