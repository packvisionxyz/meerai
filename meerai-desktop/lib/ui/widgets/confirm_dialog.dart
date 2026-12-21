import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'form_dialog.dart';

Future<bool> showConfirmDialog(
  BuildContext context, {
  required String title,
  required String message,
  required String confirmLabel,
  String cancelLabel = 'Cancel',
  bool destructive = true,
  Key? confirmKey,
  IconData? icon,
  Widget? content,
}) async {
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (dialogContext) {
      final colors = AppColors.of(dialogContext);
      final accent = destructive ? colors.destructive : colors.primary;
      final accentFg = destructive
          ? colors.destructiveForeground
          : colors.primaryForeground;
      final resolvedIcon =
          icon ??
          (destructive ? Icons.warning_amber_rounded : Icons.help_outline);

      return FormDialog(
        title: title,
        icon: resolvedIcon,
        iconTone: destructive ? AppTone.destructive : AppTone.primary,
        maxWidth: 420,
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              message,
              style: AppTypography.bodySecondary(
                colors.foreground.withValues(alpha: 0.85),
              ),
            ),
            if (content != null) ...[
              const SizedBox(height: AppSpacing.md),
              content,
            ],
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(false),
            child: Text(cancelLabel),
          ),
          FilledButton(
            key: confirmKey,
            style: FilledButton.styleFrom(
              backgroundColor: accent,
              foregroundColor: accentFg,
            ),
            onPressed: () => Navigator.of(dialogContext).pop(true),
            child: Text(confirmLabel),
          ),
        ],
      );
    },
  );
  return confirmed == true;
}
