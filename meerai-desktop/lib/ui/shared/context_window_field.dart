import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'context_window_parser.dart';

class ContextWindowField extends StatelessWidget {
  const ContextWindowField({
    super.key,
    required this.controller,
    this.label = 'Max context window',
    this.hintText = 'Model default',
    this.fieldKey,
    this.enabled = true,
    this.onChanged,
    this.onSubmitted,
    this.trailing,
    this.helperText,
  });

  final TextEditingController controller;
  final String label;
  final String hintText;
  final Key? fieldKey;
  final bool enabled;
  final ValueChanged<String>? onChanged;
  final ValueChanged<String>? onSubmitted;
  final Widget? trailing;
  final String? helperText;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final raw = controller.text.trim();
    final parsed = parseContextWindowInput(raw);
    final errorText = raw.isNotEmpty && !parsed.isOk ? parsed.error : null;
    final formatted = formatContextWindowHint(raw);
    final helper = errorText != null ? null : (formatted ?? helperText);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          label,
          style: TextStyle(
            fontSize: 14.5,
            fontWeight: FontWeight.w500,
            color: colors.mutedForeground,
          ),
        ),
        const SizedBox(height: 6),
        Row(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            Expanded(
              child: TextField(
                key: fieldKey,
                controller: controller,
                enabled: enabled,
                onChanged: onChanged,
                onSubmitted: onSubmitted,
                style: AppTypography.monoStyle(13.5, color: colors.foreground),
                decoration: InputDecoration(
                  hintText: hintText,
                  suffixText: 'tokens',
                  suffixStyle: TextStyle(
                    fontSize: 13.0,
                    fontWeight: FontWeight.w400,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            ),
            if (trailing != null) ...[
              const SizedBox(width: AppSpacing.sm),
              trailing!,
            ],
          ],
        ),
        if (errorText != null) ...[
          const SizedBox(height: 6),
          Text(
            errorText,
            style: TextStyle(
              fontSize: 12.5,
              height: 1.35,
              color: colors.destructiveText,
            ),
          ),
        ] else if (helper != null) ...[
          const SizedBox(height: 6),
          Text(
            helper,
            style: TextStyle(
              fontSize: 12.5,
              height: 1.35,
              color: colors.mutedForeground,
            ),
          ),
        ],
      ],
    );
  }
}
