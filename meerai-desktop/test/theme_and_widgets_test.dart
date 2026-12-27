import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

void main() {
  test('AppColors light and dark match docs/design-tokens.md', () {
    expect(AppColors.light.background, const Color(0xFFFFFFFF));
    expect(AppColors.light.card, const Color(0xFFFAFAFC));
    expect(AppColors.light.sidebar, const Color(0xFFF6F6F8));
    expect(AppColors.light.foreground, const Color(0xFF1E1E24));
    expect(AppColors.light.primary, const Color(0xFF18181D));
    expect(AppColors.light.success, const Color(0xFF16A34A));
    expect(AppColors.light.warning, const Color(0xFFC27803));
    expect(AppColors.light.destructive, const Color(0xFFDC2626));
    expect(AppColors.light.info, const Color(0xFF2563EB));
    expect(AppColors.light.codeStage, const Color(0xFF111115));

    expect(AppColors.dark.background, const Color(0xFF0E0E10));
    expect(AppColors.dark.card, const Color(0xFF17171B));
    expect(AppColors.dark.sidebar, const Color(0xFF16161A));
    expect(AppColors.dark.foreground, const Color(0xFFD4D4DC));
    expect(AppColors.dark.primary, const Color(0xFFE2E2EA));
    expect(AppColors.dark.success, const Color(0xFF4ADE80));
    expect(AppColors.dark.warning, const Color(0xFFF59E0B));
    expect(AppColors.dark.destructive, const Color(0xFFF87171));
    expect(AppColors.dark.info, const Color(0xFF3B82F6));
    expect(AppColors.dark.codeStage, const Color(0xFF111114));
  });

  test('AppColors exposes a distinct 4-tier ink ladder across TextTheme', () {
    for (final brightness in Brightness.values) {
      final theme = buildAppTheme(brightness);
      final colors = theme.extension<AppColors>()!;
      final ladder = <Color>{
        colors.foregroundStrong,
        colors.foreground,
        colors.secondaryForeground,
        colors.mutedForeground,
      };
      expect(ladder, hasLength(4));
      if (brightness == Brightness.dark) {
        expect(colors.foreground, isNot(const Color(0xFFFFFFFF)));
        expect(
          colors.foreground.computeLuminance(),
          lessThan(colors.foregroundStrong.computeLuminance()),
        );
      }
      expect(theme.textTheme.titleMedium?.color, colors.foregroundStrong);
      expect(theme.textTheme.bodyMedium?.color, colors.foreground);
      expect(theme.textTheme.bodySmall?.color, colors.secondaryForeground);
      expect(theme.textTheme.labelSmall?.color, colors.mutedForeground);
    }
  });

  test('buildAppTheme attaches AppColors, desktop scale, and 0 elevation', () {
    for (final brightness in Brightness.values) {
      final theme = buildAppTheme(brightness);
      final colors = theme.extension<AppColors>();
      expect(colors, isNotNull);
      expect(colors!.brightness, brightness);
      expect(theme.cardTheme.elevation, 0);
      expect(theme.textTheme.bodyMedium?.fontSize, 14.5);
      expect(theme.textTheme.bodyLarge?.fontSize, 14.0);
      expect(theme.inputDecorationTheme.hintStyle?.fontSize, 14.0);
      expect(theme.inputDecorationTheme.labelStyle?.fontSize, 14.0);
      expect(
        theme.scaffoldBackgroundColor,
        brightness == Brightness.dark
            ? const Color(0xFF0E0E10)
            : const Color(0xFFFFFFFF),
      );
    }
  });
}
