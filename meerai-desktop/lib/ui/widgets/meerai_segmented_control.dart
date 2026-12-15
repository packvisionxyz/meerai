import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiSegmentOption<T> {
  const MeeraiSegmentOption({
    required this.value,
    required this.label,
    this.icon,
  });

  final T value;
  final String label;
  final IconData? icon;
}

class MeeraiSegmentedControl<T> extends StatelessWidget {
  const MeeraiSegmentedControl({
    super.key,
    required this.options,
    required this.value,
    required this.onChanged,
  });

  final List<MeeraiSegmentOption<T>> options;
  final T value;
  final ValueChanged<T> onChanged;

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);

    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(
        color: colors.muted.withValues(alpha: 0.65),
        borderRadius: MeeraiRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (var i = 0; i < options.length; i++) ...[
            if (i > 0) const SizedBox(width: 2),
            _SegmentItem<T>(
              option: options[i],
              selected: options[i].value == value,
              onTap: () => onChanged(options[i].value),
            ),
          ],
        ],
      ),
    );
  }
}

class _SegmentItem<T> extends StatelessWidget {
  const _SegmentItem({
    required this.option,
    required this.selected,
    required this.onTap,
  });

  final MeeraiSegmentOption<T> option;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);

    return Material(
      color: selected ? colors.card : Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: MeeraiRadii.radiusSm,
        side: selected
            ? BorderSide(color: colors.border)
            : BorderSide.none,
      ),
      child: InkWell(
        onTap: onTap,
        borderRadius: MeeraiRadii.radiusSm,
        child: Container(
          height: MeeraiControlSize.compact,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          alignment: Alignment.center,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (option.icon != null) ...[
                Icon(
                  option.icon,
                  size: 13.5,
                  color: selected ? colors.primary : colors.mutedForeground,
                ),
                const SizedBox(width: 5),
              ],
              Text(
                option.label,
                style: TextStyle(
                  fontSize: 12,
                  fontWeight: selected ? FontWeight.w500 : FontWeight.w400,
                  color: selected ? colors.foreground : colors.mutedForeground,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
