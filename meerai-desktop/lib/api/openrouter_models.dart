bool _slugListEquals(List<String> a, List<String> b) {
  if (identical(a, b)) return true;
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

class OpenRouterConfig {
  const OpenRouterConfig({
    this.order = const [],
    this.only = const [],
    this.ignore = const [],
    this.allowFallbacks = true,
    this.sort,
  });

  final List<String> order;
  final List<String> only;
  final List<String> ignore;
  final bool allowFallbacks;
  final String? sort;

  static bool matchesProvider(String id, String adapter) =>
      id == 'openrouter' || adapter == 'open_router';

  bool get isEmpty =>
      order.isEmpty &&
      only.isEmpty &&
      ignore.isEmpty &&
      allowFallbacks &&
      (sort == null || sort!.trim().isEmpty);

  factory OpenRouterConfig.fromJson(Map<String, dynamic> json) {
    List<String> parseList(Object? raw) {
      if (raw is! List) return const [];
      return raw
          .map((e) => e.toString().trim())
          .where((e) => e.isNotEmpty)
          .toList(growable: false);
    }

    final rawSort = json['sort']?.toString().trim().toLowerCase();
    final rawFallbacks = json['allowFallbacks'] ?? json['allow_fallbacks'];
    return OpenRouterConfig(
      order: parseList(json['order']),
      only: parseList(json['only']),
      ignore: parseList(json['ignore']),
      allowFallbacks: rawFallbacks is bool ? rawFallbacks : true,
      sort: (rawSort != null && rawSort.isNotEmpty) ? rawSort : null,
    );
  }

  Map<String, dynamic> toJson() {
    final map = <String, dynamic>{};
    if (order.isNotEmpty) map['order'] = order;
    if (only.isNotEmpty) map['only'] = only;
    if (ignore.isNotEmpty) map['ignore'] = ignore;
    if (!allowFallbacks || order.isNotEmpty) {
      map['allowFallbacks'] = allowFallbacks;
    }
    final cleanSort = sort?.trim().toLowerCase();
    if (cleanSort != null && cleanSort.isNotEmpty) {
      map['sort'] = cleanSort;
    }
    return map;
  }

  @override
  bool operator ==(Object other) {
    return other is OpenRouterConfig &&
        _slugListEquals(order, other.order) &&
        _slugListEquals(only, other.only) &&
        _slugListEquals(ignore, other.ignore) &&
        allowFallbacks == other.allowFallbacks &&
        sort == other.sort;
  }

  @override
  int get hashCode => Object.hash(
    Object.hashAll(order),
    Object.hashAll(only),
    Object.hashAll(ignore),
    allowFallbacks,
    sort,
  );
}
