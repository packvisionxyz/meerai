import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_icons.dart';
import 'fade_menu.dart';

class SelectOption<T> {
  const SelectOption({
    required this.value,
    required this.label,
    this.leading,
    this.tooltip,
  });

  final T value;
  final String label;
  final Widget? leading;
  final String? tooltip;
}

class Select<T> extends StatefulWidget {
  const Select({
    super.key,
    required this.options,
    required this.value,
    required this.onChanged,
    this.hint,
    this.dense = false,
    this.enabled = true,
    this.dropdownKey,
  });

  final List<SelectOption<T>> options;
  final T? value;
  final ValueChanged<T?>? onChanged;
  final String? hint;
  final bool dense;
  final bool enabled;
  final Key? dropdownKey;

  @override
  State<Select<T>> createState() => _SelectState<T>();
}

class _SelectState<T> extends State<Select<T>> {
  final FocusNode _focusNode = FocusNode();
  bool _focused = false;
  bool _hovered = false;
  bool _menuOpen = false;

  @override
  void initState() {
    super.initState();
    _focusNode.addListener(_onFocusChanged);
  }

  @override
  void dispose() {
    _focusNode.removeListener(_onFocusChanged);
    _focusNode.dispose();
    super.dispose();
  }

  void _onFocusChanged() {
    if (_focusNode.hasFocus != _focused && mounted) {
      setState(() => _focused = _focusNode.hasFocus);
    }
  }

  bool get _isEnabled => widget.enabled && widget.onChanged != null;

  SelectOption<T>? get _selectedOption {
    if (widget.value == null) return null;
    for (final option in widget.options) {
      if (option.value == widget.value) return option;
    }
    return null;
  }

  Widget _buildLabel(
    SelectOption<T> option,
    Color color,
    double fontSize,
  ) {
    final text = Text(
      option.label,
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: TextStyle(
        fontSize: fontSize,
        fontWeight: FontWeight.w400,
        color: color,
      ),
    );
    if (option.leading == null) return text;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        option.leading!,
        const SizedBox(width: 6),
        Flexible(child: text),
      ],
    );
  }

  Future<void> _openMenu() async {
    if (!_isEnabled || widget.options.isEmpty) return;
    final anchorRect = anchorRectForContext(context);
    if (anchorRect == null) return;
    final fontSize = widget.dense ? 12.5 : 13.0;
    final currentValue = _selectedOption?.value;
    setState(() => _menuOpen = true);
    final result = await showFadeMenu<T>(
      context: context,
      anchorRect: anchorRect,
      offset: const Offset(0, 4),
      minWidth: anchorRect.width,
      maxHeight: 320,
      builder: (menuContext) {
        final colors = AppColors.of(menuContext);
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            for (final option in widget.options)
              _buildOptionRow(
                menuContext,
                colors,
                option,
                selected: option.value == currentValue,
                fontSize: fontSize,
              ),
          ],
        );
      },
    );
    if (mounted) {
      setState(() => _menuOpen = false);
    }
    if (result != null && widget.onChanged != null) {
      widget.onChanged!(result.value);
    }
  }

  Widget _buildOptionRow(
    BuildContext menuContext,
    AppColors colors,
    SelectOption<T> option, {
    required bool selected,
    required double fontSize,
  }) {
    final row = Material(
      color: Colors.transparent,
      child: InkWell(
        hoverColor: colors.hoverSurface,
        onTap: () => Navigator.of(
          menuContext,
        ).pop(MenuResult<T>(option.value)),
        child: Container(
          height: widget.dense ? 30 : 34,
          padding: const EdgeInsets.symmetric(horizontal: 11),
          color: selected ? colors.hoverSurface : Colors.transparent,
          alignment: Alignment.centerLeft,
          child: Row(
            children: [
              Expanded(
                child: _buildLabel(option, colors.foreground, fontSize),
              ),
              if (selected) ...[
                const SizedBox(width: 8),
                Icon(Icons.check, size: 14, color: colors.foreground),
              ],
            ],
          ),
        ),
      ),
    );

    if (option.tooltip != null && option.tooltip!.isNotEmpty) {
      return Tooltip(
        message: option.tooltip!,
        waitDuration: const Duration(milliseconds: 500),
        child: row,
      );
    }
    return row;
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final height = widget.dense
        ? AppControlSize.compact
        : AppControlSize.field;
    final fontSize = widget.dense ? 12.5 : 13.0;
    final isEnabled = _isEnabled;
    final selected = _selectedOption;

    final borderColor = (_focused || _menuOpen)
        ? colors.focusRing
        : (_hovered && isEnabled
              ? colors.foreground.withValues(alpha: 0.20)
              : colors.border);

    return Focus(
      focusNode: _focusNode,
      canRequestFocus: isEnabled,
      onKeyEvent: (_, event) {
        if (!isEnabled || event is! KeyDownEvent) {
          return KeyEventResult.ignored;
        }
        if (event.logicalKey == LogicalKeyboardKey.enter ||
            event.logicalKey == LogicalKeyboardKey.space ||
            event.logicalKey == LogicalKeyboardKey.arrowDown) {
          unawaited(_openMenu());
          return KeyEventResult.handled;
        }
        return KeyEventResult.ignored;
      },
      child: MouseRegion(
        cursor: isEnabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          key: widget.dropdownKey,
          behavior: HitTestBehavior.opaque,
          onTap: isEnabled ? () => unawaited(_openMenu()) : null,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 120),
            height: height,
            alignment: Alignment.center,
            padding: EdgeInsets.only(
              left: widget.dense ? 9 : 11,
              right: widget.dense ? 6 : 8,
            ),
            decoration: BoxDecoration(
              color: isEnabled
                  ? colors.surfaceInput
                  : colors.surfaceInput.withValues(alpha: 0.5),
              borderRadius: AppRadii.radiusMd,
              border: Border.all(
                color: borderColor,
                width: (_focused || _menuOpen)
                    ? AppBorderWidth.focus
                    : AppBorderWidth.hairline,
              ),
            ),
            child: Row(
              children: [
                Expanded(
                  child: selected != null
                      ? _buildLabel(
                          selected,
                          isEnabled
                              ? colors.foreground
                              : colors.mutedForeground,
                          fontSize,
                        )
                      : (widget.hint == null
                            ? const SizedBox.shrink()
                            : Text(
                                widget.hint!,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: fontSize,
                                  fontWeight: FontWeight.w400,
                                  color: colors.mutedForeground.withValues(
                                    alpha: 0.72,
                                  ),
                                ),
                              )),
                ),
                const SizedBox(width: 4),
                ChevronIcon(
                  direction: ChevronDirection.down,
                  size: widget.dense ? 15 : 16,
                  color: isEnabled
                      ? colors.mutedForeground
                      : colors.mutedForeground.withValues(alpha: 0.45),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
