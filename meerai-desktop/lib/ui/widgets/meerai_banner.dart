import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiBanner extends StatelessWidget {
  const MeeraiBanner({
    super.key,
    required this.message,
    this.title,
    this.bullets = const <String>[],
    this.tone = MeeraiTone.info,
    this.icon,
    this.trailing,
    this.selectable = false,
  });

  final String message;
  final String? title;
  final List<String> bullets;
  final MeeraiTone tone;
  final IconData? icon;
  final Widget? trailing;
  final bool selectable;

  IconData _defaultIcon() {
    return switch (tone) {
      MeeraiTone.info => Icons.info_outline,
      MeeraiTone.success => Icons.check_circle_outline,
      MeeraiTone.warning => Icons.warning_amber_rounded,
      MeeraiTone.destructive => Icons.error_outline,
      MeeraiTone.primary => Icons.bolt_outlined,
      MeeraiTone.neutral => Icons.info_outline,
    };
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = MeeraiColors.of(context);
    final (Color semantic, _) = colors.toneColors(tone);
    final bg = colors.tintFill(semantic);
    final border = colors.tintBorder(semantic);

    Widget buildText(String value, TextStyle style) {
      if (selectable) {
        return SelectableText(value, style: style);
      }
      return Text(value, style: style);
    }

    final bodyStyle = TextStyle(
      fontSize: 12,
      height: 1.45,
      color: colors.foreground,
    );

    final isSingleLine = title == null && bullets.isEmpty;

    return Container(
      padding: const EdgeInsets.symmetric(
        horizontal: 14,
        vertical: MeeraiSpacing.md,
      ),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: MeeraiRadii.radiusLg,
        border: Border.all(color: border),
      ),
      child: Row(
        crossAxisAlignment:
            isSingleLine ? CrossAxisAlignment.center : CrossAxisAlignment.start,
        children: [
          Padding(
            padding: EdgeInsets.only(top: isSingleLine ? 0 : 1),
            child: Icon(icon ?? _defaultIcon(), size: 16, color: semantic),
          ),
          const SizedBox(width: MeeraiSpacing.md),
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
