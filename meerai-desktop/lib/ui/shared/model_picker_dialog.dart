import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/model_catalog_api.dart';
import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import '../widgets/app_banner.dart';
import '../widgets/search_field.dart';
import '../widgets/segmented_control.dart';
import '../widgets/select.dart';
import '../widgets/shells.dart';
import '../widgets/tap_surface.dart';
import 'context_window_parser.dart';
import 'llama_server_controls.dart';
import 'mlx_server_controls.dart';

Future<void> showModelPickerDialog(
  BuildContext context, {
  required ModelCatalogApi catalogApi,
  required String? activeProvider,
  required String? activeModel,
  required String? activeEffort,
  required double? activeTemperature,
  required Future<void> Function(String provider, String model) onSelectModel,
  required Future<void> Function(String effort) onChangeEffort,
  required Future<void> Function(double? temperature) onChangeTemperature,
  required FutureOr<void> Function(String?) onOpenProviders,
  Future<void> Function(
    String provider,
    String model,
    int? contextWindowTokens,
  )?
  onChangeContextWindow,
  Future<void> Function(String provider, String model)? onForgetModel,
  List<String> availableEfforts = const [
    'low',
    'medium',
    'high',
    'extrahigh',
    'max',
  ],
  String providersButtonLabel = 'Configure providers',
  FutureOr<void> Function()? onOpenHfModels,
  PickDirectoryCallback? pickDirectory,
}) {
  return showDialog<void>(
    context: context,
    builder: (_) => ModelPickerDialog(
      activeProvider: activeProvider,
      activeModel: activeModel,
      activeEffort: activeEffort,
      activeTemperature: activeTemperature,
      availableEfforts: availableEfforts,
      providersButtonLabel: providersButtonLabel,
      loadCatalog: catalogApi.fetchProvidersCatalog,
      onSelectModel: onSelectModel,
      onChangeEffort: onChangeEffort,
      onChangeTemperature: onChangeTemperature,
      onChangeContextWindow:
          onChangeContextWindow ??
          (provider, model, tokens) async {
            await catalogApi.setModelContextWindow(provider, model, tokens);
          },
      onForgetModel: onForgetModel,
      onProbeProvider: catalogApi.probeProviderModels,
      loadLlamaServerStatus: catalogApi.fetchLlamaServerStatus,
      onStartLlamaServer: catalogApi.startLlamaServer,
      onStopLlamaServer: catalogApi.stopLlamaServer,
      loadLlamaServerConfig: catalogApi.fetchLlamaServerConfig,
      onSaveLlamaServerConfig: catalogApi.saveLlamaServerConfig,
      onUpsertLlamaServerModel: catalogApi.upsertLlamaServerModel,
      onRemoveLlamaServerModel: catalogApi.removeLlamaServerModel,
      onSetLlamaServerCacheDir: catalogApi.setLlamaServerCacheDir,
      onCleanLlamaServerCache: catalogApi.cleanLlamaServerCache,
      loadMlxServerStatus: catalogApi.fetchMlxServerStatus,
      onStartMlxServer: (model) => catalogApi.startMlxServer(model: model),
      onStopMlxServer: catalogApi.stopMlxServer,
      loadHfModels: catalogApi.fetchHfModels,
      onOpenHfModels: onOpenHfModels,
      pickDirectory: pickDirectory,
      onOpenProviders: onOpenProviders,
    ),
  );
}

class ModelPickerDialog extends StatefulWidget {
  const ModelPickerDialog({
    super.key,
    required this.activeProvider,
    required this.activeModel,
    required this.activeEffort,
    required this.activeTemperature,
    required this.loadCatalog,
    required this.onSelectModel,
    required this.onChangeEffort,
    required this.onChangeTemperature,
    required this.onOpenProviders,
    this.availableEfforts = const ['low', 'medium', 'high', 'extrahigh', 'max'],
    this.providersButtonLabel = 'Configure providers',
    this.onChangeContextWindow,
    this.onForgetModel,
    this.onProbeProvider,
    this.loadLlamaServerStatus,
    this.onStartLlamaServer,
    this.onStopLlamaServer,
    this.loadLlamaServerConfig,
    this.onSaveLlamaServerConfig,
    this.onUpsertLlamaServerModel,
    this.onRemoveLlamaServerModel,
    this.onSetLlamaServerCacheDir,
    this.onCleanLlamaServerCache,
    this.loadMlxServerStatus,
    this.onStartMlxServer,
    this.onStopMlxServer,
    this.loadHfModels,
    this.onOpenHfModels,
    this.pickDirectory,
  });

  final String? activeProvider;
  final String? activeModel;
  final String? activeEffort;
  final double? activeTemperature;
  final List<String> availableEfforts;
  final String providersButtonLabel;
  final Future<ProvidersCatalog> Function() loadCatalog;
  final Future<void> Function(String provider, String model) onSelectModel;
  final Future<void> Function(String effort) onChangeEffort;
  final Future<void> Function(double? temperature) onChangeTemperature;
  final Future<void> Function(
    String provider,
    String model,
    int? contextWindowTokens,
  )?
  onChangeContextWindow;
  final Future<void> Function(String provider, String model)? onForgetModel;
  final Future<ProviderProbeResult> Function(String providerId)?
  onProbeProvider;
  final Future<LlamaServerStatus> Function()? loadLlamaServerStatus;
  final Future<LlamaServerActionResult> Function()? onStartLlamaServer;
  final Future<LlamaServerActionResult> Function()? onStopLlamaServer;
  final Future<LlamaServerConfig> Function()? loadLlamaServerConfig;
  final Future<LlamaServerConfig> Function(String content)?
  onSaveLlamaServerConfig;
  final Future<LlamaServerConfig> Function(Map<String, dynamic> body)?
  onUpsertLlamaServerModel;
  final Future<LlamaServerConfig> Function(String modelId)?
  onRemoveLlamaServerModel;
  final Future<LlamaServerStatus> Function(String? cacheDir)?
  onSetLlamaServerCacheDir;
  final Future<LlamaCacheCleanupResult> Function()? onCleanLlamaServerCache;
  final Future<MlxServerStatus> Function()? loadMlxServerStatus;
  final Future<MlxServerActionResult> Function(String? model)? onStartMlxServer;
  final Future<MlxServerActionResult> Function()? onStopMlxServer;
  final Future<HfLibrarySnapshot> Function()? loadHfModels;
  final FutureOr<void> Function()? onOpenHfModels;
  final PickDirectoryCallback? pickDirectory;
  final FutureOr<void> Function(String?) onOpenProviders;

  @override
  State<ModelPickerDialog> createState() => _ModelPickerDialogState();
}

class _ModelPickerDialogState extends State<ModelPickerDialog> {
  final TextEditingController _searchCtrl = TextEditingController();
  final TextEditingController _tempCtrl = TextEditingController();
  final TextEditingController _ctxCtrl = TextEditingController();
  final ScrollController _listScrollCtrl = ScrollController();

  ProvidersCatalog _catalog = const ProvidersCatalog();
  String _selectedProvider = '';
  String? _effort;
  int _highlightedIndex = 0;
  bool _loading = true;
  bool _busy = false;
  bool _probing = false;
  bool _serverBusy = false;
  String? _probeMessage;
  LlamaServerStatus? _llamaStatus;
  MlxServerStatus? _mlxStatus;
  HfLibrarySnapshot _hfLibrary = const HfLibrarySnapshot();
  bool _refreshingLlama = false;
  bool _refreshingMlx = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _effort = widget.activeEffort;
    _tempCtrl.text = widget.activeTemperature?.toString() ?? '';
    unawaited(_load());
  }

  @override
  void dispose() {
    _searchCtrl.dispose();
    _tempCtrl.dispose();
    _ctxCtrl.dispose();
    _listScrollCtrl.dispose();
    super.dispose();
  }

  KeyEventResult _handleSearchKeyEvent(
    FocusNode node,
    KeyEvent event,
    List<ModelItem> filtered,
    (String, String)? customChoice,
  ) {
    if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
      return KeyEventResult.ignored;
    }
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.escape) {
      Navigator.of(context).pop();
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.arrowDown && filtered.isNotEmpty) {
      setState(() {
        _highlightedIndex = (_highlightedIndex + 1) % filtered.length;
      });
      _scrollHighlightedIntoView();
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.arrowUp && filtered.isNotEmpty) {
      setState(() {
        _highlightedIndex =
            (_highlightedIndex - 1 + filtered.length) % filtered.length;
      });
      _scrollHighlightedIntoView();
      return KeyEventResult.handled;
    }
    if (event is KeyDownEvent &&
        (key == LogicalKeyboardKey.enter ||
            key == LogicalKeyboardKey.numpadEnter)) {
      if (filtered.isNotEmpty) {
        final chosen =
            filtered[_highlightedIndex.clamp(0, filtered.length - 1)];
        unawaited(_selectModel(chosen.provider, chosen.id));
        return KeyEventResult.handled;
      }
      if (customChoice != null) {
        unawaited(_selectModel(customChoice.$1, customChoice.$2));
        return KeyEventResult.handled;
      }
    }
    return KeyEventResult.ignored;
  }

  void _scrollHighlightedIntoView() {
    if (!_listScrollCtrl.hasClients) return;
    const approxRowExtent = 54.0;
    final target = (_highlightedIndex * approxRowExtent).clamp(
      0.0,
      _listScrollCtrl.position.maxScrollExtent,
    );
    final viewport = _listScrollCtrl.position.viewportDimension;
    final current = _listScrollCtrl.offset;
    if (target < current || target + approxRowExtent > current + viewport) {
      _listScrollCtrl.jumpTo(target);
    }
  }

  Future<void> _load() async {
    try {
      final catalog = await widget.loadCatalog();
      if (!mounted) return;
      final activeCtx =
          (widget.activeProvider != null && widget.activeModel != null)
          ? catalog.models
                .where(
                  (m) =>
                      m.provider == widget.activeProvider &&
                      m.id == widget.activeModel,
                )
                .map((m) => m.contextWindowTokens)
                .firstOrNull
          : null;
      _ctxCtrl.text = activeCtx?.toString() ?? '';
      final initialTarget = widget.activeProvider;
      final autoSelectActive =
          _selectedProvider.isEmpty &&
          initialTarget != null &&
          (initialTarget == 'llama-cpp' ||
              initialTarget == 'mlx' ||
              catalog.providers.any((p) => p.id == initialTarget && p.isCustom));
      setState(() {
        _catalog = catalog;
        if (autoSelectActive) {
          _selectedProvider = initialTarget;
        }
        _loading = false;
      });
      if (initialTarget != null && _canProbe(initialTarget)) {
        unawaited(_probeProvider(initialTarget));
      }
      if (initialTarget == 'llama-cpp' ||
          catalog.providers.any((p) => p.id == 'llama-cpp')) {
        unawaited(_refreshLlamaStatus());
      }
      if (initialTarget == 'mlx' ||
          catalog.providers.any((p) => p.id == 'mlx')) {
        unawaited(_refreshMlxStatus());
      }
      if (widget.loadHfModels != null) {
        unawaited(_refreshHfModels());
      }
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  bool _canProbe(String providerId) {
    if (widget.onProbeProvider == null) return false;
    if (providerId == 'llama-cpp' ||
        providerId == 'mlx' ||
        providerId == 'ollama') {
      return true;
    }
    for (final p in _catalog.providers) {
      if (p.id == providerId) {
        return p.isCustom &&
            (p.adapter == 'openai' || p.adapter == 'ollama') &&
            (p.baseUrl?.isNotEmpty == true);
      }
    }
    return false;
  }

  bool _isOllamaProvider(String providerId) {
    if (providerId == 'ollama') return true;
    return _catalog.providers
        .any((p) => p.id == providerId && p.adapter == 'ollama');
  }

  Future<void> _refreshHfModels() async {
    final cb = widget.loadHfModels;
    if (cb == null) return;
    try {
      final lib = await cb();
      if (!mounted) return;
      setState(() => _hfLibrary = lib);
    } catch (_) {}
  }

  Future<void> _probeProvider(String providerId) async {
    final cb = widget.onProbeProvider;
    if (cb == null || _probing) return;
    setState(() {
      _probing = true;
      _probeMessage = null;
    });
    try {
      final res = await cb(providerId);
      if (!mounted) return;
      setState(() {
        if (res.providers.providers.isNotEmpty) {
          _catalog = res.providers;
        }
        _probeMessage = res.reachable
            ? 'Probed ${res.models.length} model${res.models.length == 1 ? '' : 's'}'
            : (res.error ?? 'Server unreachable');
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _probeMessage = 'Probe failed: $err');
    } finally {
      if (mounted) setState(() => _probing = false);
    }
  }

  Future<void> _refreshLlamaStatus() async {
    final cb = widget.loadLlamaServerStatus;
    if (cb == null || _refreshingLlama) return;
    _refreshingLlama = true;
    try {
      final status = await cb();
      if (!mounted) return;
      setState(() => _llamaStatus = status);
    } catch (_) {} finally {
      _refreshingLlama = false;
    }
  }

  Future<void> _startLlamaServer() async {
    final cb = widget.onStartLlamaServer;
    if (cb == null || _serverBusy) return;
    setState(() {
      _serverBusy = true;
      _error = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _llamaStatus = res.status;
        if (res.providers != null) _catalog = res.providers!;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _serverBusy = false);
    }
  }

  Future<void> _refreshMlxStatus() async {
    final cb = widget.loadMlxServerStatus;
    if (cb == null || _refreshingMlx) return;
    _refreshingMlx = true;
    try {
      final status = await cb();
      if (!mounted) return;
      setState(() => _mlxStatus = status);
    } catch (_) {} finally {
      _refreshingMlx = false;
    }
  }

  Future<void> _startMlxServer(String? model) async {
    final cb = widget.onStartMlxServer;
    if (cb == null || _serverBusy) return;
    setState(() {
      _serverBusy = true;
      _error = null;
    });
    try {
      final res = await cb(model);
      if (!mounted) return;
      setState(() {
        _mlxStatus = res.status;
        if (res.providers != null) _catalog = res.providers!;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _serverBusy = false);
    }
  }

  Future<void> _stopMlxServer() async {
    final cb = widget.onStopMlxServer;
    if (cb == null || _serverBusy) return;
    setState(() {
      _serverBusy = true;
      _error = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _mlxStatus = res.status;
        if (res.providers != null) _catalog = res.providers!;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _serverBusy = false);
    }
  }

  Future<void> _stopLlamaServer() async {
    final cb = widget.onStopLlamaServer;
    if (cb == null || _serverBusy) return;
    setState(() {
      _serverBusy = true;
      _error = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _llamaStatus = res.status;
        if (res.providers != null) _catalog = res.providers!;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _serverBusy = false);
    }
  }

  void _openLlamaConfig() {
    if (widget.loadLlamaServerConfig == null ||
        widget.onSaveLlamaServerConfig == null ||
        widget.onUpsertLlamaServerModel == null) {
      return;
    }
    showDialog<void>(
      context: context,
      builder: (dialogContext) => LlamaServerConfigDialog(
        loadConfig: widget.loadLlamaServerConfig!,
        activeModel:
            widget.activeProvider == 'llama-cpp' ? widget.activeModel : null,
        onSelectModel: (modelId) async {
          Navigator.of(dialogContext).pop();
          await _selectModel('llama-cpp', modelId);
        },
        onSaveConfig: (content) async {
          final cfg = await widget.onSaveLlamaServerConfig!(content);
          if (widget.onProbeProvider != null) {
            unawaited(_probeProvider('llama-cpp'));
          } else {
            unawaited(_load());
          }
          return cfg;
        },
        onUpsertModel: (body) async {
          final cfg = await widget.onUpsertLlamaServerModel!(body);
          if (widget.onProbeProvider != null) {
            unawaited(_probeProvider('llama-cpp'));
          } else {
            unawaited(_load());
          }
          return cfg;
        },
        onRemoveModel: widget.onRemoveLlamaServerModel,
        recentLogs: _llamaStatus?.recentLogs ?? const [],
        initialStatus: _llamaStatus,
        onSaveCacheDir: widget.onSetLlamaServerCacheDir,
        onCleanCache: widget.onCleanLlamaServerCache,
        onStatusUpdated: (updated) {
          if (mounted) setState(() => _llamaStatus = updated);
        },
        loadHfModels: widget.loadHfModels,
        onOpenHfModels: widget.onOpenHfModels != null
            ? () async {
                await widget.onOpenHfModels!();
                if (mounted) unawaited(_load());
              }
            : null,
        onConfigReloaded: () => widget.onProbeProvider != null
            ? unawaited(_probeProvider('llama-cpp'))
            : unawaited(_load()),
        pickDirectory: widget.pickDirectory,
      ),
    );
  }

  Future<void> _selectModel(String provider, String model) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.onSelectModel(provider, model);
      if (mounted) Navigator.of(context).pop();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _applyEffort(String effort) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _effort = effort;
    });
    try {
      await widget.onChangeEffort(effort);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _applyTemp() async {
    if (_busy) return;
    final raw = _tempCtrl.text.trim();
    final val = raw.isEmpty ? null : double.tryParse(raw);
    if (raw.isNotEmpty && (val == null || val < 0 || val > 2)) {
      setState(() => _error = 'Temperature must be between 0.0 and 2.0.');
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.onChangeTemperature(val);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _applyContext() async {
    final cb = widget.onChangeContextWindow;
    if (cb == null ||
        widget.activeProvider == null ||
        widget.activeModel == null ||
        _busy) {
      return;
    }
    final parsed = parseContextWindowInput(_ctxCtrl.text);
    if (!parsed.isOk) {
      setState(() => _error = parsed.error);
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await cb(widget.activeProvider!, widget.activeModel!, parsed.value);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final configuredMap = {
      for (final p in _catalog.providers) p.id: p.configured,
    };
    final sortedProviders = List<ProviderSummary>.from(_catalog.providers)
      ..sort((a, b) {
        final aConf = a.configured ? 0 : 1;
        final bConf = b.configured ? 0 : 1;
        if (aConf != bConf) return aConf.compareTo(bConf);
        final byName = a.displayName.toLowerCase().compareTo(
          b.displayName.toLowerCase(),
        );
        return byName != 0 ? byName : a.id.compareTo(b.id);
      });
    final effectiveProvider =
        _selectedProvider.isNotEmpty &&
            configuredMap.containsKey(_selectedProvider)
        ? _selectedProvider
        : '';
    final q = _searchCtrl.text.trim().toLowerCase();
    final filtered =
        _catalog.models.where((m) {
          if (effectiveProvider.isNotEmpty && m.provider != effectiveProvider) {
            return false;
          }
          if (q.isEmpty) return true;
          return m.id.toLowerCase().contains(q) ||
              m.displayName.toLowerCase().contains(q) ||
              m.provider.toLowerCase().contains(q);
        }).toList()..sort((a, b) {
          final aConf = configuredMap[a.provider] == true ? 0 : 1;
          final bConf = configuredMap[b.provider] == true ? 0 : 1;
          if (aConf != bConf) return aConf.compareTo(bConf);
          final byProv = a.provider.compareTo(b.provider);
          return byProv != 0 ? byProv : a.id.compareTo(b.id);
        });

    final noHistoryIds = <String>{
      'llama-cpp',
      'mlx',
      for (final p in _catalog.providers)
        if (p.isCustom) p.id,
    };
    final recentPairs = <(String provider, String model)>[];
    for (final entry in _catalog.recentModels.entries) {
      if (noHistoryIds.contains(entry.key)) {
        continue;
      }
      if (effectiveProvider.isNotEmpty && entry.key != effectiveProvider) {
        continue;
      }
      for (final model in entry.value) {
        recentPairs.add((entry.key, model));
      }
    }

    (String, String)? customChoice;
    final trimmed = _searchCtrl.text.trim();
    if (trimmed.isNotEmpty) {
      var prov = effectiveProvider.isNotEmpty
          ? effectiveProvider
          : widget.activeProvider;
      var mod = trimmed;
      final slash = trimmed.indexOf('/');
      if (slash > 0) {
        final prefix = trimmed.substring(0, slash).trim();
        final rest = trimmed.substring(slash + 1).trim();
        if (configuredMap.containsKey(prefix) && rest.isNotEmpty) {
          prov = prefix;
          mod = rest;
        }
      }
      if (prov != null &&
          prov.isNotEmpty &&
          prov != 'llama-cpp' &&
          !_catalog.models.any((m) => m.provider == prov && m.id == mod)) {
        customChoice = (prov, mod);
      }
    }

    final efforts = widget.availableEfforts.isNotEmpty
        ? widget.availableEfforts
        : const ['low', 'medium', 'high', 'extrahigh', 'max'];
    final activeEffort = efforts.contains(_effort)
        ? _effort!
        : (efforts.contains('medium') ? 'medium' : efforts.first);
    final probeTarget = effectiveProvider.isNotEmpty
        ? effectiveProvider
        : (widget.activeProvider ?? '');
    final showProbe = probeTarget.isNotEmpty && _canProbe(probeTarget);
    final showLlamaControls =
        (effectiveProvider == 'llama-cpp' ||
            (effectiveProvider.isEmpty && widget.activeProvider == 'llama-cpp')) &&
        widget.loadLlamaServerStatus != null;
    final showMlxControls =
        (effectiveProvider == 'mlx' ||
            (effectiveProvider.isEmpty && widget.activeProvider == 'mlx')) &&
        widget.loadMlxServerStatus != null;
    final activeCatalogCtx =
        (widget.activeProvider != null && widget.activeModel != null)
        ? _catalog.models
              .where(
                (m) =>
                    m.provider == widget.activeProvider &&
                    m.id == widget.activeModel,
              )
              .map((m) => m.contextWindowTokens)
              .firstOrNull
        : null;
    final clampedHighlight = filtered.isEmpty
        ? 0
        : _highlightedIndex.clamp(0, filtered.length - 1);

    return DialogShell(
      title: 'Model & Sampling',
      icon: Icons.auto_awesome_outlined,
      maxWidth: 720,
      maxHeight: 720,
      footer: Row(
        children: [
          OutlinedButton.icon(
            key: const Key('model-picker-configure-providers'),
            onPressed: () async {
              final targetProvider = _selectedProvider.isNotEmpty
                  ? _selectedProvider
                  : widget.activeProvider;
              await widget.onOpenProviders(targetProvider);
              if (mounted) await _load();
            },
            icon: const Icon(Icons.key_outlined, size: 14),
            label: Text(widget.providersButtonLabel),
          ),
          if (widget.onOpenHfModels != null) ...[
            const SizedBox(width: 8),
            OutlinedButton.icon(
              key: const Key('model-picker-open-hf-button'),
              onPressed: () async {
                await widget.onOpenHfModels!();
                if (mounted) await _load();
              },
              icon: const Icon(Icons.downloading_outlined, size: 14),
              label: const Text('Hugging Face…'),
            ),
          ],
          const Spacer(),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Done'),
          ),
        ],
      ),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(20, 12, 20, 12),
        child: LayoutBuilder(
          builder: (context, constraints) {
            final available = constraints.maxHeight;
            final minListHeight = available >= 320
                ? 152.0
                : (available * 0.4).floorToDouble();
            final maxHeaderHeight =
                (available - minListHeight - AppSpacing.sm)
                    .clamp(0.0, available)
                    .floorToDouble();
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                ConstrainedBox(
                  constraints: BoxConstraints(maxHeight: maxHeaderHeight),
                  child: SingleChildScrollView(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 14,
                            vertical: 8,
                          ),
                          decoration: BoxDecoration(
                            color: colors.card,
                            borderRadius: AppRadii.radiusLg,
                            border: Border.all(color: colors.border),
                          ),
                          child: Wrap(
                            spacing: 12,
                            runSpacing: 6,
                            crossAxisAlignment: WrapCrossAlignment.center,
                            children: [
                              Row(
                                mainAxisSize: MainAxisSize.min,
                                crossAxisAlignment: CrossAxisAlignment.center,
                                children: [
                                  Text(
                                    'Effort',
                                    style: AppTypography.controlLabel(
                                      colors.mutedForeground,
                                    ),
                                  ),
                                  const SizedBox(width: 8),
                                  SegmentedControl<String>(
                                    value: activeEffort,
                                    onChanged: _applyEffort,
                                    options: [
                                      for (final eff in efforts)
                                        SegmentOption<String>(
                                          value: eff,
                                          label: eff,
                                        ),
                                    ],
                                  ),
                                ],
                              ),
                              Row(
                                mainAxisSize: MainAxisSize.min,
                                crossAxisAlignment: CrossAxisAlignment.center,
                                children: [
                                  Text(
                                    'Temp',
                                    style: AppTypography.controlLabel(
                                      colors.mutedForeground,
                                    ),
                                  ),
                                  const SizedBox(width: 8),
                                  SizedBox(
                                    width: 68,
                                    height: AppControlSize.compact,
                                    child: TextField(
                                      controller: _tempCtrl,
                                      textAlignVertical:
                                          TextAlignVertical.center,
                                      onSubmitted: (_) => _applyTemp(),
                                      style: AppTypography.monoStyle(
                                        13.5,
                                        color: colors.foreground,
                                      ),
                                      decoration: const InputDecoration(
                                        hintText: 'auto',
                                        constraints: BoxConstraints.tightFor(
                                          height: AppControlSize.compact,
                                        ),
                                        contentPadding: EdgeInsets.symmetric(
                                          horizontal: 8,
                                          vertical: 4,
                                        ),
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  OutlinedButton(
                                    style: AppButtonStyles.compactOutlined(
                                      context,
                                    ),
                                    onPressed: _applyTemp,
                                    child: const Text('Apply'),
                                  ),
                                ],
                              ),
                            ],
                          ),
                        ),
                        if (widget.onChangeContextWindow != null &&
                            widget.activeProvider != null &&
                            widget.activeModel != null) ...[
                          const SizedBox(height: AppSpacing.sm),
                          Row(
                            children: [
                              Text(
                                'Max context (tokens)',
                                style: AppTypography.controlLabel(
                                  colors.mutedForeground,
                                ),
                              ),
                              const SizedBox(width: 8),
                              SizedBox(
                                width: 140,
                                child: TextField(
                                  controller: _ctxCtrl,
                                  onChanged: (_) => setState(() {}),
                                  onSubmitted: (_) => _applyContext(),
                                  style: AppTypography.monoStyle(
                                    13.5,
                                    color: colors.foreground,
                                  ),
                                  decoration: InputDecoration(
                                    hintText: activeCatalogCtx != null
                                        ? 'probed $activeCatalogCtx'
                                        : 'catalog default',
                                  ),
                                ),
                              ),
                              const SizedBox(width: 8),
                              OutlinedButton(
                                style: AppButtonStyles.fieldOutlined(
                                  context,
                                ),
                                onPressed: _applyContext,
                                child: const Text('Apply'),
                              ),
                              if (formatContextWindowHint(_ctxCtrl.text) !=
                                  null) ...[
                                const SizedBox(width: 8),
                                Flexible(
                                  child: Text(
                                    formatContextWindowHint(_ctxCtrl.text)!,
                                    overflow: TextOverflow.ellipsis,
                                    style: Theme.of(context)
                                        .textTheme
                                        .bodySmall,
                                  ),
                                ),
                              ],
                            ],
                          ),
                        ],
                        const SizedBox(height: AppSpacing.sm),
                        Row(
                          children: [
                            Expanded(
                              child: Focus(
                                onKeyEvent: (node, event) =>
                                    _handleSearchKeyEvent(
                                      node,
                                      event,
                                      filtered,
                                      customChoice,
                                    ),
                                child: SearchField(
                                  fieldKey: const Key('model-picker-search'),
                                  controller: _searchCtrl,
                                  autofocus: true,
                                  hintText: 'Filter models or providers\u2026',
                                  onChanged: (_) =>
                                      setState(() => _highlightedIndex = 0),
                                ),
                              ),
                            ),
                            const SizedBox(width: AppSpacing.sm),
                            SizedBox(
                              width: 170,
                              child: Select<String>(
                                dropdownKey: const Key(
                                  'model-picker-provider-filter',
                                ),
                                value: effectiveProvider,
                                options: [
                                  const SelectOption<String>(
                                    value: '',
                                    label: 'All providers',
                                  ),
                                  for (final p in sortedProviders)
                                    SelectOption<String>(
                                      value: p.id,
                                      label: p.displayName.isNotEmpty
                                          ? p.displayName
                                          : p.id,
                                      leading: Container(
                                        width: 6,
                                        height: 6,
                                        decoration: BoxDecoration(
                                          color: p.configured
                                              ? colors.success
                                              : colors.mutedForeground
                                                    .withValues(alpha: 0.35),
                                          shape: BoxShape.circle,
                                        ),
                                      ),
                                    ),
                                ],
                                onChanged: (next) {
                                  final target = next ?? '';
                                  setState(() {
                                    _selectedProvider = target;
                                    _highlightedIndex = 0;
                                    _probeMessage = null;
                                  });
                                  if (target.isNotEmpty && _canProbe(target)) {
                                    unawaited(_probeProvider(target));
                                  }
                                  if (target == 'llama-cpp') {
                                    unawaited(_refreshLlamaStatus());
                                  }
                                  if (target == 'mlx') {
                                    unawaited(_refreshMlxStatus());
                                  }
                                },
                              ),
                            ),
                            if (showProbe) ...[
                              const SizedBox(width: AppSpacing.sm),
                              OutlinedButton.icon(
                                key: const Key('model-picker-probe-button'),
                                style: AppButtonStyles.fieldOutlined(
                                  context,
                                ),
                                onPressed: _probing
                                    ? null
                                    : () => unawaited(
                                        _probeProvider(probeTarget),
                                      ),
                                icon: _probing
                                    ? const SizedBox(
                                        width: 12,
                                        height: 12,
                                        child: CircularProgressIndicator(
                                          strokeWidth: 1.5,
                                        ),
                                      )
                                    : const Icon(Icons.radar, size: 14),
                                label: const Text('Probe'),
                              ),
                            ],
                          ],
                        ),
                        if (_probeMessage != null) ...[
                          const SizedBox(height: 6),
                          Text(
                            _probeMessage!,
                            style: TextStyle(
                              fontSize: 13.0,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ],
                        if (showLlamaControls) ...[
                          const SizedBox(height: AppSpacing.sm),
                          LlamaServerControlsCard(
                            status: _llamaStatus,
                            busy: _serverBusy,
                            onRefresh: () => unawaited(_refreshLlamaStatus()),
                            onStart: widget.onStartLlamaServer != null
                                ? () => unawaited(_startLlamaServer())
                                : null,
                            onStop: widget.onStopLlamaServer != null
                                ? () => unawaited(_stopLlamaServer())
                                : null,
                            onOpenConfig: widget.loadLlamaServerConfig != null
                                ? _openLlamaConfig
                                : null,
                            onCleanCache: widget.onCleanLlamaServerCache,
                            onOpenHfModels: widget.onOpenHfModels != null
                                ? () async {
                                    await widget.onOpenHfModels!();
                                    if (mounted) await _load();
                                  }
                                : null,
                          ),
                        ],
                        if (showMlxControls) ...[
                          const SizedBox(height: AppSpacing.sm),
                          MlxServerControlsCard(
                            status: _mlxStatus,
                            busy: _serverBusy,
                            onRefresh: () => unawaited(_refreshMlxStatus()),
                            onStart: widget.onStartMlxServer != null
                                ? _startMlxServer
                                : null,
                            onStop: widget.onStopMlxServer != null
                                ? () => unawaited(_stopMlxServer())
                                : null,
                            onOpenHfModels: widget.onOpenHfModels != null
                                ? () async {
                                    await widget.onOpenHfModels!();
                                    if (mounted) await _load();
                                  }
                                : null,
                          ),
                        ],
                        if (_hfLibrary.models.isNotEmpty &&
                            (effectiveProvider.isNotEmpty
                                ? (_isOllamaProvider(effectiveProvider) ||
                                      _catalog.providers.any(
                                        (p) =>
                                            p.id == effectiveProvider &&
                                            p.isCustom,
                                      ))
                                : (widget.activeProvider != null &&
                                      _isOllamaProvider(
                                        widget.activeProvider!,
                                      )))) ...[
                          const SizedBox(height: AppSpacing.sm),
                          Container(
                            key: const Key('model-picker-hf-discovery'),
                            padding: const EdgeInsets.symmetric(
                              horizontal: 10,
                              vertical: 8,
                            ),
                            decoration: BoxDecoration(
                              color: colors.card,
                              borderRadius: AppRadii.radiusMd,
                              border: Border.all(color: colors.border),
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                Text(
                                  'Hugging Face models (${_hfLibrary.models.length})',
                                  style: AppTypography.controlLabel(
                                    colors.mutedForeground,
                                  ),
                                ),
                                const SizedBox(height: 6),
                                Wrap(
                                  spacing: 6,
                                  runSpacing: 6,
                                  children: [
                                    for (final m in _hfLibrary.models)
                                      ActionChip(
                                        key: Key(
                                          'model-picker-hf-chip-${m.id}',
                                        ),
                                        label: Text(
                                          _isOllamaProvider(
                                                effectiveProvider.isNotEmpty
                                                    ? effectiveProvider
                                                    : (widget.activeProvider ??
                                                          ''),
                                              )
                                              ? m.ollamaRef
                                              : m.id,
                                          style: AppTypography.monoStyle(12.0),
                                        ),
                                        onPressed: () {
                                          final targetProv =
                                              effectiveProvider.isNotEmpty
                                              ? effectiveProvider
                                              : (widget.activeProvider ?? '');
                                          final targetModel =
                                              _isOllamaProvider(targetProv)
                                              ? m.ollamaRef
                                              : m.id;
                                          unawaited(
                                            _selectModel(
                                              targetProv,
                                              targetModel,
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
                        if (customChoice != null) ...[
                          const SizedBox(height: AppSpacing.sm),
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 12,
                              vertical: 8,
                            ),
                            decoration: BoxDecoration(
                              color: colors.secondary,
                              borderRadius: AppRadii.radiusMd,
                            ),
                            child: Row(
                              children: [
                                Expanded(
                                  child: Text(
                                    'Use ${customChoice.$1}/${customChoice.$2}',
                                    style: AppTypography.monoStyle(
                                      13.5,
                                      color: colors.foreground,
                                    ),
                                  ),
                                ),
                                FilledButton(
                                  style: AppButtonStyles.compactFilled(
                                    context,
                                  ),
                                  onPressed: () => _selectModel(
                                    customChoice!.$1,
                                    customChoice.$2,
                                  ),
                                  child: const Text('Use model'),
                                ),
                              ],
                            ),
                          ),
                        ],
                        if (recentPairs.isNotEmpty && q.isEmpty) ...[
                          const SizedBox(height: AppSpacing.md),
                          Padding(
                            padding: const EdgeInsets.symmetric(horizontal: 4),
                            child: Text(
                              'RECENT',
                              style: AppTypography.sectionLabelStyle(
                                colors.mutedForeground,
                              ),
                            ),
                          ),
                          const SizedBox(height: 6),
                          ConstrainedBox(
                            constraints: const BoxConstraints(maxHeight: 76),
                            child: SingleChildScrollView(
                              child: Wrap(
                                spacing: 6,
                                runSpacing: 6,
                                children: [
                                  for (final pair in recentPairs)
                                    Container(
                                      height: AppControlSize.compact,
                                      decoration: BoxDecoration(
                                        color: colors.secondary,
                                        borderRadius: AppRadii.radiusMd,
                                        border: Border.all(
                                          color: colors.hairline,
                                        ),
                                      ),
                                      child: Row(
                                        mainAxisSize: MainAxisSize.min,
                                        children: [
                                          TapSurface(
                                            borderRadius: AppRadii.radiusMd,
                                            onTap: () =>
                                                _selectModel(pair.$1, pair.$2),
                                            child: Padding(
                                              padding: EdgeInsets.only(
                                                left: 10,
                                                right:
                                                    widget.onForgetModel == null
                                                    ? 10
                                                    : 4,
                                              ),
                                              child: Text(
                                                '${pair.$1}/${pair.$2}',
                                                style:
                                                    AppTypography.monoStyle(
                                                      13.0,
                                                      color: colors.foreground,
                                                    ),
                                              ),
                                            ),
                                          ),
                                          if (widget.onForgetModel != null)
                                            TapSurface(
                                              borderRadius:
                                                  AppRadii.radiusMd,
                                              onTap: () async {
                                                await widget.onForgetModel!(
                                                  pair.$1,
                                                  pair.$2,
                                                );
                                                if (!mounted) return;
                                                await _load();
                                              },
                                              child: Padding(
                                                padding:
                                                    const EdgeInsets.symmetric(
                                                      horizontal: 6,
                                                    ),
                                                child: Icon(
                                                  Icons.close,
                                                  size: 12,
                                                  color: colors.mutedForeground,
                                                ),
                                              ),
                                            ),
                                        ],
                                      ),
                                    ),
                                ],
                              ),
                            ),
                          ),
                        ],
                        if (_error != null) ...[
                          const SizedBox(height: 6),
                          AppBanner(
                            tone: AppTone.destructive,
                            message: _error!,
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
                const SizedBox(height: AppSpacing.sm),
                Expanded(
                  child: _loading
                      ? const Center(child: CircularProgressIndicator())
                      : filtered.isEmpty
                      ? Center(
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Text(
                                effectiveProvider == 'llama-cpp' &&
                                        q.isEmpty &&
                                        widget.loadLlamaServerConfig != null
                                    ? 'No models configured in models.ini.'
                                    : 'No matching models.',
                                style: Theme.of(context).textTheme.bodySmall,
                              ),
                              if (effectiveProvider == 'llama-cpp' &&
                                  q.isEmpty &&
                                  widget.loadLlamaServerConfig != null) ...[
                                const SizedBox(height: AppSpacing.sm),
                                OutlinedButton.icon(
                                  key: const Key(
                                    'model-picker-open-llama-config',
                                  ),
                                  onPressed: _openLlamaConfig,
                                  icon: const Icon(Icons.tune, size: 14),
                                  label: const Text('Configure models.ini'),
                                ),
                              ],
                            ],
                          ),
                        )
                      : ListView.separated(
                      controller: _listScrollCtrl,
                      itemCount: filtered.length,
                      separatorBuilder: (_, _) => const SizedBox(height: 2),
                      itemBuilder: (context, index) {
                        final m = filtered[index];
                        final active =
                            widget.activeProvider == m.provider &&
                            widget.activeModel == m.id;
                        final highlighted = index == clampedHighlight;
                        final conf = configuredMap[m.provider] == true;
                        return TapSurface(
                          key: Key('model-row-${m.provider}/${m.id}'),
                          borderRadius: AppRadii.radiusMd,
                          selected: highlighted,
                          selectedColor: colors.sidebarAccent,
                          color: active
                              ? colors.sidebarAccent.withValues(alpha: 0.6)
                              : null,
                          onHoverChanged: (hovering) {
                            if (hovering && _highlightedIndex != index) {
                              setState(() => _highlightedIndex = index);
                            }
                          },
                          onTap: () => _selectModel(m.provider, m.id),
                          child: Container(
                              decoration: BoxDecoration(
                                borderRadius: AppRadii.radiusMd,
                                border: highlighted
                                    ? Border.all(color: colors.border)
                                    : null,
                              ),
                              padding: const EdgeInsets.symmetric(
                                horizontal: 10,
                                vertical: 8,
                              ),
                              child: Row(
                                children: [
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: [
                                        Row(
                                          children: [
                                            Flexible(
                                              child: Text(
                                                m.id,
                                                overflow: TextOverflow.ellipsis,
                                                style:
                                                    AppTypography.monoStyle(
                                                      13.5,
                                                      color: colors.foreground,
                                                      fontWeight:
                                                          FontWeight.w500,
                                                    ),
                                              ),
                                            ),
                                            const SizedBox(width: 8),
                                            if (conf) ...[
                                              Container(
                                                width: 5,
                                                height: 5,
                                                decoration: BoxDecoration(
                                                  color: colors.success,
                                                  shape: BoxShape.circle,
                                                ),
                                              ),
                                              const SizedBox(width: 4),
                                            ],
                                            Text(
                                              m.provider,
                                              style: TextStyle(
                                                fontSize: 13.5,
                                                color: colors.mutedForeground,
                                              ),
                                            ),
                                          ],
                                        ),
                                        if (m.displayName != m.id)
                                          Text(
                                            m.displayName,
                                            overflow: TextOverflow.ellipsis,
                                            style: Theme.of(
                                              context,
                                            ).textTheme.bodySmall,
                                          ),
                                      ],
                                    ),
                                  ),
                                  if (m.loadState != null &&
                                      m.loadState!.isNotEmpty) ...[
                                    const SizedBox(width: 6),
                                    Container(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 6,
                                        vertical: 2,
                                      ),
                                      decoration: BoxDecoration(
                                        color: m.loadState == 'loaded'
                                            ? colors.success.withValues(alpha: 0.14)
                                            : colors.secondary,
                                        borderRadius: AppRadii.radiusSm,
                                      ),
                                      child: Text(
                                        m.loadState!,
                                        style: AppTypography.monoStyle(
                                          12.5,
                                          color: m.loadState == 'loaded'
                                              ? colors.success
                                              : colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                  ],
                                  if (m.supportsReasoning)
                                    Tooltip(
                                      message: 'Reasoning',
                                      child: Padding(
                                        padding: const EdgeInsets.only(left: 6),
                                        child: Icon(
                                          Icons.memory,
                                          size: 13,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                  if (m.supportsVision)
                                    Tooltip(
                                      message: 'Vision',
                                      child: Padding(
                                        padding: const EdgeInsets.only(left: 6),
                                        child: Icon(
                                          Icons.visibility_outlined,
                                          size: 13,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                  if (m.supportsTools)
                                    Tooltip(
                                      message: 'Tools',
                                      child: Padding(
                                        padding: const EdgeInsets.only(left: 6),
                                        child: Icon(
                                          Icons.build_outlined,
                                          size: 13,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                  if (m.contextWindowTokens != null) ...[
                                    const SizedBox(width: 8),
                                    SizedBox(
                                      width: 46,
                                      child: Text(
                                        '${(m.contextWindowTokens! / 1000).round()}k',
                                        textAlign: TextAlign.right,
                                        style: AppTypography.monoStyle(
                                          13.0,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                  ],
                                  const SizedBox(width: 6),
                                  SizedBox(
                                    width: 16,
                                    child: active
                                        ? Icon(
                                            Icons.check,
                                            size: 14,
                                            color: colors.foreground,
                                          )
                                        : null,
                                  ),
                                ],
                              ),
                            ),
                        );
                      },
                    ),
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}
