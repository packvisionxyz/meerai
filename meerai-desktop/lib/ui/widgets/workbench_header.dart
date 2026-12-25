import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class WorkbenchHeader extends StatelessWidget {
  const WorkbenchHeader({
    super.key,
    required this.leading,
    required this.center,
    this.trailing = const [],
    this.height = 40,
    this.showBottomBorder = false,
    this.backgroundColor,
    this.padding = const EdgeInsets.symmetric(horizontal: AppSpacing.md),
  });

  final Widget leading;
  final Widget center;
  final List<Widget> trailing;
  final double height;
  final bool showBottomBorder;
  final Color? backgroundColor;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      height: height,
      padding: padding,
      decoration: BoxDecoration(
        color: backgroundColor ?? colors.chatSurface,
        border: showBottomBorder
            ? Border(bottom: BorderSide(color: colors.hairline))
            : null,
      ),
      child: Row(
        children: [
          Flexible(flex: 0, child: leading),
          const SizedBox(width: AppSpacing.sm),
          Expanded(child: center),
          for (final action in trailing) ...[const SizedBox(width: 4), action],
        ],
      ),
    );
  }
}

class HeaderIconButton extends StatelessWidget {
  const HeaderIconButton({
    super.key,
    required this.tooltip,
    required this.icon,
    required this.onPressed,
    this.iconColor,
  });

  final String tooltip;
  final IconData icon;
  final VoidCallback? onPressed;
  final Color? iconColor;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return IconButton(
      tooltip: tooltip,
      onPressed: onPressed,
      icon: Icon(icon, size: 16, color: iconColor),
      constraints: const BoxConstraints.tightFor(width: 28, height: 28),
      padding: EdgeInsets.zero,
      color: colors.mutedForeground,
    );
  }
}

class NoticeBanner extends StatelessWidget {
  const NoticeBanner({
    super.key,
    required this.message,
    required this.tone,
    this.onDismiss,
    this.actions = const [],
    this.scrollable = false,
    this.maxHeight = 160,
    this.icon,
    this.margin = const EdgeInsets.fromLTRB(12, 8, 12, 0),
  });

  final String message;
  final AppTone tone;
  final VoidCallback? onDismiss;
  final List<Widget> actions;
  final bool scrollable;
  final double maxHeight;
  final IconData? icon;
  final EdgeInsetsGeometry margin;

  IconData _defaultIcon() {
    return switch (tone) {
      AppTone.destructive => Icons.error_outline,
      AppTone.warning => Icons.warning_amber_rounded,
      AppTone.success => Icons.check_circle_outline,
      _ => Icons.info_outline,
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final (Color semantic, _) = colors.toneColors(tone);
    final fg = colors.toneTextColor(tone);
    return Container(
      width: double.infinity,
      margin: margin,
      padding: const EdgeInsets.symmetric(
        horizontal: AppSpacing.md,
        vertical: 8,
      ),
      decoration: BoxDecoration(
        color: colors.tintFill(semantic),
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.tintBorder(semantic)),
      ),
      child: Row(
        crossAxisAlignment:
            scrollable ? CrossAxisAlignment.start : CrossAxisAlignment.center,
        children: [
          Padding(
            padding: EdgeInsets.only(top: scrollable ? 2 : 0),
            child: Icon(icon ?? _defaultIcon(), size: 14, color: fg),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: scrollable
                ? ConstrainedBox(
                    constraints: BoxConstraints(maxHeight: maxHeight),
                    child: SingleChildScrollView(
                      child: SelectableText(
                        message,
                        style: TextStyle(fontSize: 13.0, color: fg),
                      ),
                    ),
                  )
                : Text(
                    message,
                    style: TextStyle(fontSize: 13.0, color: fg),
                  ),
          ),
          for (final action in actions) ...[
            const SizedBox(width: 8),
            action,
          ],
          if (onDismiss != null)
            IconButton(
              tooltip: 'Dismiss',
              onPressed: onDismiss,
              icon: Icon(Icons.close, size: 14, color: fg),
              constraints: const BoxConstraints.tightFor(width: 22, height: 22),
              padding: EdgeInsets.zero,
            ),
        ],
      ),
    );
  }
}
