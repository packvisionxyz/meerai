import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class SegmentOption<T> {
  const SegmentOption({
    required this.value,
    required this.label,
    this.icon,
    this.optionKey,
  });

  final T value;
  final String label;
  final IconData? icon;
  final Key? optionKey;
}

class SegmentedControl<T> extends StatelessWidget {
  const SegmentedControl({
    super.key,
    required this.options,
    required this.value,
    required this.onChanged,
    this.expand = false,
  });

  final List<SegmentOption<T>> options;
  final T value;
  final ValueChanged<T> onChanged;
  final bool expand;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);

    final row = Row(
      mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
      children: [
        for (var i = 0; i < options.length; i++) ...[
          if (i > 0) const SizedBox(width: 2),
          if (expand)
            Expanded(
              child: _SegmentItem<T>(
                option: options[i],
                selected: options[i].value == value,
                onTap: () => onChanged(options[i].value),
                pill: true,
              ),
            )
          else
            _SegmentItem<T>(
              option: options[i],
              selected: options[i].value == value,
              onTap: () => onChanged(options[i].value),
              pill: true,
            ),
        ],
      ],
    );

    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(
        color: colors.surfaceInput,
        borderRadius: AppRadii.radiusFull,
        border: Border.all(color: colors.border),
      ),
      child: expand
          ? row
          : SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: row,
            ),
    );
  }
}

class SegmentedGrid<T> extends StatelessWidget {
  const SegmentedGrid({
    super.key,
    required this.options,
    required this.value,
    required this.onChanged,
    this.columns = 2,
  });

  final List<SegmentOption<T>> options;
  final T value;
  final ValueChanged<T> onChanged;
  final int columns;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final rows = <List<SegmentOption<T>>>[];
    for (var i = 0; i < options.length; i += columns) {
      rows.add(options.sublist(i, (i + columns).clamp(0, options.length)));
    }
    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(
        color: colors.surfaceInput,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (var r = 0; r < rows.length; r++) ...[
            if (r > 0) const SizedBox(height: 2),
            Row(
              children: [
                for (var i = 0; i < rows[r].length; i++) ...[
                  if (i > 0) const SizedBox(width: 2),
                  Expanded(
                    child: _SegmentItem<T>(
                      option: rows[r][i],
                      selected: rows[r][i].value == value,
                      onTap: () => onChanged(rows[r][i].value),
                    ),
                  ),
                ],
                for (var i = rows[r].length; i < columns; i++) ...[
                  const SizedBox(width: 2),
                  const Expanded(child: SizedBox.shrink()),
                ],
              ],
            ),
          ],
        ],
      ),
    );
  }
}

class _SegmentItem<T> extends StatefulWidget {
  const _SegmentItem({
    required this.option,
    required this.selected,
    required this.onTap,
    this.pill = false,
  });

  final SegmentOption<T> option;
  final bool selected;
  final VoidCallback onTap;
  final bool pill;

  @override
  State<_SegmentItem<T>> createState() => _SegmentItemState<T>();
}

class _SegmentItemState<T> extends State<_SegmentItem<T>> {
  bool _focused = false;
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isLight = colors.brightness == Brightness.light;
    final itemRadius =
        widget.pill ? AppRadii.radiusFull : AppRadii.radiusSm;
    final selected = widget.selected;
    final option = widget.option;
    final fg = (selected || _hovered)
        ? colors.foreground
        : colors.mutedForeground;

    return Semantics(
      selected: selected,
      inMutuallyExclusiveGroup: true,
      button: true,
      label: option.label,
      child: FocusableActionDetector(
        onShowFocusHighlight: (focused) {
          if (_focused != focused) setState(() => _focused = focused);
        },
        actions: <Type, Action<Intent>>{
          ActivateIntent: CallbackAction<ActivateIntent>(
            onInvoke: (_) {
              widget.onTap();
              return null;
            },
          ),
        },
        child: MouseRegion(
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 120),
            curve: Curves.easeOut,
            key: option.optionKey,
            decoration: BoxDecoration(
              color: selected
                  ? colors.surfaceElevated
                  : (_hovered ? colors.hoverSurface : Colors.transparent),
              borderRadius: itemRadius,
              border: _focused
                  ? Border.all(color: colors.focusRing, width: 1.5)
                  : (selected
                        ? Border.all(color: colors.border)
                        : Border.all(color: Colors.transparent)),
              boxShadow: selected && isLight
                  ? [
                      BoxShadow(
                        blurRadius: 4,
                        offset: const Offset(0, 1),
                        color: colors.ambientShadow,
                      ),
                    ]
                  : const [],
            ),
            child: Material(
              color: Colors.transparent,
              borderRadius: itemRadius,
              child: InkWell(
                onTap: widget.onTap,
                canRequestFocus: false,
                hoverColor: Colors.transparent,
                borderRadius: itemRadius,
                child: Container(
                  height: AppControlSize.compact,
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  alignment: Alignment.center,
                  child: ExcludeSemantics(
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (option.icon != null) ...[
                          Icon(option.icon, size: 13.5, color: fg),
                          const SizedBox(width: 5),
                        ],
                        Flexible(
                          child: Text(
                            option.label,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 13.5,
                              fontWeight: selected
                                  ? FontWeight.w500
                                  : FontWeight.w400,
                              color: fg,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
