import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'tap_surface.dart';

class StarterPrompt {
  const StarterPrompt({
    required this.icon,
    required this.title,
    required this.prompt,
  });

  final IconData icon;
  final String title;
  final String prompt;
}

class StarterPromptList extends StatelessWidget {
  const StarterPromptList({
    super.key,
    required this.prompts,
    required this.onSelected,
    this.maxWidth = 420,
  });

  final List<StarterPrompt> prompts;
  final ValueChanged<StarterPrompt> onSelected;
  final double maxWidth;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ConstrainedBox(
      constraints: BoxConstraints(maxWidth: maxWidth),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final prompt in prompts)
            TapSurface(
              tooltip: prompt.prompt,
              semanticLabel: prompt.title,
              semanticHint: prompt.prompt,
              onTap: () => onSelected(prompt),
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 10,
                  vertical: 8,
                ),
                child: Row(
                  children: [
                    Icon(prompt.icon, size: 15, color: colors.mutedForeground),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        prompt.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13.5,
                          color: colors.foreground.withValues(alpha: 0.88),
                        ),
                      ),
                    ),
                    Icon(
                      Icons.north_east,
                      size: 13,
                      color: colors.mutedForeground.withValues(alpha: 0.55),
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}
