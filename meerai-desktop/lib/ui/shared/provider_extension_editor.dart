import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import 'openrouter_extension_editor.dart';

bool providerSupportsExtension(ProviderSummary? provider) {
  if (provider == null) return false;
  return OpenRouterConfig.matchesProvider(provider.id, provider.adapter);
}

class ProviderExtensionSection extends StatelessWidget {
  const ProviderExtensionSection({
    super.key,
    required this.provider,
    required this.keyPrefix,
    required this.value,
    required this.onChanged,
    this.enabled = true,
    this.onSave,
    this.onReset,
    this.hasSavedValue = false,
  });

  final ProviderSummary? provider;
  final String keyPrefix;
  final ProviderExtension? value;
  final ValueChanged<ProviderExtension?> onChanged;
  final bool enabled;
  final VoidCallback? onSave;
  final VoidCallback? onReset;
  final bool hasSavedValue;

  @override
  Widget build(BuildContext context) {
    final target = provider;
    if (target == null) return const SizedBox.shrink();
    if (OpenRouterConfig.matchesProvider(target.id, target.adapter)) {
      final initial = value is OpenRouterProviderExtension
          ? (value! as OpenRouterProviderExtension).config
          : null;
      return OpenRouterExtensionEditor(
        providerKey: target.id,
        keyPrefix: keyPrefix,
        initialValue: initial,
        onChanged: (config) => onChanged(
          config == null ? null : OpenRouterProviderExtension(config),
        ),
        enabled: enabled,
        onSave: onSave,
        onReset: onReset,
        hasSavedValue: hasSavedValue,
      );
    }
    return const SizedBox.shrink();
  }
}
