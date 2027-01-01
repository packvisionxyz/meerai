import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/model_catalog_api.dart';
import '../../api/protocol_models.dart';
import '../pick_directory.dart';
import '../widgets/shells.dart';
import 'context_window_parser.dart';
import 'llama_server_controls.dart';
import 'local_servers_panel.dart';
import 'model_picker_views.dart';
import 'provider_model_controls.dart'
    show filterAndRankModels, providerSupportsProbe;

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
      onManageServers: () => showLocalServersDialog(
        context,
        api: catalogApi,
        pickDirectory: pickDirectory,
        onOpenHfModels: onOpenHfModels,
      ),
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
    this.onManageServers,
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
  final FutureOr<void> Function()? onManageServers;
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
  bool _hfLibraryView = false;
  bool _showSampling = false;
  bool _showLocalServerDetails = false;
  bool _hfActionBusy = false;
  String? _localNotice;
  Set<String> _llamaPresetIds = {};
  String? _sessionProvider;
  String? _sessionModel;
  String? _effort;
  int? _highlightedIndex;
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
    _sessionProvider = widget.activeProvider;
    _sessionModel = widget.activeModel;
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
    FocusNode? node,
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
        _highlightedIndex = _highlightedIndex == null
            ? 0
            : (_highlightedIndex! + 1) % filtered.length;
      });
      _scrollHighlightedIntoView();
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.arrowUp && filtered.isNotEmpty) {
      setState(() {
        _highlightedIndex = _highlightedIndex == null
            ? filtered.length - 1
            : (_highlightedIndex! - 1 + filtered.length) % filtered.length;
      });
      _scrollHighlightedIntoView();
      return KeyEventResult.handled;
    }
    if (event is KeyDownEvent &&
        key == LogicalKeyboardKey.tab &&
        filtered.isNotEmpty) {
      final chosen =
          filtered[(_highlightedIndex ?? 0).clamp(0, filtered.length - 1)];
      _searchCtrl.value = TextEditingValue(
        text: chosen.id,
        selection: TextSelection.collapsed(offset: chosen.id.length),
      );
      setState(() => _highlightedIndex = 0);
      return KeyEventResult.handled;
    }
    if (event is KeyDownEvent &&
        (key == LogicalKeyboardKey.enter ||
            key == LogicalKeyboardKey.numpadEnter)) {
      if (filtered.isNotEmpty) {
        final chosen =
            filtered[(_highlightedIndex ?? 0).clamp(0, filtered.length - 1)];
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
    if (!_listScrollCtrl.hasClients || _highlightedIndex == null) return;
    const approxRowExtent = 54.0;
    final target = (_highlightedIndex! * approxRowExtent).clamp(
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
              catalog.providers.any(
                (p) => p.id == initialTarget && p.isCustom,
              ));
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
      if (widget.loadLlamaServerConfig != null) {
        unawaited(_refreshLlamaPresets());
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
        return providerSupportsProbe(p);
      }
    }
    return false;
  }

  bool _isOllamaProvider(String providerId) {
    if (providerId == 'ollama') return true;
    return _catalog.providers.any(
      (p) => p.id == providerId && p.adapter == 'ollama',
    );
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
    } catch (_) {
    } finally {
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
    } catch (_) {
    } finally {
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
      builder: (_) => LlamaServerConfigDialog(
        loadConfig: widget.loadLlamaServerConfig!,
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

  Future<void> _forgetModel(String provider, String model) async {
    final cb = widget.onForgetModel;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await cb(provider, model);
      if (mounted) await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _refreshLlamaPresets() async {
    final cb = widget.loadLlamaServerConfig;
    if (cb == null) return;
    try {
      final cfg = await cb();
      if (!mounted) return;
      setState(() {
        _llamaPresetIds = {for (final m in cfg.models) m.id};
      });
    } catch (_) {}
  }

  Future<bool> _restartLlamaServer({String? modelId}) async {
    final startCb = widget.onStartLlamaServer;
    if (startCb == null || _serverBusy) return false;
    setState(() {
      _serverBusy = true;
      _error = null;
      _localNotice = null;
    });
    try {
      final running = _llamaStatus?.isRunning == true;
      if (running && widget.onStopLlamaServer != null) {
        final stopped = await widget.onStopLlamaServer!();
        if (!mounted) return false;
        setState(() => _llamaStatus = stopped.status);
      }
      final res = await startCb();
      if (!mounted) return false;
      setState(() {
        _llamaStatus = res.status;
        if (res.providers != null) _catalog = res.providers!;
      });
      await _probeProvider('llama-cpp');
      if (!mounted) return false;
      setState(() {
        _localNotice = res.status.isRunning
            ? (modelId != null
                  ? 'llama-server restarted. Load [$modelId] from the server control or select a served model.'
                  : 'llama-server restarted.')
            : 'llama-server state: ${res.status.state.replaceAll('_', ' ')}.';
      });
      return res.status.isRunning;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    } finally {
      if (mounted) setState(() => _serverBusy = false);
    }
  }

  Future<void> _restartMlxServer({String? model}) async {
    if (_serverBusy) return;
    setState(() {
      _serverBusy = true;
      _error = null;
      _localNotice = null;
    });
    try {
      if (_mlxStatus?.isRunning == true && widget.onStopMlxServer != null) {
        final stopped = await widget.onStopMlxServer!();
        if (!mounted) return;
        setState(() => _mlxStatus = stopped.status);
      }
      final res = await widget.onStartMlxServer?.call(model);
      if (!mounted || res == null) return;
      setState(() {
        _mlxStatus = res.status;
        if (res.providers != null) _catalog = res.providers!;
      });
      await _probeProvider('mlx');
      if (!mounted) return;
      setState(() {
        _localNotice = res.status.isRunning
            ? 'MLX server running${model != null ? ' with $model' : ''}.'
            : 'MLX server state: ${res.status.state.replaceAll('_', ' ')}.';
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _serverBusy = false);
    }
  }

  Future<void> _useHfModel(HfLocalModel hf, String target) async {
    if (_hfActionBusy || _serverBusy) return;
    setState(() {
      _hfActionBusy = true;
      _error = null;
      _localNotice = null;
    });
    try {
      if (target == 'mlx') {
        if (widget.onStartMlxServer == null) {
          setState(() => _error = 'MLX runtime is not available.');
          return;
        }
        if (_mlxStatus?.isRunning == true && widget.onStopMlxServer != null) {
          final stopped = await widget.onStopMlxServer!();
          if (!mounted) return;
          setState(() => _mlxStatus = stopped.status);
        }
        final res = await widget.onStartMlxServer!(hf.modelPath);
        if (!mounted) return;
        setState(() {
          _mlxStatus = res.status;
          if (res.providers != null) _catalog = res.providers!;
        });
        await _probeProvider('mlx');
        if (!mounted) return;
        await widget.onSelectModel('mlx', hf.modelPath);
        if (!mounted) return;
        setState(() {
          _sessionProvider = 'mlx';
          _sessionModel = hf.modelPath;
          _selectedProvider = 'mlx';
          _localNotice = res.status.isRunning
              ? 'MLX server started with ${hf.id} and set as the active model. Dialog stays open for monitoring.'
              : 'MLX start returned ${res.status.state}. Check server status below.';
        });
      } else if (target == 'llama-cpp') {
        if (widget.onUpsertLlamaServerModel == null ||
            widget.onStartLlamaServer == null) {
          setState(() => _error = 'llama-server configuration is unavailable.');
          return;
        }
        final cfg = await widget.onUpsertLlamaServerModel!({
          'id': hf.id,
          'model': hf.modelPath,
          if (hf.draftPath != null) 'modelDraft': hf.draftPath,
          if (hf.shards.isNotEmpty) 'shard': hf.shards.join(','),
          if (hf.mmprojPath != null) 'mmproj': hf.mmprojPath,
        });
        if (!mounted) return;
        setState(() {
          _llamaPresetIds = {for (final m in cfg.models) m.id};
        });
        await _refreshLlamaStatus();
        final wasRunning = _llamaStatus?.isRunning == true;
        if (wasRunning && widget.onStopLlamaServer != null) {
          final stopped = await widget.onStopLlamaServer!();
          if (!mounted) return;
          setState(() => _llamaStatus = stopped.status);
        }
        final started = await widget.onStartLlamaServer!();
        if (!mounted) return;
        setState(() {
          _llamaStatus = started.status;
          if (started.providers != null) _catalog = started.providers!;
        });
        await _probeProvider('llama-cpp');
        if (!mounted) return;
        if (started.status.isRunning) {
          await widget.onSelectModel('llama-cpp', hf.id);
        }
        if (!mounted) return;
        setState(() {
          if (started.status.isRunning) {
            _sessionProvider = 'llama-cpp';
            _sessionModel = hf.id;
          }
          _selectedProvider = 'llama-cpp';
          _hfLibraryView = false;
          _localNotice = started.status.isRunning
              ? (wasRunning
                    ? 'Added [${hf.id}] to models.ini, restarted llama-server, and set ${hf.id} as the active model.'
                    : 'Added [${hf.id}] to models.ini, started llama-server, and set ${hf.id} as the active model.')
              : 'Saved [${hf.id}] to models.ini, but llama-server state is ${started.status.state}. Check server status below.';
        });
      } else {
        await widget.onSelectModel(target, hf.ollamaRef);
        if (!mounted) return;
        setState(() {
          _sessionProvider = target;
          _sessionModel = hf.ollamaRef;
          _selectedProvider = target;
          _hfLibraryView = false;
          _localNotice =
              'Selected $target/${hf.ollamaRef} for this chat. Run `ollama run ${hf.ollamaRef}` in Ollama if it is not pulled yet.';
        });
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _hfActionBusy = false);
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
    final targetProvider = _sessionProvider ?? widget.activeProvider;
    final targetModel = _sessionModel ?? widget.activeModel;
    if (cb == null || targetProvider == null || targetModel == null || _busy) {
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
      await cb(targetProvider, targetModel, parsed.value);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final configuredMap = {
      for (final p in _catalog.providers) p.id: p.configured,
    };
    final providerLabels = {
      for (final p in _catalog.providers)
        p.id: p.displayName.isNotEmpty ? p.displayName : p.id,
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
    final q = _searchCtrl.text.trim();
    final scopedModels = effectiveProvider.isNotEmpty
        ? _catalog.models
              .where((m) => m.provider == effectiveProvider)
              .toList(growable: false)
        : _catalog.models;
    final filtered = filterAndRankModels(
      scopedModels,
      q,
      configuredMap: configuredMap,
    );

    final noHistoryIds = <String>{
      'llama-cpp',
      'mlx',
      for (final p in _catalog.providers)
        if (p.isCustom) p.id,
    };
    final recentPairs = <(String, String)>[];
    for (final entry in _catalog.recentModels.entries) {
      if (noHistoryIds.contains(entry.key)) continue;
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
          : (_sessionProvider ?? widget.activeProvider);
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
        : (_sessionProvider ?? '');
    final showProbe = probeTarget.isNotEmpty && _canProbe(probeTarget);
    final showLlamaControls =
        (effectiveProvider == 'llama-cpp' ||
            (effectiveProvider.isEmpty && _sessionProvider == 'llama-cpp')) &&
        widget.loadLlamaServerStatus != null;
    final showMlxControls =
        (effectiveProvider == 'mlx' ||
            (effectiveProvider.isEmpty && _sessionProvider == 'mlx')) &&
        widget.loadMlxServerStatus != null;
    final activeCtx = (_sessionProvider != null && _sessionModel != null)
        ? _catalog.models
              .where(
                (m) => m.provider == _sessionProvider && m.id == _sessionModel,
              )
              .map((m) => m.contextWindowTokens)
              .firstOrNull
        : null;
    final int? clampedHighlight =
        (filtered.isEmpty || _highlightedIndex == null)
        ? null
        : _highlightedIndex!.clamp(0, filtered.length - 1);

    String? ollamaId;
    for (final p in _catalog.providers) {
      if (_isOllamaProvider(p.id) && p.configured) {
        ollamaId = p.id;
        break;
      }
    }
    ollamaId ??= _catalog.providers.any((p) => p.id == 'ollama')
        ? 'ollama'
        : null;

    return DialogShell(
      title: 'Model & Sampling',
      subtitle: (_sessionProvider != null && _sessionModel != null)
          ? 'Current: ${providerLabels[_sessionProvider] ?? _sessionProvider} / $_sessionModel'
          : 'Select a model or load a local model from Hugging Face.',
      icon: Icons.auto_awesome_outlined,
      maxWidth: 980,
      maxHeight: 760,
      footer: Row(
        children: [
          OutlinedButton.icon(
            key: const Key('model-picker-configure-providers'),
            onPressed: () async {
              final targetProvider = _selectedProvider.isNotEmpty
                  ? _selectedProvider
                  : (_sessionProvider ?? widget.activeProvider);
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
                if (!mounted) return;
                await _load();
                await _refreshHfModels();
                await _refreshLlamaPresets();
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
      child: buildModelPickerContent(
        context,
        loading: _loading,
        busy: _busy,
        error: _error,
        localNotice: _localNotice,
        onDismissNotice: () => setState(() {
          _error = null;
          _localNotice = null;
        }),
        catalog: _catalog,
        sortedProviders: sortedProviders,
        providerLabels: providerLabels,
        selectedProvider: effectiveProvider,
        onSelectProvider: (target) {
          setState(() {
            _selectedProvider = target;
            _highlightedIndex = null;
            _probeMessage = null;
            _localNotice = null;
          });
          if (target.isNotEmpty && _canProbe(target)) {
            unawaited(_probeProvider(target));
          }
          if (target == 'llama-cpp') {
            unawaited(_refreshLlamaStatus());
            unawaited(_refreshLlamaPresets());
          }
          if (target == 'mlx') unawaited(_refreshMlxStatus());
        },
        hfLibraryView: _hfLibraryView,
        onHfLibraryViewChanged: (show) {
          setState(() => _hfLibraryView = show);
          if (show) {
            unawaited(_refreshHfModels());
            unawaited(_refreshLlamaPresets());
          }
        },
        activeProvider: _sessionProvider ?? widget.activeProvider,
        activeModel: _sessionModel ?? widget.activeModel,
        searchController: _searchCtrl,
        onSearchChanged: (_) => setState(() => _highlightedIndex = null),
        onSearchKeyEvent: (event) =>
            _handleSearchKeyEvent(null, event, filtered, customChoice),
        filtered: filtered,
        listScrollController: _listScrollCtrl,
        highlightedIndex: clampedHighlight,
        onHighlightChanged: (index) =>
            setState(() => _highlightedIndex = index),
        recentPairs: recentPairs,
        customChoice: customChoice,
        onSelectModel: _selectModel,
        onForgetModel: widget.onForgetModel != null ? _forgetModel : null,
        canProbeTarget: showProbe,
        probing: _probing,
        probeMessage: _probeMessage,
        onProbe: () => unawaited(_probeProvider(probeTarget)),
        showLlamaControls: showLlamaControls,
        showMlxControls: showMlxControls,
        server: ModelPickerServerCallbacks(
          serverBusy: _serverBusy,
          onStartLlama: () => unawaited(_startLlamaServer()),
          onStopLlama: () => unawaited(_stopLlamaServer()),
          onRestartLlama: () => unawaited(_restartLlamaServer()),
          onRefreshLlama: () => unawaited(_refreshLlamaStatus()),
          onOpenLlamaConfig: widget.loadLlamaServerConfig != null
              ? _openLlamaConfig
              : null,
          onStartMlx: widget.onStartMlxServer != null ? _startMlxServer : null,
          onStopMlx: widget.onStopMlxServer != null
              ? () => unawaited(_stopMlxServer())
              : null,
          onRestartMlx: () => unawaited(_restartMlxServer()),
          onRefreshMlx: () => unawaited(_refreshMlxStatus()),
          showLocalServerDetails: _showLocalServerDetails,
          onToggleLocalServerDetails: () => setState(
            () => _showLocalServerDetails = !_showLocalServerDetails,
          ),
          llamaStatus: _llamaStatus,
          mlxStatus: _mlxStatus,
          onManageServers: widget.onManageServers != null
              ? () async {
                  await widget.onManageServers!();
                  if (!mounted) return;
                  await _load();
                  await _refreshLlamaStatus();
                  await _refreshMlxStatus();
                }
              : null,
        ),
        hfModels: _hfLibrary.models,
        hfActionBusy: _hfActionBusy,
        llamaPresetIds: _llamaPresetIds,
        ollamaProviderId: ollamaId,
        onUseHfModel: _useHfModel,
        onOpenHfModels: widget.onOpenHfModels != null
            ? () async {
                await widget.onOpenHfModels!();
                if (!mounted) return;
                await _load();
                await _refreshHfModels();
                await _refreshLlamaPresets();
              }
            : null,
        onAddProvider: () async {
          await widget.onOpenProviders(
            _selectedProvider.isNotEmpty ? _selectedProvider : null,
          );
          if (mounted) await _load();
        },
        sampling: ModelPickerSamplingProps(
          showSampling: _showSampling,
          onToggleSampling: () =>
              setState(() => _showSampling = !_showSampling),
          efforts: efforts,
          activeEffort: activeEffort,
          onEffortChanged: (e) => unawaited(_applyEffort(e)),
          tempController: _tempCtrl,
          onApplyTemp: () => unawaited(_applyTemp()),
          showContextField:
              widget.onChangeContextWindow != null &&
              (_sessionProvider != null) &&
              (_sessionModel != null),
          contextController: _ctxCtrl,
          contextHint: activeCtx != null
              ? 'Model default (${formatTokenCount(activeCtx)})'
              : 'Model default',
          onApplyContext: () => unawaited(_applyContext()),
        ),
      ),
    );
  }
}
