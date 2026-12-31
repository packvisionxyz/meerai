import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';

import '../api/protocol_models.dart';

abstract final class AppRadii {
  static const double xs = 4.0;
  static const double sm = 6.0;
  static const double md = 8.0;
  static const double lg = 12.0;
  static const double xl = 16.0;
  static const double xxl = 20.0;
  static const double full = 999.0;

  static final BorderRadius radiusXs = BorderRadius.circular(xs);
  static final BorderRadius radiusSm = BorderRadius.circular(sm);
  static final BorderRadius radiusMd = BorderRadius.circular(md);
  static final BorderRadius radiusLg = BorderRadius.circular(lg);
  static final BorderRadius radiusXl = BorderRadius.circular(xl);
  static final BorderRadius radiusXxl = BorderRadius.circular(xxl);
  static final BorderRadius radiusFull = BorderRadius.circular(full);
}

abstract final class AppBorderWidth {
  static const double hairline = 1.0;
  static const double focus = 1.25;
}

abstract final class AppInsets {
  static const EdgeInsets settingsPage = EdgeInsets.fromLTRB(32, 8, 32, 28);
  static const EdgeInsets settingsRow = EdgeInsets.symmetric(
    horizontal: 16,
    vertical: 12,
  );
  static const EdgeInsets card = EdgeInsets.all(16);
  static const EdgeInsets dialogContent = EdgeInsets.fromLTRB(20, 16, 20, 16);
  static const EdgeInsets dialogFooter = EdgeInsets.symmetric(
    horizontal: 20,
    vertical: 12,
  );
  static const EdgeInsets dialogHeader = EdgeInsets.symmetric(horizontal: 20);
}

abstract final class AppSpacing {
  static const double xs = 4.0;
  static const double sm = 8.0;
  static const double md = 12.0;
  static const double lg = 16.0;
  static const double xl = 20.0;
  static const double xxl = 24.0;
  static const double xxxl = 32.0;
}

abstract final class AppControlSize {
  static const double field = 36.0;
  static const double toolbar = 34.0;
  static const double compact = 30.0;
  static const double xs = 24.0;
  static const double mobileButton = 48.0;
  static const double mobileField = 44.0;
  static const double mobileCompact = 36.0;
}

abstract final class AppLayout {
  static const double settingsModalMaxWidth = 1120.0;
  static const double settingsModalMaxHeight = 760.0;
  static const double settingsSidebarWidth = 236.0;
  static const double settingsContentMaxWidth = 880.0;
}

abstract final class AppButtonStyles {
  static const Duration _hoverDuration = Duration(milliseconds: 120);
  static final OutlinedBorder _shape = RoundedRectangleBorder(
    borderRadius: AppRadii.radiusMd,
  );

  static WidgetStateProperty<Color?> _filledOverlay(AppColors colors) {
    return WidgetStateProperty.resolveWith<Color?>((states) {
      if (states.contains(WidgetState.pressed)) {
        return colors.primaryForeground.withValues(alpha: 0.18);
      }
      if (states.contains(WidgetState.hovered)) {
        return colors.primaryForeground.withValues(alpha: 0.12);
      }
      return Colors.transparent;
    });
  }

  static WidgetStateProperty<Color?> _outlinedOverlay(AppColors colors) {
    return WidgetStateProperty.resolveWith<Color?>((states) {
      if (states.contains(WidgetState.pressed)) {
        return colors.accent.withValues(alpha: 0.72);
      }
      if (states.contains(WidgetState.hovered)) {
        return colors.hoverSurface;
      }
      return Colors.transparent;
    });
  }

  static WidgetStateProperty<Color?> _textForeground(AppColors colors) {
    return WidgetStateProperty.resolveWith<Color?>((states) {
      if (states.contains(WidgetState.disabled)) {
        return colors.mutedForeground.withValues(alpha: 0.45);
      }
      if (states.contains(WidgetState.hovered) ||
          states.contains(WidgetState.pressed)) {
        return colors.foreground;
      }
      return colors.mutedForeground;
    });
  }

  static WidgetStateProperty<Color?> _textOverlay(AppColors colors) {
    return WidgetStateProperty.resolveWith<Color?>((states) {
      if (states.contains(WidgetState.hovered) ||
          states.contains(WidgetState.pressed)) {
        return colors.hoverSurface;
      }
      return Colors.transparent;
    });
  }

  static WidgetStateProperty<Color?> _destructiveOverlay(AppColors colors) {
    return WidgetStateProperty.resolveWith<Color?>((states) {
      if (states.contains(WidgetState.pressed)) {
        return colors.destructive.withValues(alpha: 0.20);
      }
      if (states.contains(WidgetState.hovered)) {
        return colors.destructive.withValues(alpha: 0.14);
      }
      return Colors.transparent;
    });
  }

  static ButtonStyle _filled(
    AppColors colors, {
    required double height,
    required double horizontalPadding,
    required double fontSize,
    required double iconSize,
  }) {
    return FilledButton.styleFrom(
      elevation: 0,
      splashFactory: NoSplash.splashFactory,
      visualDensity: VisualDensity.standard,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      alignment: Alignment.center,
      foregroundColor: colors.primaryForeground,
      backgroundColor: colors.primary,
      disabledForegroundColor: colors.mutedForeground.withValues(alpha: 0.5),
      disabledBackgroundColor: colors.secondary.withValues(alpha: 0.65),
      minimumSize: Size(0, height),
      padding: EdgeInsets.symmetric(horizontal: horizontalPadding),
      iconSize: iconSize,
      shape: _shape,
      textStyle: TextStyle(
        fontSize: fontSize,
        fontWeight: FontWeight.w500,
        height: 1.0,
      ),
      animationDuration: _hoverDuration,
    ).copyWith(overlayColor: _filledOverlay(colors));
  }

  static ButtonStyle _outlined(
    AppColors colors, {
    required double height,
    required double horizontalPadding,
    required double fontSize,
    required double iconSize,
  }) {
    return OutlinedButton.styleFrom(
      elevation: 0,
      splashFactory: NoSplash.splashFactory,
      visualDensity: VisualDensity.standard,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      alignment: Alignment.center,
      foregroundColor: colors.foreground,
      backgroundColor: colors.secondary,
      disabledForegroundColor: colors.mutedForeground.withValues(alpha: 0.5),
      disabledBackgroundColor: colors.secondary.withValues(alpha: 0.45),
      side: BorderSide.none,
      minimumSize: Size(0, height),
      padding: EdgeInsets.symmetric(horizontal: horizontalPadding),
      iconSize: iconSize,
      shape: _shape,
      textStyle: TextStyle(
        fontSize: fontSize,
        fontWeight: FontWeight.w500,
        height: 1.0,
      ),
      animationDuration: _hoverDuration,
    ).copyWith(overlayColor: _outlinedOverlay(colors));
  }

  static ButtonStyle _text(
    AppColors colors, {
    required double height,
    required double horizontalPadding,
    required double fontSize,
    required double iconSize,
  }) {
    return TextButton.styleFrom(
      splashFactory: NoSplash.splashFactory,
      visualDensity: VisualDensity.standard,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      alignment: Alignment.center,
      foregroundColor: colors.mutedForeground,
      minimumSize: Size(0, height),
      padding: EdgeInsets.symmetric(horizontal: horizontalPadding),
      iconSize: iconSize,
      shape: _shape,
      textStyle: TextStyle(
        fontSize: fontSize,
        fontWeight: FontWeight.w500,
        height: 1.0,
      ),
      animationDuration: _hoverDuration,
    ).copyWith(
      foregroundColor: _textForeground(colors),
      overlayColor: _textOverlay(colors),
    );
  }

  static ButtonStyle _destructive(
    AppColors colors, {
    required double height,
    required double horizontalPadding,
    required double fontSize,
    required double iconSize,
  }) {
    return OutlinedButton.styleFrom(
      elevation: 0,
      splashFactory: NoSplash.splashFactory,
      visualDensity: VisualDensity.standard,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      alignment: Alignment.center,
      foregroundColor: colors.destructive,
      backgroundColor: colors.tintFill(colors.destructive),
      disabledForegroundColor: colors.mutedForeground.withValues(alpha: 0.5),
      disabledBackgroundColor: colors.secondary.withValues(alpha: 0.45),
      side: BorderSide.none,
      minimumSize: Size(0, height),
      padding: EdgeInsets.symmetric(horizontal: horizontalPadding),
      iconSize: iconSize,
      shape: _shape,
      textStyle: TextStyle(
        fontSize: fontSize,
        fontWeight: FontWeight.w500,
        height: 1.0,
      ),
      animationDuration: _hoverDuration,
    ).copyWith(overlayColor: _destructiveOverlay(colors));
  }

  static ButtonStyle xsFilled(BuildContext context) => _filled(
    AppColors.of(context),
    height: AppControlSize.xs,
    horizontalPadding: 6,
    fontSize: 12.0,
    iconSize: 13.0,
  );

  static ButtonStyle xsOutlined(BuildContext context) => _outlined(
    AppColors.of(context),
    height: AppControlSize.xs,
    horizontalPadding: 6,
    fontSize: 12.0,
    iconSize: 13.0,
  );

  static ButtonStyle xsText(BuildContext context) => _text(
    AppColors.of(context),
    height: AppControlSize.xs,
    horizontalPadding: 6,
    fontSize: 12.0,
    iconSize: 13.0,
  );

  static ButtonStyle xsDestructive(BuildContext context) => _destructive(
    AppColors.of(context),
    height: AppControlSize.xs,
    horizontalPadding: 6,
    fontSize: 12.0,
    iconSize: 13.0,
  );

  static ButtonStyle compactIcon(BuildContext context, {double size = 26}) {
    final colors = AppColors.of(context);
    return ButtonStyle(
      animationDuration: _hoverDuration,
      splashFactory: NoSplash.splashFactory,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      minimumSize: WidgetStatePropertyAll<Size>(Size.square(size)),
      fixedSize: WidgetStatePropertyAll<Size>(Size.square(size)),
      padding: const WidgetStatePropertyAll<EdgeInsetsGeometry>(
        EdgeInsets.zero,
      ),
      shape: WidgetStatePropertyAll<OutlinedBorder>(
        RoundedRectangleBorder(borderRadius: AppRadii.radiusSm),
      ),
      foregroundColor: WidgetStateProperty.resolveWith<Color?>((states) {
        if (states.contains(WidgetState.disabled)) {
          return colors.mutedForeground.withValues(alpha: 0.45);
        }
        if (states.contains(WidgetState.hovered) ||
            states.contains(WidgetState.pressed)) {
          return colors.foreground;
        }
        return colors.mutedForeground;
      }),
      overlayColor: WidgetStateProperty.resolveWith<Color?>((states) {
        if (states.contains(WidgetState.hovered) ||
            states.contains(WidgetState.pressed)) {
          return colors.hoverSurface;
        }
        return Colors.transparent;
      }),
    );
  }

  static ButtonStyle compactFilled(BuildContext context) => _filled(
    AppColors.of(context),
    height: AppControlSize.compact,
    horizontalPadding: 10,
    fontSize: 13.0,
    iconSize: 14.0,
  );

  static ButtonStyle compactOutlined(BuildContext context) => _outlined(
    AppColors.of(context),
    height: AppControlSize.compact,
    horizontalPadding: 10,
    fontSize: 13.0,
    iconSize: 14.0,
  );

  static ButtonStyle compactText(BuildContext context) => _text(
    AppColors.of(context),
    height: AppControlSize.compact,
    horizontalPadding: 10,
    fontSize: 13.0,
    iconSize: 14.0,
  );

  static ButtonStyle compactDestructive(BuildContext context) => _destructive(
    AppColors.of(context),
    height: AppControlSize.compact,
    horizontalPadding: 10,
    fontSize: 13.0,
    iconSize: 14.0,
  );

  static ButtonStyle toolbarFilled(BuildContext context) => _filled(
    AppColors.of(context),
    height: AppControlSize.toolbar,
    horizontalPadding: 12,
    fontSize: 13.5,
    iconSize: 15.0,
  );

  static ButtonStyle toolbarOutlined(BuildContext context) => _outlined(
    AppColors.of(context),
    height: AppControlSize.toolbar,
    horizontalPadding: 12,
    fontSize: 13.5,
    iconSize: 15.0,
  );

  static ButtonStyle toolbarText(BuildContext context) => _text(
    AppColors.of(context),
    height: AppControlSize.toolbar,
    horizontalPadding: 12,
    fontSize: 13.5,
    iconSize: 15.0,
  );

  static ButtonStyle toolbarDestructive(BuildContext context) => _destructive(
    AppColors.of(context),
    height: AppControlSize.toolbar,
    horizontalPadding: 12,
    fontSize: 13.5,
    iconSize: 15.0,
  );

  static ButtonStyle fieldFilled(BuildContext context) => _filled(
    AppColors.of(context),
    height: AppControlSize.field,
    horizontalPadding: 14,
    fontSize: 13.5,
    iconSize: 15.0,
  );

  static ButtonStyle fieldOutlined(BuildContext context) => _outlined(
    AppColors.of(context),
    height: AppControlSize.field,
    horizontalPadding: 14,
    fontSize: 13.5,
    iconSize: 15.0,
  );

  static ButtonStyle fieldText(BuildContext context) => _text(
    AppColors.of(context),
    height: AppControlSize.field,
    horizontalPadding: 14,
    fontSize: 13.5,
    iconSize: 15.0,
  );

  static ButtonStyle fieldDestructive(BuildContext context) => _destructive(
    AppColors.of(context),
    height: AppControlSize.field,
    horizontalPadding: 14,
    fontSize: 13.5,
    iconSize: 15.0,
  );
}

abstract final class AppTypography {
  static const String? sansFamily = null;
  static const List<String> sansFallback = <String>[
    'SF Pro Text',
    'Inter',
    'Segoe UI',
    'Roboto',
    'sans-serif',
  ];

  static String get monoFamily => switch (defaultTargetPlatform) {
    TargetPlatform.macOS => 'SF Mono',
    TargetPlatform.windows => 'Cascadia Mono',
    _ => 'JetBrains Mono',
  };

  static List<String> get monoFallback => switch (defaultTargetPlatform) {
    TargetPlatform.macOS => const <String>[
      'Menlo',
      'JetBrains Mono',
      'Consolas',
      'monospace',
    ],
    TargetPlatform.windows => const <String>[
      'Consolas',
      'JetBrains Mono',
      'monospace',
    ],
    _ => const <String>['SF Mono', 'Menlo', 'DejaVu Sans Mono', 'monospace'],
  };

  static const List<FontFeature> tabularFeatures = <FontFeature>[
    FontFeature.tabularFigures(),
  ];

  static TextStyle pageTitle(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 20.0,
      height: 1.28,
      letterSpacing: -0.35,
      fontWeight: FontWeight.w600,
      color: color,
    );
  }

  static TextStyle dialogTitle(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 17.0,
      height: 1.3,
      letterSpacing: -0.15,
      fontWeight: FontWeight.w600,
      color: color,
    );
  }

  static TextStyle rowTitle(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 14.5,
      height: 1.38,
      fontWeight: FontWeight.w500,
      color: color,
    );
  }

  static TextStyle fieldLabel(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 14.5,
      height: 1.35,
      fontWeight: FontWeight.w500,
      color: color,
    );
  }

  static TextStyle controlLabel(
    Color color, {
    FontWeight fontWeight = FontWeight.w500,
  }) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 14.0,
      height: 1.3,
      fontWeight: fontWeight,
      color: color,
    );
  }

  static TextStyle bodySecondary(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 13.5,
      height: 1.45,
      fontWeight: FontWeight.w400,
      color: color,
    );
  }

  static TextStyle caption(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 12.5,
      height: 1.38,
      fontWeight: FontWeight.w400,
      color: color,
    );
  }

  static TextStyle proseStyle(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 14.5,
      height: 1.58,
      letterSpacing: -0.05,
      fontWeight: FontWeight.w400,
      color: color,
    );
  }

  static TextStyle settingsHeadingStyle(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 15.5,
      height: 1.35,
      letterSpacing: -0.1,
      fontWeight: FontWeight.w600,
      color: color,
    );
  }

  static TextStyle sectionLabelStyle(Color color) {
    return TextStyle(
      fontFamilyFallback: sansFallback,
      fontSize: 12.0,
      height: 1.25,
      letterSpacing: 0.6,
      fontWeight: FontWeight.w600,
      color: color,
      fontFeatures: tabularFeatures,
    );
  }

  static TextStyle monoStyle(
    double fontSize, {
    Color? color,
    double height = 1.48,
    FontWeight? fontWeight,
  }) {
    final size = fontSize < 12.0 ? 12.0 : fontSize;
    return TextStyle(
      fontFamily: monoFamily,
      fontFamilyFallback: monoFallback,
      fontSize: size,
      height: height,
      fontWeight: fontWeight,
      color: color,
      fontFeatures: tabularFeatures,
    );
  }
}

abstract final class AppSyntaxColors {
  static Color forKind(String kind, {required bool dark}) {
    if (dark) {
      return switch (kind) {
        'comment' => const Color(0xFF767E8D),
        'string' => const Color(0xFF86E094),
        'number' => const Color(0xFF7CC0F8),
        'keyword' => const Color(0xFFF4837B),
        'function' => const Color(0xFFCCA6FA),
        'type' => const Color(0xFFF2A863),
        _ => const Color(0xFFD0D0DA),
      };
    }
    return switch (kind) {
      'comment' => const Color(0xFF6E7781),
      'string' => const Color(0xFF0A3069),
      'number' => const Color(0xFF0550AE),
      'keyword' => const Color(0xFFCF222E),
      'function' => const Color(0xFF8250DF),
      'type' => const Color(0xFF953800),
      _ => const Color(0xFF0A0A0A),
    };
  }
}

enum AppTone { neutral, primary, success, warning, destructive, info }

@immutable
class AppColors extends ThemeExtension<AppColors> {
  const AppColors({
    required this.brightness,
    required this.background,
    required this.card,
    required this.popover,
    required this.sidebar,
    required this.foreground,
    required this.secondary,
    required this.muted,
    required this.mutedForeground,
    required this.accent,
    required this.sidebarForeground,
    required this.sidebarAccent,
    required this.sidebarAccentForeground,
    required this.sidebarBorder,
    required this.border,
    required this.input,
    required this.primary,
    required this.primaryForeground,
    required this.success,
    required this.successForeground,
    required this.warning,
    required this.warningForeground,
    required this.destructive,
    required this.destructiveForeground,
    required this.info,
    required this.infoForeground,
    required this.codeStage,
    required this.codeStageForeground,
  });

  final Brightness brightness;
  final Color background;
  final Color card;
  final Color popover;
  final Color sidebar;
  final Color foreground;
  final Color secondary;
  final Color muted;
  final Color mutedForeground;
  final Color accent;
  final Color sidebarForeground;
  final Color sidebarAccent;
  final Color sidebarAccentForeground;
  final Color sidebarBorder;
  final Color border;
  final Color input;
  final Color primary;
  final Color primaryForeground;
  final Color success;
  final Color successForeground;
  final Color warning;
  final Color warningForeground;
  final Color destructive;
  final Color destructiveForeground;
  final Color info;
  final Color infoForeground;
  final Color codeStage;
  final Color codeStageForeground;

  static const AppColors light = AppColors(
    brightness: Brightness.light,
    background: Color(0xFFFFFFFF),
    card: Color(0xFFFAFAFC),
    popover: Color(0xFFFFFFFF),
    sidebar: Color(0xFFF6F6F8),
    foreground: Color(0xFF1E1E24),
    secondary: Color(0xFFEEEEF2),
    muted: Color(0xFFF2F2F5),
    mutedForeground: Color(0xFF646470),
    accent: Color(0xFFE8E8EE),
    sidebarForeground: Color(0xFF44444F),
    sidebarAccent: Color(0xFFE8E8EE),
    sidebarAccentForeground: Color(0xFF111114),
    sidebarBorder: Color(0x0F000000),
    border: Color(0x14000000),
    input: Color(0x1C000000),
    primary: Color(0xFF18181D),
    primaryForeground: Color(0xFFFFFFFF),
    success: Color(0xFF16A34A),
    successForeground: Color(0xFFF0FDF4),
    warning: Color(0xFFC27803),
    warningForeground: Color(0xFF231200),
    destructive: Color(0xFFDC2626),
    destructiveForeground: Color(0xFFFEF2F2),
    info: Color(0xFF2563EB),
    infoForeground: Color(0xFFF6FAFF),
    codeStage: Color(0xFF111115),
    codeStageForeground: Color(0xFFD6D6DF),
  );

  static const AppColors dark = AppColors(
    brightness: Brightness.dark,
    background: Color(0xFF0E0E10),
    card: Color(0xFF17171B),
    popover: Color(0xFF1A1A1F),
    sidebar: Color(0xFF16161A),
    foreground: Color(0xFFD4D4DC),
    secondary: Color(0xFF1E1E24),
    muted: Color(0xFF18181D),
    mutedForeground: Color(0xFF7E7E8B),
    accent: Color(0xFF22222A),
    sidebarForeground: Color(0xFFA6A6B2),
    sidebarAccent: Color(0xFF1F1F26),
    sidebarAccentForeground: Color(0xFFECECF1),
    sidebarBorder: Color(0x0AFFFFFF),
    border: Color(0x0DFFFFFF),
    input: Color(0x14FFFFFF),
    primary: Color(0xFFE2E2EA),
    primaryForeground: Color(0xFF0B0B0E),
    success: Color(0xFF4ADE80),
    successForeground: Color(0xFF052E16),
    warning: Color(0xFFF59E0B),
    warningForeground: Color(0xFF231200),
    destructive: Color(0xFFF87171),
    destructiveForeground: Color(0xFF2C0807),
    info: Color(0xFF3B82F6),
    infoForeground: Color(0xFFF6FAFF),
    codeStage: Color(0xFF111114),
    codeStageForeground: Color(0xFFD0D0DA),
  );

  Color get foregroundStrong => brightness == Brightness.dark
      ? (foreground == dark.foreground
            ? const Color(0xFFECECF1)
            : Color.lerp(foreground, const Color(0xFFFFFFFF), 0.35)!)
      : (foreground == light.foreground
            ? const Color(0xFF111114)
            : Color.lerp(foreground, const Color(0xFF000000), 0.35)!);

  Color get secondaryForeground => brightness == Brightness.dark
      ? (foreground == dark.foreground
            ? const Color(0xFFA5A5B2)
            : Color.lerp(foreground, mutedForeground, 0.5)!)
      : (foreground == light.foreground
            ? const Color(0xFF4A4A56)
            : Color.lerp(foreground, mutedForeground, 0.5)!);

  static AppColors of(BuildContext context) {
    final theme = Theme.of(context);
    return theme.extension<AppColors>() ??
        (theme.brightness == Brightness.dark ? dark : light);
  }

  Color get surfaceElevated => brightness == Brightness.dark
      ? const Color(0xFF1B1B20)
      : const Color(0xFFFFFFFF);

  Color get topBar => sidebar;

  Color get chatSurface => brightness == Brightness.dark
      ? const Color(0xFF0B0B0E)
      : const Color(0xFFEEEEF2);

  Color get chatSurfaceBorder => brightness == Brightness.dark
      ? const Color(0x0BFFFFFF)
      : const Color(0x0E000000);

  Color get surfaceInput => brightness == Brightness.dark
      ? const Color(0xFF151519)
      : const Color(0xFFF4F4F6);

  Color get composerOuter => brightness == Brightness.dark
      ? const Color(0xFF121216)
      : const Color(0xFFF3F3F6);

  Color get hairline => brightness == Brightness.dark
      ? const Color(0x0AFFFFFF)
      : const Color(0x0D000000);

  Color get modalEdge => brightness == Brightness.dark
      ? const Color(0x12FFFFFF)
      : const Color(0x12000000);

  Color get activeAccent => brightness == Brightness.dark
      ? const Color(0xFF3B82F6)
      : const Color(0xFF2563EB);

  Color get ambientShadow => brightness == Brightness.dark
      ? const Color(0x48000000)
      : const Color(0x10000000);

  Color get bandHeader => Colors.transparent;

  Color get bandFooter => brightness == Brightness.dark
      ? Colors.white.withValues(alpha: 0.025)
      : Colors.black.withValues(alpha: 0.025);

  Color tintFill(Color semantic) =>
      semantic.withValues(alpha: brightness == Brightness.dark ? 0.14 : 0.10);

  Color tintBorder(Color semantic) => semantic.withValues(alpha: 0.25);

  Color get hoverSurface => brightness == Brightness.dark
      ? Colors.white.withValues(alpha: 0.05)
      : Colors.black.withValues(alpha: 0.04);

  Color get subtleBorder => brightness == Brightness.dark
      ? Colors.white.withValues(alpha: 0.04)
      : Colors.black.withValues(alpha: 0.04);

  Color get focusRing => activeAccent.withValues(alpha: 0.72);

  Color get codeStageMuted => const Color(0xFF9CA3AF);

  Color get codeStageIcon => const Color(0xFFD1D5DB);

  Color get codeStageLink => const Color(0xFF93C5FD);

  Color get codeStageSuccess => const Color(0xFF4ADE80);

  Color get switchTrackOff => brightness == Brightness.dark
      ? const Color(0xFF3F3F4A)
      : const Color(0xFF8A8A96);

  Color get switchTrackOffHover => brightness == Brightness.dark
      ? const Color(0xFF565664)
      : const Color(0xFF71717A);

  Color get composerShadow => brightness == Brightness.dark
      ? const Color(0x30000000)
      : const Color(0x0A000000);

  Color get inlineCodeBackground =>
      brightness == Brightness.dark ? const Color(0xFF1D2026) : secondary;

  Color get successText => brightness == Brightness.dark
      ? const Color(0xFF4ADE80)
      : const Color(0xFF166534);

  Color get warningText => brightness == Brightness.dark
      ? const Color(0xFFFBBF24)
      : const Color(0xFF92400E);

  Color get destructiveText => brightness == Brightness.dark
      ? const Color(0xFFFCA5A5)
      : const Color(0xFFB91C1C);

  Color get infoText => brightness == Brightness.dark
      ? const Color(0xFF93C5FD)
      : const Color(0xFF1D4ED8);

  Color toneTextColor(AppTone tone) {
    return switch (tone) {
      AppTone.neutral => mutedForeground,
      AppTone.primary => primary,
      AppTone.success => successText,
      AppTone.warning => warningText,
      AppTone.destructive => destructiveText,
      AppTone.info => infoText,
    };
  }

  (Color color, Color foreground) toneColors(AppTone tone) {
    return switch (tone) {
      AppTone.neutral => (mutedForeground, foreground),
      AppTone.primary => (primary, primaryForeground),
      AppTone.success => (success, successForeground),
      AppTone.warning => (warning, warningForeground),
      AppTone.destructive => (destructive, destructiveForeground),
      AppTone.info => (info, infoForeground),
    };
  }

  @override
  AppColors copyWith({
    Brightness? brightness,
    Color? background,
    Color? card,
    Color? popover,
    Color? sidebar,
    Color? foreground,
    Color? secondary,
    Color? muted,
    Color? mutedForeground,
    Color? accent,
    Color? sidebarForeground,
    Color? sidebarAccent,
    Color? sidebarAccentForeground,
    Color? sidebarBorder,
    Color? border,
    Color? input,
    Color? primary,
    Color? primaryForeground,
    Color? success,
    Color? successForeground,
    Color? warning,
    Color? warningForeground,
    Color? destructive,
    Color? destructiveForeground,
    Color? info,
    Color? infoForeground,
    Color? codeStage,
    Color? codeStageForeground,
  }) {
    return AppColors(
      brightness: brightness ?? this.brightness,
      background: background ?? this.background,
      card: card ?? this.card,
      popover: popover ?? this.popover,
      sidebar: sidebar ?? this.sidebar,
      foreground: foreground ?? this.foreground,
      secondary: secondary ?? this.secondary,
      muted: muted ?? this.muted,
      mutedForeground: mutedForeground ?? this.mutedForeground,
      accent: accent ?? this.accent,
      sidebarForeground: sidebarForeground ?? this.sidebarForeground,
      sidebarAccent: sidebarAccent ?? this.sidebarAccent,
      sidebarAccentForeground:
          sidebarAccentForeground ?? this.sidebarAccentForeground,
      sidebarBorder: sidebarBorder ?? this.sidebarBorder,
      border: border ?? this.border,
      input: input ?? this.input,
      primary: primary ?? this.primary,
      primaryForeground: primaryForeground ?? this.primaryForeground,
      success: success ?? this.success,
      successForeground: successForeground ?? this.successForeground,
      warning: warning ?? this.warning,
      warningForeground: warningForeground ?? this.warningForeground,
      destructive: destructive ?? this.destructive,
      destructiveForeground:
          destructiveForeground ?? this.destructiveForeground,
      info: info ?? this.info,
      infoForeground: infoForeground ?? this.infoForeground,
      codeStage: codeStage ?? this.codeStage,
      codeStageForeground: codeStageForeground ?? this.codeStageForeground,
    );
  }

  @override
  AppColors lerp(covariant ThemeExtension<AppColors>? other, double t) {
    if (other is! AppColors) return this;
    return AppColors(
      brightness: t < 0.5 ? brightness : other.brightness,
      background: Color.lerp(background, other.background, t)!,
      card: Color.lerp(card, other.card, t)!,
      popover: Color.lerp(popover, other.popover, t)!,
      sidebar: Color.lerp(sidebar, other.sidebar, t)!,
      foreground: Color.lerp(foreground, other.foreground, t)!,
      secondary: Color.lerp(secondary, other.secondary, t)!,
      muted: Color.lerp(muted, other.muted, t)!,
      mutedForeground: Color.lerp(mutedForeground, other.mutedForeground, t)!,
      accent: Color.lerp(accent, other.accent, t)!,
      sidebarForeground: Color.lerp(
        sidebarForeground,
        other.sidebarForeground,
        t,
      )!,
      sidebarAccent: Color.lerp(sidebarAccent, other.sidebarAccent, t)!,
      sidebarAccentForeground: Color.lerp(
        sidebarAccentForeground,
        other.sidebarAccentForeground,
        t,
      )!,
      sidebarBorder: Color.lerp(sidebarBorder, other.sidebarBorder, t)!,
      border: Color.lerp(border, other.border, t)!,
      input: Color.lerp(input, other.input, t)!,
      primary: Color.lerp(primary, other.primary, t)!,
      primaryForeground: Color.lerp(
        primaryForeground,
        other.primaryForeground,
        t,
      )!,
      success: Color.lerp(success, other.success, t)!,
      successForeground: Color.lerp(
        successForeground,
        other.successForeground,
        t,
      )!,
      warning: Color.lerp(warning, other.warning, t)!,
      warningForeground: Color.lerp(
        warningForeground,
        other.warningForeground,
        t,
      )!,
      destructive: Color.lerp(destructive, other.destructive, t)!,
      destructiveForeground: Color.lerp(
        destructiveForeground,
        other.destructiveForeground,
        t,
      )!,
      info: Color.lerp(info, other.info, t)!,
      infoForeground: Color.lerp(infoForeground, other.infoForeground, t)!,
      codeStage: Color.lerp(codeStage, other.codeStage, t)!,
      codeStageForeground: Color.lerp(
        codeStageForeground,
        other.codeStageForeground,
        t,
      )!,
    );
  }
}

const Map<String, Color> _namedCssColors = <String, Color>{
  'black': Color(0xFF000000),
  'white': Color(0xFFFFFFFF),
  'ivory': Color(0xFFFFFFF0),
  'snow': Color(0xFFFFFAFA),
  'beige': Color(0xFFF5F5DC),
  'linen': Color(0xFFFAF0E6),
  'aliceblue': Color(0xFFF0F8FF),
  'ghostwhite': Color(0xFFF8F8FF),
  'whitesmoke': Color(0xFFF5F5F5),
  'red': Color(0xFFFF0000),
  'green': Color(0xFF008000),
  'blue': Color(0xFF0000FF),
  'yellow': Color(0xFFFFFF00),
  'cyan': Color(0xFF00FFFF),
  'magenta': Color(0xFFFF00FF),
  'gray': Color(0xFF808080),
  'grey': Color(0xFF808080),
  'orange': Color(0xFFFFA500),
  'purple': Color(0xFF800080),
  'teal': Color(0xFF008080),
};

Color? parseCssColor(String raw) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty) return null;
  if (trimmed.startsWith('#')) {
    final hex = trimmed.substring(1);
    if (hex.length == 3 && RegExp(r'^[0-9a-fA-F]{3}$').hasMatch(hex)) {
      final r = int.parse(hex[0], radix: 16) * 17;
      final g = int.parse(hex[1], radix: 16) * 17;
      final b = int.parse(hex[2], radix: 16) * 17;
      return Color.fromARGB(0xFF, r, g, b);
    }
    if (hex.length == 6 && RegExp(r'^[0-9a-fA-F]{6}$').hasMatch(hex)) {
      final val = int.parse(hex, radix: 16);
      return Color(0xFF000000 | val);
    }
    return null;
  }
  return _namedCssColors[trimmed.toLowerCase()];
}

bool isLightThemeColor(Color color) {
  final r = (color.r * 255.0).round();
  final g = (color.g * 255.0).round();
  final b = (color.b * 255.0).round();
  final luma = 2126 * r + 7152 * g + 722 * b;
  return luma > 128 * 10000;
}

AppColors colorsFromHostTokens(ThemeTokens tokens) {
  Color resolve(String raw, Color fallback) => parseCssColor(raw) ?? fallback;

  final bg = resolve(tokens.background, AppColors.dark.background);
  final light = isLightThemeColor(bg);
  final base = light ? AppColors.light : AppColors.dark;
  final accent = resolve(tokens.accent, base.primary);
  final warning = resolve(tokens.warning, base.warning);
  final primaryFg = isLightThemeColor(accent)
      ? const Color(0xFF041A18)
      : const Color(0xFFFFFFFF);
  final warningFg = isLightThemeColor(warning)
      ? const Color(0xFF231200)
      : const Color(0xFFFFFFFF);
  final surface = resolve(tokens.surface, base.card);
  final surfaceHigh = resolve(tokens.surfaceHigh, base.muted);
  final text = resolve(tokens.text, base.foreground);
  final muted = resolve(tokens.muted, base.mutedForeground);
  final border = resolve(tokens.border, base.border);

  return AppColors(
    brightness: light ? Brightness.light : Brightness.dark,
    background: bg,
    card: surface,
    popover: surfaceHigh,
    sidebar: surface,
    foreground: text,
    secondary: surfaceHigh,
    muted: surfaceHigh,
    mutedForeground: muted,
    accent: Color.lerp(bg, accent, light ? 0.12 : 0.18) ?? base.accent,
    sidebarForeground: text,
    sidebarAccent: surfaceHigh,
    sidebarAccentForeground: text,
    sidebarBorder: border,
    border: border,
    input: border,
    primary: accent,
    primaryForeground: primaryFg,
    success: resolve(tokens.success, base.success),
    successForeground: base.successForeground,
    warning: warning,
    warningForeground: warningFg,
    destructive: resolve(tokens.error, base.destructive),
    destructiveForeground: base.destructiveForeground,
    info: resolve(tokens.info, base.info),
    infoForeground: base.infoForeground,
    codeStage: base.codeStage,
    codeStageForeground: base.codeStageForeground,
  );
}

ThemeData buildAppTheme(Brightness brightness) {
  final colors = brightness == Brightness.dark
      ? AppColors.dark
      : AppColors.light;
  return _buildThemeFromColors(colors);
}

ThemeData buildAppThemeFromHostTokens(ThemeTokens tokens) {
  if (tokens.isDefault) {
    return buildAppTheme(Brightness.dark);
  }
  return _buildThemeFromColors(colorsFromHostTokens(tokens));
}

ThemeData _buildThemeFromColors(AppColors colors) {
  final brightness = colors.brightness;
  final isDark = brightness == Brightness.dark;

  final colorScheme = ColorScheme(
    brightness: brightness,
    primary: colors.primary,
    onPrimary: colors.primaryForeground,
    primaryContainer: colors.accent,
    onPrimaryContainer: colors.primary,
    secondary: colors.secondary,
    onSecondary: colors.foreground,
    secondaryContainer: colors.muted,
    onSecondaryContainer: colors.foreground,
    tertiary: colors.info,
    onTertiary: colors.infoForeground,
    tertiaryContainer: colors.tintFill(colors.warning),
    onTertiaryContainer: colors.warning,
    error: colors.destructive,
    onError: colors.destructiveForeground,
    errorContainer: colors.tintFill(colors.destructive),
    onErrorContainer: colors.destructive,
    surface: colors.card,
    onSurface: colors.foreground,
    onSurfaceVariant: colors.mutedForeground,
    surfaceContainerLowest: colors.codeStage,
    surfaceContainerLow: colors.sidebar,
    surfaceContainer: colors.card,
    surfaceContainerHigh: colors.muted,
    surfaceContainerHighest: colors.secondary,
    outline: colors.border,
    outlineVariant: colors.sidebarBorder,
    shadow: Colors.black,
    scrim: Colors.black,
    inverseSurface: colors.foreground,
    onInverseSurface: colors.background,
    inversePrimary: colors.primary,
  );

  final textTheme = TextTheme(
    displaySmall: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 28,
      fontWeight: FontWeight.w600,
      height: 1.25,
      letterSpacing: -0.45,
      color: colors.foregroundStrong,
    ),
    headlineSmall: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 23,
      fontWeight: FontWeight.w600,
      height: 1.27,
      letterSpacing: -0.35,
      color: colors.foregroundStrong,
    ),
    titleLarge: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 20,
      fontWeight: FontWeight.w600,
      height: 1.3,
      letterSpacing: -0.25,
      color: colors.foregroundStrong,
    ),
    titleMedium: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 17,
      fontWeight: FontWeight.w600,
      height: 1.32,
      letterSpacing: -0.15,
      color: colors.foregroundStrong,
    ),
    titleSmall: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 15.0,
      fontWeight: FontWeight.w600,
      height: 1.35,
      letterSpacing: -0.1,
      color: colors.foregroundStrong,
    ),
    bodyLarge: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 14.0,
      fontWeight: FontWeight.w400,
      height: 1.48,
      letterSpacing: -0.05,
      color: colors.foreground,
    ),
    bodyMedium: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 14.5,
      fontWeight: FontWeight.w400,
      height: 1.48,
      letterSpacing: -0.05,
      color: colors.foreground,
    ),
    bodySmall: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 13.5,
      fontWeight: FontWeight.w400,
      height: 1.42,
      color: colors.secondaryForeground,
    ),
    labelLarge: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 14.0,
      fontWeight: FontWeight.w500,
      height: 1.28,
      letterSpacing: -0.05,
      color: colors.foreground,
    ),
    labelMedium: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 13.0,
      fontWeight: FontWeight.w500,
      height: 1.28,
      color: colors.secondaryForeground,
    ),
    labelSmall: TextStyle(
      fontFamilyFallback: AppTypography.sansFallback,
      fontSize: 12.0,
      fontWeight: FontWeight.w600,
      height: 1.25,
      letterSpacing: 0.5,
      color: colors.mutedForeground,
    ),
  );

  final baseTheme = ThemeData(
    useMaterial3: true,
    visualDensity: VisualDensity.standard,
    brightness: brightness,
    colorScheme: colorScheme,
    fontFamily: AppTypography.sansFamily,
    textTheme: textTheme,
    scaffoldBackgroundColor: colors.background,
    dividerColor: colors.hairline,
    splashFactory: NoSplash.splashFactory,
    splashColor: Colors.transparent,
    highlightColor: Colors.transparent,
    hoverColor: colors.hoverSurface,
  );

  final buttonShape = RoundedRectangleBorder(borderRadius: AppRadii.radiusMd);

  return baseTheme.copyWith(
    extensions: <ThemeExtension<dynamic>>[colors],
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: isDark ? Colors.white : colors.foreground,
      selectionColor: colors.activeAccent.withValues(
        alpha: isDark ? 0.38 : 0.25,
      ),
      selectionHandleColor: colors.activeAccent,
    ),
    cardTheme: CardThemeData(
      elevation: 0,
      margin: EdgeInsets.zero,
      color: colors.card,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(borderRadius: AppRadii.radiusLg),
    ),
    dialogTheme: DialogThemeData(
      elevation: 16,
      shadowColor: colors.ambientShadow,
      backgroundColor: colors.popover,
      surfaceTintColor: Colors.transparent,
      insetPadding: const EdgeInsets.all(24),
      titleTextStyle: textTheme.titleMedium,
      contentTextStyle: textTheme.bodySmall,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
    ),
    dividerTheme: DividerThemeData(
      color: colors.hairline,
      thickness: 1,
      space: 1,
    ),
    inputDecorationTheme: InputDecorationTheme(
      isDense: true,
      floatingLabelBehavior: FloatingLabelBehavior.never,
      filled: true,
      fillColor: colors.surfaceInput,
      constraints: const BoxConstraints(minHeight: AppControlSize.field),
      contentPadding: const EdgeInsets.symmetric(horizontal: 11, vertical: 7.0),
      prefixIconConstraints: const BoxConstraints.tightFor(
        width: 34,
        height: 34,
      ),
      suffixIconConstraints: const BoxConstraints.tightFor(
        width: 34,
        height: 34,
      ),
      border: OutlineInputBorder(
        borderRadius: AppRadii.radiusMd,
        borderSide: BorderSide(color: colors.border),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: AppRadii.radiusMd,
        borderSide: BorderSide(color: colors.border),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: AppRadii.radiusMd,
        borderSide: BorderSide(
          color: colors.focusRing,
          width: AppBorderWidth.focus,
        ),
      ),
      errorBorder: OutlineInputBorder(
        borderRadius: AppRadii.radiusMd,
        borderSide: BorderSide(color: colors.destructive),
      ),
      focusedErrorBorder: OutlineInputBorder(
        borderRadius: AppRadii.radiusMd,
        borderSide: BorderSide(
          color: colors.destructive,
          width: AppBorderWidth.focus,
        ),
      ),
      labelStyle: TextStyle(color: colors.mutedForeground, fontSize: 14.0),
      helperStyle: TextStyle(color: colors.mutedForeground, fontSize: 12.5),
      hintStyle: TextStyle(
        color: colors.mutedForeground.withValues(alpha: isDark ? 0.72 : 0.90),
        fontSize: 14.0,
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: AppButtonStyles._filled(
        colors,
        height: AppControlSize.toolbar,
        horizontalPadding: 12,
        fontSize: 13.5,
        iconSize: 15.0,
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: AppButtonStyles._outlined(
        colors,
        height: AppControlSize.toolbar,
        horizontalPadding: 12,
        fontSize: 13.5,
        iconSize: 15.0,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: AppButtonStyles._text(
        colors,
        height: AppControlSize.toolbar,
        horizontalPadding: 12,
        fontSize: 13.5,
        iconSize: 15.0,
      ),
    ),
    iconButtonTheme: IconButtonThemeData(
      style: ButtonStyle(
        animationDuration: AppButtonStyles._hoverDuration,
        splashFactory: NoSplash.splashFactory,
        overlayColor: WidgetStateProperty.resolveWith<Color?>((states) {
          if (states.contains(WidgetState.hovered) ||
              states.contains(WidgetState.pressed)) {
            return colors.hoverSurface;
          }
          return Colors.transparent;
        }),
      ),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: ButtonStyle(
        elevation: const WidgetStatePropertyAll<double>(0),
        splashFactory: NoSplash.splashFactory,
        visualDensity: VisualDensity.compact,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        minimumSize: const WidgetStatePropertyAll<Size>(
          Size(0, AppControlSize.toolbar),
        ),
        padding: const WidgetStatePropertyAll<EdgeInsetsGeometry>(
          EdgeInsets.symmetric(horizontal: 12, vertical: 6),
        ),
        side: const WidgetStatePropertyAll<BorderSide>(BorderSide.none),
        shape: WidgetStatePropertyAll<OutlinedBorder>(buttonShape),
        backgroundColor: WidgetStateProperty.resolveWith<Color?>((states) {
          if (states.contains(WidgetState.selected)) {
            return colors.surfaceElevated;
          }
          return colors.surfaceInput;
        }),
        foregroundColor: WidgetStateProperty.resolveWith<Color?>((states) {
          if (states.contains(WidgetState.selected)) {
            return colors.foreground;
          }
          return colors.mutedForeground;
        }),
        animationDuration: AppButtonStyles._hoverDuration,
        overlayColor: WidgetStateProperty.resolveWith<Color?>((states) {
          if (states.contains(WidgetState.hovered) ||
              states.contains(WidgetState.pressed)) {
            return colors.hoverSurface;
          }
          return Colors.transparent;
        }),
        textStyle: const WidgetStatePropertyAll<TextStyle>(
          TextStyle(fontSize: 14.0, fontWeight: FontWeight.w500),
        ),
      ),
    ),
    navigationRailTheme: NavigationRailThemeData(
      backgroundColor: colors.sidebar,
      useIndicator: true,
      indicatorColor: colors.sidebarAccent,
      indicatorShape: RoundedRectangleBorder(borderRadius: AppRadii.radiusMd),
      selectedIconTheme: IconThemeData(color: colors.foreground, size: 20),
      unselectedIconTheme: IconThemeData(
        color: colors.mutedForeground,
        size: 20,
      ),
      selectedLabelTextStyle: TextStyle(
        color: colors.sidebarAccentForeground,
        fontSize: 13.5,
        fontWeight: FontWeight.w600,
      ),
      unselectedLabelTextStyle: TextStyle(
        color: colors.mutedForeground,
        fontSize: 13.5,
        fontWeight: FontWeight.w500,
      ),
    ),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith<Color?>((states) {
        if (states.contains(WidgetState.selected)) {
          return colors.primaryForeground;
        }
        return colors.mutedForeground;
      }),
      trackColor: WidgetStateProperty.resolveWith<Color?>((states) {
        if (states.contains(WidgetState.selected)) {
          return colors.primary;
        }
        return colors.surfaceInput;
      }),
      trackOutlineColor: const WidgetStatePropertyAll<Color?>(
        Colors.transparent,
      ),
      overlayColor: const WidgetStatePropertyAll<Color?>(Colors.transparent),
    ),
    checkboxTheme: CheckboxThemeData(
      shape: RoundedRectangleBorder(borderRadius: AppRadii.radiusSm),
      side: BorderSide(color: colors.input, width: 1.2),
      overlayColor: WidgetStateProperty.resolveWith<Color?>((states) {
        if (states.contains(WidgetState.hovered)) {
          return colors.hoverSurface;
        }
        return Colors.transparent;
      }),
      fillColor: WidgetStateProperty.resolveWith<Color?>((states) {
        if (states.contains(WidgetState.selected)) {
          return colors.primary;
        }
        return Colors.transparent;
      }),
      checkColor: WidgetStatePropertyAll<Color>(colors.primaryForeground),
    ),
    chipTheme: ChipThemeData(
      elevation: 0,
      backgroundColor: colors.secondary,
      color: WidgetStateProperty.resolveWith<Color?>((states) {
        final base = states.contains(WidgetState.selected)
            ? colors.accent
            : colors.secondary;
        if (states.contains(WidgetState.disabled)) {
          return base.withValues(alpha: 0.5);
        }
        if (states.contains(WidgetState.hovered) ||
            states.contains(WidgetState.pressed)) {
          return Color.alphaBlend(colors.hoverSurface, base);
        }
        return base;
      }),
      deleteIconColor: colors.mutedForeground,
      side: BorderSide.none,
      shape: RoundedRectangleBorder(borderRadius: AppRadii.radiusMd),
      labelStyle: TextStyle(
        color: colors.foreground,
        fontSize: 13.0,
        fontFeatures: AppTypography.tabularFeatures,
      ),
    ),
    scrollbarTheme: ScrollbarThemeData(
      radius: const Radius.circular(3),
      crossAxisMargin: 1.0,
      mainAxisMargin: 8.0,
      minThumbLength: 16.0,
      trackVisibility: const WidgetStatePropertyAll<bool>(false),
      trackBorderColor: const WidgetStatePropertyAll<Color>(Colors.transparent),
      thickness: WidgetStateProperty.resolveWith<double?>((states) {
        if (states.contains(WidgetState.hovered) ||
            states.contains(WidgetState.dragged)) {
          return 5;
        }
        return 3;
      }),
      thumbColor: WidgetStateProperty.resolveWith<Color?>((states) {
        if (states.contains(WidgetState.hovered) ||
            states.contains(WidgetState.dragged)) {
          return colors.mutedForeground.withValues(alpha: 0.5);
        }
        return colors.mutedForeground.withValues(alpha: 0.24);
      }),
    ),
    tooltipTheme: TooltipThemeData(
      waitDuration: const Duration(milliseconds: 350),
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 5),
      decoration: BoxDecoration(
        color: colors.popover,
        borderRadius: AppRadii.radiusSm,
        border: Border.all(color: colors.modalEdge),
        boxShadow: [
          BoxShadow(
            color: colors.ambientShadow,
            blurRadius: 10,
            offset: const Offset(0, 3),
          ),
        ],
      ),
      textStyle: TextStyle(
        color: colors.foreground,
        fontSize: 12.5,
        fontWeight: FontWeight.w500,
      ),
    ),
    popupMenuTheme: PopupMenuThemeData(
      elevation: 10,
      shadowColor: colors.ambientShadow,
      color: colors.popover,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusLg,
        side: BorderSide(color: colors.modalEdge),
      ),
      textStyle: TextStyle(color: colors.foreground, fontSize: 14.0),
    ),
  );
}
