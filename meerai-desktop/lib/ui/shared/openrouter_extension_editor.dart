import 'package:material_ui/material_ui.dart';

import '../../api/openrouter_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/field.dart';
import '../widgets/select.dart';
import '../widgets/settings_group.dart';
import '../widgets/switch_row.dart';

List<String> parseOpenRouterProviderList(String raw) {
  final seen = <String>{};
  final out = <String>[];
  for (final part in raw.split(RegExp(r'[,\n]+'))) {
    final trimmed = part.trim();
    if (trimmed.isEmpty) continue;
    final lower = trimmed.toLowerCase();
    if (seen.add(lower)) {
      out.add(trimmed);
    }
  }
  return out;
}

String formatOpenRouterProviderList(List<String> slugs) => slugs.join(', ');

const List<SelectOption<String>> _sortOptions = [
  SelectOption<String>(value: '', label: 'Default'),
  SelectOption<String>(value: 'price', label: 'Price'),
  SelectOption<String>(value: 'throughput', label: 'Throughput'),
  SelectOption<String>(value: 'latency', label: 'Latency'),
];

class OpenRouterExtensionEditor extends StatefulWidget {
  const OpenRouterExtensionEditor({
    super.key,
    required this.providerKey,
    required this.keyPrefix,
    required this.initialValue,
    required this.onChanged,
    this.enabled = true,
    this.onSave,
    this.onReset,
    this.hasSavedValue = false,
  });

  final String providerKey;
  final String keyPrefix;
  final OpenRouterConfig? initialValue;
  final ValueChanged<OpenRouterConfig?> onChanged;
  final bool enabled;
  final VoidCallback? onSave;
  final VoidCallback? onReset;
  final bool hasSavedValue;

  @override
  State<OpenRouterExtensionEditor> createState() =>
      _OpenRouterExtensionEditorState();
}

class _OpenRouterExtensionEditorState extends State<OpenRouterExtensionEditor> {
  final TextEditingController _orderCtrl = TextEditingController();
  final TextEditingController _onlyCtrl = TextEditingController();
  final TextEditingController _ignoreCtrl = TextEditingController();
  bool _allowFallbacks = true;
  String _sort = '';

  @override
  void initState() {
    super.initState();
    _syncFromValue(widget.initialValue);
  }

  @override
  void didUpdateWidget(covariant OpenRouterExtensionEditor oldWidget) {
    super.didUpdateWidget(oldWidget);
    final incoming = widget.initialValue;
    if (oldWidget.providerKey != widget.providerKey ||
        incoming != _buildDraft()) {
      _syncFromValue(incoming);
    }
  }

  @override
  void dispose() {
    _orderCtrl.dispose();
    _onlyCtrl.dispose();
    _ignoreCtrl.dispose();
    super.dispose();
  }

  void _syncFromValue(OpenRouterConfig? config) {
    _orderCtrl.text = formatOpenRouterProviderList(config?.order ?? const []);
    _onlyCtrl.text = formatOpenRouterProviderList(config?.only ?? const []);
    _ignoreCtrl.text = formatOpenRouterProviderList(config?.ignore ?? const []);
    _allowFallbacks = config?.allowFallbacks ?? true;
    _sort = config?.sort ?? '';
  }

  OpenRouterConfig? _buildDraft() {
    final config = OpenRouterConfig(
      order: parseOpenRouterProviderList(_orderCtrl.text),
      only: parseOpenRouterProviderList(_onlyCtrl.text),
      ignore: parseOpenRouterProviderList(_ignoreCtrl.text),
      allowFallbacks: _allowFallbacks,
      sort: _sort.isEmpty ? null : _sort,
    );
    return config.isEmpty ? null : config;
  }

  void _emit() {
    widget.onChanged(_buildDraft());
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return SettingsGroup(
      title: 'Provider Routing',
      subtitle: 'Order preferred OpenRouter upstream providers and configure fallback behavior.',
      children: [
        Padding(
          padding: AppInsets.card,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Field(
                label: 'Provider order',
                helperText:
                    'Comma-separated OpenRouter provider slugs tried in order.',
                child: TextField(
                  key: Key('${widget.keyPrefix}-openrouter-order'),
                  controller: _orderCtrl,
                  enabled: widget.enabled,
                  style: AppTypography.monoStyle(
                    13.0,
                    color: colors.foreground,
                  ),
                  decoration: const InputDecoration(
                    hintText: 'anthropic, together, deepinfra',
                  ),
                  onChanged: (_) => _emit(),
                ),
              ),
              const SizedBox(height: AppSpacing.md),
              SwitchRow(
                key: Key('${widget.keyPrefix}-openrouter-fallbacks'),
                padding: EdgeInsets.zero,
                title: 'Allow fallback providers',
                subtitle: 'Fall back to other OpenRouter providers if ordered providers are unavailable (allow_fallbacks).',
                value: _allowFallbacks,
                onChanged: widget.enabled
                    ? (next) {
                        setState(() => _allowFallbacks = next);
                        _emit();
                      }
                    : null,
              ),
              const SizedBox(height: AppSpacing.md),
              LayoutBuilder(
                builder: (context, constraints) {
                  final onlyField = Field(
                    label: 'Only allow providers',
                    helperText: 'Optional allowlist of slugs.',
                    child: TextField(
                      key: Key('${widget.keyPrefix}-openrouter-only'),
                      controller: _onlyCtrl,
                      enabled: widget.enabled,
                      style: AppTypography.monoStyle(
                        13.0,
                        color: colors.foreground,
                      ),
                      decoration: const InputDecoration(
                        hintText: 'vertex, bedrock',
                      ),
                      onChanged: (_) => _emit(),
                    ),
                  );
                  final ignoreField = Field(
                    label: 'Ignore providers',
                    helperText: 'Optional blocklist of slugs.',
                    child: TextField(
                      key: Key('${widget.keyPrefix}-openrouter-ignore'),
                      controller: _ignoreCtrl,
                      enabled: widget.enabled,
                      style: AppTypography.monoStyle(
                        13.0,
                        color: colors.foreground,
                      ),
                      decoration: const InputDecoration(hintText: 'azure'),
                      onChanged: (_) => _emit(),
                    ),
                  );
                  if (constraints.maxWidth < 480) {
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        onlyField,
                        const SizedBox(height: AppSpacing.md),
                        ignoreField,
                      ],
                    );
                  }
                  return Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Expanded(child: onlyField),
                      const SizedBox(width: AppSpacing.md),
                      Expanded(child: ignoreField),
                    ],
                  );
                },
              ),
              const SizedBox(height: AppSpacing.md),
              Field(
                label: 'Sort',
                helperText: 'Optional routing preference when multiple endpoints qualify.',
                child: Select<String>(
                  dropdownKey: Key('${widget.keyPrefix}-openrouter-sort'),
                  value: _sort,
                  enabled: widget.enabled,
                  options: _sortOptions,
                  onChanged: (next) {
                    setState(() => _sort = next ?? '');
                    _emit();
                  },
                ),
              ),
              if (widget.onSave != null || widget.onReset != null) ...[
                const SizedBox(height: AppSpacing.md),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    if (widget.onReset != null && widget.hasSavedValue) ...[
                      OutlinedButton(
                        key: Key('${widget.keyPrefix}-reset-extension-button'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: widget.enabled ? widget.onReset : null,
                        child: const Text('Reset'),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                    ],
                    if (widget.onSave != null)
                      FilledButton(
                        key: Key('${widget.keyPrefix}-save-extension-button'),
                        style: AppButtonStyles.compactFilled(context),
                        onPressed: widget.enabled ? widget.onSave : null,
                        child: const Text('Save routing'),
                      ),
                  ],
                ),
              ],
            ],
          ),
        ),
      ],
    );
  }
}
