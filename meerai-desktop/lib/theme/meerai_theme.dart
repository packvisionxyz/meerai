import 'package:material_ui/material_ui.dart';

abstract final class MeeraiRadii {
  static const double sm = 4.0;
  static const double md = 6.0;
  static const double lg = 8.0;
  static const double xl = 12.0;
  static const double full = 999.0;

  static final BorderRadius radiusSm = BorderRadius.circular(sm);
  static final BorderRadius radiusMd = BorderRadius.circular(md);
  static final BorderRadius radiusLg = BorderRadius.circular(lg);
  static final BorderRadius radiusXl = BorderRadius.circular(xl);
  static final BorderRadius radiusFull = BorderRadius.circular(full);
}

abstract final class MeeraiSpacing {
  static const double xs = 4.0;
  static const double sm = 8.0;
  static const double md = 12.0;
  static const double lg = 16.0;
  static const double xl = 20.0;
  static const double xxl = 24.0;
}

abstract final class MeeraiControlSize {
  static const double field = 36.0;
  static const double toolbar = 32.0;
  static const double compact = 28.0;
  static const double xs = 24.0;
  static const double mobileButton = 48.0;
  static const double mobileField = 44.0;
  static const double mobileCompact = 36.0;
}

abstract final class MeeraiButtonStyles {
  static final OutlinedBorder _shape =
      RoundedRectangleBorder(borderRadius: MeeraiRadii.radiusMd);

  static ButtonStyle compactFilled(BuildContext context) {
    final colors = MeeraiColors.of(context);
    return FilledButton.styleFrom(
      elevation: 0,
      visualDensity: VisualDensity.standard,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      foregroundColor: colors.primaryForeground,
      backgroundColor: colors.primary,
      minimumSize: const Size(0, MeeraiControlSize.compact),
      maximumSize: const Size(double.infinity, MeeraiControlSize.compact),
      padding: const EdgeInsets.symmetric(horizontal: 10),
      shape: _shape,
      textStyle: const TextStyle(fontSize: 12, fontWeight: FontWeight.w500),
    );
  }

  static ButtonStyle compactOutlined(BuildContext context) {
    final colors = MeeraiColors.of(context);
    return OutlinedButton.styleFrom(
      elevation: 0,
      visualDensity: VisualDensity.standard,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      foregroundColor: colors.foreground,
      backgroundColor: Colors.transparent,
      side: BorderSide(color: colors.input),
      minimumSize: const Size(0, MeeraiControlSize.compact),
      maximumSize: const Size(double.infinity, MeeraiControlSize.compact),
      padding: const EdgeInsets.symmetric(horizontal: 10),
      shape: _shape,
      textStyle: const TextStyle(fontSize: 12, fontWeight: FontWeight.w500),
    );
  }

  static ButtonStyle compactText(BuildContext context) {
    final colors = MeeraiColors.of(context);
    return TextButton.styleFrom(
      visualDensity: VisualDensity.standard,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      foregroundColor: colors.mutedForeground,
      minimumSize: const Size(0, MeeraiControlSize.compact),
      maximumSize: const Size(double.infinity, MeeraiControlSize.compact),
      padding: const EdgeInsets.symmetric(horizontal: 8),
      shape: _shape,
      textStyle: const TextStyle(fontSize: 12, fontWeight: FontWeight.w500),
    );
  }

  static ButtonStyle fieldOutlined(BuildContext context) {
    final colors = MeeraiColors.of(context);
    return OutlinedButton.styleFrom(
      elevation: 0,
      visualDensity: VisualDensity.standard,
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      foregroundColor: colors.foreground,
      backgroundColor: Colors.transparent,
      side: BorderSide(color: colors.input),
      minimumSize: const Size(0, MeeraiControlSize.field),
      maximumSize: const Size(double.infinity, MeeraiControlSize.field),
      padding: const EdgeInsets.symmetric(horizontal: 12),
      shape: _shape,
      textStyle: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500),
    );
  }
}

abstract final class MeeraiTypography {
  static const String? sansFamily = null;
  static const List<String> monoFallback = <String>[
    'SF Mono',
    'Menlo',
    'Consolas',
    'monospace',
  ];
  static const List<FontFeature> tabularFeatures = <FontFeature>[
    FontFeature.tabularFigures(),
  ];

  static TextStyle monoStyle(
    double fontSize, {
    Color? color,
    double height = 1.4,
    FontWeight? fontWeight,
  }) {
    return TextStyle(
      fontFamily: monoFallback.first,
      fontFamilyFallback: monoFallback,
      fontSize: fontSize,
      height: height,
      fontWeight: fontWeight,
      color: color,
      fontFeatures: tabularFeatures,
    );
  }
}

enum MeeraiTone { neutral, primary, success, warning, destructive, info }

@immutable
class MeeraiColors extends ThemeExtension<MeeraiColors> {
  const MeeraiColors({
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

  static const MeeraiColors light = MeeraiColors(
    brightness: Brightness.light,
    background: Color(0xFFFFFFFF),
    card: Color(0xFFFFFFFF),
    popover: Color(0xFFFFFFFF),
    sidebar: Color(0xFFFAFAFA),
    foreground: Color(0xFF0A0A0A),
    secondary: Color(0xFFF2F2F2),
    muted: Color(0xFFF4F4F4),
    mutedForeground: Color(0xFF575757),
    accent: Color(0xFFE6F7F5),
    sidebarForeground: Color(0xFF0F0F0F),
    sidebarAccent: Color(0xFFEDEDED),
    sidebarAccentForeground: Color(0xFF0A0A0A),
    sidebarBorder: Color(0xFFE5E5E5),
    border: Color(0xFFE3E3E3),
    input: Color(0xFFDCDCDC),
    primary: Color(0xFF0D9488),
    primaryForeground: Color(0xFFFFFFFF),
    success: Color(0xFF16A34A),
    successForeground: Color(0xFFF0FDF4),
    warning: Color(0xFFD99000),
    warningForeground: Color(0xFF231200),
    destructive: Color(0xFFDC2626),
    destructiveForeground: Color(0xFFFEF2F2),
    info: Color(0xFF155DFC),
    infoForeground: Color(0xFFF6FAFF),
    codeStage: Color(0xFF080808),
    codeStageForeground: Color(0xFFF5F5F5),
  );

  static const MeeraiColors dark = MeeraiColors(
    brightness: Brightness.dark,
    background: Color(0xFF090909),
    card: Color(0xFF111111),
    popover: Color(0xFF161616),
    sidebar: Color(0xFF050505),
    foreground: Color(0xFFF5F5F5),
    secondary: Color(0xFF1F1F1F),
    muted: Color(0xFF1A1A1A),
    mutedForeground: Color(0xFF999999),
    accent: Color(0xFF132927),
    sidebarForeground: Color(0xFFE8E8E8),
    sidebarAccent: Color(0xFF1B1B1B),
    sidebarAccentForeground: Color(0xFFF5F5F5),
    sidebarBorder: Color(0x14FFFFFF),
    border: Color(0x1AFFFFFF),
    input: Color(0x24FFFFFF),
    primary: Color(0xFF2DD4BF),
    primaryForeground: Color(0xFF041A18),
    success: Color(0xFF4ADE80),
    successForeground: Color(0xFF052E16),
    warning: Color(0xFFFBBF24),
    warningForeground: Color(0xFF231200),
    destructive: Color(0xFFFF6467),
    destructiveForeground: Color(0xFF2C0807),
    info: Color(0xFF51A2FF),
    infoForeground: Color(0xFF162456),
    codeStage: Color(0xFF080808),
    codeStageForeground: Color(0xFFF5F5F5),
  );

  static MeeraiColors of(BuildContext context) {
    final theme = Theme.of(context);
    return theme.extension<MeeraiColors>() ??
        (theme.brightness == Brightness.dark ? dark : light);
  }

  Color get bandHeader => brightness == Brightness.dark
      ? muted.withValues(alpha: 0.45)
      : muted.withValues(alpha: 0.50);
  Color get bandFooter => muted.withValues(alpha: 0.30);

  Color tintFill(Color semantic) =>
      semantic.withValues(alpha: brightness == Brightness.dark ? 0.14 : 0.10);

  Color tintBorder(Color semantic) => semantic.withValues(alpha: 0.30);

  (Color color, Color foreground) toneColors(MeeraiTone tone) {
    return switch (tone) {
      MeeraiTone.neutral => (mutedForeground, foreground),
      MeeraiTone.primary => (primary, primaryForeground),
      MeeraiTone.success => (success, successForeground),
      MeeraiTone.warning => (warning, warningForeground),
      MeeraiTone.destructive => (destructive, destructiveForeground),
      MeeraiTone.info => (info, infoForeground),
    };
  }

  @override
  MeeraiColors copyWith({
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
    return MeeraiColors(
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
  MeeraiColors lerp(covariant ThemeExtension<MeeraiColors>? other, double t) {
    if (other is! MeeraiColors) return this;
    return MeeraiColors(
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
      sidebarForeground:
          Color.lerp(sidebarForeground, other.sidebarForeground, t)!,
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
      primaryForeground:
          Color.lerp(primaryForeground, other.primaryForeground, t)!,
      success: Color.lerp(success, other.success, t)!,
      successForeground:
          Color.lerp(successForeground, other.successForeground, t)!,
      warning: Color.lerp(warning, other.warning, t)!,
      warningForeground:
          Color.lerp(warningForeground, other.warningForeground, t)!,
      destructive: Color.lerp(destructive, other.destructive, t)!,
      destructiveForeground: Color.lerp(
        destructiveForeground,
        other.destructiveForeground,
        t,
      )!,
      info: Color.lerp(info, other.info, t)!,
      infoForeground: Color.lerp(infoForeground, other.infoForeground, t)!,
      codeStage: Color.lerp(codeStage, other.codeStage, t)!,
      codeStageForeground:
          Color.lerp(codeStageForeground, other.codeStageForeground, t)!,
    );
  }
}

ThemeData buildMeeraiTheme(Brightness brightness) {
  final colors =
      brightness == Brightness.dark ? MeeraiColors.dark : MeeraiColors.light;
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
    titleLarge: TextStyle(
      fontSize: 15,
      fontWeight: FontWeight.w600,
      height: 1.3,
      letterSpacing: -0.2,
      color: colors.foreground,
    ),
    titleMedium: TextStyle(
      fontSize: 14,
      fontWeight: FontWeight.w600,
      height: 1.35,
      letterSpacing: -0.15,
      color: colors.foreground,
    ),
    titleSmall: TextStyle(
      fontSize: 13,
      fontWeight: FontWeight.w600,
      height: 1.35,
      letterSpacing: -0.1,
      color: colors.foreground,
    ),
    bodyLarge: TextStyle(
      fontSize: 13,
      fontWeight: FontWeight.w400,
      height: 1.45,
      color: colors.foreground,
    ),
    bodyMedium: TextStyle(
      fontSize: 13,
      fontWeight: FontWeight.w400,
      height: 1.45,
      color: colors.foreground,
    ),
    bodySmall: TextStyle(
      fontSize: 12,
      fontWeight: FontWeight.w400,
      height: 1.45,
      color: colors.mutedForeground,
    ),
    labelLarge: TextStyle(
      fontSize: 12.5,
      fontWeight: FontWeight.w500,
      height: 1.2,
      color: colors.foreground,
    ),
    labelMedium: TextStyle(
      fontSize: 12,
      fontWeight: FontWeight.w500,
      height: 1.25,
      color: colors.foreground,
    ),
    labelSmall: TextStyle(
      fontSize: 11,
      fontWeight: FontWeight.w500,
      height: 1.2,
      letterSpacing: 0.3,
      color: colors.mutedForeground,
    ),
  );

  final baseTheme = ThemeData(
    useMaterial3: true,
    brightness: brightness,
    colorScheme: colorScheme,
    fontFamily: MeeraiTypography.sansFamily,
    textTheme: textTheme,
    scaffoldBackgroundColor: colors.background,
    dividerColor: colors.border,
  );

  final buttonShape = RoundedRectangleBorder(borderRadius: MeeraiRadii.radiusMd);

  return baseTheme.copyWith(
    extensions: <ThemeExtension<dynamic>>[colors],
    cardTheme: CardThemeData(
      elevation: 0,
      margin: EdgeInsets.zero,
      color: colors.card,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: MeeraiRadii.radiusXl,
        side: BorderSide(color: colors.border),
      ),
    ),
    dialogTheme: DialogThemeData(
      elevation: 8,
      backgroundColor: colors.popover,
      surfaceTintColor: Colors.transparent,
      insetPadding: const EdgeInsets.all(24),
      titleTextStyle: textTheme.titleMedium,
      contentTextStyle: textTheme.bodySmall,
      shape: RoundedRectangleBorder(
        borderRadius: MeeraiRadii.radiusXl,
        side: BorderSide(color: colors.border),
      ),
    ),
    dividerTheme: DividerThemeData(
      color: colors.border,
      thickness: 1,
      space: 1,
    ),
    inputDecorationTheme: InputDecorationTheme(
      isDense: true,
      floatingLabelBehavior: FloatingLabelBehavior.never,
      filled: true,
      fillColor: isDark ? colors.background : colors.card,
      constraints: const BoxConstraints(minHeight: MeeraiControlSize.field),
      contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 9),
      prefixIconConstraints: const BoxConstraints.tightFor(width: 34, height: 34),
      suffixIconConstraints: const BoxConstraints.tightFor(width: 34, height: 34),
      border: OutlineInputBorder(
        borderRadius: MeeraiRadii.radiusMd,
        borderSide: BorderSide(color: colors.input),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: MeeraiRadii.radiusMd,
        borderSide: BorderSide(color: colors.input),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: MeeraiRadii.radiusMd,
        borderSide: BorderSide(color: colors.primary, width: 1.5),
      ),
      errorBorder: OutlineInputBorder(
        borderRadius: MeeraiRadii.radiusMd,
        borderSide: BorderSide(color: colors.destructive),
      ),
      focusedErrorBorder: OutlineInputBorder(
        borderRadius: MeeraiRadii.radiusMd,
        borderSide: BorderSide(color: colors.destructive, width: 1.5),
      ),
      labelStyle: TextStyle(color: colors.mutedForeground, fontSize: 12.5),
      helperStyle: TextStyle(color: colors.mutedForeground, fontSize: 11.5),
      hintStyle: TextStyle(
        color: colors.mutedForeground.withValues(alpha: 0.7),
        fontSize: 12.5,
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        elevation: 0,
        visualDensity: VisualDensity.standard,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        minimumSize: const Size(0, MeeraiControlSize.toolbar),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 0),
        shape: buttonShape,
        textStyle: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        elevation: 0,
        visualDensity: VisualDensity.standard,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        foregroundColor: colors.foreground,
        backgroundColor: Colors.transparent,
        side: BorderSide(color: colors.input),
        minimumSize: const Size(0, MeeraiControlSize.toolbar),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 0),
        shape: buttonShape,
        textStyle: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500),
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        visualDensity: VisualDensity.standard,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        foregroundColor: colors.mutedForeground,
        minimumSize: const Size(0, MeeraiControlSize.toolbar),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 0),
        shape: buttonShape,
        textStyle: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500),
      ),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: ButtonStyle(
        elevation: const WidgetStatePropertyAll<double>(0),
        visualDensity: VisualDensity.compact,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        minimumSize: const WidgetStatePropertyAll<Size>(
          Size(0, MeeraiControlSize.toolbar),
        ),
        padding: const WidgetStatePropertyAll<EdgeInsetsGeometry>(
          EdgeInsets.symmetric(horizontal: 12, vertical: 6),
        ),
        side: WidgetStatePropertyAll<BorderSide>(BorderSide(color: colors.border)),
        shape: WidgetStatePropertyAll<OutlinedBorder>(buttonShape),
        backgroundColor: WidgetStateProperty.resolveWith<Color?>((states) {
          if (states.contains(WidgetState.selected)) {
            return colors.accent;
          }
          return colors.muted.withValues(alpha: 0.6);
        }),
        foregroundColor: WidgetStateProperty.resolveWith<Color?>((states) {
          if (states.contains(WidgetState.selected)) {
            return colors.primary;
          }
          return colors.mutedForeground;
        }),
        textStyle: const WidgetStatePropertyAll<TextStyle>(
          TextStyle(fontSize: 12.5, fontWeight: FontWeight.w500),
        ),
      ),
    ),
    navigationRailTheme: NavigationRailThemeData(
      backgroundColor: colors.sidebar,
      useIndicator: true,
      indicatorColor: colors.sidebarAccent,
      indicatorShape: RoundedRectangleBorder(borderRadius: MeeraiRadii.radiusMd),
      selectedIconTheme: IconThemeData(color: colors.primary, size: 20),
      unselectedIconTheme:
          IconThemeData(color: colors.mutedForeground, size: 20),
      selectedLabelTextStyle: TextStyle(
        color: colors.sidebarAccentForeground,
        fontSize: 11.5,
        fontWeight: FontWeight.w600,
      ),
      unselectedLabelTextStyle: TextStyle(
        color: colors.mutedForeground,
        fontSize: 11.5,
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
        return colors.muted;
      }),
      trackOutlineColor: WidgetStateProperty.resolveWith<Color?>((states) {
        if (states.contains(WidgetState.selected)) {
          return Colors.transparent;
        }
        return colors.input;
      }),
    ),
    checkboxTheme: CheckboxThemeData(
      shape: RoundedRectangleBorder(borderRadius: MeeraiRadii.radiusSm),
      side: BorderSide(color: colors.input, width: 1.2),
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
      deleteIconColor: colors.mutedForeground,
      side: BorderSide(color: colors.border),
      shape: RoundedRectangleBorder(borderRadius: MeeraiRadii.radiusMd),
      labelStyle: TextStyle(
        color: colors.foreground,
        fontSize: 12,
        fontFeatures: MeeraiTypography.tabularFeatures,
      ),
    ),
  );
}
