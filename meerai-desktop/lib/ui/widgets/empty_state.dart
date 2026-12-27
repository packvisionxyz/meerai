import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'status_badge.dart';

class EmptyState extends StatelessWidget {
  const EmptyState({
    super.key,
    this.icon,
    this.customIcon,
    required this.title,
    this.description,
    this.tone = AppTone.neutral,
    this.badge,
    this.actions = const <Widget>[],
    this.footer,
    this.maxWidth = 640,
  });

  final IconData? icon;
  final Widget? customIcon;
  final String title;
  final String? description;
  final AppTone tone;
  final String? badge;
  final List<Widget> actions;
  final Widget? footer;
  final double maxWidth;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isNeutral = tone == AppTone.neutral;
    final (Color accent, _) = colors.toneColors(tone);

    return Center(
      child: LayoutBuilder(
        builder: (context, constraints) {
          final compact = constraints.maxWidth < 520;
          return SingleChildScrollView(
            padding: EdgeInsets.all(
              compact ? AppSpacing.lg : AppSpacing.xl,
            ),
            child: ConstrainedBox(
              constraints: BoxConstraints(maxWidth: maxWidth),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (customIcon != null)
                    customIcon!
                  else if (icon != null)
                    Container(
                      width: 40,
                      height: 40,
                      decoration: BoxDecoration(
                        color: isNeutral
                            ? colors.card
                            : colors.tintFill(accent),
                        borderRadius: AppRadii.radiusMd,
                        border: Border.all(
                          color: isNeutral
                              ? colors.border
                              : colors.tintBorder(accent),
                        ),
                      ),
                      child: Icon(
                        icon,
                        size: 20,
                        color: isNeutral ? colors.mutedForeground : accent,
                      ),
                    ),
                  const SizedBox(height: AppSpacing.md),
                  if (badge != null) ...[
                    StatusBadge(label: badge!, tone: tone),
                    const SizedBox(height: AppSpacing.sm),
                  ],
                  Text(
                    title,
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontFamilyFallback: AppTypography.sansFallback,
                      fontSize: compact ? 17 : 19,
                      fontWeight: FontWeight.w500,
                      height: 1.25,
                      letterSpacing: -0.4,
                      color: colors.foreground,
                    ),
                  ),
                  if (description != null && description!.isNotEmpty) ...[
                    const SizedBox(height: 6),
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 460),
                      child: Text(
                        description!,
                        textAlign: TextAlign.center,
                        style: Theme.of(context).textTheme.bodySmall
                            ?.copyWith(color: colors.mutedForeground),
                      ),
                    ),
                  ],
                  if (actions.isNotEmpty) ...[
                    const SizedBox(height: AppSpacing.lg),
                    Wrap(
                      spacing: AppSpacing.sm,
                      runSpacing: AppSpacing.sm,
                      alignment: WrapAlignment.center,
                      children: actions,
                    ),
                  ],
                  if (footer != null) ...[
                    const SizedBox(height: AppSpacing.lg),
                    footer!,
                  ],
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}

class SidebarEmptyState extends StatelessWidget {
  const SidebarEmptyState({
    super.key,
    this.icon,
    required this.title,
    this.description,
    this.action,
    this.margin = const EdgeInsets.all(AppSpacing.md),
    this.expand = true,
  });

  final IconData? icon;
  final String title;
  final String? description;
  final Widget? action;
  final EdgeInsetsGeometry margin;
  final bool expand;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final inner = Container(
      margin: margin,
      padding: const EdgeInsets.symmetric(
        horizontal: AppSpacing.lg,
        vertical: AppSpacing.xl,
      ),
      decoration: BoxDecoration(
        color: colors.card.withValues(alpha: 0.45),
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.hairline),
      ),
      child: Center(
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (icon != null) ...[
                Icon(
                  icon,
                  size: 22,
                  color: colors.mutedForeground.withValues(alpha: 0.72),
                ),
                const SizedBox(height: AppSpacing.sm),
              ],
              Text(
                title,
                textAlign: TextAlign.center,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w500,
                  color: colors.foreground,
                ),
              ),
              if (description != null && description!.isNotEmpty) ...[
                const SizedBox(height: 4),
                Text(
                  description!,
                  textAlign: TextAlign.center,
                  style: TextStyle(
                    fontSize: 13.0,
                    height: 1.4,
                    color: colors.mutedForeground,
                  ),
                ),
              ],
              if (action != null) ...[
                const SizedBox(height: AppSpacing.md),
                action!,
              ],
            ],
          ),
        ),
      ),
    );
    return expand ? SizedBox.expand(child: inner) : inner;
  }
}
