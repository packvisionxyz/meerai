import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/field.dart';
import '../widgets/page_body.dart';
import '../widgets/select.dart';
import '../widgets/settings_group.dart';
import '../widgets/status_badge.dart';

class ProfileDefaultModelPanel extends StatefulWidget {
  const ProfileDefaultModelPanel({
    super.key,
    required this.title,
    required this.description,
    required this.daemonRunning,
    required this.fetchCatalog,
    required this.saveDefaultModel,
    this.onOpenProviders,
    this.providersButtonLabel = 'Configure Providers',
  });

  final String title;
  final String description;
  final bool daemonRunning;
  final Future<ProvidersCatalog> Function() fetchCatalog;
  final Future<ProvidersCatalog> Function({
    required String provider,
    required String model,
  }) saveDefaultModel;
  final VoidCallback? onOpenProviders;
  final String providersButtonLabel;

  @override
  State<ProfileDefaultModelPanel> createState() =>
      _ProfileDefaultModelPanelState();
}

class _ProfileDefaultModelPanelState extends State<ProfileDefaultModelPanel> {
  final TextEditingController _customModelCtrl = TextEditingController();
  ProvidersCatalog? _catalog;
  String _provider = '';
  String _model = '';
  bool _loading = false;
  bool _saving = false;
  String? _notice;
  String? _error;

  @override
  void initState() {
    super.initState();
    if (widget.daemonRunning) {
      unawaited(_load());
    }
  }

  @override
  void didUpdateWidget(covariant ProfileDefaultModelPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!oldWidget.daemonRunning && widget.daemonRunning) {
      unawaited(_load());
    }
  }

  @override
  void dispose() {
    _customModelCtrl.dispose();
    super.dispose();
  }

  void _applyCatalog(ProvidersCatalog catalog) {
    _catalog = catalog;
    final defaultProv = catalog.defaultProvider ?? '';
    final defaultModel = catalog.defaultModel ?? '';
    if (defaultProv.isNotEmpty) {
      _provider = defaultProv;
    } else if (_provider.isEmpty && catalog.providers.isNotEmpty) {
      final configured = catalog.providers.where((p) => p.configured);
      _provider = configured.isNotEmpty
          ? configured.first.id
          : catalog.providers.first.id;
    }
    final models = _modelsFor(_provider);
    if (defaultModel.isNotEmpty && models.any((m) => m.id == defaultModel)) {
      _model = defaultModel;
      _customModelCtrl.clear();
    } else if (defaultModel.isNotEmpty) {
      _model = '';
      _customModelCtrl.text = defaultModel;
    } else if (_model.isEmpty || !models.any((m) => m.id == _model)) {
      _model = models.isNotEmpty ? models.first.id : '';
    }
  }

  List<ModelItem> _modelsFor(String providerId) {
    final all = _catalog?.models ?? const <ModelItem>[];
    if (providerId.isEmpty) return all;
    return all.where((m) => m.provider == providerId).toList(growable: false);
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final catalog = await widget.fetchCatalog();
      if (!mounted) return;
      setState(() {
        _applyCatalog(catalog);
        _loading = false;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  Future<void> _save() async {
    final provider = _provider.trim();
    final customModel = _customModelCtrl.text.trim();
    final model = customModel.isNotEmpty ? customModel : _model.trim();
    if (provider.isEmpty || model.isEmpty) {
      setState(() => _error = 'Choose both a provider and a model.');
      return;
    }
    setState(() {
      _saving = true;
      _error = null;
      _notice = null;
    });
    try {
      final updated = await widget.saveDefaultModel(
        provider: provider,
        model: model,
      );
      if (!mounted) return;
      setState(() {
        _applyCatalog(updated);
        _saving = false;
        _notice = 'Saved default model: $provider / $model';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _saving = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final providers = _catalog?.providers ?? const <ProviderSummary>[];
    final models = _modelsFor(_provider);
    final currentProvider = _catalog?.defaultProvider;
    final currentModel = _catalog?.defaultModel;
    final currentLabel = (currentProvider != null && currentModel != null)
        ? '$currentProvider / $currentModel'
        : 'Not set';
    final header = SettingsPageHeader(
      title: widget.title,
      subtitle: widget.description,
      trailing: widget.onOpenProviders != null
          ? OutlinedButton.icon(
              onPressed: widget.onOpenProviders,
              icon: const Icon(Icons.key_outlined, size: 14),
              label: Text(widget.providersButtonLabel),
            )
          : null,
    );

    if (!widget.daemonRunning) {
      return PageFrame(
        maxWidth: AppLayout.settingsContentMaxWidth,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            header,
            const Expanded(
              child: SettingsOfflineState(
                message: 'Start the local daemon to configure the default model.',
              ),
            ),
          ],
        ),
      );
    }

    return Column(
      children: [
        Expanded(
          child: PageBody(
            maxWidth: AppLayout.settingsContentMaxWidth,
            children: [
              header,
              const SizedBox(height: AppSpacing.xl),
              SettingsGroup(
                title: 'Active Default',
                subtitle:
                    'Used when a workspace, project, or worker does not set its own override.',
                trailing: StatusBadge(
                  label: currentLabel,
                  tone:
                      currentModel != null ? AppTone.success : AppTone.neutral,
                ),
                children: [
                  Padding(
                    padding: AppInsets.card,
                    child: _loading && _catalog == null
                        ? const Center(
                            child: Padding(
                              padding: EdgeInsets.all(16),
                              child: CircularProgressIndicator(strokeWidth: 2),
                            ),
                          )
                        : Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              Field(
                                label: 'Default Provider',
                                child: Select<String>(
                                  dropdownKey: const Key(
                                    'profile-default-provider',
                                  ),
                                  value: _provider,
                                  hint: 'Select provider',
                                  options: [
                                    for (final p in providers)
                                      SelectOption(
                                        value: p.id,
                                        label: p.configured
                                            ? p.displayName
                                            : '${p.displayName} (not configured)',
                                      ),
                                  ],
                                  onChanged: (next) {
                                    final nextProvider = next ?? '';
                                    final nextModels = _modelsFor(nextProvider);
                                    setState(() {
                                      _provider = nextProvider;
                                      _model = nextModels.isNotEmpty
                                          ? nextModels.first.id
                                          : '';
                                      _customModelCtrl.clear();
                                    });
                                  },
                                ),
                              ),
                              const SizedBox(height: AppSpacing.md),
                              Field(
                                label: 'Default Model',
                                child: Select<String>(
                                  dropdownKey: const Key(
                                    'profile-default-model',
                                  ),
                                  value: _model,
                                  hint: models.isEmpty
                                      ? 'Enter a custom model ID below'
                                      : 'Select model',
                                  options: [
                                    for (final m in models)
                                      SelectOption(
                                        value: m.id,
                                        label: m.displayName,
                                      ),
                                  ],
                                  onChanged: (next) => setState(() {
                                    _model = next ?? '';
                                    if (_model.isNotEmpty) {
                                      _customModelCtrl.clear();
                                    }
                                  }),
                                ),
                              ),
                              const SizedBox(height: AppSpacing.md),
                              Field(
                                label: 'Custom model ID (optional override)',
                                child: TextField(
                                  key: const Key(
                                    'profile-default-custom-model',
                                  ),
                                  controller: _customModelCtrl,
                                  decoration: const InputDecoration(
                                    hintText: 'Leave blank to use selected model',
                                  ),
                                ),
                              ),
                              if (_error != null) ...[
                                const SizedBox(height: AppSpacing.md),
                                AppBanner(
                                  tone: AppTone.destructive,
                                  message: _error!,
                                  selectable: true,
                                ),
                              ],
                              if (_notice != null) ...[
                                const SizedBox(height: AppSpacing.md),
                                AppBanner(
                                  tone: AppTone.success,
                                  message: _notice!,
                                ),
                              ],
                            ],
                          ),
                  ),
                ],
              ),
            ],
          ),
        ),
        SettingsFooterBar(
          leading: Row(
            children: [
              OutlinedButton.icon(
                onPressed: _saving ? null : () => unawaited(_load()),
                icon: const Icon(Icons.refresh, size: 14),
                label: const Text('Refresh'),
              ),
            ],
          ),
          actions: [
            FilledButton(
              key: const Key('profile-default-save'),
              onPressed: _saving ? null : () => unawaited(_save()),
              child: Text(_saving ? 'Saving…' : 'Save Default Model'),
            ),
          ],
        ),
      ],
    );
  }
}
