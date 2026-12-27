import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_divider.dart';
import '../widgets/field.dart';
import '../widgets/select.dart';
import '../widgets/settings_group.dart';
import 'context_window_field.dart';
import 'context_window_parser.dart';
import 'provider_vault_panel.dart'
    show customProviderAdapters, effortTierOptions;

enum CustomFormMode { none, create, edit }

class CustomProviderForm extends StatefulWidget {
  const CustomProviderForm({
    super.key,
    this.initialProvider,
    this.initialContextWindow,
    required this.showSampling,
    required this.busy,
    this.error,
    required this.onCancel,
    this.onDelete,
    required this.onSubmit,
    this.loadHfModels,
  });

  final ProviderSummary? initialProvider;
  final int? initialContextWindow;
  final bool showSampling;
  final bool busy;
  final String? error;
  final VoidCallback onCancel;
  final VoidCallback? onDelete;
  final Future<void> Function(Map<String, dynamic> body) onSubmit;
  final Future<HfLibrarySnapshot> Function()? loadHfModels;

  @override
  State<CustomProviderForm> createState() => _CustomProviderFormState();
}

class _CustomProviderFormState extends State<CustomProviderForm> {
  late final TextEditingController _nameCtrl;
  late final TextEditingController _urlCtrl;
  late final TextEditingController _keyCtrl;
  late final TextEditingController _modelCtrl;
  late final TextEditingController _ctxCtrl;
  late final TextEditingController _tempCtrl;
  late String _adapter;
  String? _effort;
  bool _revealKey = false;
  String? _localError;
  List<HfLocalModel> _hfModels = const [];

  @override
  void initState() {
    super.initState();
    final p = widget.initialProvider;
    _nameCtrl = TextEditingController(text: p?.displayName ?? '');
    _urlCtrl = TextEditingController(text: p?.baseUrl ?? '');
    _keyCtrl = TextEditingController();
    _modelCtrl = TextEditingController(text: p?.defaultModel ?? '');
    _ctxCtrl = TextEditingController(
      text: widget.initialContextWindow?.toString() ?? '',
    );
    _tempCtrl = TextEditingController();
    _adapter = (p?.adapter.isNotEmpty == true) ? p!.adapter : 'openai';
    _effort = p == null ? 'medium' : null;
    if (widget.loadHfModels != null) {
      unawaited(_loadHfModels());
    }
  }

  Future<void> _loadHfModels() async {
    try {
      final lib = await widget.loadHfModels!();
      if (!mounted) return;
      setState(() => _hfModels = lib.models);
    } catch (_) {}
  }

  @override
  void dispose() {
    _nameCtrl.dispose();
    _urlCtrl.dispose();
    _keyCtrl.dispose();
    _modelCtrl.dispose();
    _ctxCtrl.dispose();
    _tempCtrl.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final name = _nameCtrl.text.trim();
    final url = _urlCtrl.text.trim();
    if (name.isEmpty) {
      setState(() => _localError = 'Provider name is required.');
      return;
    }
    if (url.isEmpty) {
      setState(() => _localError = 'Base URL is required.');
      return;
    }
    final ctxParsed = parseContextWindowInput(_ctxCtrl.text);
    if (!ctxParsed.isOk) {
      setState(() => _localError = ctxParsed.error);
      return;
    }
    double? temp;
    if (widget.showSampling && _tempCtrl.text.trim().isNotEmpty) {
      final parsed = double.tryParse(_tempCtrl.text.trim());
      if (parsed == null || parsed < 0 || parsed > 2) {
        setState(
          () => _localError = 'Temperature must be between 0.0 and 2.0.',
        );
        return;
      }
      temp = parsed;
    }
    setState(() => _localError = null);
    final key = _keyCtrl.text.trim();
    final model = _modelCtrl.text.trim();
    final existing = widget.initialProvider;
    await widget.onSubmit({
      if (existing != null) 'id': existing.id,
      'displayName': name,
      'adapter': _adapter,
      'baseUrl': url,
      if (key.isNotEmpty) 'apiKey': key,
      'requiresApiKey': key.isNotEmpty
          ? true
          : (existing != null ? existing.authKind != 'none' : false),
      if (model.isNotEmpty) 'model': model,
      if (ctxParsed.value != null) 'contextWindowTokens': ctxParsed.value,
      if (widget.showSampling && _effort != null) 'effort': _effort,
      if (widget.showSampling && temp != null) 'temperature': temp,
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final shownError = _localError ?? widget.error;
    final adapterValue = customProviderAdapters.any((a) => a.$1 == _adapter)
        ? _adapter
        : customProviderAdapters.first.$1;
    final isEdit = widget.initialProvider != null;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(
          child: ListView(
            padding: const EdgeInsets.fromLTRB(4, 4, 8, 24),
            children: [
              SettingsPageHeader(
                title: isEdit ? 'Edit custom provider' : 'Add custom provider',
                subtitle: 'Connect any OpenAI-compatible, Anthropic, Gemini, or Ollama endpoint.',
              ),
              const SizedBox(height: AppSpacing.xl),
              SettingsGroup(
                title: 'Connection',
                children: [
                  Padding(
                    padding: AppInsets.card,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        LayoutBuilder(
                          builder: (context, constraints) {
                            final nameField = Field(
                              label: 'Display name',
                              child: TextField(
                                key: const Key('custom-provider-name-input'),
                                controller: _nameCtrl,
                                decoration: const InputDecoration(
                                  hintText: 'Provider name',
                                ),
                              ),
                            );
                            final adapterField = Field(
                              label: 'API adapter',
                              child: Select<String>(
                                value: adapterValue,
                                hint: 'Adapter',
                                options: [
                                  for (final a in customProviderAdapters)
                                    SelectOption(value: a.$1, label: a.$2),
                                ],
                                onChanged: (next) {
                                  if (next != null) {
                                    setState(() => _adapter = next);
                                  }
                                },
                              ),
                            );
                            if (constraints.maxWidth < 520) {
                              return Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: [
                                  nameField,
                                  const SizedBox(height: AppSpacing.md),
                                  adapterField,
                                ],
                              );
                            }
                            return Row(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Expanded(child: nameField),
                                const SizedBox(width: AppSpacing.md),
                                Expanded(child: adapterField),
                              ],
                            );
                          },
                        ),
                        const SizedBox(height: AppSpacing.lg),
                        Field(
                          label: 'Base URL',
                          child: TextField(
                            key: const Key('custom-provider-url-input'),
                            controller: _urlCtrl,
                            style: AppTypography.monoStyle(
                              13.5,
                              color: colors.foreground,
                            ),
                            decoration: const InputDecoration(
                              hintText: 'https://api.example.com/v1/',
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: AppSpacing.xl),
              SettingsGroup(
                title: 'Credentials & Model',
                children: [
                  Padding(
                    padding: AppInsets.card,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        LayoutBuilder(
                          builder: (context, constraints) {
                            final keyField = Field(
                              label: 'API key',
                              child: TextField(
                                key: const Key('custom-provider-key-input'),
                                controller: _keyCtrl,
                                obscureText: !_revealKey,
                                decoration: InputDecoration(
                                  hintText: isEdit
                                      ? 'Blank = keep saved'
                                      : 'Optional',
                                  suffixIcon: IconButton(
                                    tooltip: _revealKey
                                        ? 'Hide API key'
                                        : 'Reveal API key',
                                    onPressed: () => setState(
                                      () => _revealKey = !_revealKey,
                                    ),
                                    icon: Icon(
                                      _revealKey
                                          ? Icons.visibility_off_outlined
                                          : Icons.visibility_outlined,
                                      size: 15,
                                    ),
                                  ),
                                ),
                              ),
                            );
                            final modelField = Field(
                              label: 'Default model',
                              child: TextField(
                                key: const Key('custom-provider-model-input'),
                                controller: _modelCtrl,
                                style: AppTypography.monoStyle(
                                  13.5,
                                  color: colors.foreground,
                                ),
                                decoration: const InputDecoration(
                                  hintText: 'Model id',
                                ),
                              ),
                            );
                            if (constraints.maxWidth < 520) {
                              return Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: [
                                  keyField,
                                  const SizedBox(height: AppSpacing.md),
                                  modelField,
                                ],
                              );
                            }
                            return Row(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Expanded(child: keyField),
                                const SizedBox(width: AppSpacing.md),
                                Expanded(child: modelField),
                              ],
                            );
                          },
                        ),
                        const SizedBox(height: AppSpacing.lg),
                        ContextWindowField(
                          controller: _ctxCtrl,
                          onChanged: (_) => setState(() {}),
                          helperText: 'Leave blank to use the model default. Use K or M suffixes.',
                        ),
                        if (_hfModels.isNotEmpty) ...[
                          const SizedBox(height: AppSpacing.md),
                          Text(
                            'Use a local Hugging Face model',
                            style: AppTypography.controlLabel(
                              colors.mutedForeground,
                            ),
                          ),
                          const SizedBox(height: 6),
                          Wrap(
                            spacing: 6,
                            runSpacing: 6,
                            children: [
                              for (final m in _hfModels.take(12))
                                ActionChip(
                                  label: Text(
                                    _adapter == 'ollama' ? m.ollamaRef : m.id,
                                    style: AppTypography.monoStyle(12.0),
                                  ),
                                  onPressed: () {
                                    setState(() {
                                      _modelCtrl.text = _adapter == 'ollama'
                                          ? m.ollamaRef
                                          : m.id;
                                    });
                                  },
                                ),
                            ],
                          ),
                        ],
                      ],
                    ),
                  ),
                ],
              ),
              if (widget.showSampling) ...[
                const SizedBox(height: AppSpacing.xl),
                SettingsGroup(
                  title: 'Sampling Defaults',
                  children: [
                    Padding(
                      padding: AppInsets.card,
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Expanded(
                            child: Field(
                              label: 'Default effort',
                              child: Select<String>(
                                value: _effort,
                                hint: isEdit
                                    ? 'Keep existing'
                                    : 'Select effort',
                                options: [
                                  for (final e in effortTierOptions)
                                    SelectOption(value: e, label: e),
                                ],
                                onChanged: (next) {
                                  if (next != null) {
                                    setState(() => _effort = next);
                                  }
                                },
                              ),
                            ),
                          ),
                          const SizedBox(width: AppSpacing.md),
                          Expanded(
                            child: Field(
                              label: 'Temperature',
                              helperText: '0.0 to 2.0. Leave blank for provider default.',
                              child: TextField(
                                controller: _tempCtrl,
                                style: AppTypography.monoStyle(
                                  13.5,
                                  color: colors.foreground,
                                ),
                                decoration: const InputDecoration(
                                  hintText: 'Provider default',
                                ),
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ],
              if (shownError != null) ...[
                const SizedBox(height: AppSpacing.lg),
                AppBanner(
                  tone: AppTone.destructive,
                  message: shownError,
                  selectable: true,
                ),
              ],
            ],
          ),
        ),
        const AppDivider(),
        Padding(
          padding: const EdgeInsets.fromLTRB(4, 12, 8, 0),
          child: SettingsFooterBar(
            decorated: false,
            leading: widget.onDelete != null
                ? OutlinedButton(
                    style: AppButtonStyles.toolbarDestructive(context),
                    onPressed: widget.busy ? null : widget.onDelete,
                    child: const Text('Delete provider'),
                  )
                : null,
            actions: [
              TextButton(
                onPressed: widget.busy ? null : widget.onCancel,
                child: const Text('Cancel'),
              ),
              FilledButton(
                key: const Key('custom-provider-save-button'),
                onPressed: widget.busy ? null : _submit,
                child: Text(widget.busy ? 'Saving…' : 'Save provider'),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
