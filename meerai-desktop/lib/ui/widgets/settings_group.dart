import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_divider.dart';
import 'tap_surface.dart';

class SettingsPageHeader extends StatelessWidget {
  const SettingsPageHeader({
    super.key,
    required this.title,
    this.subtitle,
    this.trailing,
  });

  final String title;
  final String? subtitle;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                title,
                style: AppTypography.pageTitle(colors.foreground),
              ),
              if (subtitle != null && subtitle!.isNotEmpty) ...[
                const SizedBox(height: 4),
                Text(
                  subtitle!,
                  style: AppTypography.bodySecondary(colors.mutedForeground),
                ),
              ],
            ],
          ),
        ),
        if (trailing != null) ...[
          const SizedBox(width: AppSpacing.md),
          trailing!,
        ],
      ],
    );
  }
}

class SettingsGroup extends StatelessWidget {
  const SettingsGroup({
    super.key,
    this.title,
    this.subtitle,
    this.trailing,
    required this.children,
  });

  final String? title;
  final String? subtitle;
  final Widget? trailing;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final hasHeader = title != null || subtitle != null || trailing != null;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (hasHeader) ...[
          Row(
            children: [
              if (title != null || (subtitle != null && subtitle!.isNotEmpty))
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (title != null)
                        Text(
                          title!,
                          style: AppTypography.settingsHeadingStyle(
                            colors.foreground,
                          ),
                        ),
                      if (subtitle != null && subtitle!.isNotEmpty) ...[
                        const SizedBox(height: 2),
                        Text(
                          subtitle!,
                          style: AppTypography.caption(colors.mutedForeground),
                        ),
                      ],
                    ],
                  ),
                )
              else
                const Spacer(),
              ?trailing,
            ],
          ),
          const SizedBox(height: 10),
        ],
        Container(
          decoration: BoxDecoration(
            color: colors.card,
            borderRadius: AppRadii.radiusLg,
            border: Border.all(color: colors.border),
          ),
          clipBehavior: Clip.antiAlias,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              for (var i = 0; i < children.length; i++) ...[
                if (i > 0) const AppDivider(),
                children[i],
              ],
            ],
          ),
        ),
      ],
    );
  }
}

class SettingsRow extends StatelessWidget {
  const SettingsRow({
    super.key,
    required this.title,
    this.subtitle,
    required this.trailing,
    this.onTap,
    this.padding = AppInsets.settingsRow,
  });

  final String title;
  final String? subtitle;
  final Widget trailing;
  final VoidCallback? onTap;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final row = Padding(
      padding: padding,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  title,
                  style: AppTypography.rowTitle(colors.foreground),
                ),
                if (subtitle != null && subtitle!.isNotEmpty) ...[
                  const SizedBox(height: 2),
                  Text(
                    subtitle!,
                    style: AppTypography.caption(colors.mutedForeground),
                  ),
                ],
              ],
            ),
          ),
          const SizedBox(width: 16),
          trailing,
        ],
      ),
    );
    if (onTap == null) return row;
    return TapSurface(
      semanticLabel: title,
      semanticHint: subtitle,
      onTap: onTap,
      child: row,
    );
  }
}

class SettingsFooterBar extends StatelessWidget {
  const SettingsFooterBar({
    super.key,
    this.leading,
    this.statusText,
    this.statusTone,
    this.actions = const <Widget>[],
    this.decorated = true,
  });

  final Widget? leading;
  final String? statusText;
  final AppTone? statusTone;
  final List<Widget> actions;
  final bool decorated;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final statusColor = statusTone != null
        ? colors.toneTextColor(statusTone!)
        : colors.mutedForeground;
    final statusWeight =
        statusTone == AppTone.destructive || statusTone == AppTone.success
        ? FontWeight.w500
        : FontWeight.w400;

    final row = ConstrainedBox(
      constraints: const BoxConstraints(minHeight: AppControlSize.toolbar),
      child: Row(
        children: [
          Expanded(
            child:
                leading ??
                (statusText != null
                    ? Text(
                        statusText!,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.controlLabel(
                          statusColor,
                          fontWeight: statusWeight,
                        ),
                      )
                    : const SizedBox.shrink()),
          ),
          if (actions.isNotEmpty) ...[
            const SizedBox(width: AppSpacing.md),
            Wrap(
              alignment: WrapAlignment.end,
              crossAxisAlignment: WrapCrossAlignment.center,
              spacing: AppSpacing.sm,
              runSpacing: AppSpacing.xs,
              children: actions,
            ),
          ],
        ],
      ),
    );

    if (!decorated) return row;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const AppDivider(),
        Container(
          color: colors.bandFooter,
          padding: AppInsets.dialogFooter,
          child: row,
        ),
      ],
    );
  }
}

class SettingsOfflineState extends StatelessWidget {
  const SettingsOfflineState({
    super.key,
    required this.message,
    this.icon = Icons.cloud_off_outlined,
  });

  final String message;
  final IconData icon;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(AppSpacing.xxl),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 28, color: colors.mutedForeground),
              const SizedBox(height: AppSpacing.sm),
              Text(
                message,
                textAlign: TextAlign.center,
                style: AppTypography.bodySecondary(colors.mutedForeground),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class OptionCard extends StatelessWidget {
  const OptionCard({
    super.key,
    this.cardKey,
    required this.icon,
    required this.title,
    this.description,
    required this.selected,
    required this.onTap,
  });

  final Key? cardKey;
  final IconData icon;
  final String title;
  final String? description;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final radius = AppRadii.radiusLg;
    return Material(
      key: cardKey,
      color: selected ? colors.tintFill(colors.activeAccent) : colors.card,
      borderRadius: radius,
      child: InkWell(
        onTap: onTap,
        borderRadius: radius,
        hoverColor: selected ? null : colors.hoverSurface,
        child: Container(
          padding: const EdgeInsets.all(14),
          decoration: BoxDecoration(
            borderRadius: radius,
            border: Border.all(
              color: selected ? colors.activeAccent : colors.border,
              width: selected ? 1.25 : 1.0,
            ),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                icon,
                size: 17,
                color: selected ? colors.foreground : colors.mutedForeground,
              ),
              const SizedBox(height: 10),
              Text(
                title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.0,
                  fontWeight: FontWeight.w600,
                  color: colors.foreground,
                ),
              ),
              if (description != null && description!.isNotEmpty) ...[
                const SizedBox(height: 3),
                Text(
                  description!,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12,
                    height: 1.35,
                    color: colors.mutedForeground,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class KeycapBadge extends StatelessWidget {
  const KeycapBadge({super.key, required this.keys});

  final String keys;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
      decoration: BoxDecoration(
        color: colors.surfaceElevated,
        borderRadius: AppRadii.radiusFull,
        border: Border.all(color: colors.border),
      ),
      child: Text(
        keys,
        style: AppTypography.monoStyle(
          11.5,
          color: colors.foreground,
          height: 1.2,
        ),
      ),
    );
  }
}
