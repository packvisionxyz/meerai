import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import '../widgets/app_banner.dart';
import '../widgets/code_box.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/shells.dart';
import '../widgets/status_badge.dart';
import 'context_window_parser.dart';
import 'hf_models_panel.dart';
import 'local_model_runtime.dart';

String _formatCacheSourceLabel(String? source) => formatCacheSourceLabel(source);

Future<void> _defaultOpenLocalDirectory(String dirPath) =>
    openLocalDirectory(dirPath);

class LlamaServerControlsCard extends StatefulWidget {
  const LlamaServerControlsCard({
    super.key,
    required this.status,
    required this.busy,
    this.onStart,
    this.onStop,
    this.onOpenConfig,
    this.onRefresh,
    this.onOpenCacheDir,
    this.onCleanCache,
    this.onOpenHfModels,
  });

  final LlamaServerStatus? status;
  final bool busy;
  final VoidCallback? onStart;
  final VoidCallback? onStop;
  final VoidCallback? onOpenConfig;
  final VoidCallback? onRefresh;
  final Future<void> Function(String path)? onOpenCacheDir;
  final Future<LlamaCacheCleanupResult> Function()? onCleanCache;
  final VoidCallback? onOpenHfModels;

  @override
  State<LlamaServerControlsCard> createState() =>
      _LlamaServerControlsCardState();
}

class _LlamaServerControlsCardState extends State<LlamaServerControlsCard> {
  bool _showLogs = false;
  bool _userCollapsedFailure = false;
  bool _copied = false;
  bool _cacheBusy = false;
  String? _cacheNotice;
  String? _cacheError;
  Timer? _pollTimer;
  Timer? _copiedTimer;
  final ScrollController _logScrollCtrl = ScrollController();
  String _lastLogSignature = '';

  @override
  void initState() {
    super.initState();
    if (widget.status?.state == 'failed') {
      _showLogs = true;
    }
    _syncPollTimer();
  }

  @override
  void didUpdateWidget(covariant LlamaServerControlsCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    final oldState = oldWidget.status?.state;
    final newState = widget.status?.state;
    if (newState != 'failed') {
      _userCollapsedFailure = false;
    } else if (oldState != 'failed' && !_userCollapsedFailure) {
      _showLogs = true;
    }
    _syncPollTimer();
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _copiedTimer?.cancel();
    _logScrollCtrl.dispose();
    super.dispose();
  }

  bool get _shouldPoll {
    final state = widget.status?.state;
    return _showLogs &&
        widget.onRefresh != null &&
        (state == 'starting' || state == 'running_managed');
  }

  void _syncPollTimer() {
    if (_shouldPoll) {
      _pollTimer ??= Timer.periodic(const Duration(seconds: 2), (_) {
        widget.onRefresh?.call();
      });
    } else {
      _pollTimer?.cancel();
      _pollTimer = null;
    }
  }

  void _toggleLogs() {
    setState(() {
      _showLogs = !_showLogs;
      if (!_showLogs && widget.status?.state == 'failed') {
        _userCollapsedFailure = true;
      }
    });
    if (_showLogs) {
      widget.onRefresh?.call();
    }
    _syncPollTimer();
  }

  Future<void> _copyLogs(List<String> logs) async {
    await Clipboard.setData(ClipboardData(text: logs.join('\n')));
    if (!mounted) return;
    _copiedTimer?.cancel();
    setState(() => _copied = true);
    _copiedTimer = Timer(const Duration(seconds: 2), () {
      if (mounted) setState(() => _copied = false);
    });
  }

  Future<void> _openCacheDir(String path) async {
    setState(() {
      _cacheError = null;
      _cacheNotice = null;
    });
    try {
      final cb = widget.onOpenCacheDir ?? _defaultOpenLocalDirectory;
      await cb(path);
    } catch (err) {
      if (!mounted) return;
      setState(() => _cacheError = err.toString());
    }
  }

  Future<void> _confirmAndCleanCache(String path) async {
    final cb = widget.onCleanCache;
    if (cb == null || _cacheBusy) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Clean cached llama.cpp models?',
      message:
          'Delete cached model files, partial downloads, and lock folders in:\n$path\n\nUnrelated files are kept.',
      confirmLabel: 'Clean cache',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _cacheBusy = true;
      _cacheError = null;
      _cacheNotice = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _cacheNotice = res.removedEntries == 0
            ? 'Cache is already empty.'
            : 'Removed ${res.removedEntries} item${res.removedEntries == 1 ? '' : 's'} (${formatHfBytes(res.freedBytes)}).';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _cacheError = err.toString());
    } finally {
      if (mounted) setState(() => _cacheBusy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final s = widget.status;
    final state = s?.state ?? 'stopped';
    final logs = s?.recentLogs ?? const <String>[];
    final logSignature = '${logs.length}:${logs.isEmpty ? '' : logs.last}';
    if (_showLogs && logs.isNotEmpty && logSignature != _lastLogSignature) {
      _lastLogSignature = logSignature;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _logScrollCtrl.hasClients) {
          _logScrollCtrl.jumpTo(_logScrollCtrl.position.maxScrollExtent);
        }
      });
    } else if (!_showLogs || logs.isEmpty) {
      _lastLogSignature = '';
    }
    final (label, tone) = switch (state) {
      'running_managed' => (
        s?.pid != null
            ? 'Running (managed · pid ${s!.pid})'
            : 'Running (managed)',
        AppTone.success,
      ),
      'running_external' => ('Running (external)', AppTone.success),
      'starting' => ('Starting…', AppTone.warning),
      'failed' => ('Failed', AppTone.destructive),
      _ => (
        s != null && !s.binaryFound
            ? 'llama-server not found'
            : 'Stopped',
        AppTone.neutral,
      ),
    };
    final logsLabel = logs.isNotEmpty ? 'Logs (${logs.length})' : 'Logs';

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: 8,
            runSpacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Text(
                'llama-server',
                style: AppTypography.controlLabel(colors.foreground),
              ),
              StatusBadge(label: label, tone: tone),
              if (widget.onRefresh != null)
                IconButton(
                  tooltip: 'Refresh llama-server status',
                  constraints: const BoxConstraints.tightFor(
                    width: 28,
                    height: 28,
                  ),
                  padding: EdgeInsets.zero,
                  onPressed: widget.busy ? null : widget.onRefresh,
                  icon: const Icon(Icons.refresh, size: 15),
                ),
              if (widget.onOpenConfig != null)
                OutlinedButton(
                  key: const Key('llama-server-config-button'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: widget.busy ? null : widget.onOpenConfig,
                  child: const Text('models.ini'),
                ),
              if (widget.onOpenHfModels != null)
                OutlinedButton(
                  key: const Key('llama-server-open-hf-button'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: widget.busy ? null : widget.onOpenHfModels,
                  child: const Text('Hugging Face'),
                ),
              OutlinedButton(
                key: const Key('llama-server-logs-button'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _toggleLogs,
                child: Text(logsLabel),
              ),
              if (s?.isManaged == true && widget.onStop != null)
                OutlinedButton(
                  key: const Key('llama-server-stop-button'),
                  style: AppButtonStyles.compactDestructive(context),
                  onPressed: widget.busy
                      ? null
                      : () => _confirmAndStop(context, s),
                  child: const Text('Stop'),
                )
              else if (s?.isRunning != true && widget.onStart != null)
                FilledButton(
                  key: const Key('llama-server-start-button'),
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: widget.busy ? null : widget.onStart,
                  child: const Text('Start'),
                ),
            ],
          ),
          if (s?.lastError != null && s!.lastError!.isNotEmpty) ...[
            const SizedBox(height: 6),
            Text(
              s.lastError!,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(fontSize: 13.0, color: colors.destructiveText),
            ),
          ],
          if (s?.configPath != null && s!.configPath!.isNotEmpty) ...[
            const SizedBox(height: 4),
            Text(
              s.configPath!,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: AppTypography.monoStyle(
                12.5,
                color: colors.mutedForeground,
              ),
            ),
          ],
          if (s?.cacheDir != null && s!.cacheDir!.isNotEmpty) ...[
            const SizedBox(height: 2),
            Row(
              children: [
                Expanded(
                  child: Text(
                    'Cache: ${s.cacheDir!} (${_formatCacheSourceLabel(s.cacheSource)})',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
                IconButton(
                  key: const Key('llama-server-open-cache-button'),
                  tooltip: 'Open cache folder',
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                  onPressed: () => unawaited(_openCacheDir(s.cacheDir!)),
                  icon: const Icon(Icons.folder_open_outlined, size: 14),
                ),
                if (widget.onCleanCache != null)
                  IconButton(
                    key: const Key('llama-server-clean-cache-button'),
                    tooltip: 'Clean cached models',
                    constraints: const BoxConstraints.tightFor(
                      width: 24,
                      height: 24,
                    ),
                    padding: EdgeInsets.zero,
                    onPressed: _cacheBusy || widget.busy
                        ? null
                        : () => unawaited(_confirmAndCleanCache(s.cacheDir!)),
                    icon: const Icon(Icons.cleaning_services_outlined, size: 14),
                  ),
              ],
            ),
          ],
          if (_cacheError != null) ...[
            const SizedBox(height: 4),
            Text(
              _cacheError!,
              style: TextStyle(fontSize: 12.5, color: colors.destructiveText),
            ),
          ],
          if (_cacheNotice != null) ...[
            const SizedBox(height: 4),
            Text(
              _cacheNotice!,
              style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
            ),
          ],
          if (_showLogs) ...[
            const SizedBox(height: 8),
            Row(
              children: [
                Text(
                  'Server logs',
                  style: AppTypography.controlLabel(colors.mutedForeground),
                ),
                const SizedBox(width: 6),
                Text(
                  '(${logs.length})',
                  style: AppTypography.monoStyle(
                    12.0,
                    color: colors.mutedForeground,
                  ),
                ),
                const Spacer(),
                if (logs.isNotEmpty)
                  TextButton.icon(
                    onPressed: () => unawaited(_copyLogs(logs)),
                    icon: Icon(
                      _copied ? Icons.check : Icons.copy,
                      size: 13,
                    ),
                    label: Text(_copied ? 'Copied' : 'Copy'),
                  ),
                if (widget.onRefresh != null)
                  IconButton(
                    tooltip: 'Refresh logs',
                    constraints: const BoxConstraints.tightFor(
                      width: 26,
                      height: 26,
                    ),
                    padding: EdgeInsets.zero,
                    onPressed: widget.busy ? null : widget.onRefresh,
                    icon: const Icon(Icons.refresh, size: 14),
                  ),
              ],
            ),
            const SizedBox(height: 4),
            RepaintBoundary(
              child: SizedBox(
                height: 180,
                child: LogBox(
                  lines: logs,
                  scrollController: _logScrollCtrl,
                  padding: const EdgeInsets.all(8),
                  emptyText: state == 'running_external'
                      ? 'Server is running externally; logs are in its own terminal.'
                      : 'No logs captured yet.',
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Future<void> _confirmAndStop(
    BuildContext context,
    LlamaServerStatus? status,
  ) async {
    final pidNote = status?.pid != null ? ' (pid ${status!.pid})' : '';
    final confirmed = await showConfirmDialog(
      context,
      title: 'Stop managed llama-server?',
      message:
          'Stop the managed llama-server process$pidNote? Active requests will fail.',
      confirmLabel: 'Stop',
    );
    if (confirmed) widget.onStop?.call();
  }
}

String removeLlamaIniSection(String content, String sectionId) {
  final target = sectionId.trim();
  if (target.isEmpty) return content;
  final lines = content.split('\n');
  final kept = <String>[];
  var skipping = false;
  for (final raw in lines) {
    final trimmed = raw.trim();
    if (trimmed.startsWith('[') && trimmed.endsWith(']')) {
      final header = trimmed.substring(1, trimmed.length - 1).trim();
      skipping = header == target;
      if (skipping) continue;
    }
    if (!skipping) {
      kept.add(raw);
    }
  }
  final cleaned = <String>[];
  for (final line in kept) {
    if (line.trim().isEmpty) {
      if (cleaned.isEmpty || cleaned.last.trim().isEmpty) continue;
    }
    cleaned.add(line);
  }
  while (cleaned.isNotEmpty && cleaned.last.trim().isEmpty) {
    cleaned.removeLast();
  }
  if (cleaned.isEmpty) {
    return '[*]\n';
  }
  return '${cleaned.join('\n')}\n';
}

class LlamaServerConfigDialog extends StatefulWidget {
  const LlamaServerConfigDialog({
    super.key,
    required this.loadConfig,
    required this.onSaveConfig,
    required this.onUpsertModel,
    this.onRemoveModel,
    this.activeModel,
    this.onSelectModel,
    this.recentLogs = const [],
    this.initialStatus,
    this.onSaveCacheDir,
    this.onCleanCache,
    this.onOpenCacheDir,
    this.onStatusUpdated,
    this.loadHfModels,
    this.onOpenHfModels,
    this.onConfigReloaded,
    this.pickDirectory,
  });

  final Future<LlamaServerConfig> Function() loadConfig;
  final Future<LlamaServerConfig> Function(String content) onSaveConfig;
  final Future<LlamaServerConfig> Function(Map<String, dynamic> body)
  onUpsertModel;
  final Future<LlamaServerConfig> Function(String modelId)? onRemoveModel;
  final String? activeModel;
  final Future<void> Function(String modelId)? onSelectModel;
  final List<String> recentLogs;
  final LlamaServerStatus? initialStatus;
  final Future<LlamaServerStatus> Function(String? cacheDir)? onSaveCacheDir;
  final Future<LlamaCacheCleanupResult> Function()? onCleanCache;
  final Future<void> Function(String path)? onOpenCacheDir;
  final ValueChanged<LlamaServerStatus>? onStatusUpdated;
  final Future<HfLibrarySnapshot> Function()? loadHfModels;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onConfigReloaded;
  final PickDirectoryCallback? pickDirectory;

  @override
  State<LlamaServerConfigDialog> createState() =>
      _LlamaServerConfigDialogState();
}

class _LlamaServerConfigDialogState extends State<LlamaServerConfigDialog> {
  final TextEditingController _iniCtrl = TextEditingController();
  final TextEditingController _cacheCtrl = TextEditingController();
  final TextEditingController _modelIdCtrl = TextEditingController();
  final TextEditingController _modelPathCtrl = TextEditingController();
  final TextEditingController _hfRepoCtrl = TextEditingController();
  final TextEditingController _mmprojCtrl = TextEditingController();
  final TextEditingController _ctxCtrl = TextEditingController();
  final TextEditingController _imgTokensCtrl = TextEditingController();
  final TextEditingController _tempCtrl = TextEditingController();
  final TextEditingController _topPCtrl = TextEditingController();
  final TextEditingController _topKCtrl = TextEditingController();

  LlamaServerStatus? _status;
  HfLibrarySnapshot _hfLibrary = const HfLibrarySnapshot();
  bool _loadOnStartup = false;
  bool _showHfDiscover = false;
  String _path = '';
  String _lastLoadedIni = '';
  List<LlamaServerPresetModel> _presets = const [];
  bool _loading = true;
  bool _busy = false;
  String? _error;
  String? _notice;

  @override
  void initState() {
    super.initState();
    _status = widget.initialStatus;
    _cacheCtrl.text = widget.initialStatus?.cacheDirOverride ?? '';
    unawaited(_load());
    if (widget.loadHfModels != null) {
      unawaited(_refreshHfModels());
    }
  }

  @override
  void dispose() {
    _iniCtrl.dispose();
    _cacheCtrl.dispose();
    _modelIdCtrl.dispose();
    _modelPathCtrl.dispose();
    _hfRepoCtrl.dispose();
    _mmprojCtrl.dispose();
    _ctxCtrl.dispose();
    _imgTokensCtrl.dispose();
    _tempCtrl.dispose();
    _topPCtrl.dispose();
    _topKCtrl.dispose();
    super.dispose();
  }

  String _restartSuffix() => _status?.isManaged == true
      ? ' Restart llama-server to apply updated presets.'
      : '';

  Future<void> _refreshHfModels() async {
    final cb = widget.loadHfModels;
    if (cb == null) return;
    try {
      final lib = await cb();
      if (!mounted) return;
      setState(() => _hfLibrary = lib);
    } catch (_) {}
  }

  Future<void> _addHfModelPreset(HfLocalModel model) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final cfg = await widget.onUpsertModel({
        'id': model.id,
        'model': model.modelPath,
        if (model.draftPath != null) 'modelDraft': model.draftPath,
        if (model.shards.isNotEmpty) 'shard': model.shards.join(','),
        if (model.mmprojPath != null) 'mmproj': model.mmprojPath,
      });
      if (!mounted) return;
      setState(() {
        _path = cfg.path;
        _lastLoadedIni = cfg.content;
        _iniCtrl.text = cfg.content;
        _presets = cfg.models;
        _notice = 'Added [${model.id}] to models.ini.${_restartSuffix()}';
      });
      widget.onConfigReloaded?.call();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _browseCacheDir() async {
    final picker = resolvePickDirectory(widget.pickDirectory);
    final current = _cacheCtrl.text.trim();
    final initial = current.isNotEmpty ? current : _status?.cacheDir;
    final picked = await picker(initialDirectory: initial);
    if (picked == null || picked.isEmpty || !mounted) return;
    setState(() => _cacheCtrl.text = picked);
  }

  Future<void> _saveCacheDir() async {
    final cb = widget.onSaveCacheDir;
    if (cb == null || _busy) return;
    final raw = _cacheCtrl.text.trim();
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final updated = await cb(raw.isEmpty ? null : raw);
      if (!mounted) return;
      _status = updated;
      _cacheCtrl.text = updated.cacheDirOverride ?? '';
      widget.onStatusUpdated?.call(updated);
      final restartHint = updated.isManaged
          ? ' Restart llama-server to apply.'
          : '';
      setState(
        () => _notice = raw.isEmpty
            ? 'Cleared LLAMA_CACHE override.$restartHint'
            : 'Saved LLAMA_CACHE override.$restartHint',
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _openCacheDir() async {
    final dir = _status?.cacheDir;
    if (dir == null || dir.isEmpty) return;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      final cb = widget.onOpenCacheDir ?? _defaultOpenLocalDirectory;
      await cb(dir);
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  Future<void> _cleanCacheDir() async {
    final cb = widget.onCleanCache;
    final dir = _status?.cacheDir ?? '';
    if (cb == null || _busy) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Clean cached llama.cpp models?',
      message:
          'Delete cached model files, partial downloads, and lock folders in:\n$dir\n\nUnrelated files are kept.',
      confirmLabel: 'Clean cache',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _notice = res.removedEntries == 0
            ? 'Cache is already empty.'
            : 'Removed ${res.removedEntries} item${res.removedEntries == 1 ? '' : 's'} (${formatHfBytes(res.freedBytes)}).';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _load() async {
    try {
      final cfg = await widget.loadConfig();
      if (!mounted) return;
      _path = cfg.path;
      _lastLoadedIni = cfg.content;
      _iniCtrl.text = cfg.content;
      _presets = cfg.models;
      setState(() => _loading = false);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  Future<void> _reloadConfigIfClean() async {
    try {
      final cfg = await widget.loadConfig();
      if (!mounted) return;
      final isClean = _iniCtrl.text == _lastLoadedIni;
      setState(() {
        _path = cfg.path;
        _presets = cfg.models;
        if (isClean) {
          _lastLoadedIni = cfg.content;
          _iniCtrl.text = cfg.content;
        }
      });
    } catch (_) {}
  }

  Future<void> _openHfModels() async {
    final cb = widget.onOpenHfModels;
    if (cb == null) return;
    await cb();
    if (!mounted) return;
    await _refreshHfModels();
    await _reloadConfigIfClean();
  }

  Future<void> _saveRaw() async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final cfg = await widget.onSaveConfig(_iniCtrl.text);
      if (!mounted) return;
      _path = cfg.path;
      _lastLoadedIni = cfg.content;
      _iniCtrl.text = cfg.content;
      _presets = cfg.models;
      setState(() => _notice = 'Saved models.ini.${_restartSuffix()}');
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _upsertPreset() async {
    if (_busy) return;
    final id = _modelIdCtrl.text.trim();
    if (id.isEmpty) {
      setState(() => _error = 'Model id is required.');
      return;
    }
    final ctx = parseContextWindowInput(_ctxCtrl.text);
    if (!ctx.isOk) {
      setState(() => _error = ctx.error);
      return;
    }
    final modelPath = _modelPathCtrl.text.trim();
    final hfRepo = _hfRepoCtrl.text.trim();
    final mmproj = _mmprojCtrl.text.trim();
    final imgRaw = _imgTokensCtrl.text.trim();
    final imgTokens = imgRaw.isEmpty ? null : int.tryParse(imgRaw);
    final tempRaw = _tempCtrl.text.trim();
    final temp = tempRaw.isEmpty ? null : double.tryParse(tempRaw);
    final topPRaw = _topPCtrl.text.trim();
    final topP = topPRaw.isEmpty ? null : double.tryParse(topPRaw);
    final topKRaw = _topKCtrl.text.trim();
    final topK = topKRaw.isEmpty ? null : int.tryParse(topKRaw);

    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final cfg = await widget.onUpsertModel({
        'id': id,
        if (modelPath.isNotEmpty) 'model': modelPath,
        if (hfRepo.isNotEmpty) 'hfRepo': hfRepo,
        if (mmproj.isNotEmpty) 'mmproj': mmproj,
        if (_loadOnStartup) 'loadOnStartup': true,
        'ctxSize': ?ctx.value,
        'imageMaxTokens': ?imgTokens,
        'temp': ?temp,
        'topP': ?topP,
        'topK': ?topK,
      });
      if (!mounted) return;
      _path = cfg.path;
      _lastLoadedIni = cfg.content;
      _iniCtrl.text = cfg.content;
      _presets = cfg.models;
      setState(
        () => _notice = 'Updated [$id] in models.ini.${_restartSuffix()}',
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  void _editPreset(LlamaServerPresetModel preset) {
    setState(() {
      _modelIdCtrl.text = preset.id;
      _modelPathCtrl.text = preset.model ?? '';
      _hfRepoCtrl.text = preset.hfRepo ?? '';
      _mmprojCtrl.text = preset.mmproj ?? '';
      _loadOnStartup = preset.loadOnStartup == true;
      _ctxCtrl.text = preset.ctxSize?.toString() ?? '';
      _imgTokensCtrl.text = preset.imageMaxTokens?.toString() ?? '';
      _tempCtrl.text = preset.temp?.toString() ?? '';
      _topPCtrl.text = preset.topP?.toString() ?? '';
      _topKCtrl.text = preset.topK?.toString() ?? '';
      _error = null;
      _notice = 'Loaded [${preset.id}] into the preset form.';
    });
  }

  Future<void> _removePreset(String id) async {
    if (_busy) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove models.ini preset?',
      message: 'Remove [$id] from models.ini? Downloaded model files are kept.',
      confirmLabel: 'Remove',
    );
    if (!confirmed || !mounted) return;

    final removeCb = widget.onRemoveModel;
    if (removeCb == null) {
      _iniCtrl.text = removeLlamaIniSection(_iniCtrl.text, id);
      await _saveRaw();
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final cfg = await removeCb(id);
      if (!mounted) return;
      setState(() {
        _path = cfg.path;
        _lastLoadedIni = cfg.content;
        _iniCtrl.text = cfg.content;
        _presets = cfg.models;
        _notice = 'Removed [$id] from models.ini.${_restartSuffix()}';
      });
      widget.onConfigReloaded?.call();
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
    final presetIds = _presets.map((p) => p.id).toSet();
    return DialogShell(
      title: 'llama-server models.ini',
      icon: Icons.tune,
      maxWidth: 820,
      maxHeight: 760,
      footer: Row(
        children: [
          if (_path.isNotEmpty)
            Expanded(
              child: Text(
                _path,
                overflow: TextOverflow.ellipsis,
                style: AppTypography.monoStyle(
                  12.5,
                  color: colors.mutedForeground,
                ),
              ),
            )
          else
            const Spacer(),
          const SizedBox(width: 8),
          OutlinedButton(
            key: const Key('llama-server-dialog-close-button'),
            onPressed: _busy ? null : () => Navigator.of(context).pop(),
            child: const Text('Close'),
          ),
          const SizedBox(width: 8),
          FilledButton(
            onPressed: _busy || _loading ? null : _saveRaw,
            child: const Text('Save INI'),
          ),
        ],
      ),
      child: _loading
          ? const Center(child: CircularProgressIndicator())
          : Padding(
              padding: const EdgeInsets.all(16),
              child: LayoutBuilder(
                builder: (context, constraints) {
                  final available = constraints.maxHeight;
                  final minEditorHeight = available >= 340
                      ? 140.0
                      : (available * 0.35).floorToDouble();
                  final maxTopHeight =
                      (available - minEditorHeight - AppSpacing.sm)
                          .clamp(0.0, available)
                          .floorToDouble();
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      ConstrainedBox(
                        constraints: BoxConstraints(maxHeight: maxTopHeight),
                        child: SingleChildScrollView(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              if (_error != null) ...[
                                AppBanner(
                                  tone: AppTone.destructive,
                                  message: _error!,
                                ),
                                const SizedBox(height: 8),
                              ],
                              if (_notice != null) ...[
                                AppBanner(
                                  tone: AppTone.success,
                                  message: _notice!,
                                ),
                                const SizedBox(height: 8),
                              ],
                              if (_status != null ||
                                  widget.onSaveCacheDir != null) ...[
                                Text(
                                  'Model cache (LLAMA_CACHE)',
                                  style: AppTypography.controlLabel(
                                    colors.mutedForeground,
                                  ),
                                ),
                                const SizedBox(height: 4),
                                if (_status?.cacheDir != null &&
                                    _status!.cacheDir!.isNotEmpty) ...[
                                  Text(
                                    '${_status!.cacheDir!} (${_formatCacheSourceLabel(_status!.cacheSource)})',
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: AppTypography.monoStyle(
                                      12.5,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                  const SizedBox(height: 6),
                                ],
                                Row(
                                  children: [
                                    if (widget.onSaveCacheDir != null) ...[
                                      Expanded(
                                        child: TextField(
                                          key: const Key(
                                            'llama-server-cache-override-input',
                                          ),
                                          controller: _cacheCtrl,
                                          style: AppTypography.monoStyle(
                                            13.0,
                                            color: colors.foreground,
                                          ),
                                          decoration: const InputDecoration(
                                            hintText:
                                                'Override LLAMA_CACHE path (blank = inherit env/default)',
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 6),
                                      OutlinedButton(
                                        onPressed: _busy
                                            ? null
                                            : _browseCacheDir,
                                        child: const Text('Browse'),
                                      ),
                                      const SizedBox(width: 6),
                                      OutlinedButton(
                                        key: const Key(
                                          'llama-server-cache-save-button',
                                        ),
                                        onPressed: _busy ? null : _saveCacheDir,
                                        child: const Text('Save'),
                                      ),
                                    ],
                                    if (_status?.cacheDir != null &&
                                        _status!.cacheDir!.isNotEmpty) ...[
                                      const SizedBox(width: 6),
                                      OutlinedButton(
                                        key: const Key(
                                          'llama-server-dialog-open-cache-button',
                                        ),
                                        onPressed: _busy ? null : _openCacheDir,
                                        child: const Text('Open'),
                                      ),
                                    ],
                                    if (widget.onCleanCache != null) ...[
                                      const SizedBox(width: 6),
                                      OutlinedButton(
                                        key: const Key(
                                          'llama-server-dialog-clean-cache-button',
                                        ),
                                        style:
                                            AppButtonStyles.compactDestructive(
                                              context,
                                            ),
                                        onPressed: _busy
                                            ? null
                                            : _cleanCacheDir,
                                        child: const Text('Clean'),
                                      ),
                                    ],
                                  ],
                                ),
                                const SizedBox(height: 12),
                              ],
                              if (widget.loadHfModels != null ||
                                  widget.onOpenHfModels != null) ...[
                                Row(
                                  children: [
                                    Expanded(
                                      child: Text(
                                        'Discover Hugging Face models (${_hfLibrary.models.length})',
                                        overflow: TextOverflow.ellipsis,
                                        style: AppTypography.controlLabel(
                                          colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                    const SizedBox(width: 8),
                                    if (widget.loadHfModels != null)
                                      OutlinedButton(
                                        key: const Key(
                                          'llama-hf-discover-toggle-button',
                                        ),
                                        style: AppButtonStyles.compactOutlined(
                                          context,
                                        ),
                                        onPressed: () => setState(
                                          () => _showHfDiscover =
                                              !_showHfDiscover,
                                        ),
                                        child: Text(
                                          _showHfDiscover
                                              ? 'Hide'
                                              : 'Discover local',
                                        ),
                                      ),
                                    if (widget.onOpenHfModels != null) ...[
                                      const SizedBox(width: 6),
                                      OutlinedButton(
                                        key: const Key(
                                          'llama-dialog-open-hf-button',
                                        ),
                                        style: AppButtonStyles.compactOutlined(
                                          context,
                                        ),
                                        onPressed: () =>
                                            unawaited(_openHfModels()),
                                        child: const Text('Open Hugging Face'),
                                      ),
                                    ],
                                  ],
                                ),
                                if (_showHfDiscover) ...[
                                  const SizedBox(height: 6),
                                  if (_hfLibrary.models.isEmpty)
                                    Text(
                                      'No local GGUF models found. Open Hugging Face to download models.',
                                      style: TextStyle(
                                        fontSize: 13.0,
                                        color: colors.mutedForeground,
                                      ),
                                    )
                                  else
                                    for (final model in _hfLibrary.models)
                                      Container(
                                        margin: const EdgeInsets.only(bottom: 4),
                                        padding: const EdgeInsets.symmetric(
                                          horizontal: 10,
                                          vertical: 6,
                                        ),
                                        decoration: BoxDecoration(
                                          color: colors.card,
                                          borderRadius: AppRadii.radiusMd,
                                          border: Border.all(
                                            color: colors.border,
                                          ),
                                        ),
                                        child: Row(
                                          children: [
                                            Expanded(
                                              child: Text(
                                                model.id,
                                                maxLines: 1,
                                                overflow: TextOverflow.ellipsis,
                                                style:
                                                    AppTypography.monoStyle(
                                                      13.0,
                                                      color: colors.foreground,
                                                    ),
                                              ),
                                            ),
                                            const SizedBox(width: 6),
                                            Text(
                                              formatHfBytes(model.sizeBytes),
                                              style: AppTypography.monoStyle(
                                                12.0,
                                                color: colors.mutedForeground,
                                              ),
                                            ),
                                            const SizedBox(width: 6),
                                            presetIds.contains(model.id)
                                                ? const StatusBadge(
                                                    label: 'In models.ini',
                                                    tone: AppTone.success,
                                                  )
                                                : FilledButton(
                                                    key: Key(
                                                      'llama-discover-add-${model.id}',
                                                    ),
                                                    style:
                                                        AppButtonStyles.compactFilled(
                                                          context,
                                                        ),
                                                    onPressed: _busy
                                                        ? null
                                                        : () => unawaited(
                                                            _addHfModelPreset(
                                                              model,
                                                            ),
                                                          ),
                                                    child: const Text(
                                                      '+ Add to models.ini',
                                                    ),
                                                  ),
                                          ],
                                        ),
                                      ),
                                ],
                                const SizedBox(height: 12),
                              ],
                              Row(
                                children: [
                                  Text(
                                    'Configured models (${_presets.length})',
                                    style: AppTypography.controlLabel(
                                      colors.mutedForeground,
                                    ),
                                  ),
                                  const SizedBox(width: 8),
                                  Flexible(
                                    child: Text(
                                      'models.ini supports multiple [model-id] sections inheriting [*] defaults.',
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        fontSize: 12.5,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                              const SizedBox(height: 6),
                              if (_presets.isEmpty)
                                Text(
                                  'No [model] sections yet. Discover from Hugging Face or add a preset below.',
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    color: colors.mutedForeground,
                                  ),
                                )
                              else
                                Column(
                                  crossAxisAlignment:
                                      CrossAxisAlignment.stretch,
                                  children: [
                                    for (final preset in _presets)
                                      Container(
                                        margin: const EdgeInsets.only(bottom: 4),
                                        padding: const EdgeInsets.symmetric(
                                          horizontal: 10,
                                          vertical: 6,
                                        ),
                                        decoration: BoxDecoration(
                                          color: colors.card,
                                          borderRadius: AppRadii.radiusMd,
                                          border: Border.all(
                                            color:
                                                widget.activeModel == preset.id
                                                ? colors.primary
                                                : colors.border,
                                          ),
                                        ),
                                        child: Row(
                                          children: [
                                            if (widget.activeModel ==
                                                preset.id) ...[
                                              Icon(
                                                Icons.check,
                                                size: 13,
                                                color: colors.success,
                                              ),
                                              const SizedBox(width: 6),
                                            ],
                                            Expanded(
                                              child: Text(
                                                preset.id,
                                                maxLines: 1,
                                                overflow: TextOverflow.ellipsis,
                                                style:
                                                    AppTypography.monoStyle(
                                                      13.0,
                                                      color: colors.foreground,
                                                    ),
                                              ),
                                            ),
                                            if (preset.model != null &&
                                                preset.model!.isNotEmpty) ...[
                                              const SizedBox(width: 6),
                                              const StatusBadge(
                                                label: 'local',
                                                tone: AppTone.neutral,
                                              ),
                                            ] else if (preset.hfRepo != null &&
                                                preset.hfRepo!.isNotEmpty) ...[
                                              const SizedBox(width: 6),
                                              const StatusBadge(
                                                label: 'hf-repo',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            if (preset.loadOnStartup ==
                                                true) ...[
                                              const SizedBox(width: 4),
                                              const StatusBadge(
                                                label: 'startup',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            if (preset.ctxSize != null) ...[
                                              const SizedBox(width: 4),
                                              StatusBadge(
                                                label:
                                                    '${(preset.ctxSize! / 1000).round()}k',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            if (preset.mmproj != null ||
                                                preset.imageMaxTokens !=
                                                    null) ...[
                                              const SizedBox(width: 4),
                                              const StatusBadge(
                                                label: 'vision',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            if (preset.modelDraft != null &&
                                                preset
                                                    .modelDraft!
                                                    .isNotEmpty) ...[
                                              const SizedBox(width: 4),
                                              const StatusBadge(
                                                label: 'draft',
                                                tone: AppTone.neutral,
                                              ),
                                            ],
                                            const SizedBox(width: 6),
                                            OutlinedButton(
                                              key: Key(
                                                'llama-preset-edit-${preset.id}',
                                              ),
                                              style:
                                                  AppButtonStyles.compactOutlined(
                                                    context,
                                                  ),
                                              onPressed: _busy
                                                  ? null
                                                  : () => _editPreset(preset),
                                              child: const Text('Edit'),
                                            ),
                                            if (widget.onSelectModel !=
                                                null) ...[
                                              const SizedBox(width: 6),
                                              FilledButton(
                                                key: Key(
                                                  'llama-preset-use-${preset.id}',
                                                ),
                                                style:
                                                    AppButtonStyles.compactFilled(
                                                      context,
                                                    ),
                                                onPressed: _busy
                                                    ? null
                                                    : () => unawaited(
                                                        widget.onSelectModel!(
                                                          preset.id,
                                                        ),
                                                      ),
                                                child: const Text('Use'),
                                              ),
                                            ],
                                            const SizedBox(width: 4),
                                            IconButton(
                                              key: Key(
                                                'llama-preset-remove-${preset.id}',
                                              ),
                                              tooltip: 'Remove preset',
                                              constraints:
                                                  const BoxConstraints.tightFor(
                                                    width: 26,
                                                    height: 26,
                                                  ),
                                              padding: EdgeInsets.zero,
                                              onPressed: _busy
                                                  ? null
                                                  : () => unawaited(
                                                      _removePreset(preset.id),
                                                    ),
                                              icon: Icon(
                                                Icons.delete_outline,
                                                size: 15,
                                                color: colors.destructiveText,
                                              ),
                                            ),
                                          ],
                                        ),
                                      ),
                                  ],
                                ),
                              const SizedBox(height: 12),
                              Text(
                                'Add or update model preset',
                                style: AppTypography.controlLabel(
                                  colors.mutedForeground,
                                ),
                              ),
                              const SizedBox(height: 6),
                              Row(
                                children: [
                                  Expanded(
                                    flex: 3,
                                    child: TextField(
                                      controller: _modelIdCtrl,
                                      style: AppTypography.monoStyle(
                                        13.0,
                                        color: colors.foreground,
                                      ),
                                      decoration: const InputDecoration(
                                        hintText: 'org/model-GGUF:Q4_K_M',
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  Expanded(
                                    child: TextField(
                                      controller: _ctxCtrl,
                                      decoration: const InputDecoration(
                                        hintText: 'ctx-size',
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  Expanded(
                                    child: TextField(
                                      controller: _imgTokensCtrl,
                                      decoration: const InputDecoration(
                                        hintText: 'img-max',
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                              const SizedBox(height: 6),
                              Row(
                                children: [
                                  Expanded(
                                    child: TextField(
                                      controller: _modelPathCtrl,
                                      style: AppTypography.monoStyle(
                                        13.0,
                                        color: colors.foreground,
                                      ),
                                      decoration: const InputDecoration(
                                        hintText: 'model path (optional)',
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  Expanded(
                                    child: TextField(
                                      controller: _hfRepoCtrl,
                                      style: AppTypography.monoStyle(
                                        13.0,
                                        color: colors.foreground,
                                      ),
                                      decoration: const InputDecoration(
                                        hintText: 'hf-repo (optional)',
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                              const SizedBox(height: 6),
                              Row(
                                children: [
                                  Expanded(
                                    child: TextField(
                                      controller: _mmprojCtrl,
                                      style: AppTypography.monoStyle(
                                        13.0,
                                        color: colors.foreground,
                                      ),
                                      decoration: const InputDecoration(
                                        hintText: 'mmproj path (optional)',
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  Checkbox(
                                    value: _loadOnStartup,
                                    onChanged: (val) => setState(
                                      () => _loadOnStartup = val ?? false,
                                    ),
                                  ),
                                  const Text(
                                    'Load on startup',
                                    style: TextStyle(fontSize: 13.0),
                                  ),
                                ],
                              ),
                              const SizedBox(height: 6),
                              Row(
                                children: [
                                  Expanded(
                                    child: TextField(
                                      controller: _tempCtrl,
                                      decoration: const InputDecoration(
                                        hintText: 'temp',
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  Expanded(
                                    child: TextField(
                                      controller: _topPCtrl,
                                      decoration: const InputDecoration(
                                        hintText: 'top-p',
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 6),
                                  Expanded(
                                    child: TextField(
                                      controller: _topKCtrl,
                                      decoration: const InputDecoration(
                                        hintText: 'top-k',
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 8),
                                  OutlinedButton(
                                    onPressed: _busy ? null : _upsertPreset,
                                    child: const Text('Upsert'),
                                  ),
                                ],
                              ),
                              if (widget.recentLogs.isNotEmpty) ...[
                                const SizedBox(height: 10),
                                Text(
                                  'Recent server logs',
                                  style: AppTypography.controlLabel(
                                    colors.mutedForeground,
                                  ),
                                ),
                                const SizedBox(height: 4),
                                RepaintBoundary(
                                  child: SizedBox(
                                    height: 92,
                                    child: LogBox(
                                      lines: widget.recentLogs,
                                      padding: const EdgeInsets.all(8),
                                    ),
                                  ),
                                ),
                              ],
                            ],
                          ),
                        ),
                      ),
                      const SizedBox(height: AppSpacing.sm),
                      Expanded(
                        child: TextField(
                          controller: _iniCtrl,
                          maxLines: null,
                          expands: true,
                          textAlignVertical: TextAlignVertical.top,
                          style: AppTypography.monoStyle(
                            13.5,
                            color: colors.foreground,
                          ),
                          decoration: const InputDecoration(
                            hintText: '[*]\nngl = 99\n',
                          ),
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
