import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/agent_api_client.dart';
import '../../api/hub_api_client.dart';
import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_icons.dart';
import '../widgets/code_box.dart';
import '../widgets/confirm_dialog.dart';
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
    required this.profileLabel,
    required this.loadStatus,
    required this.startDownload,
    required this.cancelDownload,
    required this.loadLibrary,
    required this.setDownloadDir,
    required this.deleteModel,
    this.loadLlamaConfig,
    this.addToLlamaCpp,
    this.loadHubLlamaConfig,
    this.addToHubLlamaCpp,
    this.startMlxServer,
    this.onOpenDirectory,
  });

  factory HfModelsAdapter.shared(AgentApiClient agent, {HubApiClient? hub}) {
    return HfModelsAdapter(
      profileLabel: '',
      loadStatus: agent.fetchHfDownloadStatus,
      startDownload: agent.startHfDownload,
      cancelDownload: agent.cancelHfDownload,
      loadLibrary: agent.fetchHfModels,
      setDownloadDir: agent.setHfDownloadDir,
      deleteModel: agent.deleteHfModel,
      loadLlamaConfig: agent.fetchLlamaServerConfig,
      addToLlamaCpp: agent.upsertLlamaServerModel,
      loadHubLlamaConfig: hub?.fetchLlamaServerConfig,
      addToHubLlamaCpp: hub?.upsertLlamaServerModel,
      startMlxServer: (model) => agent.startMlxServer(model: model),
    );
  }

  factory HfModelsAdapter.agent(AgentApiClient client) {
    return HfModelsAdapter(
      profileLabel: 'Agent',
      loadStatus: client.fetchHfDownloadStatus,
      startDownload: client.startHfDownload,
      cancelDownload: client.cancelHfDownload,
      loadLibrary: client.fetchHfModels,
      setDownloadDir: client.setHfDownloadDir,
      deleteModel: client.deleteHfModel,
      loadLlamaConfig: client.fetchLlamaServerConfig,
      addToLlamaCpp: client.upsertLlamaServerModel,
      startMlxServer: (model) => client.startMlxServer(model: model),
    );
  }

  factory HfModelsAdapter.hub(HubApiClient client) {
    return HfModelsAdapter(
      profileLabel: 'Hub',
      loadStatus: client.fetchHfDownloadStatus,
      startDownload: client.startHfDownload,
      cancelDownload: client.cancelHfDownload,
      loadLibrary: client.fetchHfModels,
      setDownloadDir: client.setHfDownloadDir,
      deleteModel: client.deleteHfModel,
      loadLlamaConfig: client.fetchLlamaServerConfig,
      addToLlamaCpp: client.upsertLlamaServerModel,
      startMlxServer: (model) => client.startMlxServer(model: model),
    );
  }

  factory HfModelsAdapter.studio(StudioApiClient client) {
    return HfModelsAdapter(
      profileLabel: 'Studio',
      loadStatus: client.fetchHfDownloadStatus,
      startDownload: client.startHfDownload,
      cancelDownload: client.cancelHfDownload,
      loadLibrary: client.fetchHfModels,
      setDownloadDir: client.setHfDownloadDir,
      deleteModel: client.deleteHfModel,
      loadLlamaConfig: client.fetchLlamaServerConfig,
      addToLlamaCpp: client.upsertLlamaServerModel,
      startMlxServer: (model) => client.startMlxServer(model: model),
    );
  }

  final String profileLabel;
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
  final Future<LlamaServerConfig> Function()? loadHubLlamaConfig;
  final Future<LlamaServerConfig> Function(Map<String, dynamic> body)?
  addToHubLlamaCpp;
  final Future<MlxServerActionResult> Function(String? model)? startMlxServer;
  final Future<void> Function(String path)? onOpenDirectory;
}

class HfModelsDialog extends StatelessWidget {
  const HfModelsDialog({
    super.key,
    required this.adapter,
    this.daemonRunning = true,
    this.pickDirectory,
  });

  final HfModelsAdapter adapter;
  final bool daemonRunning;
  final PickDirectoryCallback? pickDirectory;

  @override
  Widget build(BuildContext context) {
    final title = adapter.profileLabel.isEmpty
        ? 'Hugging Face Models'
        : '${adapter.profileLabel} Hugging Face Models';
    return DialogShell(
      title: title,
      icon: Icons.downloading_outlined,
      maxWidth: 980,
      maxHeight: 700,
      footer: Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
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
      ),
    );
  }
}

class HfModelsPanel extends StatefulWidget {
  const HfModelsPanel({
    super.key,
    required this.adapter,
    this.daemonRunning = true,
    this.showHeader = true,
    this.pickDirectory,
  });

  final HfModelsAdapter adapter;
  final bool daemonRunning;
  final bool showHeader;
  final PickDirectoryCallback? pickDirectory;

  @override
  State<HfModelsPanel> createState() => _HfModelsPanelState();
}

class _HfModelsPanelState extends State<HfModelsPanel> {
  final TextEditingController _dirCtrl = TextEditingController();
  final TextEditingController _repoCtrl = TextEditingController();
  final TextEditingController _includeCtrl = TextEditingController();
  final TextEditingController _revisionCtrl = TextEditingController();
  final TextEditingController _targetDirCtrl = TextEditingController();

  HfDownloadStatus? _status;
  HfLibrarySnapshot _library = const HfLibrarySnapshot();
  Set<String> _llamaPresetIds = const <String>{};
  Set<String> _hubLlamaPresetIds = const <String>{};
  bool _loading = false;
  bool _busy = false;
  bool _showLogs = false;
  bool _refreshing = false;
  Timer? _pollTimer;
  String? _error;
  String? _notice;

  @override
  void initState() {
    super.initState();
    if (widget.daemonRunning) {
      unawaited(_loadAll());
    }
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _dirCtrl.dispose();
    _repoCtrl.dispose();
    _includeCtrl.dispose();
    _revisionCtrl.dispose();
    _targetDirCtrl.dispose();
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
      profile: widget.adapter.profileLabel.isEmpty
          ? 'shared'
          : widget.adapter.profileLabel.toLowerCase(),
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
      Set<String> hubLlamaIds = _hubLlamaPresetIds;
      final hubCfgLoader = widget.adapter.loadHubLlamaConfig;
      if (hubCfgLoader != null) {
        try {
          final cfg = await hubCfgLoader();
          hubLlamaIds = cfg.models.map((m) => m.id).toSet();
        } catch (_) {}
      }
      if (!mounted) return;
      setState(() {
        _applyStatus(status);
        _library = library;
        _llamaPresetIds = llamaIds;
        _hubLlamaPresetIds = hubLlamaIds;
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
        if (wasRunning && next.isCompleted) {
          _notice =
              'Downloaded ${next.repoId ?? 'model'} (${next.discoveredModels.length} ready).';
        } else if (wasRunning && next.isFailed && next.lastError != null) {
          _error = next.lastError;
        }
      });
      if (wasRunning && next.isCompleted) {
        final library = await widget.adapter.loadLibrary();
        if (mounted) {
          setState(() => _library = library);
        }
      }
    } catch (_) {
    } finally {
      _refreshing = false;
    }
  }

  Future<void> _saveDownloadDir() async {
    if (_busy) return;
    final raw = _dirCtrl.text.trim();
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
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
        _notice = raw.isEmpty
            ? 'Cleared Hugging Face directory override.'
            : 'Saved Hugging Face directory override.';
      });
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
      _notice = null;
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
        _notice =
            'Started ${next.repoId ?? repo}. You can close this dialog while it runs.';
      });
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
        _notice = 'Cancelled Hugging Face download.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _addToLlamaCpp(HfLocalModel model, {required bool isHub}) async {
    final cb = isHub
        ? widget.adapter.addToHubLlamaCpp
        : widget.adapter.addToLlamaCpp;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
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
        final ids = cfg.models.map((m) => m.id).toSet();
        if (isHub) {
          _hubLlamaPresetIds = ids;
          _notice = 'Added [${model.id}] to Hub llama-cpp models.ini.';
        } else {
          _llamaPresetIds = ids;
          final targetLabel = widget.adapter.addToHubLlamaCpp != null
              ? 'Agent llama-cpp'
              : 'llama-cpp';
          _notice = 'Added [${model.id}] to $targetLabel models.ini.';
        }
      });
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
      _notice = null;
    });
    try {
      await cb(model.modelPath);
      if (!mounted) return;
      setState(() => _notice = 'Started mlx_lm.server with ${model.id}.');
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
    setState(() {
      _error = null;
      _notice = notice;
    });
  }

  Future<void> _deleteModel(HfLocalModel model) async {
    if (_busy || !model.isLocalDir) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Delete local Hugging Face repo?',
      message:
          'Delete downloaded files for ${model.repoId} (selected: ${model.id}) from:\n${model.localDir}',
      confirmLabel: 'Delete',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final updated = await widget.adapter.deleteModel(model.repoId);
      if (!mounted) return;
      setState(() {
        _library = updated;
        _notice = 'Deleted ${model.repoId}.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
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
    final isShared = widget.adapter.profileLabel.isEmpty;
    final hasBothTargets =
        widget.adapter.addToLlamaCpp != null &&
        widget.adapter.addToHubLlamaCpp != null;
    final headerTitle = isShared
        ? 'Hugging Face Models'
        : '${widget.adapter.profileLabel} Hugging Face Models';
    final headerSubtitle = isShared
        ? 'Shared local model library for Agent and Hub. Download GGUF models once and use them with llama.cpp, Ollama, or custom providers.'
        : 'Download GGUF models once and discover them from llama.cpp, Ollama, and custom providers.';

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
                          title: headerTitle,
                          subtitle: headerSubtitle,
                          trailing: OutlinedButton.icon(
                            key: const Key('hf-models-refresh-button'),
                            onPressed: _busy ? null : _loadAll,
                            icon: const Icon(Icons.refresh, size: 14),
                            label: const Text('Refresh'),
                          ),
                        ),
                        const SizedBox(height: AppSpacing.xl),
                      ],
                      if (_notice != null) ...[
                        AppBanner(tone: AppTone.success, message: _notice!),
                        const SizedBox(height: 10),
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
                        title: 'Storage Directory',
                        children: [
                          Padding(
                            padding: const EdgeInsets.all(14),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                if (root != null && root.isNotEmpty) ...[
                                  Text(
                                    '$root (${formatHfRootSourceLabel(rootSource)})',
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: AppTypography.monoStyle(
                                      12.5,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                  const SizedBox(height: 8),
                                ],
                                Row(
                                  children: [
                                    Expanded(
                                      child: TextField(
                                        key: const Key('hf-dir-override-input'),
                                        controller: _dirCtrl,
                                        style: AppTypography.monoStyle(
                                          13.0,
                                          color: colors.foreground,
                                        ),
                                        decoration: const InputDecoration(
                                          hintText: 'Override HF download root (blank = HF_HOME / default)',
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
                                      style: AppButtonStyles.fieldFilled(
                                        context,
                                      ),
                                      onPressed: _busy
                                          ? null
                                          : _saveDownloadDir,
                                      child: const Text('Save'),
                                    ),
                                    if (root != null && root.isNotEmpty) ...[
                                      const SizedBox(width: 6),
                                      OutlinedButton(
                                        style: AppButtonStyles.fieldOutlined(
                                          context,
                                        ),
                                        onPressed: _busy
                                            ? null
                                            : () =>
                                                  unawaited(_openRootDir(root)),
                                        child: const Text('Open'),
                                      ),
                                    ],
                                  ],
                                ),
                              ],
                            ),
                          ),
                        ],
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
                                    Expanded(
                                      child: TextField(
                                        key: const Key(
                                          'hf-download-revision-input',
                                        ),
                                        controller: _revisionCtrl,
                                        enabled: !running,
                                        style: AppTypography.monoStyle(
                                          13.0,
                                          color: colors.foreground,
                                        ),
                                        decoration: const InputDecoration(
                                          hintText: 'revision (opt)',
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                                const SizedBox(height: 8),
                                TextField(
                                  key: const Key('hf-download-include-input'),
                                  controller: _includeCtrl,
                                  enabled: !running,
                                  style: AppTypography.monoStyle(
                                    13.0,
                                    color: colors.foreground,
                                  ),
                                  decoration: const InputDecoration(
                                    hintText: 'Include globs (e.g. *Q4_K_M*.gguf, mmproj-*)',
                                  ),
                                ),
                                const SizedBox(height: 8),
                                Row(
                                  children: [
                                    Expanded(
                                      child: TextField(
                                        key: const Key(
                                          'hf-download-target-dir-input',
                                        ),
                                        controller: _targetDirCtrl,
                                        enabled: !running,
                                        style: AppTypography.monoStyle(
                                          13.0,
                                          color: colors.foreground,
                                        ),
                                        decoration: const InputDecoration(
                                          hintText: 'One-off target dir override (blank = storage dir)',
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
                                    const SizedBox(width: 6),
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
                        title: 'Local Models (${_library.models.length})',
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
                        children: _library.models.isEmpty
                            ? [
                                Padding(
                                  padding: const EdgeInsets.all(AppSpacing.md),
                                  child: Text(
                                    'No local GGUF models discovered yet. Download a repository above or place GGUF files under local-models/.',
                                    style: TextStyle(
                                      fontSize: 13.5,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                ),
                              ]
                            : [
                                for (final model in _library.models)
                                  Padding(
                                    padding: const EdgeInsets.all(14),
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.stretch,
                                      children: [
                                        Row(
                                          children: [
                                            Expanded(
                                              child: Text(
                                                model.id,
                                                maxLines: 1,
                                                overflow: TextOverflow.ellipsis,
                                                style: AppTypography.monoStyle(
                                                  13.5,
                                                  color: colors.foreground,
                                                ),
                                              ),
                                            ),
                                            const SizedBox(width: 6),
                                            StatusBadge(
                                              label: model.isLocalDir
                                                  ? 'local'
                                                  : 'hub cache',
                                              tone: AppTone.neutral,
                                            ),
                                            if (model.isMlx) ...[
                                              const SizedBox(width: 4),
                                              const StatusBadge(
                                                label: 'mlx',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            if (model.mmprojPath != null) ...[
                                              const SizedBox(width: 4),
                                              const StatusBadge(
                                                label: 'vision',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            if (model.draftPath != null) ...[
                                              const SizedBox(width: 4),
                                              const StatusBadge(
                                                label: 'draft',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            if (model.shards.isNotEmpty) ...[
                                              const SizedBox(width: 4),
                                              StatusBadge(
                                                label:
                                                    '${model.shards.length} shard',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            const SizedBox(width: 6),
                                            Text(
                                              formatHfBytes(model.sizeBytes),
                                              style: AppTypography.monoStyle(
                                                12.0,
                                                color: colors.mutedForeground,
                                              ),
                                            ),
                                          ],
                                        ),
                                        const SizedBox(height: 4),
                                        Text(
                                          model.modelPath,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: AppTypography.monoStyle(
                                            12.0,
                                            color: colors.mutedForeground,
                                          ),
                                        ),
                                        const SizedBox(height: 8),
                                        Wrap(
                                          spacing: 6,
                                          runSpacing: 6,
                                          crossAxisAlignment:
                                              WrapCrossAlignment.center,
                                          children: [
                                            if (model.isMlx &&
                                                widget.adapter.startMlxServer !=
                                                    null)
                                              FilledButton(
                                                key: Key(
                                                  'hf-run-mlx-${model.id}',
                                                ),
                                                style:
                                                    AppButtonStyles.compactFilled(
                                                      context,
                                                    ),
                                                onPressed: _busy
                                                    ? null
                                                    : () => unawaited(
                                                        _runInMlx(model),
                                                      ),
                                                child: const Text('Run in MLX'),
                                              ),
                                            if (!model.isMlx &&
                                                widget.adapter.addToLlamaCpp !=
                                                    null)
                                              _llamaPresetIds.contains(model.id)
                                                  ? StatusBadge(
                                                      label: hasBothTargets
                                                          ? 'In Agent llama.cpp'
                                                          : 'In llama.cpp',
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
                                                              _addToLlamaCpp(
                                                                model,
                                                                isHub: false,
                                                              ),
                                                            ),
                                                      child: Text(
                                                        hasBothTargets
                                                            ? 'Add to Agent llama.cpp'
                                                            : 'Add to llama.cpp',
                                                      ),
                                                    ),
                                            if (!model.isMlx &&
                                                widget
                                                        .adapter
                                                        .addToHubLlamaCpp !=
                                                    null)
                                              _hubLlamaPresetIds.contains(
                                                    model.id,
                                                  )
                                                  ? const StatusBadge(
                                                      label: 'In Hub llama.cpp',
                                                      tone: AppTone.success,
                                                    )
                                                  : OutlinedButton(
                                                      key: Key(
                                                        'hf-add-hub-llama-${model.id}',
                                                      ),
                                                      style:
                                                          AppButtonStyles.compactOutlined(
                                                            context,
                                                          ),
                                                      onPressed: _busy
                                                          ? null
                                                          : () => unawaited(
                                                              _addToLlamaCpp(
                                                                model,
                                                                isHub: true,
                                                              ),
                                                            ),
                                                      child: const Text(
                                                        'Add to Hub llama.cpp',
                                                      ),
                                                    ),
                                            if (!model.isMlx)
                                              OutlinedButton(
                                                key: Key(
                                                  'hf-copy-ollama-${model.id}',
                                                ),
                                                style:
                                                    AppButtonStyles.compactOutlined(
                                                      context,
                                                    ),
                                                onPressed: () => unawaited(
                                                  _copyText(
                                                    model.ollamaRef,
                                                    'Copied ${model.ollamaRef} (run: ollama run ${model.ollamaRef})',
                                                  ),
                                                ),
                                                child: const Text(
                                                  'Copy Ollama ref',
                                                ),
                                              ),
                                            OutlinedButton(
                                              key: Key(
                                                'hf-copy-path-${model.id}',
                                              ),
                                              style:
                                                  AppButtonStyles.compactOutlined(
                                                    context,
                                                  ),
                                              onPressed: () => unawaited(
                                                _copyText(
                                                  model.modelPath,
                                                  'Copied path ${model.modelPath}',
                                                ),
                                              ),
                                              child: const Text('Copy path'),
                                            ),
                                            if (model.isLocalDir)
                                              IconButton(
                                                key: Key(
                                                  'hf-delete-${model.id}',
                                                ),
                                                tooltip: 'Delete local repo',
                                                constraints:
                                                    const BoxConstraints.tightFor(
                                                      width: 26,
                                                      height: 26,
                                                    ),
                                                padding: EdgeInsets.zero,
                                                onPressed: _busy
                                                    ? null
                                                    : () => unawaited(
                                                        _deleteModel(model),
                                                      ),
                                                icon: Icon(
                                                  Icons.delete_outline,
                                                  size: 15,
                                                  color: colors.destructiveText,
                                                ),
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
