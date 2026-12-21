import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class AppBanner extends StatelessWidget {
  const AppBanner({
    super.key,
    required this.message,
    this.title,
    this.bullets = const <String>[],
    this.tone = AppTone.info,
    this.icon,
    this.trailing,
    this.selectable = false,
  });

  final String message;
  final String? title;
  final List<String> bullets;
  final AppTone tone;
  final IconData? icon;
  final Widget? trailing;
  final bool selectable;

  IconData _defaultIcon() {
    return switch (tone) {
      AppTone.info => Icons.info_outline,
      AppTone.success => Icons.check_circle_outline,
      AppTone.warning => Icons.warning_amber_rounded,
      AppTone.destructive => Icons.error_outline,
      AppTone.primary => Icons.bolt_outlined,
      AppTone.neutral => Icons.info_outline,
    };
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = AppColors.of(context);
    final (Color semantic, _) = colors.toneColors(tone);
    final bg = colors.tintFill(semantic);

    Widget buildText(String value, TextStyle style) {
      if (selectable) {
        return SelectableText(value, style: style);
      }
      return Text(value, style: style);
    }

    final bodyStyle = TextStyle(
      fontSize: 13.5,
      height: 1.48,
      color: colors.foreground,
    );

    final isSingleLine = title == null && bullets.isEmpty;

    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: 14,
        vertical: AppSpacing.md,
      ),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.tintBorder(semantic)),
      ),
      child: Row(
        crossAxisAlignment:
            isSingleLine ? CrossAxisAlignment.center : CrossAxisAlignment.start,
        children: [
          Padding(
            padding: EdgeInsets.only(top: isSingleLine ? 0 : 1),
            child: Icon(icon ?? _defaultIcon(), size: 16, color: semantic),
          ),
          const SizedBox(width: AppSpacing.md),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                if (title != null) ...[
                  Text(
                    title!,
                    style: theme.textTheme.labelLarge?.copyWith(
                      fontWeight: FontWeight.w600,
                      color: semantic,
                    ),
                  ),
                  const SizedBox(height: 3),
                ],
                if (message.isNotEmpty) buildText(message, bodyStyle),
                for (final bullet in bullets) ...[
                  const SizedBox(height: 3),
                  buildText('• $bullet', bodyStyle),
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
    );
  }
}
