import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_switch.dart';
import 'tap_surface.dart';

class SwitchRow extends StatelessWidget {
  const SwitchRow({
    super.key,
    required this.title,
    this.subtitle,
    required this.value,
    required this.onChanged,
    this.switchKey,
    this.padding = const EdgeInsets.symmetric(vertical: AppSpacing.md),
  });

  final String title;
  final String? subtitle;
  final bool value;
  final ValueChanged<bool>? onChanged;
  final Key? switchKey;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final enabled = onChanged != null;

    return Semantics(
      toggled: value,
      enabled: enabled,
      label: title,
      hint: subtitle,
      child: TapSurface(
        borderRadius: AppRadii.radiusMd,
        onTap: enabled ? () => onChanged!(!value) : null,
        child: Padding(
          padding: padding,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              Expanded(
                child: ExcludeSemantics(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        title,
                        style: AppTypography.rowTitle(colors.foreground),
                      ),
                      if (subtitle != null) ...[
                        const SizedBox(height: 2),
                        Text(
                          subtitle!,
                          style: AppTypography.caption(
                            colors.mutedForeground,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              const SizedBox(width: AppSpacing.lg),
              ExcludeFocus(
                child: ExcludeSemantics(
                  child: AppSwitch(
                    key: switchKey,
                    value: value,
                    onChanged: onChanged,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
