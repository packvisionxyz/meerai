import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/code_box.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/status_badge.dart';
import 'hf_models_panel.dart';
import 'local_model_runtime.dart';

export 'llama_models_ini.dart';
export 'llama_server_config_dialog.dart';

String _formatCacheSourceLabel(String? source) =>
    formatCacheSourceLabel(source);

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
    this.expanded = false,
    this.initialShowLogs = false,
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
  final bool expanded;
  final bool initialShowLogs;

  @override
  State<LlamaServerControlsCard> createState() =>
      _LlamaServerControlsCardState();
}

class _LlamaServerControlsCardState extends State<LlamaServerControlsCard> {
  bool _showLogs = false;
  bool _userCollapsedFailure = false;
  bool _cacheBusy = false;
  String? _cacheNotice;
  String? _cacheError;
  Timer? _pollTimer;

  @override
  void initState() {
    super.initState();
    _showLogs = widget.initialShowLogs || widget.status?.state == 'failed';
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
        s != null && !s.binaryFound ? 'llama-server not found' : 'Stopped',
        AppTone.neutral,
      ),
    };
    final logsLabel = logs.isNotEmpty ? 'Logs (${logs.length})' : 'Logs';
    final logPanel = ResizableLogPanel(
      title: 'Server logs',
      lines: logs,
      expanded: widget.expanded,
      initialHeight: 320,
      minHeight: 180,
      maxHeight: 720,
      persistenceKey: 'logs.llama_server',
      onRefresh: widget.onRefresh,
      busy: widget.busy,
      showFilter: true,
      emptyText: state == 'running_external'
          ? 'Server is running externally; logs are in its own terminal.'
          : 'No logs captured yet.',
    );

    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusMd,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (!widget.expanded)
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
                      width: AppControlSize.compact,
                      height: AppControlSize.compact,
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
                    icon: const Icon(
                      Icons.cleaning_services_outlined,
                      size: 14,
                    ),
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
            const SizedBox(height: 10),
            if (widget.expanded) Expanded(child: logPanel) else logPanel,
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
