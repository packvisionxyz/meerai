import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class AppSwitch extends StatefulWidget {
  const AppSwitch({
    super.key,
    required this.value,
    this.onChanged,
    this.label,
  });

  final bool value;
  final ValueChanged<bool>? onChanged;
  final String? label;

  @override
  State<AppSwitch> createState() => _AppSwitchState();
}

class _AppSwitchState extends State<AppSwitch> {
  bool _focused = false;
  bool _hovered = false;

  void _toggle() {
    widget.onChanged?.call(!widget.value);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final enabled = widget.onChanged != null;
    final trackColor = widget.value
        ? ((_hovered && enabled)
              ? Color.alphaBlend(
                  Colors.white.withValues(alpha: 0.12),
                  colors.activeAccent,
                )
              : colors.activeAccent)
        : ((_hovered && enabled)
              ? colors.switchTrackOffHover
              : colors.switchTrackOff);
    final trackBorder = widget.value
        ? Colors.transparent
        : colors.switchTrackOffHover;

    return Semantics(
      toggled: widget.value,
      enabled: enabled,
      label: widget.label,
      child: FocusableActionDetector(
        enabled: enabled,
        mouseCursor:
            enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
        onShowFocusHighlight: (focused) {
          if (_focused != focused) setState(() => _focused = focused);
        },
        actions: <Type, Action<Intent>>{
          ActivateIntent: CallbackAction<ActivateIntent>(
            onInvoke: (_) {
              if (enabled) _toggle();
              return null;
            },
          ),
        },
        child: MouseRegion(
          cursor:
              enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
          onEnter: (_) {
            if (!_hovered) setState(() => _hovered = true);
          },
          onExit: (_) {
            if (_hovered) setState(() => _hovered = false);
          },
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: enabled ? _toggle : null,
            child: Opacity(
              opacity: enabled ? 1.0 : 0.45,
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 150),
                curve: Curves.easeOutCubic,
                width: 36,
                height: 20,
                padding: const EdgeInsets.all(2),
                decoration: BoxDecoration(
                  color: trackColor,
                  borderRadius: AppRadii.radiusFull,
                  border: Border.all(
                    color: _focused ? colors.focusRing : trackBorder,
                    width: _focused ? 2 : 1,
                  ),
                  boxShadow: _focused
                      ? [
                          BoxShadow(
                            color: colors.focusRing.withValues(alpha: 0.35),
                            blurRadius: 0,
                            spreadRadius: 2,
                          ),
                        ]
                      : const [],
                ),
                child: AnimatedAlign(
                  duration: const Duration(milliseconds: 150),
                  curve: Curves.easeOutCubic,
                  alignment:
                      widget.value ? Alignment.centerRight : Alignment.centerLeft,
                  child: Container(
                    width: 14,
                    height: 14,
                    decoration: const BoxDecoration(
                      color: Colors.white,
                      shape: BoxShape.circle,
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
