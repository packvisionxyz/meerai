import 'package:material_ui/material_ui.dart';

import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';

typedef HighlightToken = ({String kind, String text});

List<TextSpan> highlightCodeLineSpans({
  required MeeraiRustBridge bridge,
  required String line,
  required String lang,
  required Color baseColor,
  required bool isDark,
  Map<int, List<HighlightToken>>? cache,
  int? lineIndex,
}) {
  if (!bridge.isNativeLoaded || line.isEmpty || lang.isEmpty) {
    return [
      TextSpan(
        text: line,
        style: TextStyle(color: baseColor),
      ),
    ];
  }
  List<HighlightToken>? cached;
  if (cache != null && lineIndex != null) {
    cached = cache[lineIndex];
  }
  if (cached == null) {
    try {
      final raw = bridge.highlightCode(lang, line);
      final tokens = raw is List && raw.isNotEmpty
          ? (raw.first is List ? raw.first as List : raw)
          : const [];
      final parsed = <HighlightToken>[];
      for (final token in tokens) {
        if (token is! Map) continue;
        parsed.add((
          kind: token['kind']?.toString() ?? 'plain',
          text: token['text']?.toString() ?? '',
        ));
      }
      cached = parsed;
    } catch (_) {
      cached = const [];
    }
    if (cache != null && lineIndex != null) {
      cache[lineIndex] = cached;
    }
  }
  if (cached.isEmpty) {
    return [
      TextSpan(
        text: line,
        style: TextStyle(color: baseColor),
      ),
    ];
  }
  return [
    for (final token in cached)
      TextSpan(
        text: token.text,
        style: TextStyle(
          color: token.kind == 'plain'
              ? baseColor
              : AppSyntaxColors.forKind(token.kind, dark: isDark),
        ),
      ),
  ];
}
