import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/agent_api_client.dart';
import '../../api/model_catalog_api.dart';
import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_toast.dart';
import '../widgets/code_box.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/page_body.dart';
import '../widgets/settings_group.dart';
import '../widgets/shells.dart';
import '../widgets/status_badge.dart';
import 'llama_server_config_dialog.dart';
import 'local_model_runtime.dart';
import 'mlx_server_controls.dart' show mlxInstallHint;
import 'provider_model_controls.dart' show formatContextWindowShort;

class LocalServersDialog extends StatelessWidget {
  const LocalServersDialog({
    super.key,
    required this.api,
    this.daemonRunning = true,
    this.pickDirectory,
    this.onOpenHfModels,
    this.onCatalogUpdated,
    this.initialFocus,
  });

  final ModelCatalogApi api;
  final bool daemonRunning;
  final PickDirectoryCallback? pickDirectory;
  final FutureOr<void> Function()? onOpenHfModels;
  final ValueChanged<ProvidersCatalog>? onCatalogUpdated;
  final String? initialFocus;

  @override
  Widget build(BuildContext context) {
    return DialogShell(
      title: 'Local Servers',
      subtitle: 'Shared across Agent, Hub, and Studio on this machine.',
      icon: Icons.dns_outlined,
      maxWidth: 920,
      maxHeight: 720,
      footer: Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
          OutlinedButton(
            key: const Key('local-servers-dialog-close'),
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
      child: LocalServersPanel(
        api: api,
        daemonRunning: daemonRunning,
        showHeader: false,
        pickDirectory: pickDirectory,
        onOpenHfModels: onOpenHfModels,
        onCatalogUpdated: onCatalogUpdated,
      ),
    );
  }
}

Future<void> showLocalServersDialog(
  BuildContext context, {
  required ModelCatalogApi api,
  bool daemonRunning = true,
  PickDirectoryCallback? pickDirectory,
  FutureOr<void> Function()? onOpenHfModels,
  ValueChanged<ProvidersCatalog>? onCatalogUpdated,
}) {
  return showDialog<void>(
    context: context,
    builder: (_) => LocalServersDialog(
      api: api,
      daemonRunning: daemonRunning,
      pickDirectory: pickDirectory,
      onOpenHfModels: onOpenHfModels,
      onCatalogUpdated: onCatalogUpdated,
    ),
  );
}

class LocalServersPanel extends StatefulWidget {
  const LocalServersPanel({
    super.key,
    required this.api,
    this.daemonRunning = true,
    this.showHeader = true,
    this.pickDirectory,
    this.onOpenHfModels,
    this.onCatalogUpdated,
  });

  final ModelCatalogApi api;
  final bool daemonRunning;
  final bool showHeader;
  final PickDirectoryCallback? pickDirectory;
  final FutureOr<void> Function()? onOpenHfModels;
  final ValueChanged<ProvidersCatalog>? onCatalogUpdated;

  factory LocalServersPanel.agent(
    AgentApiClient client, {
    Key? key,
    bool daemonRunning = true,
    bool showHeader = true,
    PickDirectoryCallback? pickDirectory,
    FutureOr<void> Function()? onOpenHfModels,
    ValueChanged<ProvidersCatalog>? onCatalogUpdated,
  }) {
    return LocalServersPanel(
      key: key,
      api: client,
      daemonRunning: daemonRunning,
      showHeader: showHeader,
      pickDirectory: pickDirectory,
      onOpenHfModels: onOpenHfModels,
      onCatalogUpdated: onCatalogUpdated,
    );
  }

  @override
  State<LocalServersPanel> createState() => _LocalServersPanelState();
}

class _LocalServersPanelState extends State<LocalServersPanel> {
  final TextEditingController _llamaUrlCtrl = TextEditingController();
  final TextEditingController _mlxUrlCtrl = TextEditingController();
  final TextEditingController _mlxModelCtrl = TextEditingController();
  final TextEditingController _mlxCtxSizeCtrl = TextEditingController();
  final TextEditingController _mlxMaxTokensCtrl = TextEditingController();
  final TextEditingController _mlxTempCtrl = TextEditingController();
  final TextEditingController _mlxPrefixCacheMemCtrl = TextEditingController();
  final TextEditingController _mlxPrefixCacheDiskCtrl = TextEditingController();
  String? _mlxKvQuant;
  bool _mlxNoSplash = false;
  bool _showMlxFlags = false;

  LlamaServerStatus? _llamaStatus;
  MlxServerStatus? _mlxStatus;
  ProvidersCatalog? _catalog;
  HfLibrarySnapshot _hfLibrary = const HfLibrarySnapshot();
  bool _loading = true;
  bool _llamaBusy = false;
  bool _mlxBusy = false;
  bool _showLlamaLogs = false;
  bool _showMlxLogs = false;
  bool _copiedMlxHint = false;
  String? _error;
  Timer? _pollTimer;

  @override
  void initState() {
    super.initState();
    if (widget.daemonRunning) {
      unawaited(_loadAll());
    }
  }

  @override
  void didUpdateWidget(covariant LocalServersPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!oldWidget.daemonRunning && widget.daemonRunning) {
      unawaited(_loadAll());
    }
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _llamaUrlCtrl.dispose();
    _mlxUrlCtrl.dispose();
    _mlxModelCtrl.dispose();
    _mlxCtxSizeCtrl.dispose();
    _mlxMaxTokensCtrl.dispose();
    _mlxTempCtrl.dispose();
    _mlxPrefixCacheMemCtrl.dispose();
    _mlxPrefixCacheDiskCtrl.dispose();
    super.dispose();
  }

  void _syncPollTimer() {
    final active =
        (_llamaStatus?.state == 'starting' ||
            (_showLlamaLogs && _llamaStatus?.isManaged == true)) ||
        (_mlxStatus?.state == 'starting' ||
            (_showMlxLogs && _mlxStatus?.isManaged == true));
    if (active) {
      _pollTimer ??= Timer.periodic(const Duration(seconds: 2), (_) {
        unawaited(_refreshStatuses());
      });
    } else {
      _pollTimer?.cancel();
      _pollTimer = null;
    }
  }

  Future<void> _loadAll() async {
    if (!widget.daemonRunning) return;
    setState(() {
      _loading = _llamaStatus == null && _mlxStatus == null;
      _error = null;
    });
    try {
      final results = await Future.wait([
        widget.api.fetchLlamaServerStatus(),
        widget.api.fetchMlxServerStatus(),
        widget.api.fetchProvidersCatalog(),
        widget.api.fetchHfModels(),
      ]);
      if (!mounted) return;
      final llama = results[0] as LlamaServerStatus;
      final mlx = results[1] as MlxServerStatus;
      final catalog = results[2] as ProvidersCatalog;
      final hf = results[3] as HfLibrarySnapshot;
      setState(() {
        _llamaStatus = llama;
        _mlxStatus = mlx;
        _catalog = catalog;
        _hfLibrary = hf;
        _llamaUrlCtrl.text = llama.baseUrl;
        _mlxUrlCtrl.text = mlx.baseUrl;
        if (_mlxModelCtrl.text.isEmpty && (mlx.model?.isNotEmpty ?? false)) {
          _mlxModelCtrl.text = mlx.model!;
        }
        _syncMlxOptions(mlx.options);
        if (llama.state == 'failed') _showLlamaLogs = true;
        if (mlx.state == 'failed') _showMlxLogs = true;
        _loading = false;
      });
      widget.onCatalogUpdated?.call(catalog);
      _syncPollTimer();
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  Future<void> _refreshStatuses() async {
    try {
      final results = await Future.wait([
        widget.api.fetchLlamaServerStatus(),
        widget.api.fetchMlxServerStatus(),
      ]);
      if (!mounted) return;
      setState(() {
        _llamaStatus = results[0] as LlamaServerStatus;
        _mlxStatus = results[1] as MlxServerStatus;
      });
      _syncPollTimer();
    } catch (_) {}
  }

  Future<void> _probeProvider(String providerId) async {
    setState(() {
      if (providerId == 'llama-cpp') {
        _llamaBusy = true;
      } else {
        _mlxBusy = true;
      }
      _error = null;
    });
    try {
      final res = await widget.api.probeProviderModels(providerId);
      if (!mounted) return;
      setState(() {
        if (res.providers.providers.isNotEmpty) {
          _catalog = res.providers;
          widget.onCatalogUpdated?.call(res.providers);
        }
        if (!res.reachable) {
          _error = res.error ?? '$providerId is unreachable.';
        }
      });
      if (res.reachable) {
        AppToast.success(
          context,
          'Probed ${res.models.length} model${res.models.length == 1 ? '' : 's'} from $providerId.',
        );
      }
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) {
        setState(() {
          if (providerId == 'llama-cpp') {
            _llamaBusy = false;
          } else {
            _mlxBusy = false;
          }
        });
      }
    }
  }

  Future<void> _startLlama() async {
    setState(() {
      _llamaBusy = true;
      _error = null;
    });
    try {
      final res = await widget.api.startLlamaServer();
      if (!mounted) return;
      setState(() {
        _llamaStatus = res.status;
        if (res.providers != null) {
          _catalog = res.providers;
          widget.onCatalogUpdated?.call(res.providers!);
        }
        if (res.status.state == 'failed') _showLlamaLogs = true;
      });
      AppToast.info(
        context,
        'llama-server: ${res.status.state.replaceAll('_', ' ')}.',
      );
      _syncPollTimer();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _llamaBusy = false);
    }
  }

  Future<void> _stopLlama() async {
    final pidNote = _llamaStatus?.pid != null
        ? ' (pid ${_llamaStatus!.pid})'
        : '';
    final confirmed = await showConfirmDialog(
      context,
      title: 'Stop managed llama-server?',
      message:
          'Stop llama-server$pidNote? Active requests across Agent, Hub, and Studio will fail.',
      confirmLabel: 'Stop',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _llamaBusy = true;
      _error = null;
    });
    try {
      final res = await widget.api.stopLlamaServer();
      if (!mounted) return;
      setState(() {
        _llamaStatus = res.status;
        if (res.providers != null) {
          _catalog = res.providers;
          widget.onCatalogUpdated?.call(res.providers!);
        }
      });
      AppToast.info(context, 'llama-server stopped.');
      _syncPollTimer();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _llamaBusy = false);
    }
  }

  Future<void> _saveLlamaUrl() async {
    final raw = _llamaUrlCtrl.text.trim();
    setState(() {
      _llamaBusy = true;
      _error = null;
    });
    try {
      await widget.api.setProviderBaseUrl(
        'llama-cpp',
        raw.isEmpty ? null : raw,
      );
      await _loadAll();
      if (!mounted) return;
      AppToast.success(context, 'Updated shared llama-server URL.');
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _llamaBusy = false);
    }
  }

  Future<void> _openLlamaConfig() async {
    await showDialog<void>(
      context: context,
      builder: (_) => LlamaServerConfigDialog(
        loadConfig: widget.api.fetchLlamaServerConfig,
        onSaveConfig: (content) async {
          final cfg = await widget.api.saveLlamaServerConfig(content);
          unawaited(_probeProvider('llama-cpp'));
          return cfg;
        },
        onUpsertModel: (body) async {
          final cfg = await widget.api.upsertLlamaServerModel(body);
          unawaited(_probeProvider('llama-cpp'));
          return cfg;
        },
        onRemoveModel: widget.api.removeLlamaServerModel,
        recentLogs: _llamaStatus?.recentLogs ?? const [],
        initialStatus: _llamaStatus,
        onSaveCacheDir: widget.api.setLlamaServerCacheDir,
        onCleanCache: widget.api.cleanLlamaServerCache,
        onStatusUpdated: (updated) {
          if (mounted) setState(() => _llamaStatus = updated);
        },
        loadHfModels: widget.api.fetchHfModels,
        onOpenHfModels: widget.onOpenHfModels,
        onConfigReloaded: () => unawaited(_probeProvider('llama-cpp')),
        pickDirectory: widget.pickDirectory,
      ),
    );
    if (mounted) unawaited(_loadAll());
  }

  Future<void> _cleanLlamaCache() async {
    final dir = _llamaStatus?.cacheDir;
    if (dir == null || dir.isEmpty) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Clean cached llama.cpp models?',
      message:
          'Delete cached model files, partial downloads, and lock folders in:\n$dir\n\nUnrelated files are kept.',
      confirmLabel: 'Clean cache',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _llamaBusy = true;
      _error = null;
    });
    try {
      final res = await widget.api.cleanLlamaServerCache();
      if (!mounted) return;
      AppToast.success(
        context,
        res.removedEntries == 0
            ? 'Cache is already empty.'
            : 'Removed ${res.removedEntries} item${res.removedEntries == 1 ? '' : 's'} (freed ${(res.freedBytes / (1024 * 1024)).toStringAsFixed(1)} MB).',
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _llamaBusy = false);
    }
  }

  void _syncMlxOptions(MlxServerOptions opts) {
    _mlxCtxSizeCtrl.text = opts.ctxSize?.toString() ?? '';
    _mlxMaxTokensCtrl.text = opts.maxTokens?.toString() ?? '';
    _mlxTempCtrl.text = opts.temp?.toString() ?? '';
    _mlxKvQuant = opts.kvQuant;
    _mlxPrefixCacheMemCtrl.text = opts.prefixCacheMem ?? '';
    _mlxPrefixCacheDiskCtrl.text = opts.prefixCacheDisk ?? '';
    _mlxNoSplash = opts.noSplash;
  }

  MlxServerOptions _collectMlxOptions() {
    int? parseInt(String raw, String label) {
      final t = raw.trim();
      if (t.isEmpty) return null;
      final v = int.tryParse(t);
      if (v == null || v <= 0) {
        throw FormatException('$label must be a positive integer.');
      }
      return v;
    }

    double? parseDouble(String raw, String label, double min, double max) {
      final t = raw.trim();
      if (t.isEmpty) return null;
      final v = double.tryParse(t);
      if (v == null || !v.isFinite || v < min || v > max) {
        throw FormatException('$label must be between $min and $max.');
      }
      return v;
    }

    final prefixCacheMem = _mlxPrefixCacheMemCtrl.text.trim();
    final prefixCacheDisk = _mlxPrefixCacheDiskCtrl.text.trim();
    return MlxServerOptions(
      ctxSize: parseInt(_mlxCtxSizeCtrl.text, 'Context size'),
      maxTokens: parseInt(_mlxMaxTokensCtrl.text, 'Max tokens'),
      temp: parseDouble(_mlxTempCtrl.text, 'Temp', 0.0, 2.0),
      kvQuant: _mlxKvQuant,
      prefixCacheMem: prefixCacheMem.isEmpty ? null : prefixCacheMem,
      prefixCacheDisk: prefixCacheDisk.isEmpty ? null : prefixCacheDisk,
      noSplash: _mlxNoSplash,
    );
  }

  Future<void> _saveMlxOptions() async {
    setState(() {
      _mlxBusy = true;
      _error = null;
    });
    try {
      final opts = _collectMlxOptions();
      final status = await widget.api.setMlxServerOptions(opts);
      if (!mounted) return;
      setState(() {
        _mlxStatus = status;
        _syncMlxOptions(status.options);
      });
      AppToast.success(context, 'Saved mlx-serve flags.');
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _mlxBusy = false);
    }
  }

  Future<void> _startMlx() async {
    final model = _mlxModelCtrl.text.trim();
    setState(() {
      _mlxBusy = true;
      _error = null;
    });
    try {
      final opts = _collectMlxOptions();
      final res = await widget.api.startMlxServer(
        model: model.isEmpty ? null : model,
        options: opts,
      );
      if (!mounted) return;
      setState(() {
        _mlxStatus = res.status;
        _syncMlxOptions(res.status.options);
        if (res.providers != null) {
          _catalog = res.providers;
          widget.onCatalogUpdated?.call(res.providers!);
        }
        if (res.status.state == 'failed') _showMlxLogs = true;
      });
      AppToast.info(
        context,
        'mlx-serve: ${res.status.state.replaceAll('_', ' ')}.',
      );
      _syncPollTimer();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _mlxBusy = false);
    }
  }

  Future<void> _stopMlx() async {
    final pidNote = _mlxStatus?.pid != null ? ' (pid ${_mlxStatus!.pid})' : '';
    final confirmed = await showConfirmDialog(
      context,
      title: 'Stop managed mlx-serve?',
      message:
          'Stop mlx-serve$pidNote? Active requests across Agent, Hub, and Studio will fail.',
      confirmLabel: 'Stop',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _mlxBusy = true;
      _error = null;
    });
    try {
      final res = await widget.api.stopMlxServer();
      if (!mounted) return;
      setState(() {
        _mlxStatus = res.status;
        if (res.providers != null) {
          _catalog = res.providers;
          widget.onCatalogUpdated?.call(res.providers!);
        }
      });
      AppToast.info(context, 'mlx-serve stopped.');
      _syncPollTimer();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _mlxBusy = false);
    }
  }

  Future<void> _saveMlxUrl() async {
    final raw = _mlxUrlCtrl.text.trim();
    setState(() {
      _mlxBusy = true;
      _error = null;
    });
    try {
      await widget.api.setProviderBaseUrl('mlx', raw.isEmpty ? null : raw);
      await _loadAll();
      if (!mounted) return;
      AppToast.success(context, 'Updated shared MLX server URL.');
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _mlxBusy = false);
    }
  }

  List<ModelItem> _modelsFor(String providerId) {
    return (_catalog?.models ?? const <ModelItem>[])
        .where((m) => m.provider == providerId)
        .toList(growable: false);
  }

  (String, AppTone) _llamaBadge(LlamaServerStatus? s) {
    return switch (s?.state) {
      'running_managed' => (
        s?.pid != null ? 'Running · pid ${s!.pid}' : 'Running (managed)',
        AppTone.success,
      ),
      'running_external' => ('Running (external)', AppTone.success),
      'starting' => ('Starting…', AppTone.warning),
      'failed' => ('Failed', AppTone.destructive),
      _ => (
        s != null && !s.binaryFound ? 'Binary not found' : 'Stopped',
        AppTone.neutral,
      ),
    };
  }

  (String, AppTone) _mlxBadge(MlxServerStatus? s) {
    return switch (s?.state) {
      'running_managed' => (
        s?.pid != null ? 'Running · pid ${s!.pid}' : 'Running (managed)',
        AppTone.success,
      ),
      'running_external' => ('Running (external)', AppTone.success),
      'starting' => ('Starting…', AppTone.warning),
      'failed' => ('Failed', AppTone.destructive),
      _ => (
        s != null && !s.binaryFound ? 'Binary not found' : 'Stopped',
        AppTone.neutral,
      ),
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (!widget.daemonRunning) {
      return const SettingsOfflineState(
        message: 'Start the local daemon to manage shared local model servers.',
      );
    }
    if (_loading) {
      return const Center(child: CircularProgressIndicator());
    }

    final llama = _llamaStatus;
    final mlx = _mlxStatus;
    final llamaModels = _modelsFor('llama-cpp');
    final mlxLocalHf = _hfLibrary.models
        .where((m) => m.isMlx)
        .toList(growable: false);
    final (llamaLabel, llamaTone) = _llamaBadge(llama);
    final (mlxLabel, mlxTone) = _mlxBadge(mlx);

    final children = <Widget>[
      if (widget.showHeader) ...[
        SettingsPageHeader(
          title: 'Local Servers',
          subtitle: 'Run llama-server and mlx-serve once. Agent, Hub, and Studio share the same processes, models.ini, and endpoints.',
          trailing: Wrap(
            spacing: 8,
            children: [
              if (widget.onOpenHfModels != null)
                OutlinedButton.icon(
                  key: const Key('local-servers-open-hf'),
                  onPressed: widget.onOpenHfModels,
                  icon: const Icon(Icons.downloading_outlined, size: 14),
                  label: const Text('Hugging Face'),
                ),
              OutlinedButton.icon(
                key: const Key('local-servers-refresh'),
                onPressed: _llamaBusy || _mlxBusy ? null : _loadAll,
                icon: const Icon(Icons.refresh, size: 14),
                label: const Text('Refresh'),
              ),
            ],
          ),
        ),
        const SizedBox(height: AppSpacing.xl),
      ],
      if (_error != null) ...[
        AppBanner(
          tone: AppTone.destructive,
          message: _error!,
          selectable: true,
        ),
        const SizedBox(height: 10),
      ],
      SettingsGroup(
        title: 'llama-server (llama.cpp)',
        subtitle: llama?.configPath != null && llama!.configPath!.isNotEmpty
            ? 'Shared config: ${llama.configPath!}'
            : 'Shared router mode using models.ini.',
        trailing: Wrap(
          spacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            StatusBadge(label: llamaLabel, tone: llamaTone),
            if (llama?.isManaged == true)
              OutlinedButton(
                key: const Key('local-servers-llama-stop'),
                style: AppButtonStyles.compactDestructive(context),
                onPressed: _llamaBusy ? null : _stopLlama,
                child: const Text('Stop'),
              )
            else if (llama?.isRunning != true)
              FilledButton(
                key: const Key('local-servers-llama-start'),
                style: AppButtonStyles.compactFilled(context),
                onPressed: _llamaBusy || llama?.binaryFound == false
                    ? null
                    : _startLlama,
                child: const Text('Start'),
              ),
          ],
        ),
        children: [
          Padding(
            padding: AppInsets.card,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        key: const Key('local-servers-llama-url'),
                        controller: _llamaUrlCtrl,
                        enabled: !_llamaBusy,
                        style: AppTypography.monoStyle(
                          13.0,
                          color: colors.foreground,
                        ),
                        decoration: const InputDecoration(
                          labelText: 'Shared endpoint URL',
                          hintText: 'http://127.0.0.1:9931/v1/',
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    OutlinedButton(
                      key: const Key('local-servers-llama-url-save'),
                      style: AppButtonStyles.fieldOutlined(context),
                      onPressed: _llamaBusy ? null : _saveLlamaUrl,
                      child: const Text('Save URL'),
                    ),
                  ],
                ),
                const SizedBox(height: 10),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    OutlinedButton.icon(
                      key: const Key('local-servers-llama-config'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: _llamaBusy ? null : _openLlamaConfig,
                      icon: const Icon(Icons.tune_outlined, size: 14),
                      label: const Text('Edit models.ini'),
                    ),
                    OutlinedButton.icon(
                      key: const Key('local-servers-llama-probe'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: _llamaBusy
                          ? null
                          : () => unawaited(_probeProvider('llama-cpp')),
                      icon: const Icon(Icons.radar, size: 14),
                      label: const Text('Probe models'),
                    ),
                    if (llama?.cacheDir != null &&
                        llama!.cacheDir!.isNotEmpty) ...[
                      OutlinedButton.icon(
                        key: const Key('local-servers-llama-open-cache'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () =>
                            unawaited(openLocalDirectory(llama.cacheDir!)),
                        icon: const Icon(Icons.folder_open_outlined, size: 14),
                        label: const Text('Open cache'),
                      ),
                      OutlinedButton.icon(
                        key: const Key('local-servers-llama-clean-cache'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: _llamaBusy ? null : _cleanLlamaCache,
                        icon: const Icon(
                          Icons.cleaning_services_outlined,
                          size: 14,
                        ),
                        label: const Text('Clean cache'),
                      ),
                    ],
                    OutlinedButton.icon(
                      key: const Key('local-servers-llama-logs'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: () {
                        setState(() => _showLlamaLogs = !_showLlamaLogs);
                        _syncPollTimer();
                      },
                      icon: const Icon(Icons.article_outlined, size: 14),
                      label: Text(
                        (llama?.recentLogs.isNotEmpty ?? false)
                            ? 'Logs (${llama!.recentLogs.length})'
                            : 'Logs',
                      ),
                    ),
                  ],
                ),
                if (llama?.lastError != null &&
                    llama!.lastError!.isNotEmpty) ...[
                  const SizedBox(height: 8),
                  AppBanner(
                    tone: AppTone.destructive,
                    message: llama.lastError!,
                    selectable: true,
                  ),
                ],
                if (llamaModels.isNotEmpty) ...[
                  const SizedBox(height: 12),
                  Text(
                    'Models (${llamaModels.length})',
                    style: AppTypography.controlLabel(colors.mutedForeground),
                  ),
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      for (final m in llamaModels)
                        Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 4,
                          ),
                          decoration: BoxDecoration(
                            color: colors.secondary,
                            borderRadius: AppRadii.radiusSm,
                            border: Border.all(color: colors.border),
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(
                                Icons.circle,
                                size: 7,
                                color: m.loadState == 'loaded'
                                    ? colors.success
                                    : colors.mutedForeground,
                              ),
                              const SizedBox(width: 6),
                              Text(
                                m.contextWindowTokens != null
                                    ? '${m.id} · ${formatContextWindowShort(m.contextWindowTokens!)}'
                                    : m.id,
                                style: AppTypography.monoStyle(
                                  12.0,
                                  color: colors.foreground,
                                ),
                              ),
                            ],
                          ),
                        ),
                    ],
                  ),
                ],
                if (_showLlamaLogs) ...[
                  const SizedBox(height: 10),
                  ResizableLogPanel(
                    title: 'llama-server logs',
                    lines: llama?.recentLogs ?? const [],
                    initialHeight: 280,
                    minHeight: 160,
                    maxHeight: 620,
                    persistenceKey: 'logs.llama_server',
                    onRefresh: () => unawaited(_refreshStatuses()),
                    busy: _llamaBusy,
                    showFilter: true,
                    emptyText: llama?.state == 'running_external'
                        ? 'Server is running externally; logs are in its own terminal.'
                        : 'No logs captured yet.',
                  ),
                ],
              ],
            ),
          ),
        ],
      ),
      const SizedBox(height: AppSpacing.xl),
      SettingsGroup(
        title: 'mlx-serve (MLX)',
        subtitle: 'Apple Silicon local inference server.',
        trailing: Wrap(
          spacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            StatusBadge(label: mlxLabel, tone: mlxTone),
            if (mlx?.isManaged == true)
              OutlinedButton(
                key: const Key('local-servers-mlx-stop'),
                style: AppButtonStyles.compactDestructive(context),
                onPressed: _mlxBusy ? null : _stopMlx,
                child: const Text('Stop'),
              ),
          ],
        ),
        children: [
          Padding(
            padding: AppInsets.card,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (mlx != null && !mlx.binaryFound) ...[
                  Row(
                    children: [
                      Expanded(
                        child: Text(
                          'Install with: $mlxInstallHint',
                          style: AppTypography.monoStyle(
                            12.0,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      OutlinedButton(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () {
                          Clipboard.setData(
                            const ClipboardData(text: mlxInstallHint),
                          );
                          setState(() => _copiedMlxHint = true);
                        },
                        child: Text(_copiedMlxHint ? 'Copied' : 'Copy'),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                ],
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        key: const Key('local-servers-mlx-url'),
                        controller: _mlxUrlCtrl,
                        enabled: !_mlxBusy,
                        style: AppTypography.monoStyle(
                          13.0,
                          color: colors.foreground,
                        ),
                        decoration: const InputDecoration(
                          labelText: 'Shared endpoint URL',
                          hintText: 'http://127.0.0.1:11234/v1/',
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    OutlinedButton(
                      key: const Key('local-servers-mlx-url-save'),
                      style: AppButtonStyles.fieldOutlined(context),
                      onPressed: _mlxBusy ? null : _saveMlxUrl,
                      child: const Text('Save URL'),
                    ),
                  ],
                ),
                if (mlx?.isExternal != true) ...[
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      Expanded(
                        child: TextField(
                          key: const Key('local-servers-mlx-model'),
                          controller: _mlxModelCtrl,
                          enabled: !_mlxBusy,
                          style: AppTypography.monoStyle(
                            13.0,
                            color: colors.foreground,
                          ),
                          decoration: const InputDecoration(
                            labelText: 'Model path (optional)',
                            hintText: 'Leave empty to serve local-models & ~/.mlx-serve/models on demand',
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      FilledButton(
                        key: const Key('local-servers-mlx-start'),
                        style: AppButtonStyles.fieldFilled(context),
                        onPressed: _mlxBusy || mlx?.binaryFound == false
                            ? null
                            : _startMlx,
                        child: Text(
                          mlx?.isManaged == true ? 'Restart' : 'Start',
                        ),
                      ),
                    ],
                  ),
                  if (mlxLocalHf.isNotEmpty) ...[
                    const SizedBox(height: 8),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final model in mlxLocalHf.take(6))
                          ActionChip(
                            label: Text(
                              model.id,
                              style: AppTypography.monoStyle(
                                11.5,
                                color: colors.foreground,
                              ),
                            ),
                            onPressed: () {
                              setState(
                                () => _mlxModelCtrl.text = model.modelPath,
                              );
                            },
                          ),
                      ],
                    ),
                  ],
                ],
                const SizedBox(height: 10),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    OutlinedButton.icon(
                      key: const Key('local-servers-mlx-probe'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: _mlxBusy
                          ? null
                          : () => unawaited(_probeProvider('mlx')),
                      icon: const Icon(Icons.radar, size: 14),
                      label: const Text('Probe models'),
                    ),
                    OutlinedButton.icon(
                      key: const Key('local-servers-mlx-flags'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: () =>
                          setState(() => _showMlxFlags = !_showMlxFlags),
                      icon: const Icon(Icons.tune, size: 14),
                      label: const Text('Server flags'),
                    ),
                    OutlinedButton.icon(
                      key: const Key('local-servers-mlx-logs'),
                      style: AppButtonStyles.compactOutlined(context),
                      onPressed: () {
                        setState(() => _showMlxLogs = !_showMlxLogs);
                        _syncPollTimer();
                      },
                      icon: const Icon(Icons.article_outlined, size: 14),
                      label: Text(
                        (mlx?.recentLogs.isNotEmpty ?? false)
                            ? 'Logs (${mlx!.recentLogs.length})'
                            : 'Logs',
                      ),
                    ),
                  ],
                ),
                if (mlx?.lastError != null && mlx!.lastError!.isNotEmpty) ...[
                  const SizedBox(height: 8),
                  AppBanner(
                    tone: AppTone.destructive,
                    message: mlx.lastError!,
                    selectable: true,
                  ),
                ],
                if (_showMlxFlags) ...[
                  const SizedBox(height: 10),
                  Container(
                    padding: const EdgeInsets.all(12),
                    decoration: BoxDecoration(
                      color: colors.surfaceElevated,
                      borderRadius: AppRadii.radiusMd,
                      border: Border.all(color: colors.border),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Row(
                          children: [
                            Expanded(
                              child: TextField(
                                key: const Key('local-servers-mlx-ctx-size'),
                                controller: _mlxCtxSizeCtrl,
                                enabled: !_mlxBusy,
                                decoration: const InputDecoration(
                                  labelText: 'Context size (--ctx-size)',
                                  hintText: 'auto',
                                ),
                              ),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: TextField(
                                key: const Key('local-servers-mlx-max-tokens'),
                                controller: _mlxMaxTokensCtrl,
                                enabled: !_mlxBusy,
                                decoration: const InputDecoration(
                                  labelText: 'Max tokens',
                                  hintText: '4096',
                                ),
                              ),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: TextField(
                                key: const Key('local-servers-mlx-temp'),
                                controller: _mlxTempCtrl,
                                enabled: !_mlxBusy,
                                decoration: const InputDecoration(
                                  labelText: 'Temp',
                                  hintText: '0.2',
                                ),
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 8),
                        Row(
                          children: [
                            Expanded(
                              child: TextField(
                                key: const Key(
                                  'local-servers-mlx-prefix-cache-mem',
                                ),
                                controller: _mlxPrefixCacheMemCtrl,
                                enabled: !_mlxBusy,
                                decoration: const InputDecoration(
                                  labelText: 'Prefix cache RAM',
                                  hintText: '4GB',
                                ),
                              ),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: TextField(
                                key: const Key(
                                  'local-servers-mlx-prefix-cache-disk',
                                ),
                                controller: _mlxPrefixCacheDiskCtrl,
                                enabled: !_mlxBusy,
                                decoration: const InputDecoration(
                                  labelText: 'Prefix cache disk',
                                  hintText: '16GB',
                                ),
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 8),
                        Wrap(
                          spacing: 6,
                          runSpacing: 6,
                          crossAxisAlignment: WrapCrossAlignment.center,
                          children: [
                            Text(
                              'KV quant',
                              style: TextStyle(
                                fontSize: 12.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                            for (final item in const [
                              (null, 'Auto'),
                              ('off', 'off'),
                              ('4', '4-bit'),
                              ('8', '8-bit'),
                              ('sym8gs16', 'sym8gs16'),
                            ])
                              ChoiceChip(
                                label: Text(
                                  item.$2,
                                  style: const TextStyle(fontSize: 12.0),
                                ),
                                selected: _mlxKvQuant == item.$1,
                                onSelected: _mlxBusy
                                    ? null
                                    : (_) => setState(
                                        () => _mlxKvQuant = item.$1,
                                      ),
                              ),
                          ],
                        ),
                        const SizedBox(height: 8),
                        Row(
                          children: [
                            Switch(
                              key: const Key('local-servers-mlx-no-splash'),
                              value: _mlxNoSplash,
                              onChanged: _mlxBusy
                                  ? null
                                  : (v) => setState(() => _mlxNoSplash = v),
                            ),
                            const SizedBox(width: 6),
                            const Expanded(
                              child: Text(
                                'Disable Splash ANE (--no-splash)',
                                style: TextStyle(fontSize: 13.0),
                              ),
                            ),
                            OutlinedButton(
                              key: const Key('local-servers-mlx-options-save'),
                              style: AppButtonStyles.compactOutlined(context),
                              onPressed: _mlxBusy ? null : _saveMlxOptions,
                              child: const Text('Save flags'),
                            ),
                          ],
                        ),
                      ],
                    ),
                  ),
                ],
                if (_showMlxLogs) ...[
                  const SizedBox(height: 10),
                  ResizableLogPanel(
                    title: 'mlx-serve logs',
                    lines: mlx?.recentLogs ?? const [],
                    initialHeight: 240,
                    minHeight: 160,
                    maxHeight: 560,
                    persistenceKey: 'logs.mlx_server',
                    onRefresh: () => unawaited(_refreshStatuses()),
                    busy: _mlxBusy,
                    showFilter: true,
                    emptyText: mlx?.isExternal == true
                        ? 'Server is running externally; logs are in its own terminal.'
                        : 'No mlx-serve logs yet.',
                  ),
                ],
              ],
            ),
          ),
        ],
      ),
    ];

    if (widget.showHeader) {
      return PageBody(
        maxWidth: AppLayout.settingsContentMaxWidth,
        children: children,
      );
    }
    return ListView(
      padding: AppInsets.dialogContent,
      children: children,
    );
  }
}
