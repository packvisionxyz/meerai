import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiStatusBadge extends StatefulWidget {
  const MeeraiStatusBadge({
    super.key,
    required this.label,
    this.tone = MeeraiTone.neutral,
    this.pulse = false,
  });

  final String label;
  final MeeraiTone tone;
  final bool pulse;

  @override
  State<MeeraiStatusBadge> createState() => _MeeraiStatusBadgeState();
}

class _MeeraiStatusBadgeState extends State<MeeraiStatusBadge>
    with SingleTickerProviderStateMixin {
  late final AnimationController _pulseController;

  @override
  void initState() {
    super.initState();
    _pulseController = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 1400),
    );
    if (widget.pulse) {
      _pulseController.repeat(reverse: true);
    }
  }

  @override
  void didUpdateWidget(covariant MeeraiStatusBadge oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.pulse != oldWidget.pulse) {
      if (widget.pulse) {
        _pulseController.repeat(reverse: true);
      } else {
        _pulseController.stop();
        _pulseController.value = 1;
      }
    }
  }

  @override
  void dispose() {
    _pulseController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);
    final (Color semantic, _) = colors.toneColors(widget.tone);
    final bg = widget.tone == MeeraiTone.neutral
        ? colors.secondary
        : colors.tintFill(semantic);
    final border = widget.tone == MeeraiTone.neutral
        ? colors.border
        : colors.tintBorder(semantic);
    final fg = widget.tone == MeeraiTone.neutral
        ? colors.mutedForeground
        : semantic;

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2.5),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: MeeraiRadii.radiusFull,
        border: Border.all(color: border),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          AnimatedBuilder(
            animation: _pulseController,
            builder: (context, child) {
              final opacity =
                  widget.pulse ? 0.35 + (0.65 * _pulseController.value) : 1.0;
              return Opacity(opacity: opacity, child: child);
            },
            child: Container(
              width: 6,
              height: 6,
              decoration: BoxDecoration(
                color: semantic,
                shape: BoxShape.circle,
              ),
            ),
          ),
          const SizedBox(width: 6),
          Text(
            widget.label,
            style: TextStyle(
              fontSize: 11,
              fontWeight: FontWeight.w500,
              color: fg,
              fontFeatures: MeeraiTypography.tabularFeatures,
            ),
          ),
        ],
      ),
    );
  }
}
