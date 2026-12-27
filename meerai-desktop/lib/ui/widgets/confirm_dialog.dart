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

enum DeleteSessionAction { cancel, delete, compactAndNew }

Future<DeleteSessionAction> showDeleteSessionDialog(
  BuildContext context, {
  required String title,
  required String message,
  String deleteLabel = 'Delete',
  String compactLabel = 'Compact & New Session',
  String cancelLabel = 'Cancel',
  Key? deleteKey,
  Key? compactKey,
}) async {
  final action = await showDialog<DeleteSessionAction>(
    context: context,
    builder: (dialogContext) {
      final colors = AppColors.of(dialogContext);
      return FormDialog(
        title: title,
        icon: Icons.warning_amber_rounded,
        iconTone: AppTone.destructive,
        maxWidth: 480,
        body: Text(
          message,
          style: AppTypography.bodySecondary(
            colors.foreground.withValues(alpha: 0.85),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () =>
                Navigator.of(dialogContext).pop(DeleteSessionAction.cancel),
            child: Text(cancelLabel),
          ),
          OutlinedButton.icon(
            key: compactKey,
            onPressed: () =>
                Navigator.of(dialogContext)
                    .pop(DeleteSessionAction.compactAndNew),
            icon: const Icon(Icons.compress_outlined, size: 15),
            label: Text(compactLabel),
          ),
          FilledButton(
            key: deleteKey,
            style: FilledButton.styleFrom(
              backgroundColor: colors.destructive,
              foregroundColor: colors.destructiveForeground,
            ),
            onPressed: () =>
                Navigator.of(dialogContext).pop(DeleteSessionAction.delete),
            child: Text(deleteLabel),
          ),
        ],
      );
    },
  );
  return action ?? DeleteSessionAction.cancel;
}
