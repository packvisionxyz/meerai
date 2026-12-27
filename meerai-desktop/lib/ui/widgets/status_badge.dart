import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'copy_button.dart';

class StatusBadge extends StatelessWidget {
  const StatusBadge({
    super.key,
    required this.label,
    this.tone = AppTone.neutral,
    this.pulse = false,
  });

  final String label;
  final AppTone tone;
  final bool pulse;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final (Color semantic, _) = colors.toneColors(tone);
    final bg = tone == AppTone.neutral
        ? colors.secondary
        : colors.tintFill(semantic);
    final fg = tone == AppTone.neutral
        ? colors.mutedForeground
        : colors.toneTextColor(tone);

    return MergeSemantics(
      child: SelectionContainer.disabled(
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8.5, vertical: 3),
          decoration: BoxDecoration(
            color: bg,
            borderRadius: AppRadii.radiusFull,
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              PulsingDot(color: semantic, pulse: pulse, size: 5.5),
              const SizedBox(width: 6),
              Flexible(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w500,
                    height: 1.2,
                    color: fg,
                    fontFeatures: AppTypography.tabularFeatures,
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

class WorkingDotsIndicator extends StatefulWidget {
  const WorkingDotsIndicator({super.key, this.size = 11.0, this.color});

  final double size;
  final Color? color;

  @override
  State<WorkingDotsIndicator> createState() => _WorkingDotsIndicatorState();
}

class _WorkingDotsIndicatorState extends State<WorkingDotsIndicator>
    with SingleTickerProviderStateMixin {
  late final AnimationController _controller = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 900),
  );
  bool _animating = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _syncAnimation();
  }

  void _syncAnimation() {
    final shouldAnimate =
        TickerMode.valuesOf(context).enabled &&
        !MediaQuery.disableAnimationsOf(context);
    if (shouldAnimate && !_animating) {
      _animating = true;
      _controller.repeat();
    } else if (!shouldAnimate && _animating) {
      _animating = false;
      _controller.stop();
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  double _alphaForDot(double phase, int clockwiseIndex) {
    final raw = (phase * 4.0 - clockwiseIndex) % 4.0;
    final dist = raw > 2.0 ? 4.0 - raw : raw;
    final wave = (1.0 - (dist / 1.5)).clamp(0.0, 1.0);
    return 0.26 + wave * 0.69;
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final baseColor = widget.color ?? colors.secondaryForeground;
    final dotSize = widget.size * 0.34;
    final gap = widget.size - dotSize * 2;

    Widget buildGrid(double phase) {
      Widget dot(int clockwiseIndex) => Container(
        width: dotSize,
        height: dotSize,
        decoration: BoxDecoration(
          color: baseColor.withValues(
            alpha: _animating ? _alphaForDot(phase, clockwiseIndex) : 0.72,
          ),
          shape: BoxShape.circle,
        ),
      );

      return SizedBox(
        width: widget.size,
        height: widget.size,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                dot(0),
                SizedBox(width: gap),
                dot(1),
              ],
            ),
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                dot(3),
                SizedBox(width: gap),
                dot(2),
              ],
            ),
          ],
        ),
      );
    }

    return Semantics(
      label: 'Working',
      child: AnimatedBuilder(
        animation: _controller,
        builder: (_, _) => buildGrid(_controller.value),
      ),
    );
  }
}

class SessionStatusDot extends StatelessWidget {
  const SessionStatusDot({
    super.key,
    required this.color,
    this.outerSize = 15.0,
    this.dotSize = 6.5,
    this.pulse = false,
  });

  final Color color;
  final double outerSize;
  final double dotSize;
  final bool pulse;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: outerSize,
      height: outerSize,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.20),
        shape: BoxShape.circle,
      ),
      child: PulsingDot(color: color, size: dotSize, pulse: pulse),
    );
  }
}
