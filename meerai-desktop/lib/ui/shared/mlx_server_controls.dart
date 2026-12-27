import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/code_box.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/status_badge.dart';

const String mlxInstallHint = 'uv tool install mlx-lm';

class MlxServerControlsCard extends StatefulWidget {
  const MlxServerControlsCard({
    super.key,
    required this.status,
    required this.busy,
    this.onStart,
    this.onStop,
    this.onRefresh,
    this.onOpenHfModels,
    this.expanded = false,
    this.initialShowLogs = false,
  });

  final MlxServerStatus? status;
  final bool busy;
  final Future<void> Function(String? model)? onStart;
  final VoidCallback? onStop;
  final VoidCallback? onRefresh;
  final VoidCallback? onOpenHfModels;
  final bool expanded;
  final bool initialShowLogs;

  @override
  State<MlxServerControlsCard> createState() => _MlxServerControlsCardState();
}

class _MlxServerControlsCardState extends State<MlxServerControlsCard> {
  final TextEditingController _modelCtrl = TextEditingController();
  bool _showLogs = false;
  bool _userCollapsedFailure = false;
  bool _copiedInstall = false;
  Timer? _pollTimer;
  Timer? _copiedInstallTimer;

  @override
  void initState() {
    super.initState();
    _showLogs = widget.initialShowLogs || widget.status?.state == 'failed';
    _syncPollTimer();
  }

  @override
  void didUpdateWidget(covariant MlxServerControlsCard oldWidget) {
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
    _copiedInstallTimer?.cancel();
    _modelCtrl.dispose();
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

  Future<void> _copyInstallHint() async {
    await Clipboard.setData(const ClipboardData(text: mlxInstallHint));
    if (!mounted) return;
    _copiedInstallTimer?.cancel();
    setState(() => _copiedInstall = true);
    _copiedInstallTimer = Timer(const Duration(seconds: 2), () {
      if (mounted) setState(() => _copiedInstall = false);
    });
  }

  Future<void> _confirmAndStop(BuildContext context, MlxServerStatus? s) async {
    final pidPart = s?.pid != null ? ' (pid ${s!.pid})' : '';
    final confirmed = await showConfirmDialog(
      context,
      title: 'Stop managed mlx_lm.server?',
      message:
          'Stop the managed mlx_lm.server process$pidPart? Active requests will fail.',
      confirmLabel: 'Stop',
    );
    if (confirmed && mounted) {
      widget.onStop?.call();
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
        s != null && !s.binaryFound ? 'mlx_lm.server not found' : 'Stopped',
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
      persistenceKey: 'logs.mlx_server',
      onRefresh: widget.onRefresh,
      busy: widget.busy,
      showFilter: true,
      emptyText: state == 'running_external'
          ? 'Server is running externally; logs are in its own terminal.'
          : 'No mlx_lm.server logs yet.',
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
                  'mlx_lm.server',
                  style: AppTypography.controlLabel(colors.foreground),
                ),
                StatusBadge(label: label, tone: tone),
                if (s?.model != null && s!.model!.isNotEmpty)
                  StatusBadge(label: s.model!, tone: AppTone.neutral),
                if (widget.onRefresh != null)
                  IconButton(
                    tooltip: 'Refresh mlx_lm.server status',
                    constraints: const BoxConstraints.tightFor(
                      width: AppControlSize.compact,
                      height: AppControlSize.compact,
                    ),
                    padding: EdgeInsets.zero,
                    onPressed: widget.busy ? null : widget.onRefresh,
                    icon: const Icon(Icons.refresh, size: 15),
                  ),
                if (widget.onOpenHfModels != null)
                  OutlinedButton(
                    key: const Key('mlx-server-open-hf-button'),
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: widget.busy ? null : widget.onOpenHfModels,
                    child: const Text('Hugging Face'),
                  ),
                OutlinedButton(
                  key: const Key('mlx-server-logs-button'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: _toggleLogs,
                  child: Text(logsLabel),
                ),
                if (s?.isManaged == true && widget.onStop != null)
                  OutlinedButton(
                    key: const Key('mlx-server-stop-button'),
                    style: AppButtonStyles.compactDestructive(context),
                    onPressed: widget.busy
                        ? null
                        : () => _confirmAndStop(context, s),
                    child: const Text('Stop'),
                  ),
              ],
            ),
          if (s != null && !s.binaryFound) ...[
            const SizedBox(height: 6),
            Row(
              children: [
                Expanded(
                  child: Text(
                    'Install with: $mlxInstallHint',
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
                  key: const Key('mlx-install-hint-copy-button'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => unawaited(_copyInstallHint()),
                  child: Text(_copiedInstall ? 'Copied' : 'Copy'),
                ),
              ],
            ),
          ],
          if (widget.onStart != null && s?.isExternal != true) ...[
            const SizedBox(height: 8),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    key: const Key('mlx-server-model-input'),
                    controller: _modelCtrl,
                    enabled: !widget.busy,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.foreground,
                    ),
                    decoration: const InputDecoration(
                      hintText: 'Model id or local path (optional, e.g. mlx-community/Qwen3-8B-4bit)',
                    ),
                  ),
                ),
                const SizedBox(width: 6),
                FilledButton(
                  key: const Key('mlx-server-start-button'),
                  style: AppButtonStyles.fieldFilled(context),
                  onPressed: widget.busy || s?.binaryFound == false
                      ? null
                      : () {
                          final raw = _modelCtrl.text.trim();
                          unawaited(widget.onStart!(raw.isEmpty ? null : raw));
                        },
                  child: Text(s?.isManaged == true ? 'Restart' : 'Start'),
                ),
              ],
            ),
          ],
          if (s?.lastError != null && s!.lastError!.isNotEmpty) ...[
            const SizedBox(height: 6),
            Text(
              s.lastError!,
              maxLines: 3,
              overflow: TextOverflow.ellipsis,
              style: AppTypography.monoStyle(12.0, color: colors.destructive),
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
}
