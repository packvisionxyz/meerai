import 'package:material_ui/material_ui.dart';

import '../daemon/daemon_controller.dart';
import '../plugins/plugin_manager.dart';
import '../theme/app_theme.dart';
import 'widgets/app_banner.dart';
import 'widgets/code_box.dart';
import 'widgets/confirm_dialog.dart';
import 'widgets/copy_button.dart';
import 'widgets/key_value_row.dart';
import 'widgets/page_body.dart';
import 'widgets/resizable_pane.dart';
import 'widgets/search_field.dart';
import 'widgets/settings_group.dart';
import 'widgets/stat_strip.dart';
import 'widgets/tap_surface.dart';

class StatusLogsTab extends StatefulWidget {
  const StatusLogsTab({
    super.key,
    required this.controller,
    this.pluginManager,
  });

  final DaemonController controller;
  final DesktopPluginManager? pluginManager;

  @override
  State<StatusLogsTab> createState() => _StatusLogsTabState();
}

class _StatusLogsTabState extends State<StatusLogsTab> {
  static const String _logHeightKey = 'logs.daemon';
  static const double _defaultLogHeight = 440;
  static const double _minLogHeight = 240;
  static const double _maxLogHeight = 900;

  final ScrollController _scrollController = ScrollController();
  final TextEditingController _filterController = TextEditingController();
  bool _autoScroll = true;
  bool _wrapLines = true;
  bool _draggingHandle = false;
  bool _hoverHandle = false;
  double? _logHeight;
  bool _loadedHeight = false;
  String _lastLogSignature = '';

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_loadedHeight) {
      _loadedHeight = true;
      _logHeight =
          (PaneSizeScope.maybeOf(context)?.read(
                    _logHeightKey,
                    _defaultLogHeight,
                  ) ??
                  _defaultLogHeight)
              .clamp(_minLogHeight, _maxLogHeight);
    }
  }

  @override
  void dispose() {
    _filterController.dispose();
    _scrollController.dispose();
    super.dispose();
  }

  double get _currentLogHeight =>
      (_logHeight ?? _defaultLogHeight).clamp(_minLogHeight, _maxLogHeight);

  void _applyLogHeight(double next) {
    final clamped = next.clamp(_minLogHeight, _maxLogHeight);
    PaneSizeScope.maybeOf(context)?.write(_logHeightKey, clamped);
    if (_logHeight != clamped) {
      setState(() => _logHeight = clamped);
    }
  }

  String _formatDaemonStatus(DaemonStatus status) {
    return switch (status) {
      DaemonStatus.stopped => 'Stopped',
      DaemonStatus.starting => 'Starting…',
      DaemonStatus.running => 'Running',
      DaemonStatus.runningNeedsAttention => 'Needs attention',
      DaemonStatus.error => 'Error',
    };
  }

  String _logSignature(List<String> logs) {
    if (logs.isEmpty) return '0';
    final tailStart = logs.length > 3 ? logs.length - 3 : 0;
    return '${logs.length}|${logs.first}|${logs.sublist(tailStart).join('\u0000')}';
  }

  Future<void> _confirmStopExternal() async {
    final controller = widget.controller;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Stop external server?',
      message:
          'Stop the external meerai server running on port ${controller.activePort} (PID ${controller.activePid ?? "?"}).',
      confirmLabel: 'Stop External Server',
    );
    if (!confirmed || !mounted) return;
    await controller.stopExternalServer();
  }

  AppTone _statusTone(DaemonStatus status) {
    return switch (status) {
      DaemonStatus.stopped => AppTone.neutral,
      DaemonStatus.starting => AppTone.info,
      DaemonStatus.running => AppTone.success,
      DaemonStatus.runningNeedsAttention => AppTone.warning,
      DaemonStatus.error => AppTone.destructive,
    };
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final colors = AppColors.of(context);
    final info = controller.statusInfo;
    final allLogs = controller.logs;
    final filterQuery = _filterController.text.trim().toLowerCase();
    final logs = filterQuery.isEmpty
        ? allLogs
        : allLogs
              .where((line) => line.toLowerCase().contains(filterQuery))
              .toList(growable: false);

    final signature = _logSignature(logs);
    if (_autoScroll && signature != _lastLogSignature) {
      _lastLogSignature = signature;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _scrollController.hasClients) {
          _scrollController.jumpTo(_scrollController.position.maxScrollExtent);
        }
      });
    } else if (logs.isEmpty) {
      _lastLogSignature = '0';
    }

    return PageBody(
      maxWidth: AppLayout.settingsContentMaxWidth,
      children: [
        const SettingsPageHeader(
          title: 'Status & Logs',
          subtitle:
              'Daemon runtime telemetry, vault status, and live server output.',
        ),
        const SizedBox(height: AppSpacing.xl),
        if (controller.status == DaemonStatus.error &&
            controller.lastError != null) ...[
          AppBanner(
            tone: AppTone.destructive,
            message: controller.lastError!,
            selectable: true,
            trailing: FilledButton(
              onPressed: controller.startServer,
              child: const Text('Retry Start'),
            ),
          ),
          const SizedBox(height: AppSpacing.sm),
        ],
        if (controller.ownership == DaemonOwnership.external) ...[
          AppBanner(
            tone: AppTone.info,
            icon: Icons.link,
            message:
                'Attached to an external meerai server started outside the tray app (PID ${controller.activePid ?? "?"}, port ${controller.activePort}).',
            trailing: OutlinedButton(
              onPressed: _confirmStopExternal,
              child: const Text('Stop External Server'),
            ),
          ),
          const SizedBox(height: AppSpacing.sm),
        ],
        StatStrip(
          items: [
            StatItem(
              label: 'Status',
              value: _formatDaemonStatus(controller.status),
              tone: _statusTone(controller.status),
            ),
            StatItem(
              label: 'Port',
              value: ':${controller.activePort}',
              tone: controller.isRunning ? AppTone.success : AppTone.neutral,
            ),
            StatItem(
              label: 'PID',
              value: '${controller.activePid ?? "n/a"}',
              tone: AppTone.info,
            ),
            StatItem(
              label: 'Pending Hub',
              value: controller.pendingHubCount.toString(),
              tone: controller.pendingHubCount > 0
                  ? AppTone.warning
                  : AppTone.neutral,
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Runtime Details',
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(
                horizontal: AppSpacing.lg,
                vertical: 2,
              ),
              child: Column(
                children: [
                  KeyValueRow(
                    label: 'Version',
                    value: info?.version ?? 'n/a',
                    monospace: true,
                    showDivider: true,
                  ),
                  KeyValueRow(
                    label: 'Workspace',
                    value:
                        info?.workspaceRoot ??
                        controller.config.defaultWorkspace ??
                        'n/a',
                    monospace: true,
                    showDivider: true,
                  ),
                  KeyValueRow(
                    label: 'Config directory',
                    value: info?.configDir ?? controller.paths.configDir,
                    monospace: true,
                    showDivider: true,
                  ),
                  KeyValueRow(
                    label: 'Agent / Hub data',
                    value:
                        '${info?.agentDataDir ?? controller.paths.dataDir}  |  ${info?.hubDataDir ?? controller.paths.hubDataDir}',
                    monospace: true,
                    showDivider: true,
                  ),
                  KeyValueRow(
                    label: 'Vault state (Agent / Hub)',
                    value:
                        '${info?.agentVaultMode ?? "unknown"} / ${info?.hubVaultMode ?? "unknown"}',
                  ),
                ],
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Daemon Logs',
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 12, 12, 0),
              child: Wrap(
                spacing: AppSpacing.sm,
                runSpacing: AppSpacing.sm,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  OutlinedButton.icon(
                    onPressed: controller.openLogsFolder,
                    icon: const Icon(Icons.folder_outlined, size: 15),
                    label: const Text('Open Logs Folder'),
                  ),
                  CopyButton(
                    text: (() {
                      final base = controller.buildDiagnosticsText();
                      final pluginLines =
                          widget.pluginManager?.buildEnabledDiagnostics() ??
                          const <String>[];
                      return pluginLines.isEmpty
                          ? base
                          : '$base\n${pluginLines.join('\n')}';
                    })(),
                    compactLabel: 'Copy Diagnostics',
                    height: AppControlSize.toolbar,
                    iconSize: 14,
                  ),
                  TextButton(
                    onPressed: () {
                      _lastLogSignature = '0';
                      controller.clearLogsView();
                    },
                    child: const Text('Clear View'),
                  ),
                  SizedBox(
                    width: 210,
                    child: SearchField(
                      fieldKey: const Key('status-logs-filter-input'),
                      controller: _filterController,
                      compact: true,
                      height: AppControlSize.toolbar,
                      hintText: 'Filter logs…',
                      onChanged: (_) => setState(() {}),
                    ),
                  ),
                  TextButton.icon(
                    onPressed: () => setState(() => _wrapLines = !_wrapLines),
                    icon: Icon(
                      _wrapLines ? Icons.wrap_text : Icons.notes,
                      size: 15,
                    ),
                    label: Text(_wrapLines ? 'Wrap' : 'No wrap'),
                  ),
                  TapSurface(
                    borderRadius: AppRadii.radiusMd,
                    onTap: () => setState(() => _autoScroll = !_autoScroll),
                    child: Container(
                      height: AppControlSize.toolbar,
                      padding: const EdgeInsets.symmetric(horizontal: 8),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          SizedBox(
                            width: 18,
                            height: 18,
                            child: Checkbox(
                              materialTapTargetSize:
                                  MaterialTapTargetSize.shrinkWrap,
                              visualDensity: VisualDensity.compact,
                              value: _autoScroll,
                              onChanged: (v) =>
                                  setState(() => _autoScroll = v ?? true),
                            ),
                          ),
                          const SizedBox(width: 6),
                          Text(
                            'Auto-scroll',
                            style: TextStyle(
                              fontSize: 13.5,
                              height: 1.0,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                  OutlinedButton.icon(
                    onPressed: () => showLogViewerDialog(
                      context,
                      title: 'Daemon Logs',
                      listenable: controller,
                      linesBuilder: () => controller.logs,
                      emptyText: 'No daemon logs captured yet.',
                      initialFilter: _filterController.text,
                      initialWrapLines: _wrapLines,
                    ),
                    icon: const Icon(Icons.open_in_full, size: 14),
                    label: const Text('Expand'),
                  ),
                ],
              ),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 12, 12, 4),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  SizedBox(
                    height: _currentLogHeight,
                    child: LogBox(
                      lines: logs,
                      scrollController: _scrollController,
                      wrapLines: _wrapLines,
                      emptyText: 'No daemon logs captured yet.',
                    ),
                  ),
                  MouseRegion(
                    cursor: SystemMouseCursors.resizeRow,
                    onEnter: (_) => setState(() => _hoverHandle = true),
                    onExit: (_) => setState(() => _hoverHandle = false),
                    child: GestureDetector(
                      behavior: HitTestBehavior.opaque,
                      onVerticalDragStart: (_) =>
                          setState(() => _draggingHandle = true),
                      onVerticalDragUpdate: (details) =>
                          _applyLogHeight(_currentLogHeight + details.delta.dy),
                      onVerticalDragEnd: (_) =>
                          setState(() => _draggingHandle = false),
                      onVerticalDragCancel: () =>
                          setState(() => _draggingHandle = false),
                      child: SizedBox(
                        height: 12,
                        child: Center(
                          child: AnimatedContainer(
                            duration: const Duration(milliseconds: 120),
                            width: 36,
                            height: 3,
                            decoration: BoxDecoration(
                              color: _draggingHandle || _hoverHandle
                                  ? colors.activeAccent.withValues(alpha: 0.7)
                                  : colors.border,
                              borderRadius: AppRadii.radiusFull,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ],
    );
  }
}
