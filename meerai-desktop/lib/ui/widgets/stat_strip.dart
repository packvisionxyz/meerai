import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'copy_button.dart';

class StatItem {
  const StatItem({
    required this.label,
    required this.value,
    this.tone = AppTone.neutral,
    this.pulse = false,
  });

  final String label;
  final String value;
  final AppTone tone;
  final bool pulse;
}

class StatStrip extends StatelessWidget {
  const StatStrip({super.key, required this.items});

  final List<StatItem> items;

  @override
  Widget build(BuildContext context) {
    if (items.isEmpty) return const SizedBox.shrink();

    return LayoutBuilder(
      builder: (context, constraints) {
        final useGrid =
            items.length >= 3 && constraints.maxWidth < items.length * 125;

        if (!useGrid) {
          return IntrinsicHeight(
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (var i = 0; i < items.length; i++) ...[
                  if (i > 0) const SizedBox(width: AppSpacing.sm),
                  Expanded(child: _StatCell(item: items[i])),
                ],
              ],
            ),
          );
        }

        final rows = <List<StatItem>>[];
        for (var i = 0; i < items.length; i += 2) {
          rows.add(items.sublist(i, (i + 2).clamp(0, items.length)));
        }
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            for (var r = 0; r < rows.length; r++) ...[
              if (r > 0) const SizedBox(height: AppSpacing.sm),
              IntrinsicHeight(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Expanded(child: _StatCell(item: rows[r][0])),
                    const SizedBox(width: AppSpacing.sm),
                    Expanded(
                      child: rows[r].length > 1
                          ? _StatCell(item: rows[r][1])
                          : const SizedBox.shrink(),
                    ),
                  ],
                ),
              ),
            ],
          ],
        );
      },
    );
  }
}

class _StatCell extends StatelessWidget {
  const _StatCell({required this.item});

  final StatItem item;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final (Color dotColor, _) = colors.toneColors(item.tone);

    return Container(
      constraints: const BoxConstraints(minHeight: 64),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisAlignment: MainAxisAlignment.center,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              PulsingDot(color: dotColor, pulse: item.pulse, size: 5.5),
              const SizedBox(width: 6),
              Flexible(
                child: Text(
                  item.label.toUpperCase(),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.sectionLabelStyle(
                    colors.mutedForeground,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Text(
            item.value,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 17,
              fontWeight: FontWeight.w600,
              letterSpacing: -0.3,
              color: colors.foreground,
              fontFeatures: AppTypography.tabularFeatures,
            ),
          ),
        ],
      ),
    );
  }
}
