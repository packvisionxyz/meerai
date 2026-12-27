import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class SearchField extends StatelessWidget {
  const SearchField({
    super.key,
    required this.controller,
    this.hintText = 'Search…',
    this.autofocus = false,
    this.onChanged,
    this.onSubmitted,
    this.fieldKey,
    this.compact = false,
    this.height,
    this.pill = true,
    this.onClear,
  });

  final TextEditingController controller;
  final String hintText;
  final bool autofocus;
  final ValueChanged<String>? onChanged;
  final ValueChanged<String>? onSubmitted;
  final Key? fieldKey;
  final bool compact;
  final double? height;
  final bool pill;
  final VoidCallback? onClear;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final height = this.height ?? (compact ? 32.0 : AppControlSize.field);
    final radius = pill ? AppRadii.radiusFull : AppRadii.radiusMd;

    return ValueListenableBuilder<TextEditingValue>(
      valueListenable: controller,
      builder: (context, value, _) {
        final hasText = value.text.isNotEmpty;
        return SizedBox(
          height: height,
          child: TextField(
            key: fieldKey,
            controller: controller,
            autofocus: autofocus,
            onChanged: onChanged,
            onSubmitted: onSubmitted,
            style: AppTypography.controlLabel(
              colors.foreground,
              fontWeight: FontWeight.w400,
            ),
            decoration: InputDecoration(
              isDense: true,
              constraints: BoxConstraints.tightFor(height: height),
              contentPadding: EdgeInsets.symmetric(
                horizontal: pill ? 14 : 10,
                vertical: 6,
              ),
              prefixIcon: Icon(
                Icons.search,
                size: compact ? 14 : 15,
                color: colors.mutedForeground,
              ),
              prefixIconConstraints: BoxConstraints.tightFor(
                width: pill ? (compact ? 32 : 36) : (compact ? 30 : 34),
                height: height,
              ),
              suffixIcon: hasText
                  ? IconButton(
                      tooltip: 'Clear search',
                      onPressed: () {
                        controller.clear();
                        onClear?.call();
                        onChanged?.call('');
                      },
                      icon: Icon(
                        Icons.close,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                      constraints: BoxConstraints.tightFor(
                        width: compact ? 28 : 32,
                        height: height,
                      ),
                      padding: EdgeInsets.zero,
                    )
                  : null,
              suffixIconConstraints: BoxConstraints.tightFor(
                width: compact ? 28 : 32,
                height: height,
              ),
              hintText: hintText,
              border: OutlineInputBorder(
                borderRadius: radius,
                borderSide: BorderSide(color: colors.border),
              ),
              enabledBorder: OutlineInputBorder(
                borderRadius: radius,
                borderSide: BorderSide(color: colors.border),
              ),
              focusedBorder: OutlineInputBorder(
                borderRadius: radius,
                borderSide: BorderSide(
                  color: colors.focusRing,
                  width: AppBorderWidth.focus,
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}
