import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/agent_api_client.dart';
import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_toast.dart';
import '../widgets/app_icons.dart';
import '../widgets/code_box.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/search_field.dart';
import '../widgets/select.dart';
import '../widgets/settings_group.dart';
import '../widgets/shells.dart';
import '../widgets/status_badge.dart';
import 'local_model_runtime.dart';

String formatHfRootSourceLabel(String? source) =>
    formatCacheSourceLabel(source);

String formatHfBytes(int bytes) {
  if (bytes < 1024) return '$bytes B';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).toStringAsFixed(1)} KB';
  if (bytes < 1024 * 1024 * 1024) {
    return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB';
  }
  return '${(bytes / (1024 * 1024 * 1024)).toStringAsFixed(2)} GB';
}

Future<void> _defaultOpenHfDirectory(String dirPath) =>
    openLocalDirectory(dirPath);

class HfDownloadActivity {
  const HfDownloadActivity({required this.profile, required this.status});

  final String profile;
  final HfDownloadStatus status;
}

final ValueNotifier<HfDownloadActivity?> hfDownloadActivityNotifier =
    ValueNotifier<HfDownloadActivity?>(null);

class HfDownloadProgressBar extends StatelessWidget {
  const HfDownloadProgressBar({
    super.key,
    required this.progress,
    this.compact = false,
    this.toneColor,
  });

  final HfDownloadProgress? progress;
  final bool compact;
  final Color? toneColor;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final pct = progress?.percent;
    final barValue = pct != null ? (pct.clamp(0, 100) / 100.0) : null;
    final barColor = toneColor ?? colors.primary;
    final detail = progress?.formattedDetail ?? '';
    final file = progress?.currentFile;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (!compact && ((file?.isNotEmpty ?? false) || detail.isNotEmpty)) ...[
          Row(
            children: [
              if (file != null && file.isNotEmpty)
                Expanded(
                  child: Text(
                    file,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.monoStyle(
                      12.0,
                      color: colors.foreground,
                    ),
                  ),
                )
              else
                const Spacer(),
              if (detail.isNotEmpty) ...[
                const SizedBox(width: 8),
                Text(
                  detail,
                  style: AppTypography.monoStyle(
                    12.0,
                    color: colors.mutedForeground,
                  ),
                ),
              ],
            ],
          ),
          const SizedBox(height: 4),
        ],
        ClipRRect(
          borderRadius: AppRadii.radiusFull,
          child: SizedBox(
            height: compact ? 3 : 5,
            child: LinearProgressIndicator(
              value: barValue,
              backgroundColor: colors.foreground.withValues(alpha: 0.12),
              valueColor: AlwaysStoppedAnimation<Color>(barColor),
            ),
          ),
        ),
        if (compact && detail.isNotEmpty) ...[
          const SizedBox(height: 2),
          Text(
            detail,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: AppTypography.monoStyle(12.5, color: colors.mutedForeground),
          ),
        ],
      ],
    );
  }
}

class HfDownloadBackgroundBanner extends StatelessWidget {
  const HfDownloadBackgroundBanner({
    super.key,
    required this.activity,
    this.busy = false,
    this.onOpen,
    this.onCancel,
    this.onDismiss,
  });

  final HfDownloadActivity activity;
  final bool busy;
  final VoidCallback? onOpen;
  final VoidCallback? onCancel;
  final VoidCallback? onDismiss;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final status = activity.status;
    if (status.state == 'idle' || status.state == 'cancelled') {
      return const SizedBox.shrink();
    }
    final isHub = activity.profile == 'hub';
    final prefix = isHub ? 'Hub · ' : '';
    final repo = status.repoId ?? 'Hugging Face model';
    final running = status.isRunning;
    final failed = status.isFailed;
    final accent = failed
        ? colors.destructive
        : status.isCompleted
        ? colors.success
        : colors.primary;
    final label = running
        ? '${prefix}Downloading $repo'
        : failed
        ? '${prefix}Download failed: ${status.lastError ?? repo}'
        : status.registeredPreset
        ? '${prefix}Downloaded & registered [${status.detected?.presetId ?? repo}]'
        : '${prefix}Downloaded $repo';
    final detail = status.progress?.formattedDetail ?? '';

    return Container(
      key: const Key('hf-download-background-banner'),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
      decoration: BoxDecoration(
        color: colors.tintFill(accent),
        border: Border(bottom: BorderSide(color: colors.hairline)),
      ),
      child: Row(
        children: [
          Icon(
            running
                ? Icons.downloading_outlined
                : failed
                ? Icons.error_outline
                : Icons.check_circle_outline,
            size: 15,
            color: accent,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              mainAxisSize: MainAxisSize.min,
              children: [
                Row(
                  children: [
                    Flexible(
                      child: Text(
                        label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 13.5,
                          color: colors.foreground,
                        ),
                      ),
                    ),
                    if (running && detail.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      Text(
                        detail,
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ],
                ),
                if (running) ...[
                  const SizedBox(height: 4),
                  HfDownloadProgressBar(
                    progress: status.progress,
                    compact: true,
                    toneColor: accent,
                  ),
                ],
              ],
            ),
          ),
          const SizedBox(width: 8),
          if (onOpen != null) ...[
            OutlinedButton(
              key: const Key('hf-banner-open-button'),
              style: AppButtonStyles.compactOutlined(context),
              onPressed: onOpen,
              child: const Text('Open'),
            ),
            if ((running && onCancel != null) ||
                (!running && onDismiss != null))
              const SizedBox(width: 8),
          ],
          if (running && onCancel != null)
            OutlinedButton(
              key: const Key('hf-banner-cancel-button'),
              style: AppButtonStyles.compactDestructive(context),
              onPressed: busy ? null : onCancel,
              child: const Text('Cancel'),
            )
          else if (!running && onDismiss != null)
            IconButton(
              key: const Key('hf-banner-dismiss-button'),
              tooltip: 'Dismiss',
              constraints: const BoxConstraints.tightFor(width: 24, height: 24),
              padding: EdgeInsets.zero,
              onPressed: onDismiss,
              icon: Icon(Icons.close, size: 14, color: colors.mutedForeground),
            ),
        ],
      ),
    );
  }
}

class HfModelsAdapter {
  const HfModelsAdapter({
    required this.loadStatus,
    required this.startDownload,
    required this.cancelDownload,
    required this.loadLibrary,
    required this.setDownloadDir,
    required this.deleteModel,
    this.loadLlamaConfig,
    this.addToLlamaCpp,
    this.startMlxServer,
    this.loadHardware,
    this.inspectRepo,
    this.onOpenDirectory,
  });

  factory HfModelsAdapter.shared(AgentApiClient agent) {
    return HfModelsAdapter(
      loadStatus: agent.fetchHfDownloadStatus,
      startDownload: agent.startHfDownload,
      cancelDownload: agent.cancelHfDownload,
      loadLibrary: agent.fetchHfModels,
      setDownloadDir: agent.setHfDownloadDir,
      deleteModel: agent.deleteHfModel,
      loadLlamaConfig: agent.fetchLlamaServerConfig,
      addToLlamaCpp: agent.upsertLlamaServerModel,
      startMlxServer: (model) => agent.startMlxServer(model: model),
      loadHardware: agent.fetchSystemHardware,
      inspectRepo: agent.inspectHfRepo,
    );
  }

  final Future<HfDownloadStatus> Function() loadStatus;
  final Future<HfDownloadStatus> Function(Map<String, dynamic> body)
  startDownload;
  final Future<HfDownloadStatus> Function() cancelDownload;
  final Future<HfLibrarySnapshot> Function() loadLibrary;
  final Future<HfDownloadStatus> Function(String? downloadDir) setDownloadDir;
  final Future<HfLibrarySnapshot> Function(String repoId) deleteModel;
  final Future<LlamaServerConfig> Function()? loadLlamaConfig;
  final Future<LlamaServerConfig> Function(Map<String, dynamic> body)?
  addToLlamaCpp;
  final Future<MlxServerActionResult> Function(String? model)? startMlxServer;
  final Future<SystemHardwareProfile> Function()? loadHardware;
  final Future<HfRepoInspection> Function(String repoId, {String? revision})?
  inspectRepo;
  final Future<void> Function(String path)? onOpenDirectory;
}

class HfModelsDialog extends StatelessWidget {
  const HfModelsDialog({
    super.key,
    required this.adapter,
    this.daemonRunning = true,
    this.pickDirectory,
    this.onOpenLocalServers,
  });

  final HfModelsAdapter adapter;
  final bool daemonRunning;
  final PickDirectoryCallback? pickDirectory;
  final VoidCallback? onOpenLocalServers;

  @override
  Widget build(BuildContext context) {
    return DialogShell(
      title: 'Hugging Face',
      subtitle: 'Shared local model library for Agent, Hub, and Studio.',
      icon: Icons.downloading_outlined,
      maxWidth: 980,
      maxHeight: 720,
      footer: Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
          if (onOpenLocalServers != null) ...[
            OutlinedButton.icon(
              onPressed: () {
                Navigator.of(context).pop();
                onOpenLocalServers!();
              },
              icon: const Icon(Icons.dns_outlined, size: 14),
              label: const Text('Local Servers'),
            ),
            const SizedBox(width: 8),
          ],
          OutlinedButton(
            key: const Key('hf-models-dialog-close-button'),
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
      child: HfModelsPanel(
        adapter: adapter,
        daemonRunning: daemonRunning,
        showHeader: false,
        pickDirectory: pickDirectory,
        onOpenLocalServers: onOpenLocalServers,
      ),
    );
  }
}

enum _HfLibraryFilter { all, gguf, mlx, configured }

class HfModelsPanel extends StatefulWidget {
  const HfModelsPanel({
    super.key,
    required this.adapter,
    this.daemonRunning = true,
    this.showHeader = true,
    this.pickDirectory,
    this.onOpenLocalServers,
  });

  final HfModelsAdapter adapter;
  final bool daemonRunning;
  final bool showHeader;
  final PickDirectoryCallback? pickDirectory;
  final VoidCallback? onOpenLocalServers;

  @override
  State<HfModelsPanel> createState() => _HfModelsPanelState();
}

class _HfModelsPanelState extends State<HfModelsPanel> {
  final TextEditingController _dirCtrl = TextEditingController();
  final TextEditingController _repoCtrl = TextEditingController();
  final TextEditingController _includeCtrl = TextEditingController();
  final TextEditingController _revisionCtrl = TextEditingController();
  final TextEditingController _targetDirCtrl = TextEditingController();
  final TextEditingController _searchCtrl = TextEditingController();

  HfDownloadStatus? _status;
  HfLibrarySnapshot _library = const HfLibrarySnapshot();
  SystemHardwareProfile? _hardware;
  HfRepoInspection? _inspection;
  String? _selectedVariantId;
  String _selectedMmprojPath = '';
  int? _selectedCtxSize;
  bool _autoAddLlama = true;
  bool _autoStartMlx = true;
  bool _pendingAutoSetup = false;
  bool _inspecting = false;
  Set<String> _llamaPresetIds = const <String>{};
  _HfLibraryFilter _filter = _HfLibraryFilter.all;
  bool _loading = false;
  bool _busy = false;
  bool _showDirEditor = false;
  bool _showDownloadOptions = false;
  bool _showLogs = false;
  bool _refreshing = false;
  Timer? _pollTimer;
  String? _error;

  @override
  void initState() {
    super.initState();
    _searchCtrl.addListener(_onSearchChanged);
    if (widget.daemonRunning) {
      unawaited(_loadAll());
    }
  }

  void _onSearchChanged() {
    if (mounted) setState(() {});
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _searchCtrl.removeListener(_onSearchChanged);
    _dirCtrl.dispose();
    _repoCtrl.dispose();
    _includeCtrl.dispose();
    _revisionCtrl.dispose();
    _targetDirCtrl.dispose();
    _searchCtrl.dispose();
    super.dispose();
  }

  void _syncPollTimer() {
    if (_status?.isRunning == true) {
      _pollTimer ??= Timer.periodic(const Duration(seconds: 2), (_) {
        unawaited(_pollStatus());
      });
    } else {
      _pollTimer?.cancel();
      _pollTimer = null;
    }
  }

  void _applyStatus(HfDownloadStatus status) {
    _status = status;
    hfDownloadActivityNotifier.value = HfDownloadActivity(
      profile: 'shared',
      status: status,
    );
    if (_repoCtrl.text.isEmpty && (status.repoId?.isNotEmpty ?? false)) {
      _repoCtrl.text = status.repoId!;
    }
    if (_includeCtrl.text.isEmpty && status.include.isNotEmpty) {
      _includeCtrl.text = status.include.join(', ');
    }
    _syncPollTimer();
  }

  Future<void> _loadAll() async {
    setState(() {
      _loading = _status == null;
      _error = null;
    });
    try {
      final results = await Future.wait([
        widget.adapter.loadStatus(),
        widget.adapter.loadLibrary(),
      ]);
      final status = results[0] as HfDownloadStatus;
      final library = results[1] as HfLibrarySnapshot;
      Set<String> llamaIds = _llamaPresetIds;
      final cfgLoader = widget.adapter.loadLlamaConfig;
      if (cfgLoader != null) {
        try {
          final cfg = await cfgLoader();
          llamaIds = cfg.models.map((m) => m.id).toSet();
        } catch (_) {}
      }
      SystemHardwareProfile? hw = _hardware;
      final hwLoader = widget.adapter.loadHardware;
      if (hwLoader != null) {
        try {
          hw = await hwLoader();
        } catch (_) {}
      }
      if (!mounted) return;
      setState(() {
        _applyStatus(status);
        _library = library;
        _hardware = hw;
        _llamaPresetIds = llamaIds;
        if (_dirCtrl.text.isEmpty &&
            (library.downloadDirOverride?.isNotEmpty ?? false)) {
          _dirCtrl.text = library.downloadDirOverride!;
        }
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

  Future<void> _pollStatus() async {
    if (_refreshing) return;
    _refreshing = true;
    try {
      final wasRunning = _status?.isRunning == true;
      final next = await widget.adapter.loadStatus();
      if (!mounted) return;
      setState(() {
        _applyStatus(next);
        if (wasRunning && next.isFailed && next.lastError != null) {
          _error = next.lastError;
        }
      });
      if (wasRunning && next.isCompleted) {
        AppToast.success(
          context,
          'Downloaded ${next.repoId ?? 'model'} (${next.discoveredModels.length} ready).',
        );
      }
      if (wasRunning && next.isCompleted) {
        final library = await widget.adapter.loadLibrary();
        if (mounted) {
          setState(() => _library = library);
        }
        if (_pendingAutoSetup) {
          _pendingAutoSetup = false;
          await _applyPostDownloadSetup(next);
        }
      } else if (wasRunning && (next.isFailed || next.state == 'cancelled')) {
        _pendingAutoSetup = false;
      }
    } catch (_) {
    } finally {
      _refreshing = false;
    }
  }

  Future<void> _inspectRepo() async {
    final inspectFn = widget.adapter.inspectRepo;
    if (inspectFn == null || _inspecting || _busy) return;
    final repo = _repoCtrl.text.trim();
    if (repo.isEmpty) {
      setState(() => _error = 'Enter a Hugging Face repo ID or URL first.');
      return;
    }
    final rev = _revisionCtrl.text.trim();
    setState(() {
      _inspecting = true;
      _error = null;
    });
    try {
      final info = await inspectFn(repo, revision: rev.isEmpty ? null : rev);
      if (!mounted) return;
      final recommended = info.ggufVariants
          .where((v) => v.recommended)
          .firstOrNull;
      final defaultVariant =
          recommended ??
          (info.ggufVariants.isNotEmpty ? info.ggufVariants.first : null);
      final defaultCtx = info.recommendedCtxSizes.isNotEmpty
          ? (info.recommendedCtxSizes.contains(16384)
                ? 16384
                : info.recommendedCtxSizes.first)
          : null;
      setState(() {
        _inspection = info;
        _selectedVariantId = defaultVariant?.id;
        _selectedMmprojPath = info.mmprojFiles.isNotEmpty
            ? info.mmprojFiles.first.path
            : '';
        _selectedCtxSize = defaultCtx;
        _autoAddLlama = info.format == 'gguf';
        _autoStartMlx = info.format == 'mlx';
      });
      _applyInspectionIncludes();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _inspecting = false);
    }
  }

  void _applyInspectionIncludes() {
    final info = _inspection;
    if (info == null) return;
    if (info.format == 'gguf') {
      final variant = info.ggufVariants
          .where((v) => v.id == _selectedVariantId)
          .firstOrNull;
      final includes = <String>[
        if (variant != null) ...variant.includePatterns,
        if (_selectedMmprojPath.isNotEmpty) _selectedMmprojPath,
      ];
      _includeCtrl.text = includes.join(', ');
    } else if (info.format == 'mlx') {
      _includeCtrl.clear();
    }
  }

  Future<void> _downloadFromInspection() async {
    _applyInspectionIncludes();
    final info = _inspection;
    _pendingAutoSetup =
        info != null &&
        ((info.format == 'gguf' && _autoAddLlama) ||
            (info.format == 'mlx' && _autoStartMlx));
    await _startDownload();
    if (_status?.isRunning != true) {
      _pendingAutoSetup = false;
    }
  }

  Future<void> _applyPostDownloadSetup(HfDownloadStatus status) async {
    final info = _inspection;
    if (info == null || !mounted) return;
    try {
      if (info.format == 'gguf' && widget.adapter.addToLlamaCpp != null) {
        final detected = status.detected;
        final modelPath = detected?.model;
        if (modelPath != null && modelPath.isNotEmpty) {
          final id = detected?.presetId ?? status.repoId ?? 'local-model';
          final cfg = await widget.adapter.addToLlamaCpp!({
            'id': id,
            'model': modelPath,
            if (detected?.draft != null) 'modelDraft': detected!.draft,
            if (detected != null && detected.shards.isNotEmpty)
              'shard': detected.shards.join(','),
            if (detected?.mmproj != null) 'mmproj': detected!.mmproj,
            if (_selectedCtxSize != null) 'ctxSize': _selectedCtxSize,
            'loadOnStartup': true,
          });
          if (!mounted) return;
          setState(() {
            _llamaPresetIds = cfg.models.map((m) => m.id).toSet();
          });
          AppToast.success(context, 'Added [$id] to llama.cpp models.ini.');
        }
      } else if (info.format == 'mlx' &&
          widget.adapter.startMlxServer != null) {
        final mlx = status.discoveredModels
            .where((m) => m.format == 'mlx')
            .firstOrNull;
        if (mlx != null) {
          await widget.adapter.startMlxServer!(mlx.modelPath);
          if (!mounted) return;
          AppToast.success(context, 'Started mlx_lm.server with ${mlx.id}.');
        }
      }
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  AppTone _fitTone(String fit) {
    return switch (fit) {
      'comfortable' => AppTone.success,
      'tight' => AppTone.warning,
      'too_large' => AppTone.destructive,
      _ => AppTone.neutral,
    };
  }

  String _fitLabel(String fit) {
    return switch (fit) {
      'comfortable' => 'Fits',
      'tight' => 'Tight',
      'too_large' => 'Too large',
      _ => 'Unknown',
    };
  }

  Widget _buildHardwareCard(AppColors colors, SystemHardwareProfile hw) {
    final memParts = <String>[
      if (hw.totalRamBytes > 0) '${formatHfBytes(hw.totalRamBytes)} RAM',
      if (hw.recommendedModelMemoryBytes > 0)
        '~${formatHfBytes(hw.recommendedModelMemoryBytes)} budget',
      if (hw.freeDiskBytes != null)
        '${formatHfBytes(hw.freeDiskBytes!)} disk free',
    ];
    final gpuSummary = hw.gpus.isNotEmpty
        ? hw.gpus
              .map(
                (g) => g.unifiedMemory
                    ? '${g.name} (unified)'
                    : g.vramBytes != null
                    ? '${g.name} (${formatHfBytes(g.vramBytes!)})'
                    : g.name,
              )
              .join(', ')
        : (hw.cpuBrand ?? '${hw.os}/${hw.arch} (${hw.cpuCores} cores)');
    return Container(
      key: const Key('hf-hardware-summary-card'),
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: 12,
            runSpacing: 6,
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(
                gpuSummary,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
              Text(
                memParts.join(' · '),
                style: AppTypography.monoStyle(
                  12.0,
                  color: colors.mutedForeground,
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              StatusBadge(
                label: hw.llamaCpp.running
                    ? 'llama-server running'
                    : hw.llamaCpp.binaryFound
                    ? 'llama-server ready'
                    : 'llama-server missing',
                tone: hw.llamaCpp.running
                    ? AppTone.success
                    : hw.llamaCpp.binaryFound
                    ? AppTone.info
                    : AppTone.neutral,
              ),
              StatusBadge(
                label: hw.mlx.running
                    ? 'mlx_lm running'
                    : hw.mlx.binaryFound
                    ? 'mlx_lm ready'
                    : 'mlx_lm missing',
                tone: hw.mlx.running
                    ? AppTone.success
                    : hw.mlx.binaryFound
                    ? AppTone.info
                    : AppTone.neutral,
              ),
              StatusBadge(
                label: hw.ollama.running
                    ? 'ollama running'
                    : hw.ollama.binaryFound
                    ? 'ollama ready'
                    : 'ollama missing',
                tone: hw.ollama.running
                    ? AppTone.success
                    : hw.ollama.binaryFound
                    ? AppTone.info
                    : AppTone.neutral,
              ),
              StatusBadge(
                label: hw.hfCli.binaryFound ? 'hf cli ready' : 'hf cli missing',
                tone: hw.hfCli.binaryFound ? AppTone.success : AppTone.warning,
              ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _buildInspectionCard(
    AppColors colors,
    HfRepoInspection info,
    bool running,
  ) {
    return Container(
      key: const Key('hf-inspection-card'),
      margin: const EdgeInsets.only(top: 10),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.surfaceElevated,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: 8,
            runSpacing: 6,
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Wrap(
                spacing: 6,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(
                    info.repoId,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.foregroundStrong,
                    ),
                  ),
                  StatusBadge(
                    label: info.format.toUpperCase(),
                    tone: info.format == 'gguf' || info.format == 'mlx'
                        ? AppTone.info
                        : AppTone.neutral,
                  ),
                  if (info.maxContextLength != null)
                    StatusBadge(
                      label: 'max ctx ${info.maxContextLength}',
                      tone: AppTone.neutral,
                    ),
                  if (info.gated)
                    const StatusBadge(label: 'Gated', tone: AppTone.warning),
                ],
              ),
              IconButton(
                tooltip: 'Close inspection',
                constraints: const BoxConstraints.tightFor(
                  width: 24,
                  height: 24,
                ),
                padding: EdgeInsets.zero,
                onPressed: () => setState(() => _inspection = null),
                icon: Icon(
                  Icons.close,
                  size: 14,
                  color: colors.mutedForeground,
                ),
              ),
            ],
          ),
          for (final w in info.warnings) ...[
            const SizedBox(height: 6),
            Text(w, style: TextStyle(fontSize: 12.5, color: colors.warning)),
          ],
          if (info.format == 'gguf' && info.ggufVariants.isNotEmpty) ...[
            const SizedBox(height: 10),
            Row(
              children: [
                Expanded(
                  flex: 2,
                  child: Select<String>(
                    dropdownKey: const Key('hf-inspect-variant-select'),
                    dense: true,
                    value: _selectedVariantId ?? info.ggufVariants.first.id,
                    options: [
                      for (final v in info.ggufVariants)
                        SelectOption(
                          value: v.id,
                          label:
                              '${v.quant ?? v.id} · ${formatHfBytes(v.totalBytes)}'
                              '${v.splitCount > 1 ? " (${v.splitCount} parts)" : ""}'
                              ' · ${_fitLabel(v.fit)}'
                              '${v.recommended ? " ★" : ""}',
                        ),
                    ],
                    onChanged: running
                        ? null
                        : (val) {
                            if (val == null) return;
                            setState(() => _selectedVariantId = val);
                            _applyInspectionIncludes();
                          },
                  ),
                ),
                if (info.mmprojFiles.isNotEmpty) ...[
                  const SizedBox(width: 8),
                  Expanded(
                    flex: 2,
                    child: Select<String>(
                      dropdownKey: const Key('hf-inspect-mmproj-select'),
                      dense: true,
                      value: _selectedMmprojPath,
                      options: [
                        const SelectOption(value: '', label: 'No mmproj'),
                        for (final mm in info.mmprojFiles)
                          SelectOption(
                            value: mm.path,
                            label:
                                'mmproj ${mm.precision ?? mm.path} · ${formatHfBytes(mm.sizeBytes)}',
                          ),
                      ],
                      onChanged: running
                          ? null
                          : (val) {
                              setState(() => _selectedMmprojPath = val ?? '');
                              _applyInspectionIncludes();
                            },
                    ),
                  ),
                ],
                const SizedBox(width: 8),
                SizedBox(
                  width: 120,
                  child: Select<int>(
                    dropdownKey: const Key('hf-inspect-ctx-select'),
                    dense: true,
                    value: _selectedCtxSize ?? info.recommendedCtxSizes.first,
                    options: [
                      for (final ctx in info.recommendedCtxSizes)
                        SelectOption(value: ctx, label: 'ctx $ctx'),
                    ],
                    onChanged: running
                        ? null
                        : (val) {
                            if (val != null) {
                              setState(() => _selectedCtxSize = val);
                            }
                          },
                  ),
                ),
              ],
            ),
            const SizedBox(height: 8),
            Wrap(
              spacing: 12,
              runSpacing: 6,
              alignment: WrapAlignment.spaceBetween,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (widget.adapter.addToLlamaCpp != null)
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Checkbox(
                        value: _autoAddLlama,
                        onChanged: running
                            ? null
                            : (v) => setState(() => _autoAddLlama = v == true),
                      ),
                      const Text(
                        'Add to llama.cpp models.ini after download',
                        style: TextStyle(fontSize: 13.0),
                      ),
                    ],
                  )
                else
                  const SizedBox.shrink(),
                FilledButton(
                  key: const Key('hf-inspect-download-setup-button'),
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: _busy || running ? null : _downloadFromInspection,
                  child: Text(
                    _autoAddLlama ? 'Download & Setup' : 'Download Selected',
                  ),
                ),
              ],
            ),
          ] else if (info.format == 'mlx') ...[
            const SizedBox(height: 10),
            Wrap(
              spacing: 12,
              runSpacing: 6,
              alignment: WrapAlignment.spaceBetween,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                Wrap(
                  spacing: 8,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Text(
                      '${info.mlxFileCount} files · ${formatHfBytes(info.mlxTotalBytes)}',
                      style: AppTypography.monoStyle(
                        12.5,
                        color: colors.foreground,
                      ),
                    ),
                    StatusBadge(
                      label: _fitLabel(info.mlxFit),
                      tone: _fitTone(info.mlxFit),
                    ),
                  ],
                ),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (widget.adapter.startMlxServer != null) ...[
                      Checkbox(
                        value: _autoStartMlx,
                        onChanged: running
                            ? null
                            : (v) => setState(() => _autoStartMlx = v == true),
                      ),
                      const Text(
                        'Start mlx_lm.server after download',
                        style: TextStyle(fontSize: 13.0),
                      ),
                      const SizedBox(width: 8),
                    ],
                    FilledButton(
                      key: const Key('hf-inspect-download-setup-button'),
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: _busy || running
                          ? null
                          : _downloadFromInspection,
                      child: Text(
                        _autoStartMlx ? 'Download & Start' : 'Download MLX',
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ],
        ],
      ),
    );
  }

  Future<void> _saveDownloadDir() async {
    if (_busy) return;
    final raw = _dirCtrl.text.trim();
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final status = await widget.adapter.setDownloadDir(
        raw.isEmpty ? null : raw,
      );
      final library = await widget.adapter.loadLibrary();
      if (!mounted) return;
      setState(() {
        _applyStatus(status);
        _library = library;
        _dirCtrl.text = library.downloadDirOverride ?? '';
        _showDirEditor = false;
      });
      AppToast.success(
        context,
        raw.isEmpty
            ? 'Cleared shared Hugging Face directory override.'
            : 'Saved shared Hugging Face directory override.',
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _browseDir(TextEditingController target) async {
    final picker = resolvePickDirectory(widget.pickDirectory);
    final current = target.text.trim();
    final initial = current.isNotEmpty
        ? current
        : (_library.downloadRoot ?? _status?.downloadRoot);
    final picked = await picker(initialDirectory: initial);
    if (picked == null || picked.isEmpty || !mounted) return;
    setState(() => target.text = picked);
  }

  Future<void> _openRootDir(String path) async {
    try {
      final opener = widget.adapter.onOpenDirectory ?? _defaultOpenHfDirectory;
      await opener(path);
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  Future<void> _startDownload() async {
    if (_busy) return;
    final repo = _repoCtrl.text.trim();
    if (repo.isEmpty) {
      setState(() => _error = 'Hugging Face repo ID or URL is required.');
      return;
    }
    final include = _includeCtrl.text
        .split(RegExp(r'[,\s]+'))
        .map((e) => e.trim())
        .where((e) => e.isNotEmpty)
        .toList(growable: false);
    final rev = _revisionCtrl.text.trim();
    final targetDir = _targetDirCtrl.text.trim();
    setState(() {
      _busy = true;
      _error = null;
      _showLogs = true;
    });
    try {
      final next = await widget.adapter.startDownload({
        'repoId': repo,
        'include': include,
        if (rev.isNotEmpty) 'revision': rev,
        if (targetDir.isNotEmpty) 'targetDir': targetDir,
      });
      if (!mounted) return;
      setState(() {
        _applyStatus(next);
      });
      AppToast.info(
        context,
        'Started ${next.repoId ?? repo}. You can close this panel while it runs.',
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _cancelDownload() async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final next = await widget.adapter.cancelDownload();
      if (!mounted) return;
      setState(() {
        _applyStatus(next);
      });
      AppToast.info(context, 'Cancelled Hugging Face download.');
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _addToLlamaCpp(HfLocalModel model) async {
    final cb = widget.adapter.addToLlamaCpp;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final cfg = await cb({
        'id': model.id,
        'model': model.modelPath,
        if (model.draftPath != null) 'modelDraft': model.draftPath,
        if (model.shards.isNotEmpty) 'shard': model.shards.join(','),
        if (model.mmprojPath != null) 'mmproj': model.mmprojPath,
      });
      if (!mounted) return;
      setState(() {
        _llamaPresetIds = cfg.models.map((m) => m.id).toSet();
      });
      AppToast.success(
        context,
        'Added [${model.id}] to shared llama.cpp models.ini.',
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _runInMlx(HfLocalModel model) async {
    final cb = widget.adapter.startMlxServer;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await cb(model.modelPath);
      if (!mounted) return;
      AppToast.success(context, 'Started mlx_lm.server with ${model.id}.');
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _copyText(String value, String notice) async {
    await Clipboard.setData(ClipboardData(text: value));
    if (!mounted) return;
    setState(() => _error = null);
    AppToast.info(context, notice);
  }

  Future<void> _deleteModel(HfLocalModel model) async {
    if (_busy || !model.isLocalDir) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Delete local Hugging Face repo?',
      message:
          'Delete downloaded files for ${model.repoId} (selected: ${model.id}) from:\n${model.localDir}',
      confirmLabel: 'Delete',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final updated = await widget.adapter.deleteModel(model.repoId);
      if (!mounted) return;
      setState(() {
        _library = updated;
      });
      AppToast.info(context, 'Deleted ${model.repoId}.');
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  List<HfLocalModel> get _filteredModels {
    final q = _searchCtrl.text.trim().toLowerCase();
    return _library.models
        .where((m) {
          final matchesFilter = switch (_filter) {
            _HfLibraryFilter.all => true,
            _HfLibraryFilter.gguf => !m.isMlx,
            _HfLibraryFilter.mlx => m.isMlx,
            _HfLibraryFilter.configured => _llamaPresetIds.contains(m.id),
          };
          if (!matchesFilter) return false;
          if (q.isEmpty) return true;
          return m.id.toLowerCase().contains(q) ||
              m.repoId.toLowerCase().contains(q) ||
              m.modelPath.toLowerCase().contains(q);
        })
        .toList(growable: false);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (!widget.daemonRunning) {
      return const SettingsOfflineState(
        message: 'Start the local daemon to download or discover Hugging Face models.',
      );
    }

    final root = _library.downloadRoot ?? _status?.downloadRoot;
    final rootSource =
        _library.downloadRootSource ?? _status?.downloadRootSource;
    final running = _status?.isRunning == true;
    final totalBytes = _library.models.fold<int>(
      0,
      (sum, m) => sum + m.sizeBytes,
    );
    final ggufCount = _library.models.where((m) => !m.isMlx).length;
    final mlxCount = _library.models.where((m) => m.isMlx).length;
    final visibleModels = _filteredModels;

    return _loading
        ? const Center(child: CircularProgressIndicator())
        : ListView(
            padding: widget.showHeader
                ? AppInsets.settingsPage
                : const EdgeInsets.all(AppSpacing.xl),
            children: [
              Center(
                child: ConstrainedBox(
                  constraints: const BoxConstraints(
                    maxWidth: AppLayout.settingsContentMaxWidth,
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      if (widget.showHeader) ...[
                        SettingsPageHeader(
                          title: 'Hugging Face',
                          subtitle: 'Shared local model library for Agent, Hub, and Studio. Download once and add to llama-server or run with MLX.',
                          trailing: Wrap(
                            spacing: 8,
                            children: [
                              if (widget.onOpenLocalServers != null)
                                OutlinedButton.icon(
                                  key: const Key('hf-open-local-servers'),
                                  onPressed: widget.onOpenLocalServers,
                                  icon: const Icon(
                                    Icons.dns_outlined,
                                    size: 14,
                                  ),
                                  label: const Text('Local Servers'),
                                ),
                              OutlinedButton.icon(
                                key: const Key('hf-models-refresh-button'),
                                onPressed: _busy ? null : _loadAll,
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
                      if (_hardware != null) ...[
                        _buildHardwareCard(colors, _hardware!),
                        const SizedBox(height: AppSpacing.md),
                      ],
                      Container(
                        padding: const EdgeInsets.all(14),
                        decoration: BoxDecoration(
                          color: colors.card,
                          borderRadius: AppRadii.radiusMd,
                          border: Border.all(color: colors.border),
                        ),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            Wrap(
                              spacing: 12,
                              runSpacing: 8,
                              alignment: WrapAlignment.spaceBetween,
                              crossAxisAlignment: WrapCrossAlignment.center,
                              children: [
                                Wrap(
                                  spacing: 16,
                                  runSpacing: 6,
                                  children: [
                                    _HfStatPill(
                                      label: 'Models',
                                      value: '${_library.models.length}',
                                    ),
                                    _HfStatPill(
                                      label: 'GGUF',
                                      value: '$ggufCount',
                                    ),
                                    _HfStatPill(
                                      label: 'MLX',
                                      value: '$mlxCount',
                                    ),
                                    _HfStatPill(
                                      label: 'Disk',
                                      value: formatHfBytes(totalBytes),
                                    ),
                                  ],
                                ),
                                Wrap(
                                  spacing: 6,
                                  children: [
                                    if (root != null && root.isNotEmpty)
                                      OutlinedButton.icon(
                                        style: AppButtonStyles.compactOutlined(
                                          context,
                                        ),
                                        onPressed: _busy
                                            ? null
                                            : () =>
                                                  unawaited(_openRootDir(root)),
                                        icon: const Icon(
                                          Icons.folder_open_outlined,
                                          size: 14,
                                        ),
                                        label: const Text('Open folder'),
                                      ),
                                    OutlinedButton(
                                      style: AppButtonStyles.compactOutlined(
                                        context,
                                      ),
                                      onPressed: () => setState(
                                        () => _showDirEditor = !_showDirEditor,
                                      ),
                                      child: Text(
                                        _showDirEditor
                                            ? 'Hide path'
                                            : 'Change folder',
                                      ),
                                    ),
                                  ],
                                ),
                              ],
                            ),
                            if (root != null && root.isNotEmpty) ...[
                              const SizedBox(height: 8),
                              Text(
                                '$root (${formatHfRootSourceLabel(rootSource)})',
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  12.0,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ],
                            if (_showDirEditor) ...[
                              const SizedBox(height: 10),
                              Row(
                                children: [
                                  Expanded(
                                    child: TextField(
                                      key: const Key('hf-dir-override-input'),
                                      controller: _dirCtrl,
                                      style: AppTypography.monoStyle(
                                        12.5,
                                        color: colors.foreground,
                                      ),
                                      decoration: const InputDecoration(
                                        hintText: 'Shared download folder (blank = HF_HOME / default)',
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  OutlinedButton(
                                    style: AppButtonStyles.fieldOutlined(
                                      context,
                                    ),
                                    onPressed: _busy
                                        ? null
                                        : () => _browseDir(_dirCtrl),
                                    child: const Text('Browse'),
                                  ),
                                  const SizedBox(width: 6),
                                  FilledButton(
                                    key: const Key('hf-dir-save-button'),
                                    style: AppButtonStyles.fieldFilled(context),
                                    onPressed: _busy ? null : _saveDownloadDir,
                                    child: const Text('Save'),
                                  ),
                                ],
                              ),
                            ],
                          ],
                        ),
                      ),
                      const SizedBox(height: AppSpacing.xl),
                      SettingsGroup(
                        title: 'Download Model',
                        trailing: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            if (_status != null &&
                                _status!.state != 'idle') ...[
                              StatusBadge(
                                label: _status!.state,
                                tone: switch (_status!.state) {
                                  'running' => AppTone.warning,
                                  'completed' => AppTone.success,
                                  'failed' => AppTone.destructive,
                                  _ => AppTone.neutral,
                                },
                              ),
                              const SizedBox(width: 8),
                            ],
                            if (_status != null)
                              Text(
                                _status!.binaryFound
                                    ? 'cli: ${_status!.binaryName ?? 'hf'}'
                                    : 'cli: not found',
                                style: AppTypography.monoStyle(
                                  12.0,
                                  color: colors.mutedForeground,
                                ),
                              ),
                          ],
                        ),
                        children: [
                          Padding(
                            padding: const EdgeInsets.all(14),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                if (_status != null &&
                                    !_status!.binaryFound) ...[
                                  Row(
                                    children: [
                                      Expanded(
                                        child: Text(
                                          'Install Hugging Face CLI with: uv tool install "huggingface_hub[cli]"',
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: AppTypography.monoStyle(
                                            12.0,
                                            color: colors.mutedForeground,
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 6),
                                      OutlinedButton(
                                        key: const Key(
                                          'hf-install-hint-copy-button',
                                        ),
                                        style: AppButtonStyles.compactOutlined(
                                          context,
                                        ),
                                        onPressed: () => unawaited(
                                          _copyText(
                                            'uv tool install "huggingface_hub[cli]"',
                                            'Copied uv tool install "huggingface_hub[cli]"',
                                          ),
                                        ),
                                        child: const Text('Copy'),
                                      ),
                                    ],
                                  ),
                                  const SizedBox(height: 8),
                                ],
                                Row(
                                  children: [
                                    Expanded(
                                      flex: 3,
                                      child: TextField(
                                        key: const Key(
                                          'hf-download-repo-input',
                                        ),
                                        controller: _repoCtrl,
                                        enabled: !running,
                                        style: AppTypography.monoStyle(
                                          13.0,
                                          color: colors.foreground,
                                        ),
                                        decoration: const InputDecoration(
                                          hintText: 'org/model-GGUF or huggingface.co URL',
                                        ),
                                      ),
                                    ),
                                    const SizedBox(width: 6),
                                    if (widget.adapter.inspectRepo != null) ...[
                                      OutlinedButton(
                                        key: const Key(
                                          'hf-inspect-repo-button',
                                        ),
                                        style: AppButtonStyles.fieldOutlined(
                                          context,
                                        ),
                                        onPressed:
                                            _busy || _inspecting || running
                                            ? null
                                            : _inspectRepo,
                                        child: Text(
                                          _inspecting
                                              ? 'Inspecting…'
                                              : 'Inspect',
                                        ),
                                      ),
                                      const SizedBox(width: 6),
                                    ],
                                    if (running)
                                      OutlinedButton(
                                        key: const Key(
                                          'hf-download-cancel-button',
                                        ),
                                        style: AppButtonStyles.fieldDestructive(
                                          context,
                                        ),
                                        onPressed: _busy
                                            ? null
                                            : _cancelDownload,
                                        child: const Text('Cancel'),
                                      )
                                    else
                                      FilledButton(
                                        key: const Key(
                                          'hf-download-start-button',
                                        ),
                                        style: AppButtonStyles.fieldFilled(
                                          context,
                                        ),
                                        onPressed: _busy
                                            ? null
                                            : _startDownload,
                                        child: const Text('Download'),
                                      ),
                                  ],
                                ),
                                const SizedBox(height: 8),
                                Row(
                                  children: [
                                    Expanded(
                                      child: TextField(
                                        key: const Key(
                                          'hf-download-include-input',
                                        ),
                                        controller: _includeCtrl,
                                        enabled: !running,
                                        style: AppTypography.monoStyle(
                                          12.5,
                                          color: colors.foreground,
                                        ),
                                        decoration: const InputDecoration(
                                          hintText: 'File filter globs (e.g. *Q4_K_M*.gguf, mmproj-*)',
                                        ),
                                      ),
                                    ),
                                    const SizedBox(width: 6),
                                    TextButton.icon(
                                      style: AppButtonStyles.compactText(
                                        context,
                                      ),
                                      onPressed: () => setState(
                                        () => _showDownloadOptions =
                                            !_showDownloadOptions,
                                      ),
                                      icon: ChevronIcon(
                                        direction: _showDownloadOptions
                                            ? ChevronDirection.up
                                            : ChevronDirection.down,
                                        size: 16,
                                      ),
                                      label: const Text('Options'),
                                    ),
                                  ],
                                ),
                                if (_inspection != null)
                                  _buildInspectionCard(
                                    colors,
                                    _inspection!,
                                    running,
                                  ),
                                if (_showDownloadOptions) ...[
                                  const SizedBox(height: 8),
                                  Row(
                                    children: [
                                      Expanded(
                                        child: TextField(
                                          key: const Key(
                                            'hf-download-revision-input',
                                          ),
                                          controller: _revisionCtrl,
                                          enabled: !running,
                                          style: AppTypography.monoStyle(
                                            12.5,
                                            color: colors.foreground,
                                          ),
                                          decoration: const InputDecoration(
                                            hintText: 'Revision (optional)',
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 6),
                                      Expanded(
                                        flex: 2,
                                        child: TextField(
                                          key: const Key(
                                            'hf-download-target-dir-input',
                                          ),
                                          controller: _targetDirCtrl,
                                          enabled: !running,
                                          style: AppTypography.monoStyle(
                                            12.5,
                                            color: colors.foreground,
                                          ),
                                          decoration: const InputDecoration(
                                            hintText: 'One-off target dir (blank = shared folder)',
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 6),
                                      OutlinedButton(
                                        style: AppButtonStyles.fieldOutlined(
                                          context,
                                        ),
                                        onPressed: _busy || running
                                            ? null
                                            : () => _browseDir(_targetDirCtrl),
                                        child: const Text('Browse'),
                                      ),
                                    ],
                                  ),
                                ],
                                if (_status != null &&
                                    (running ||
                                        (_status!.isCompleted &&
                                            _status!.progress != null))) ...[
                                  const SizedBox(height: 10),
                                  HfDownloadProgressBar(
                                    progress: _status!.progress,
                                    toneColor: _status!.isCompleted
                                        ? colors.success
                                        : colors.primary,
                                  ),
                                ],
                                if (_status != null &&
                                    _status!.recentLogs.isNotEmpty) ...[
                                  const SizedBox(height: 6),
                                  Align(
                                    alignment: Alignment.centerLeft,
                                    child: TextButton.icon(
                                      style: AppButtonStyles.compactText(
                                        context,
                                      ),
                                      onPressed: () => setState(
                                        () => _showLogs = !_showLogs,
                                      ),
                                      icon: ChevronIcon(
                                        direction: _showLogs
                                            ? ChevronDirection.up
                                            : ChevronDirection.down,
                                        size: 16,
                                      ),
                                      label: Text(
                                        _showLogs
                                            ? 'Hide logs (${_status!.recentLogs.length})'
                                            : 'Show logs (${_status!.recentLogs.length})',
                                      ),
                                    ),
                                  ),
                                  if (_showLogs)
                                    ResizableLogPanel(
                                      title: 'Download logs',
                                      lines: _status!.recentLogs,
                                      initialHeight: 240,
                                      minHeight: 140,
                                      maxHeight: 520,
                                    ),
                                ],
                              ],
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: AppSpacing.xl),
                      SettingsGroup(
                        title:
                            'Library (${visibleModels.length}${visibleModels.length != _library.models.length ? ' / ${_library.models.length}' : ''})',
                        trailing: !widget.showHeader
                            ? IconButton(
                                key: const Key('hf-models-refresh-button'),
                                tooltip: 'Refresh library',
                                constraints: const BoxConstraints.tightFor(
                                  width: 28,
                                  height: 28,
                                ),
                                padding: EdgeInsets.zero,
                                onPressed: _busy ? null : _loadAll,
                                icon: const Icon(Icons.refresh, size: 15),
                              )
                            : null,
                        children: [
                          if (_library.models.isNotEmpty)
                            Padding(
                              padding: const EdgeInsets.fromLTRB(14, 12, 14, 8),
                              child: Wrap(
                                spacing: 8,
                                runSpacing: 8,
                                crossAxisAlignment: WrapCrossAlignment.center,
                                children: [
                                  SizedBox(
                                    width: 260,
                                    child: SearchField(
                                      controller: _searchCtrl,
                                      hintText: 'Filter downloaded models…',
                                    ),
                                  ),
                                  for (final item in const [
                                    (_HfLibraryFilter.all, 'All'),
                                    (_HfLibraryFilter.gguf, 'GGUF'),
                                    (_HfLibraryFilter.mlx, 'MLX'),
                                    (
                                      _HfLibraryFilter.configured,
                                      'In llama.cpp',
                                    ),
                                  ])
                                    ChoiceChip(
                                      label: Text(
                                        item.$2,
                                        style: const TextStyle(fontSize: 12.0),
                                      ),
                                      selected: _filter == item.$1,
                                      onSelected: (_) =>
                                          setState(() => _filter = item.$1),
                                    ),
                                ],
                              ),
                            ),
                          if (visibleModels.isEmpty)
                            Padding(
                              padding: const EdgeInsets.all(AppSpacing.md),
                              child: Text(
                                _library.models.isEmpty
                                    ? 'No local models yet. Download a repository above or place GGUF files under local-models/.'
                                    : 'No models match the current filter.',
                                style: TextStyle(
                                  fontSize: 13.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            )
                          else
                            for (final model in visibleModels)
                              Padding(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 14,
                                  vertical: 12,
                                ),
                                child: Row(
                                  crossAxisAlignment: CrossAxisAlignment.center,
                                  children: [
                                    Expanded(
                                      child: Column(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          Wrap(
                                            spacing: 6,
                                            runSpacing: 4,
                                            crossAxisAlignment:
                                                WrapCrossAlignment.center,
                                            children: [
                                              Text(
                                                model.id,
                                                maxLines: 1,
                                                overflow: TextOverflow.ellipsis,
                                                style: AppTypography.monoStyle(
                                                  13.0,
                                                  color: colors.foreground,
                                                ),
                                              ),
                                              StatusBadge(
                                                label: model.isMlx
                                                    ? 'MLX'
                                                    : 'GGUF',
                                                tone: AppTone.neutral,
                                              ),
                                              StatusBadge(
                                                label: model.isLocalDir
                                                    ? 'local'
                                                    : 'cache',
                                                tone: AppTone.neutral,
                                              ),
                                              if (model.mmprojPath != null)
                                                const StatusBadge(
                                                  label: 'vision',
                                                  tone: AppTone.neutral,
                                                ),
                                              if (model.draftPath != null)
                                                const StatusBadge(
                                                  label: 'draft',
                                                  tone: AppTone.neutral,
                                                ),
                                              if (model.shards.isNotEmpty)
                                                StatusBadge(
                                                  label:
                                                      '${model.shards.length} shard',
                                                  tone: AppTone.neutral,
                                                ),
                                            ],
                                          ),
                                          const SizedBox(height: 3),
                                          Text(
                                            '${formatHfBytes(model.sizeBytes)} · ${model.repoId}',
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: AppTypography.monoStyle(
                                              11.5,
                                              color: colors.mutedForeground,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                    const SizedBox(width: 10),
                                    if (model.isMlx &&
                                        widget.adapter.startMlxServer != null)
                                      FilledButton(
                                        key: Key('hf-run-mlx-${model.id}'),
                                        style: AppButtonStyles.compactFilled(
                                          context,
                                        ),
                                        onPressed: _busy
                                            ? null
                                            : () => unawaited(_runInMlx(model)),
                                        child: const Text('Run in MLX'),
                                      )
                                    else if (!model.isMlx &&
                                        widget.adapter.addToLlamaCpp != null)
                                      _llamaPresetIds.contains(model.id)
                                          ? const StatusBadge(
                                              label: 'In llama.cpp',
                                              tone: AppTone.success,
                                            )
                                          : FilledButton(
                                              key: Key(
                                                'hf-add-llama-${model.id}',
                                              ),
                                              style:
                                                  AppButtonStyles.compactFilled(
                                                    context,
                                                  ),
                                              onPressed: _busy
                                                  ? null
                                                  : () => unawaited(
                                                      _addToLlamaCpp(model),
                                                    ),
                                              child: const Text(
                                                'Add to llama.cpp',
                                              ),
                                            ),
                                    const SizedBox(width: 4),
                                    PopupMenuButton<String>(
                                      tooltip: 'More actions',
                                      icon: const Icon(
                                        Icons.more_horiz,
                                        size: 16,
                                      ),
                                      onSelected: (action) {
                                        if (action == 'ollama') {
                                          unawaited(
                                            _copyText(
                                              model.ollamaRef,
                                              'Copied ${model.ollamaRef}',
                                            ),
                                          );
                                        } else if (action == 'path') {
                                          unawaited(
                                            _copyText(
                                              model.modelPath,
                                              'Copied path ${model.modelPath}',
                                            ),
                                          );
                                        } else if (action == 'delete') {
                                          unawaited(_deleteModel(model));
                                        }
                                      },
                                      itemBuilder: (context) => [
                                        if (!model.isMlx)
                                          const PopupMenuItem(
                                            value: 'ollama',
                                            child: Text('Copy Ollama ref'),
                                          ),
                                        const PopupMenuItem(
                                          value: 'path',
                                          child: Text('Copy path'),
                                        ),
                                        if (model.isLocalDir)
                                          const PopupMenuItem(
                                            value: 'delete',
                                            child: Text('Delete'),
                                          ),
                                      ],
                                    ),
                                  ],
                                ),
                              ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
            ],
          );
  }
}

class _HfStatPill extends StatelessWidget {
  const _HfStatPill({required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          label.toUpperCase(),
          style: TextStyle(
            fontSize: 10.5,
            fontWeight: FontWeight.w600,
            letterSpacing: 0.6,
            color: colors.mutedForeground,
          ),
        ),
        Text(
          value,
          style: AppTypography.monoStyle(13.5, color: colors.foreground),
        ),
      ],
    );
  }
}
