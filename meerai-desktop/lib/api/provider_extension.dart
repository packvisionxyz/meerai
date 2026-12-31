import 'openrouter_models.dart';

export 'openrouter_models.dart';

sealed class ProviderExtension {
  const ProviderExtension();

  bool get isEmpty;

  Map<String, dynamic> toJson();

  static ProviderExtension? fromJson(Map<String, dynamic> json) {
    final type = json['type']?.toString();
    final data = json['data'];
    if (type == 'openrouter' && data is Map) {
      final config = OpenRouterConfig.fromJson(Map<String, dynamic>.from(data));
      return config.isEmpty ? null : OpenRouterProviderExtension(config);
    }
    return null;
  }
}

final class OpenRouterProviderExtension extends ProviderExtension {
  const OpenRouterProviderExtension(this.config);

  final OpenRouterConfig config;

  @override
  bool get isEmpty => config.isEmpty;

  @override
  Map<String, dynamic> toJson() => {
    'type': 'openrouter',
    'data': config.toJson(),
  };

  @override
  bool operator ==(Object other) =>
      other is OpenRouterProviderExtension && config == other.config;

  @override
  int get hashCode => config.hashCode;
}
