import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class PulsingDot extends StatefulWidget {
  const PulsingDot({
    super.key,
    required this.color,
    this.size = 6.0,
    this.pulse = false,
  });

  final Color color;
  final double size;
  final bool pulse;

  @override
  State<PulsingDot> createState() => _PulsingDotState();
}

class _PulsingDotState extends State<PulsingDot>
    with SingleTickerProviderStateMixin {
  late final AnimationController _controller;
  bool _disableAnimations = false;

  @override
  void initState() {
    super.initState();
    _controller = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 1400),
    );
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final disabled = MediaQuery.disableAnimationsOf(context);
    if (disabled != _disableAnimations) {
      _disableAnimations = disabled;
    }
    _syncAnimation();
  }

  @override
  void didUpdateWidget(covariant PulsingDot oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.pulse != oldWidget.pulse) {
      _syncAnimation();
    }
  }

  void _syncAnimation() {
    if (widget.pulse && !_disableAnimations) {
      if (!_controller.isAnimating) {
        _controller.repeat(reverse: true);
      }
    } else {
      _controller.stop();
      _controller.value = 1.0;
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final animate = widget.pulse && !_disableAnimations;
    return AnimatedBuilder(
      animation: _controller,
      builder: (context, child) {
        final opacity = animate ? 0.35 + (0.65 * _controller.value) : 1.0;
        return Opacity(opacity: opacity, child: child);
      },
      child: Container(
        width: widget.size,
        height: widget.size,
        decoration: BoxDecoration(color: widget.color, shape: BoxShape.circle),
      ),
    );
  }
}

class CopyButton extends StatefulWidget {
  const CopyButton({
    super.key,
    required this.text,
    this.tooltip = 'Copy',
    this.compactLabel,
    this.height,
    this.iconSize = 13.5,
    this.buttonKey,
    this.color,
    this.copiedColor,
    this.onCopied,
  });

  final String text;
  final String tooltip;
  final String? compactLabel;
  final double? height;
  final double iconSize;
  final Key? buttonKey;
  final Color? color;
  final Color? copiedColor;
  final VoidCallback? onCopied;

  @override
  State<CopyButton> createState() => _CopyButtonState();
}

class _CopyButtonState extends State<CopyButton> {
  Timer? _resetTimer;
  bool _copied = false;
  bool _focused = false;
  bool _hovered = false;

  @override
  void dispose() {
    _resetTimer?.cancel();
    super.dispose();
  }

  void _copy() {
    unawaited(Clipboard.setData(ClipboardData(text: widget.text)));
    widget.onCopied?.call();
    _resetTimer?.cancel();
    setState(() => _copied = true);
    _resetTimer = Timer(const Duration(milliseconds: 1500), () {
      if (mounted) {
        setState(() => _copied = false);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final baseColor = widget.color ?? colors.mutedForeground;
    final successColor = widget.copiedColor ?? colors.successText;
    final activeColor = _copied
        ? successColor
        : (_hovered ? colors.foreground : baseColor);
    final icon = _copied ? Icons.check : Icons.copy_outlined;
    final label = _copied ? 'Copied' : widget.tooltip;

    if (widget.compactLabel != null) {
      final hasHeight = widget.height != null;
      final radius = hasHeight ? AppRadii.radiusMd : AppRadii.radiusSm;
      return SelectionContainer.disabled(
        child: Semantics(
          button: true,
          label: label,
          child: Tooltip(
            message: label,
            child: FocusableActionDetector(
              onShowFocusHighlight: (v) {
                if (_focused != v) setState(() => _focused = v);
              },
              actions: <Type, Action<Intent>>{
                ActivateIntent: CallbackAction<ActivateIntent>(
                  onInvoke: (_) {
                    _copy();
                    return null;
                  },
                ),
              },
              child: MouseRegion(
                onEnter: (_) => setState(() => _hovered = true),
                onExit: (_) => setState(() => _hovered = false),
                child: Material(
                  color: Colors.transparent,
                  borderRadius: radius,
                  child: InkWell(
                    key: widget.buttonKey,
                    onTap: _copy,
                    hoverColor: Colors.transparent,
                    borderRadius: radius,
                    child: AnimatedContainer(
                      duration: const Duration(milliseconds: 120),
                      curve: Curves.easeOut,
                      height: widget.height,
                      alignment: hasHeight ? Alignment.center : null,
                      padding: hasHeight
                          ? const EdgeInsets.symmetric(horizontal: 10)
                          : const EdgeInsets.symmetric(
                              horizontal: 6,
                              vertical: 3,
                            ),
                      decoration: BoxDecoration(
                        color: _hovered
                            ? colors.hoverSurface
                            : (hasHeight
                                  ? colors.secondary
                                  : Colors.transparent),
                        borderRadius: radius,
                      ),
                      foregroundDecoration: _focused
                          ? BoxDecoration(
                              borderRadius: radius,
                              border: Border.all(
                                color: colors.focusRing,
                                width: 1.5,
                              ),
                            )
                          : null,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(icon, size: widget.iconSize, color: activeColor),
                          const SizedBox(width: 6),
                          Text(
                            _copied ? 'Copied' : widget.compactLabel!,
                            style: TextStyle(
                              fontSize: 13.0,
                              height: hasHeight ? 1.0 : null,
                              fontWeight: FontWeight.w500,
                              color: activeColor,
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

    return Semantics(
      button: true,
      label: label,
      child: IconButton(
        key: widget.buttonKey,
        tooltip: label,
        onPressed: _copy,
        icon: Icon(icon, size: widget.iconSize, color: activeColor),
        constraints: const BoxConstraints.tightFor(width: 26, height: 26),
        padding: EdgeInsets.zero,
      ),
    );
  }
}
