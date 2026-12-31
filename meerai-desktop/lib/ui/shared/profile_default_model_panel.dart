import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_spinner.dart';
import '../widgets/field.dart';
import '../widgets/page_body.dart';
import '../widgets/segmented_control.dart';
import '../widgets/select.dart';
import '../widgets/settings_group.dart';
import '../widgets/status_badge.dart';
import '../widgets/tap_surface.dart';
import 'context_window_field.dart';
import 'context_window_parser.dart';
import 'provider_extension_editor.dart';
import 'provider_model_controls.dart';

const List<String> _allEffortTiers = [
  'low',
  'medium',
  'high',
  'extrahigh',
  'max',
];

const List<({double? value, String label})> _tempPresets = [
  (value: null, label: 'Auto'),
  (value: 0.0, label: '0.0 Precise'),
  (value: 0.2, label: '0.2 Balanced'),
  (value: 0.5, label: '0.5 Moderate'),
  (value: 0.7, label: '0.7 Creative'),
  (value: 1.0, label: '1.0 High'),
];

String _effortLabel(String effort) {
  return switch (effort.trim().toLowerCase()) {
    'low' => 'Low',
    'medium' => 'Medium',
    'high' => 'High',
    'extrahigh' => 'Extra High',
    'max' => 'Max',
    _ => effort,
  };
}

double _defaultTempForEffort(String? effort) {
  return switch (effort?.trim().toLowerCase()) {
    'low' => 0.0,
    'high' => 0.5,
    'extrahigh' => 0.7,
    'max' => 0.9,
    _ => 0.2,
  };
}

String _formatTemp(double value) {
  if (value == value.roundToDouble()) return value.toStringAsFixed(1);
  final two = value.toStringAsFixed(2);
  return two.endsWith('0') ? value.toStringAsFixed(1) : two;
}

class ProfileDefaultModelPanel extends StatefulWidget {
  const ProfileDefaultModelPanel({
    super.key,
    required this.title,
    required this.description,
    required this.daemonRunning,
    required this.fetchCatalog,
    required this.saveDefaultModel,
    this.saveProviderExtension,
    this.probeProviderModels,
    this.setModelContextWindow,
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
    String? effort,
    bool clearEffort,
    double? temperature,
    bool clearTemperature,
  })
  saveDefaultModel;
  final Future<ProvidersCatalog> Function(
    String providerId,
    ProviderExtension? extension,
  )?
  saveProviderExtension;
  final Future<ProviderProbeResult> Function(String providerId)?
  probeProviderModels;
  final Future<ProvidersCatalog> Function(
    String providerId,
    String model,
    int? contextWindowTokens,
  )?
  setModelContextWindow;
  final VoidCallback? onOpenProviders;
  final String providersButtonLabel;

  @override
  State<ProfileDefaultModelPanel> createState() =>
      _ProfileDefaultModelPanelState();
}

class _ProfileDefaultModelPanelState extends State<ProfileDefaultModelPanel> {
  final TextEditingController _customModelCtrl = TextEditingController();
  final TextEditingController _tempCtrl = TextEditingController();
  final TextEditingController _ctxCtrl = TextEditingController();
  ProviderExtension? _extensionDraft;
  ProvidersCatalog? _catalog;
  String _provider = '';
  String _model = '';
  String? _effort;
  double? _temperature;
  bool _showCustomModel = false;
  bool _loading = false;
  bool _saving = false;
  bool _probing = false;
  bool _dirty = false;
  String? _tempError;
  String? _ctxError;
  String? _probeMessage;
  bool _probeIsError = false;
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
    _tempCtrl.dispose();
    _ctxCtrl.dispose();
    super.dispose();
  }

  void _syncContextDraft(String? providerId, String? modelId) {
    final modelItem = _findModel(providerId, modelId);
    final ctx = modelItem?.contextWindowTokens;
    _ctxCtrl.text = ctx == null ? '' : ctx.toString();
    _ctxError = null;
  }

  void _onContextTextChanged(String raw) {
    final parsed = parseContextWindowInput(raw);
    setState(() {
      _ctxError = parsed.isOk ? null : parsed.error;
      _dirty = true;
      _notice = null;
    });
  }

  Future<void> _probeSelectedProvider() async {
    final probe = widget.probeProviderModels;
    final providerId = _provider.trim();
    if (probe == null || providerId.isEmpty || _probing) return;
    setState(() {
      _probing = true;
      _probeMessage = null;
      _probeIsError = false;
      _error = null;
    });
    try {
      final res = await probe(providerId);
      if (!mounted) return;
      final currentModel = _effectiveDraftModel;
      setState(() {
        if (res.providers.providers.isNotEmpty) {
          _catalog = res.providers;
        }
        if (res.reachable) {
          final models = _modelsFor(_provider);
          if (currentModel != null && models.any((m) => m.id == currentModel)) {
            _model = currentModel;
            _customModelCtrl.clear();
            _showCustomModel = false;
          } else if ((currentModel == null || currentModel.isEmpty) &&
              models.isNotEmpty) {
            _model = models.first.id;
            _showCustomModel = false;
          }
          _syncContextDraft(_provider, _effectiveDraftModel);
          _probeMessage =
              'Probed ${res.models.length} model${res.models.length == 1 ? '' : 's'}.';
          _probeIsError = false;
        } else {
          _probeMessage = res.error ?? 'Server unreachable.';
          _probeIsError = true;
        }
        _probing = false;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _probeMessage = 'Probe failed: $err';
        _probeIsError = true;
        _probing = false;
      });
    }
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
      _showCustomModel = false;
    } else if (defaultModel.isNotEmpty) {
      _model = '';
      _customModelCtrl.text = defaultModel;
      _showCustomModel = true;
    } else if (_model.isEmpty || !models.any((m) => m.id == _model)) {
      _model = models.isNotEmpty ? models.first.id : '';
      _customModelCtrl.clear();
      _showCustomModel = models.isEmpty;
    }
    _effort =
        catalog.defaultEffort != null &&
            catalog.defaultEffort!.trim().isNotEmpty
        ? catalog.defaultEffort!.trim().toLowerCase()
        : null;
    _temperature = catalog.defaultTemperature;
    _tempCtrl.text = _temperature == null ? '' : _formatTemp(_temperature!);
    _tempError = null;
    _probeMessage = null;
    _probeIsError = false;
    _syncExtensionDraft(_provider);
    _syncContextDraft(_provider, _effectiveDraftModel);
    _dirty = false;
  }

  ProviderSummary? _providerById(String providerId) {
    for (final p in _catalog?.providers ?? const <ProviderSummary>[]) {
      if (p.id == providerId) return p;
    }
    return null;
  }

  void _syncExtensionDraft(String providerId) {
    _extensionDraft = _providerById(providerId)?.extension;
  }

  List<ModelItem> _modelsFor(String providerId) {
    final all = _catalog?.models ?? const <ModelItem>[];
    if (providerId.isEmpty) return all;
    return all.where((m) => m.provider == providerId).toList(growable: false);
  }

  ModelItem? _findModel(String? providerId, String? modelId) {
    if (providerId == null || modelId == null || modelId.isEmpty) return null;
    for (final m in _catalog?.models ?? const <ModelItem>[]) {
      if (m.provider == providerId && m.id == modelId) return m;
    }
    return null;
  }

  String? get _effectiveDraftModel {
    final custom = _customModelCtrl.text.trim();
    return custom.isNotEmpty ? custom : (_model.isEmpty ? null : _model);
  }

  List<String> _availableEffortsFor(ModelItem? model) {
    final reported = model?.effortLevels ?? const <String>[];
    final base = reported.isNotEmpty
        ? reported.map((e) => e.trim().toLowerCase()).toList()
        : List<String>.from(_allEffortTiers);
    if (_effort != null && _effort!.isNotEmpty && !base.contains(_effort)) {
      base.add(_effort!);
    }
    return base;
  }

  void _selectProviderAndModel(String providerId, String modelId) {
    final models = _modelsFor(providerId);
    final inCatalog = models.any((m) => m.id == modelId);
    setState(() {
      _provider = providerId;
      if (inCatalog) {
        _model = modelId;
        _customModelCtrl.clear();
        _showCustomModel = false;
      } else {
        _model = '';
        _customModelCtrl.text = modelId;
        _showCustomModel = true;
      }
      _syncExtensionDraft(providerId);
      _syncContextDraft(providerId, modelId);
      _probeMessage = null;
      _probeIsError = false;
      _dirty = true;
      _notice = null;
    });
  }

  Future<void> _browseAllModels() async {
    final catalog = _catalog;
    if (catalog == null) return;
    final current = _effectiveDraftModel != null && _provider.isNotEmpty
        ? '$_provider/${_effectiveDraftModel!}'
        : null;
    final picked = await showProviderModelPairPickerDialog(
      context,
      catalog: catalog,
      currentValue: current,
      title: 'Choose default model',
    );
    if (!mounted || picked == null || picked.trim().isEmpty) return;
    final raw = picked.trim();
    final slash = raw.indexOf('/');
    if (slash > 0 && slash < raw.length - 1) {
      _selectProviderAndModel(
        raw.substring(0, slash),
        raw.substring(slash + 1),
      );
    } else if (_provider.isNotEmpty) {
      _selectProviderAndModel(_provider, raw);
    }
  }

  void _setTemperaturePreset(double? value) {
    setState(() {
      _temperature = value;
      _tempCtrl.text = value == null ? '' : _formatTemp(value);
      _tempError = null;
      _dirty = true;
      _notice = null;
    });
  }

  void _onTempTextChanged(String raw) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) {
      setState(() {
        _temperature = null;
        _tempError = null;
        _dirty = true;
        _notice = null;
      });
      return;
    }
    final parsed = double.tryParse(trimmed);
    if (parsed == null || !parsed.isFinite || parsed < 0.0 || parsed > 2.0) {
      setState(() {
        _tempError =
            'Enter a value between 0.0 and 2.0, or leave blank for Auto.';
        _dirty = true;
        _notice = null;
      });
      return;
    }
    setState(() {
      _temperature = parsed;
      _tempError = null;
      _dirty = true;
      _notice = null;
    });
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
    final model = _effectiveDraftModel ?? '';
    if (provider.isEmpty || model.isEmpty) {
      setState(() => _error = 'Choose both a provider and a model.');
      return;
    }
    if (_tempError != null) {
      setState(() => _error = _tempError);
      return;
    }
    final ctxParsed = parseContextWindowInput(_ctxCtrl.text);
    if (!ctxParsed.isOk) {
      setState(() {
        _ctxError = ctxParsed.error;
        _error = ctxParsed.error;
      });
      return;
    }
    setState(() {
      _saving = true;
      _error = null;
      _notice = null;
    });
    try {
      var updated = await widget.saveDefaultModel(
        provider: provider,
        model: model,
        effort: _effort,
        clearEffort: _effort == null,
        temperature: _temperature,
        clearTemperature: _temperature == null,
      );
      if (widget.setModelContextWindow != null) {
        final existingCtx = _findModel(provider, model)?.contextWindowTokens;
        if (ctxParsed.value != existingCtx) {
          updated = await widget.setModelContextWindow!(
            provider,
            model,
            ctxParsed.value,
          );
        }
      }
      final providerSummary = _providerById(provider);
      if (providerSupportsExtension(providerSummary) &&
          widget.saveProviderExtension != null) {
        final nextExtension =
            _extensionDraft != null && !_extensionDraft!.isEmpty
            ? _extensionDraft
            : null;
        if (nextExtension != providerSummary?.extension) {
          updated = await widget.saveProviderExtension!(
            provider,
            nextExtension,
          );
        }
      }
      if (!mounted) return;
      setState(() {
        _applyCatalog(updated);
        _saving = false;
        final effPart = _effort == null ? 'Auto' : _effortLabel(_effort!);
        final tempPart = _temperature == null
            ? 'Auto'
            : _formatTemp(_temperature!);
        _notice =
            'Defaults saved: $provider / $model · Effort $effPart · Temp $tempPart.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _saving = false;
      });
    }
  }

  Widget _summaryPill(
    AppColors colors, {
    required IconData icon,
    required String text,
  }) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: colors.secondary,
        borderRadius: AppRadii.radiusFull,
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 12.5, color: colors.mutedForeground),
          const SizedBox(width: 5),
          Text(
            text,
            style: AppTypography.monoStyle(12.0, color: colors.foreground),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final providers =
        List<ProviderSummary>.from(
          _catalog?.providers ?? const <ProviderSummary>[],
        )..sort((a, b) {
          if (a.configured != b.configured) return a.configured ? -1 : 1;
          return a.displayName.compareTo(b.displayName);
        });
    final providerMap = {for (final p in providers) p.id: p};
    final selectedProviderSummary = providerMap[_provider];
    final models = _modelsFor(_provider);
    final draftModelItem = _findModel(_provider, _effectiveDraftModel);
    final currentProvider = _catalog?.defaultProvider;
    final currentModel = _catalog?.defaultModel;
    final hasDefault = currentProvider != null && currentModel != null;
    final currentProviderSummary = providerMap[currentProvider];
    final currentProviderLabel =
        currentProviderSummary?.displayName ?? currentProvider;
    final currentModelItem = _findModel(currentProvider, currentModel);
    final effortOptions = _availableEffortsFor(draftModelItem);
    final effectiveAutoTemp = _defaultTempForEffort(_effort);
    final sliderValue = (_temperature ?? effectiveAutoTemp).clamp(0.0, 2.0);
    final hasReportedEfforts =
        draftModelItem != null && draftModelItem.effortLevels.isNotEmpty;

    final recentPairs = <(String, String)>[];
    final seenRecent = <String>{};
    for (final entry
        in (_catalog?.recentModels ?? const <String, List<String>>{}).entries) {
      for (final modelId in entry.value) {
        final key = '${entry.key}/$modelId';
        if (seenRecent.add(key)) {
          recentPairs.add((entry.key, modelId));
          if (recentPairs.length >= 6) break;
        }
      }
      if (recentPairs.length >= 6) break;
    }

    final headerActions = Wrap(
      spacing: AppSpacing.sm,
      runSpacing: AppSpacing.xs,
      children: [
        if (widget.onOpenProviders != null)
          OutlinedButton.icon(
            onPressed: widget.onOpenProviders,
            icon: const Icon(Icons.key_outlined, size: 14),
            label: Text(widget.providersButtonLabel),
          ),
        OutlinedButton.icon(
          onPressed: _loading || _saving ? null : () => unawaited(_load()),
          icon: const Icon(Icons.refresh, size: 14),
          label: const Text('Refresh'),
        ),
      ],
    );

    if (!widget.daemonRunning) {
      return PageFrame(
        maxWidth: AppLayout.settingsContentMaxWidth,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SettingsPageHeader(
              title: widget.title,
              subtitle: widget.description,
              trailing: headerActions,
            ),
            const Expanded(
              child: SettingsOfflineState(
                message: 'Start the local daemon to configure the default model and sampling.',
              ),
            ),
          ],
        ),
      );
    }

    final heroEffortText = _effort == null
        ? 'Effort: Auto (${_effortLabel('medium')})'
        : 'Effort: ${_effortLabel(_effort!)}';
    final heroTempText = _temperature == null
        ? 'Temp: Auto (${_formatTemp(effectiveAutoTemp)})'
        : 'Temp: ${_formatTemp(_temperature!)}';

    return Column(
      children: [
        Expanded(
          child: PageBody(
            maxWidth: AppLayout.settingsContentMaxWidth,
            children: [
              SettingsPageHeader(
                title: widget.title,
                subtitle: widget.description,
                trailing: headerActions,
              ),
              const SizedBox(height: AppSpacing.xl),
              SettingsGroup(
                title: 'Active Default',
                subtitle: 'Used when a workspace, project, or worker does not set its own override.',
                trailing: StatusBadge(
                  label: _dirty
                      ? 'Unsaved'
                      : (hasDefault ? 'Active' : 'Not set'),
                  tone: _dirty
                      ? AppTone.warning
                      : (hasDefault ? AppTone.success : AppTone.neutral),
                ),
                children: [
                  Padding(
                    padding: AppInsets.card,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Row(
                          crossAxisAlignment: CrossAxisAlignment.center,
                          children: [
                            Container(
                              width: 40,
                              height: 40,
                              alignment: Alignment.center,
                              decoration: BoxDecoration(
                                color: colors.secondary,
                                borderRadius: AppRadii.radiusMd,
                                border: Border.all(color: colors.border),
                              ),
                              child: Stack(
                                clipBehavior: Clip.none,
                                children: [
                                  Icon(
                                    Icons.smart_toy_outlined,
                                    size: 20,
                                    color: hasDefault
                                        ? colors.foreground
                                        : colors.mutedForeground,
                                  ),
                                  Positioned(
                                    right: -3,
                                    bottom: -3,
                                    child: Container(
                                      padding: const EdgeInsets.all(1.5),
                                      decoration: BoxDecoration(
                                        color: colors.secondary,
                                        shape: BoxShape.circle,
                                      ),
                                      child: ProviderStatusDot(
                                        configured:
                                            currentProviderSummary
                                                ?.configured ??
                                            false,
                                        size: 7,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(width: AppSpacing.md),
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Wrap(
                                    spacing: 8,
                                    runSpacing: 4,
                                    crossAxisAlignment:
                                        WrapCrossAlignment.center,
                                    children: [
                                      Text(
                                        hasDefault
                                            ? (currentProviderLabel ?? '')
                                            : 'No default model set',
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: AppTypography.rowTitle(
                                          colors.foreground,
                                        ),
                                      ),
                                      if (currentProviderSummary != null)
                                        StatusBadge(
                                          label: providerStatusLabel(
                                            currentProviderSummary,
                                          ),
                                          tone:
                                              currentProviderSummary.configured
                                              ? AppTone.success
                                              : AppTone.warning,
                                        ),
                                    ],
                                  ),
                                  const SizedBox(height: 3),
                                  Row(
                                    children: [
                                      Expanded(
                                        child: Text(
                                          currentModel ?? 'Choose a provider and model below',
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: AppTypography.monoStyle(
                                            13.0,
                                            color: colors.mutedForeground,
                                          ),
                                        ),
                                      ),
                                      if (currentModelItem != null) ...[
                                        const SizedBox(width: 8),
                                        ModelMetaBadges(
                                          model: currentModelItem,
                                        ),
                                      ],
                                    ],
                                  ),
                                ],
                              ),
                            ),
                            if (currentProviderSummary != null &&
                                !currentProviderSummary.configured &&
                                widget.onOpenProviders != null) ...[
                              const SizedBox(width: AppSpacing.sm),
                              OutlinedButton(
                                style: AppButtonStyles.compactOutlined(context),
                                onPressed: widget.onOpenProviders,
                                child: const Text('Configure'),
                              ),
                            ],
                          ],
                        ),
                        if (hasDefault) ...[
                          const SizedBox(height: AppSpacing.md),
                          Wrap(
                            spacing: 6,
                            runSpacing: 6,
                            children: [
                              _summaryPill(
                                colors,
                                icon: Icons.psychology_outlined,
                                text: heroEffortText,
                              ),
                              _summaryPill(
                                colors,
                                icon: Icons.thermostat_outlined,
                                text: heroTempText,
                              ),
                              if (currentModelItem?.contextWindowTokens != null)
                                _summaryPill(
                                  colors,
                                  icon: Icons.data_usage_outlined,
                                  text:
                                      'Max context: ${formatContextWindowShort(currentModelItem!.contextWindowTokens!)}',
                                ),
                            ],
                          ),
                        ],
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: AppSpacing.xl),
              SettingsGroup(
                title: 'Model',
                subtitle: 'Select the provider and model for new sessions.',
                trailing: _catalog == null
                    ? null
                    : OutlinedButton.icon(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: _saving
                            ? null
                            : () => unawaited(_browseAllModels()),
                        icon: const Icon(Icons.search, size: 13.5),
                        label: const Text('Browse all…'),
                      ),
                children: [
                  Padding(
                    padding: AppInsets.card,
                    child: _loading && _catalog == null
                        ? const Padding(
                            padding: EdgeInsets.all(16),
                            child: AppSpinner.centered(size: 20),
                          )
                        : Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              if (recentPairs.isNotEmpty) ...[
                                Text(
                                  'RECENT',
                                  style: AppTypography.sectionLabelStyle(
                                    colors.mutedForeground,
                                  ),
                                ),
                                const SizedBox(height: 6),
                                SingleChildScrollView(
                                  scrollDirection: Axis.horizontal,
                                  child: Row(
                                    children: [
                                      for (final pair in recentPairs)
                                        Padding(
                                          padding: const EdgeInsets.only(
                                            right: 6,
                                          ),
                                          child: TapSurface(
                                            borderRadius: AppRadii.radiusFull,
                                            selected:
                                                _provider == pair.$1 &&
                                                _effectiveDraftModel == pair.$2,
                                            selectedColor: colors.sidebarAccent,
                                            color: colors.secondary,
                                            onTap: () =>
                                                _selectProviderAndModel(
                                                  pair.$1,
                                                  pair.$2,
                                                ),
                                            child: Padding(
                                              padding:
                                                  const EdgeInsets.symmetric(
                                                    horizontal: 10,
                                                    vertical: 5,
                                                  ),
                                              child: Text(
                                                '${providerMap[pair.$1]?.displayName ?? pair.$1} · ${pair.$2}',
                                                style: AppTypography.monoStyle(
                                                  12.0,
                                                  color: colors.foreground,
                                                ),
                                              ),
                                            ),
                                          ),
                                        ),
                                    ],
                                  ),
                                ),
                                const SizedBox(height: AppSpacing.lg),
                              ],
                              LayoutBuilder(
                                builder: (context, constraints) {
                                  final stacked = constraints.maxWidth < 540;
                                  final provField = Field(
                                    label: 'Provider',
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
                                            label: p.displayName,
                                            leading: ProviderStatusDot(
                                              configured: p.configured,
                                            ),
                                          ),
                                        if (_provider.isNotEmpty &&
                                            !providers.any(
                                              (p) => p.id == _provider,
                                            ))
                                          SelectOption(
                                            value: _provider,
                                            label: _provider,
                                          ),
                                      ],
                                      onChanged: (next) {
                                        final nextProvider = next ?? '';
                                        final nextModels = _modelsFor(
                                          nextProvider,
                                        );
                                        setState(() {
                                          _provider = nextProvider;
                                          _model = nextModels.isNotEmpty
                                              ? nextModels.first.id
                                              : '';
                                          _customModelCtrl.clear();
                                          _showCustomModel = nextModels.isEmpty;
                                          _syncExtensionDraft(nextProvider);
                                          _syncContextDraft(
                                            nextProvider,
                                            _effectiveDraftModel,
                                          );
                                          _probeMessage = null;
                                          _probeIsError = false;
                                          _dirty = true;
                                          _notice = null;
                                        });
                                      },
                                    ),
                                  );
                                  final canProbe =
                                      widget.probeProviderModels != null &&
                                      providerSupportsProbe(
                                        selectedProviderSummary,
                                      );
                                  final modelField = Field(
                                    label: 'Model',
                                    trailing: canProbe
                                        ? ProbeModelsButton(
                                            key: const Key(
                                              'profile-default-probe-models',
                                            ),
                                            probing: _probing,
                                            onPressed: _saving
                                                ? null
                                                : () => unawaited(
                                                    _probeSelectedProvider(),
                                                  ),
                                          )
                                        : null,
                                    child: ModelAutocompleteField(
                                      fieldKey: const Key(
                                        'profile-default-model',
                                      ),
                                      models: models,
                                      value: _effectiveDraftModel ?? '',
                                      allowCustomValue: true,
                                      hint: models.isEmpty
                                          ? 'Enter custom model ID'
                                          : 'Search or select model…',
                                      onChanged: (next) {
                                        final inCatalog = models.any(
                                          (m) => m.id == next,
                                        );
                                        setState(() {
                                          if (next.isEmpty) {
                                            _model = '';
                                            _customModelCtrl.clear();
                                          } else if (inCatalog) {
                                            _model = next;
                                            _customModelCtrl.clear();
                                          } else {
                                            _model = '';
                                            _customModelCtrl.text = next;
                                            _showCustomModel = true;
                                          }
                                          _syncContextDraft(
                                            _provider,
                                            _effectiveDraftModel,
                                          );
                                          _dirty = true;
                                          _notice = null;
                                        });
                                      },
                                    ),
                                  );
                                  if (stacked) {
                                    return Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.stretch,
                                      children: [
                                        provField,
                                        const SizedBox(height: AppSpacing.lg),
                                        modelField,
                                      ],
                                    );
                                  }
                                  return Row(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: [
                                      Expanded(child: provField),
                                      const SizedBox(width: AppSpacing.lg),
                                      Expanded(child: modelField),
                                    ],
                                  );
                                },
                              ),
                              if (_probeMessage != null) ...[
                                const SizedBox(height: AppSpacing.sm),
                                AppBanner(
                                  tone: _probeIsError
                                      ? AppTone.warning
                                      : AppTone.success,
                                  message: _probeMessage!,
                                ),
                              ],
                              if (selectedProviderSummary != null &&
                                  !selectedProviderSummary.configured) ...[
                                const SizedBox(height: AppSpacing.md),
                                AppBanner(
                                  tone: AppTone.warning,
                                  message:
                                      '${selectedProviderSummary.displayName} is ${providerStatusLabel(selectedProviderSummary).toLowerCase()}.',
                                  trailing: widget.onOpenProviders == null
                                      ? null
                                      : OutlinedButton(
                                          style:
                                              AppButtonStyles.compactOutlined(
                                                context,
                                              ),
                                          onPressed: widget.onOpenProviders,
                                          child: Text(
                                            widget.providersButtonLabel,
                                          ),
                                        ),
                                ),
                              ],
                              const SizedBox(height: AppSpacing.md),
                              Align(
                                alignment: Alignment.centerLeft,
                                child: TapSurface(
                                  borderRadius: AppRadii.radiusSm,
                                  onTap: () => setState(
                                    () => _showCustomModel = !_showCustomModel,
                                  ),
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 4,
                                      vertical: 4,
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Icon(
                                          _showCustomModel
                                              ? Icons.expand_more
                                              : Icons.chevron_right,
                                          size: 16,
                                          color: colors.mutedForeground,
                                        ),
                                        const SizedBox(width: 4),
                                        Text(
                                          'Use a custom model ID',
                                          style: AppTypography.controlLabel(
                                            colors.mutedForeground,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                              ),
                              if (_showCustomModel) ...[
                                const SizedBox(height: AppSpacing.sm),
                                Field(
                                  label: 'Custom model ID (optional override)',
                                  helperText: 'Only needed for model IDs not listed above. Leave blank to use the selected model.',
                                  child: TextField(
                                    key: const Key(
                                      'profile-default-custom-model',
                                    ),
                                    controller: _customModelCtrl,
                                    style: AppTypography.monoStyle(
                                      13.5,
                                      color: colors.foreground,
                                    ),
                                    decoration: const InputDecoration(
                                      hintText:
                                          'Leave blank to use selected model',
                                    ),
                                    onChanged: (_) => setState(() {
                                      _syncContextDraft(
                                        _provider,
                                        _effectiveDraftModel,
                                      );
                                      _dirty = true;
                                      _notice = null;
                                    }),
                                  ),
                                ),
                              ],
                              if (widget.setModelContextWindow != null &&
                                  (_effectiveDraftModel?.isNotEmpty ==
                                      true)) ...[
                                const SizedBox(height: AppSpacing.lg),
                                ContextWindowField(
                                  fieldKey: const Key(
                                    'profile-default-context-window',
                                  ),
                                  controller: _ctxCtrl,
                                  enabled: !_saving,
                                  label: 'Max context window',
                                  hintText: 'Model or server default',
                                  helperText: 'Supports K or M suffixes (e.g. 128K, 1M). Leave blank to use the model or server default.',
                                  onChanged: _onContextTextChanged,
                                  trailing: _ctxCtrl.text.trim().isNotEmpty
                                      ? TextButton(
                                          style: AppButtonStyles.fieldText(
                                            context,
                                          ),
                                          onPressed: _saving
                                              ? null
                                              : () {
                                                  _ctxCtrl.clear();
                                                  _onContextTextChanged('');
                                                },
                                          child: const Text('Clear'),
                                        )
                                      : null,
                                ),
                              ],
                            ],
                          ),
                  ),
                ],
              ),
              if (providerSupportsExtension(selectedProviderSummary) &&
                  widget.saveProviderExtension != null) ...[
                const SizedBox(height: AppSpacing.xl),
                ProviderExtensionSection(
                  provider: selectedProviderSummary,
                  keyPrefix: 'profile-default',
                  value: _extensionDraft,
                  onChanged: (next) => setState(() {
                    _extensionDraft = next;
                    _dirty = true;
                    _notice = null;
                  }),
                  enabled: !_saving,
                ),
              ],
              const SizedBox(height: AppSpacing.xl),
              SettingsGroup(
                title: 'Reasoning & Sampling',
                subtitle:
                    'Applied to new sessions and workers unless overridden.',
                children: [
                  Padding(
                    padding: AppInsets.card,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Row(
                          children: [
                            Expanded(
                              child: Text(
                                'Reasoning Effort',
                                style: AppTypography.rowTitle(
                                  colors.foreground,
                                ),
                              ),
                            ),
                            StatusBadge(
                              label: _effort == null
                                  ? 'Auto'
                                  : _effortLabel(_effort!),
                              tone: _effort == null
                                  ? AppTone.neutral
                                  : AppTone.info,
                            ),
                          ],
                        ),
                        const SizedBox(height: 4),
                        Text(
                          hasReportedEfforts
                              ? 'Filtered to tiers supported by the selected model.'
                              : 'Auto uses Medium (0.2 default temperature).',
                          style: AppTypography.caption(colors.mutedForeground),
                        ),
                        const SizedBox(height: AppSpacing.sm),
                        SegmentedControl<String>(
                          key: const Key('profile-default-effort'),
                          value: _effort ?? '',
                          onChanged: (next) => setState(() {
                            _effort = next.isEmpty ? null : next;
                            _dirty = true;
                            _notice = null;
                          }),
                          options: [
                            const SegmentOption<String>(
                              value: '',
                              label: 'Auto',
                            ),
                            for (final tier in effortOptions)
                              SegmentOption<String>(
                                value: tier,
                                label: _effortLabel(tier),
                              ),
                          ],
                        ),
                        const SizedBox(height: AppSpacing.xl),
                        Row(
                          children: [
                            Expanded(
                              child: Text(
                                'Temperature',
                                style: AppTypography.rowTitle(
                                  colors.foreground,
                                ),
                              ),
                            ),
                            StatusBadge(
                              label: _temperature == null
                                  ? 'Auto (${_formatTemp(effectiveAutoTemp)})'
                                  : 'Custom · ${_formatTemp(_temperature!)}',
                              tone: _temperature == null
                                  ? AppTone.neutral
                                  : AppTone.info,
                            ),
                            if (_temperature != null) ...[
                              const SizedBox(width: 6),
                              TextButton(
                                style: AppButtonStyles.compactText(context),
                                onPressed: () => _setTemperaturePreset(null),
                                child: const Text('Reset to Auto'),
                              ),
                            ],
                          ],
                        ),
                        const SizedBox(height: 4),
                        Text(
                          'Lower values produce more deterministic responses; higher values increase variety.',
                          style: AppTypography.caption(colors.mutedForeground),
                        ),
                        const SizedBox(height: AppSpacing.sm),
                        Row(
                          children: [
                            Expanded(
                              child: SliderTheme(
                                data: SliderTheme.of(context).copyWith(
                                  trackHeight: 4,
                                  activeTrackColor: _temperature == null
                                      ? colors.mutedForeground.withValues(
                                          alpha: 0.55,
                                        )
                                      : colors.activeAccent,
                                  inactiveTrackColor: colors.secondary,
                                  thumbColor: _temperature == null
                                      ? colors.foreground
                                      : colors.activeAccent,
                                  overlayShape: const RoundSliderOverlayShape(
                                    overlayRadius: 14,
                                  ),
                                  thumbShape: const RoundSliderThumbShape(
                                    enabledThumbRadius: 7,
                                  ),
                                ),
                                child: Slider(
                                  min: 0.0,
                                  max: 2.0,
                                  divisions: 40,
                                  value: sliderValue,
                                  label: _formatTemp(sliderValue),
                                  onChanged: (value) {
                                    final rounded = (value * 20).round() / 20.0;
                                    _setTemperaturePreset(rounded);
                                  },
                                ),
                              ),
                            ),
                            const SizedBox(width: AppSpacing.sm),
                            SizedBox(
                              width: 76,
                              height: AppControlSize.field,
                              child: TextField(
                                key: const Key('profile-default-temperature'),
                                controller: _tempCtrl,
                                textAlign: TextAlign.center,
                                keyboardType:
                                    const TextInputType.numberWithOptions(
                                      decimal: true,
                                    ),
                                style: AppTypography.monoStyle(
                                  13.5,
                                  color: colors.foreground,
                                ),
                                decoration: const InputDecoration(
                                  hintText: 'Auto',
                                  isDense: true,
                                  contentPadding: EdgeInsets.symmetric(
                                    horizontal: 8,
                                    vertical: 8,
                                  ),
                                ),
                                onChanged: _onTempTextChanged,
                              ),
                            ),
                          ],
                        ),
                        if (_tempError != null) ...[
                          const SizedBox(height: 6),
                          Text(
                            _tempError!,
                            style: AppTypography.caption(colors.destructive),
                          ),
                        ],
                        const SizedBox(height: AppSpacing.sm),
                        Wrap(
                          spacing: 6,
                          runSpacing: 6,
                          children: [
                            for (final preset in _tempPresets)
                              Builder(
                                builder: (context) {
                                  final selected = preset.value == null
                                      ? _temperature == null
                                      : (_temperature != null &&
                                            (_temperature! - preset.value!)
                                                    .abs() <
                                                0.001);
                                  return TapSurface(
                                    borderRadius: AppRadii.radiusFull,
                                    selected: selected,
                                    selectedColor: colors.tintFill(colors.info),
                                    color: colors.secondary,
                                    onTap: () =>
                                        _setTemperaturePreset(preset.value),
                                    child: Container(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 10,
                                        vertical: 5,
                                      ),
                                      decoration: BoxDecoration(
                                        borderRadius: AppRadii.radiusFull,
                                        border: Border.all(
                                          color: selected
                                              ? colors.tintBorder(colors.info)
                                              : Colors.transparent,
                                        ),
                                      ),
                                      child: Text(
                                        preset.label,
                                        style: TextStyle(
                                          fontSize: 12.5,
                                          fontWeight: selected
                                              ? FontWeight.w600
                                              : FontWeight.w500,
                                          color: selected
                                              ? colors.toneTextColor(
                                                  AppTone.info,
                                                )
                                              : colors.foreground,
                                        ),
                                      ),
                                    ),
                                  );
                                },
                              ),
                          ],
                        ),
                      ],
                    ),
                  ),
                ],
              ),
              if (_error != null) ...[
                const SizedBox(height: AppSpacing.lg),
                AppBanner(
                  tone: AppTone.destructive,
                  message: _error!,
                  selectable: true,
                ),
              ],
              if (_notice != null && !_dirty) ...[
                const SizedBox(height: AppSpacing.lg),
                AppBanner(tone: AppTone.success, message: _notice!),
              ],
            ],
          ),
        ),
        SettingsFooterBar(
          statusText: _dirty
              ? 'Unsaved changes'
              : (_notice ?? 'All changes saved'),
          statusTone: _dirty
              ? AppTone.warning
              : (_notice != null ? AppTone.success : null),
          actions: [
            if (_dirty)
              TextButton(
                onPressed: _saving
                    ? null
                    : () {
                        if (_catalog != null) {
                          setState(() {
                            _applyCatalog(_catalog!);
                            _notice = null;
                            _error = null;
                          });
                        } else {
                          unawaited(_load());
                        }
                      },
                child: const Text('Revert'),
              ),
            FilledButton(
              key: const Key('profile-default-save'),
              onPressed: _saving || _tempError != null || _ctxError != null
                  ? null
                  : () => unawaited(_save()),
              child: Text(_saving ? 'Saving…' : 'Save Defaults'),
            ),
          ],
        ),
      ],
    );
  }
}
