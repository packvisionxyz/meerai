import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/provider_model_controls.dart';
import '../../../ui/widgets/field.dart';
import '../../../ui/widgets/key_value_row.dart';
import '../../../ui/widgets/select.dart';
import '../studio_controller.dart';

class StudioProjectDrawerTab extends StatefulWidget {
  const StudioProjectDrawerTab({
    super.key,
    required this.client,
    required this.project,
    required this.manifest,
    required this.onToggleModule,
    required this.onSaveDefaults,
    this.onOpenProjectSettings,
    this.providersRevision = 0,
  });

  final StudioApiClient? client;
  final StudioProjectInfo project;
  final StudioManifestDoc? manifest;
  final ValueChanged<String> onToggleModule;
  final Future<void> Function({String? provider, String? model, String? effort})
  onSaveDefaults;
  final VoidCallback? onOpenProjectSettings;
  final int providersRevision;

  @override
  State<StudioProjectDrawerTab> createState() => _StudioProjectDrawerTabState();
}

class _StudioProjectDrawerTabState extends State<StudioProjectDrawerTab> {
  ProvidersCatalog? _catalog;
  int _catalogFetchSeq = 0;
  String _provider = '';
  String _model = '';
  String _effort = '';
  bool _saving = false;
  String? _savedMsg;
  String? _syncedProjectId;
  String? _syncedSha;

  @override
  void initState() {
    super.initState();
    _syncFromManifest();
    unawaited(_loadCatalog());
  }

  @override
  void didUpdateWidget(covariant StudioProjectDrawerTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncFromManifest();
    if (oldWidget.client != widget.client ||
        oldWidget.providersRevision != widget.providersRevision) {
      unawaited(_loadCatalog());
    }
  }

  void _syncFromManifest() {
    final sha = widget.manifest?.sha256;
    if (_syncedProjectId == widget.project.id && _syncedSha == sha) return;
    _syncedProjectId = widget.project.id;
    _syncedSha = sha;
    _provider = widget.manifest?.defaultProvider ?? '';
    _model = widget.manifest?.defaultModel ?? '';
    _effort = widget.manifest?.defaultEffort ?? '';
    _savedMsg = null;
  }

  Future<void> _loadCatalog() async {
    final client = widget.client;
    if (client == null) return;
    final seq = ++_catalogFetchSeq;
    try {
      final cat = await client.fetchProvidersCatalog();
      if (!mounted || seq != _catalogFetchSeq) return;
      setState(() => _catalog = cat);
    } catch (_) {}
  }

  Future<void> _saveDefaults() async {
    setState(() {
      _saving = true;
      _savedMsg = null;
    });
    try {
      await widget.onSaveDefaults(
        provider: _provider.isEmpty ? null : _provider,
        model: _model.isEmpty ? null : _model,
        effort: _effort.isEmpty ? null : _effort,
      );
      if (!mounted) return;
      setState(() {
        _saving = false;
        _savedMsg = 'Saved project default.';
      });
    } catch (_) {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final providers = _catalog?.providers ?? const <ProviderSummary>[];
    final models = (_catalog?.models ?? const <ModelItem>[])
        .where((m) => _provider.isEmpty || m.provider == _provider)
        .toList(growable: false);

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        Text(
          'Details',
          style: TextStyle(
            fontSize: 13.0,
            fontWeight: FontWeight.w600,
            color: colors.foregroundStrong,
          ),
        ),
        const SizedBox(height: 8),
        KeyValueRow(
          label: 'Kind',
          value: studioModuleLabel(widget.project.studioKind),
          labelWidth: 84,
        ),
        if (widget.project.targetRuntime != null)
          KeyValueRow(
            label: 'Target',
            value: widget.project.targetRuntime!,
            labelWidth: 84,
          ),
        KeyValueRow(
          label: 'Folder',
          value: widget.project.rootPath,
          labelWidth: 84,
        ),
        const SizedBox(height: 16),
        Text(
          'Default model',
          style: TextStyle(
            fontSize: 13.0,
            fontWeight: FontWeight.w600,
            color: colors.foregroundStrong,
          ),
        ),
        const SizedBox(height: 2),
        Text(
          'Workers inherit this default unless overridden.',
          style: TextStyle(fontSize: 12.0, color: colors.mutedForeground),
        ),
        const SizedBox(height: 8),
        Builder(
          builder: (context) {
            final studioProviderId = _catalog?.defaultProvider ?? '';
            final studioProviderName = providerDisplayName(
              _catalog,
              studioProviderId,
            );
            final studioModel = _catalog?.defaultModel ?? '';
            final studioEffort = _catalog?.defaultEffort;
            ProviderSummary? selectedProvider;
            if (_provider.isNotEmpty) {
              for (final p in providers) {
                if (p.id == _provider) {
                  selectedProvider = p;
                  break;
                }
              }
            }
            final effectiveProviderId = _provider.isNotEmpty
                ? _provider
                : studioProviderId;
            final effectiveModelId = _model.isNotEmpty
                ? _model
                : (_provider.isNotEmpty
                      ? (selectedProvider?.defaultModel ?? '')
                      : studioModel);
            final effectiveEffort = _effort.isNotEmpty ? _effort : studioEffort;
            final hasOverride =
                _provider.isNotEmpty || _model.isNotEmpty || _effort.isNotEmpty;
            final modelEmptyLabel = _provider.isNotEmpty
                ? formatInheritedOptionLabel(
                    'Provider default',
                    selectedProvider?.defaultModel,
                  )
                : formatInheritedOptionLabel('Studio default', studioModel);
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                EffectiveModelSummaryBar(
                  catalog: _catalog,
                  effectiveProviderId: effectiveProviderId,
                  effectiveModelId: effectiveModelId,
                  effectiveEffort: effectiveEffort,
                  isOverride: hasOverride,
                  inheritedSourceLabel: 'Studio default',
                  compact: true,
                  onReset: hasOverride
                      ? () => setState(() {
                          _provider = '';
                          _model = '';
                          _effort = '';
                        })
                      : null,
                ),
                const SizedBox(height: 8),
                Field(
                  label: 'Provider',
                  child: Select<String>(
                    value: _provider,
                    options: [
                      SelectOption(
                        value: '',
                        label: formatInheritedOptionLabel(
                          'Studio default',
                          studioProviderName,
                        ),
                      ),
                      for (final p in providers)
                        SelectOption(value: p.id, label: p.displayName),
                      if (_provider.isNotEmpty &&
                          !providers.any((p) => p.id == _provider))
                        SelectOption(value: _provider, label: _provider),
                    ],
                    onChanged: (next) => setState(() {
                      _provider = next ?? '';
                      _model = '';
                    }),
                  ),
                ),
                const SizedBox(height: 8),
                Field(
                  label: 'Model',
                  child: ModelAutocompleteField(
                    models: models,
                    value: _model,
                    emptyOptionLabel: modelEmptyLabel,
                    allowCustomValue: true,
                    hint: 'Search models…',
                    onChanged: (next) => setState(() => _model = next),
                  ),
                ),
                const SizedBox(height: 8),
                Field(
                  label: 'Effort',
                  child: Select<String>(
                    value: _effort,
                    options: [
                      SelectOption(
                        value: '',
                        label: formatInheritedOptionLabel(
                          'Studio default',
                          formatEffortDisplay(studioEffort),
                        ),
                      ),
                      const SelectOption(value: 'low', label: 'Low'),
                      const SelectOption(value: 'medium', label: 'Medium'),
                      const SelectOption(value: 'high', label: 'High'),
                      const SelectOption(
                        value: 'extrahigh',
                        label: 'Extra High',
                      ),
                      const SelectOption(value: 'max', label: 'Max'),
                    ],
                    onChanged: (next) => setState(() => _effort = next ?? ''),
                  ),
                ),
              ],
            );
          },
        ),
        const SizedBox(height: 8),
        Row(
          children: [
            Expanded(
              child: FilledButton(
                key: const Key('studio-inspector-save-defaults'),
                style: AppButtonStyles.fieldFilled(context),
                onPressed: widget.client == null || _saving
                    ? null
                    : () => unawaited(_saveDefaults()),
                child: Text(_saving ? 'Saving…' : 'Save Default'),
              ),
            ),
          ],
        ),
        if (_savedMsg != null) ...[
          const SizedBox(height: 4),
          Text(
            _savedMsg!,
            style: TextStyle(fontSize: 12.0, color: colors.success),
          ),
        ],
        const SizedBox(height: 16),
        Text(
          'Modules (${widget.project.modules.length}/${allStudioModules.length})',
          style: TextStyle(
            fontSize: 13.0,
            fontWeight: FontWeight.w600,
            color: colors.foregroundStrong,
          ),
        ),
        const SizedBox(height: 4),
        Text(
          'Modules add domain viewports, tools, and specialists. Shared roles (Director, Product Manager, Critic QA) are always enabled.',
          style: TextStyle(fontSize: 12.0, color: colors.mutedForeground),
        ),
        const SizedBox(height: 6),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: [
            for (final moduleId in allStudioModules)
              Tooltip(
                message: studioModuleDescription(moduleId),
                child: FilterChip(
                  label: Text(studioModuleLabel(moduleId)),
                  selected: widget.project.modules.contains(moduleId),
                  onSelected: (_) => widget.onToggleModule(moduleId),
                ),
              ),
          ],
        ),
        if (widget.onOpenProjectSettings != null) ...[
          const SizedBox(height: 16),
          OutlinedButton.icon(
            key: const Key('studio-project-tab-open-settings'),
            onPressed: widget.onOpenProjectSettings,
            icon: const Icon(Icons.tune_outlined, size: 15),
            label: const Text('Open Project Settings'),
          ),
        ],
      ],
    );
  }
}
