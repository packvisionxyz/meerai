import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiCard extends StatelessWidget {
  const MeeraiCard({
    super.key,
    this.title,
    this.subtitle,
    this.trailing,
    required this.child,
    this.footer,
    this.tone,
    this.padding = const EdgeInsets.all(MeeraiSpacing.lg),
  });

  final String? title;
  final String? subtitle;
  final Widget? trailing;
  final Widget child;
  final Widget? footer;
  final MeeraiTone? tone;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = MeeraiColors.of(context);
    final isDestructive = tone == MeeraiTone.destructive;
    final borderColor = isDestructive
        ? colors.tintBorder(colors.destructive)
        : colors.border;
    final hasHeader = title != null || subtitle != null || trailing != null;

    return Material(
      color: colors.card,
      elevation: 0,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: MeeraiRadii.radiusXl,
        side: BorderSide(color: borderColor),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          if (hasHeader)
            Container(
              padding: const EdgeInsets.symmetric(
                horizontal: MeeraiSpacing.lg,
                vertical: MeeraiSpacing.md,
              ),
              decoration: BoxDecoration(
                color: isDestructive
                    ? colors.tintFill(colors.destructive)
                    : colors.bandHeader,
                border: Border(bottom: BorderSide(color: borderColor)),
              ),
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
                          const SizedBox(height: 1),
                          Text(
                            subtitle!,
                            style: TextStyle(
                              fontSize: 11.5,
                              height: 1.35,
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
            padding: padding,
            child: child,
          ),
          if (footer != null)
            Container(
              padding:
                  const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
              decoration: BoxDecoration(
                color: colors.bandFooter,
                border: Border(top: BorderSide(color: borderColor)),
              ),
              child: footer!,
            ),
        ],
      ),
    );
  }
}
