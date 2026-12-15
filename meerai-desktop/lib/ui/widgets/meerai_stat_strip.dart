import 'package:material_ui/material_ui.dart';

import '../../theme/meerai_theme.dart';

class MeeraiStatItem {
  const MeeraiStatItem({
    required this.label,
    required this.value,
    this.tone = MeeraiTone.neutral,
    this.pulse = false,
  });

  final String label;
  final String value;
  final MeeraiTone tone;
  final bool pulse;
}

class MeeraiStatStrip extends StatelessWidget {
  const MeeraiStatStrip({
    super.key,
    required this.items,
  });

  final List<MeeraiStatItem> items;

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);
    if (items.isEmpty) return const SizedBox.shrink();

    return Container(
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: MeeraiRadii.radiusXl,
        border: Border.all(color: colors.border),
      ),
      child: IntrinsicHeight(
        child: Row(
          children: [
            for (var i = 0; i < items.length; i++) ...[
              if (i > 0)
                Container(
                  width: 1,
                  color: colors.border,
                ),
              Expanded(
                child: _StatCell(item: items[i]),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _StatCell extends StatelessWidget {
  const _StatCell({required this.item});

  final MeeraiStatItem item;

  @override
  Widget build(BuildContext context) {
    final colors = MeeraiColors.of(context);
    final (Color dotColor, _) = colors.toneColors(item.tone);

    return Padding(
      padding: const EdgeInsets.symmetric(
        horizontal: MeeraiSpacing.lg,
        vertical: MeeraiSpacing.md,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 6,
                height: 6,
                decoration: BoxDecoration(
                  color: dotColor,
                  shape: BoxShape.circle,
                ),
              ),
              const SizedBox(width: 6),
              Flexible(
                child: Text(
                  item.label.toUpperCase(),
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11,
                    fontWeight: FontWeight.w500,
                    letterSpacing: 0.6,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Text(
            item.value,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 14,
              fontWeight: FontWeight.w600,
              color: colors.foreground,
              fontFeatures: MeeraiTypography.tabularFeatures,
            ),
          ),
        ],
      ),
    );
  }
}
