import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../daemon/daemon_controller.dart';
import '../plugins/plugin_manager.dart';
import '../theme/meerai_theme.dart';
import 'widgets/meerai_banner.dart';
import 'widgets/meerai_card.dart';
import 'widgets/meerai_code_box.dart';
import 'widgets/meerai_key_value_row.dart';
import 'widgets/meerai_page_body.dart';
import 'widgets/meerai_section_header.dart';
import 'widgets/meerai_stat_strip.dart';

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
  final ScrollController _scrollController = ScrollController();
  bool _autoScroll = true;
  int _lastLineCount = 0;

  @override
  void dispose() {
    _scrollController.dispose();
    super.dispose();
  }

  MeeraiTone _statusTone(DaemonStatus status) {
    return switch (status) {
      DaemonStatus.stopped => MeeraiTone.neutral,
      DaemonStatus.starting => MeeraiTone.info,
      DaemonStatus.running => MeeraiTone.success,
      DaemonStatus.runningNeedsAttention => MeeraiTone.warning,
      DaemonStatus.error => MeeraiTone.destructive,
    };
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final colors = MeeraiColors.of(context);
    final info = controller.statusInfo;
    final logs = controller.logs;

    if (_autoScroll && logs.length != _lastLineCount) {
      _lastLineCount = logs.length;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (_scrollController.hasClients) {
          _scrollController.jumpTo(_scrollController.position.maxScrollExtent);
        }
      });
    }

    return MeeraiPageFrame(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const MeeraiSectionHeader(
            title: 'Status & Logs',
            description:
                'Daemon runtime telemetry, vault status, and live server output.',
            icon: Icons.article_outlined,
          ),
          const SizedBox(height: MeeraiSpacing.lg),
          if (controller.status == DaemonStatus.error &&
              controller.lastError != null) ...[
            MeeraiBanner(
              tone: MeeraiTone.destructive,
              message: controller.lastError!,
              selectable: true,
              trailing: FilledButton(
                onPressed: controller.startServer,
                child: const Text('Retry Start'),
              ),
            ),
            const SizedBox(height: MeeraiSpacing.md),
          ],
          if (controller.ownership == DaemonOwnership.external) ...[
            MeeraiBanner(
              tone: MeeraiTone.info,
              icon: Icons.link,
              message:
                  'Attached to an external meerai server started outside the tray app (PID ${controller.activePid ?? "?"}, port ${controller.activePort}).',
              trailing: OutlinedButton(
                onPressed: controller.stopExternalServer,
                child: const Text('Stop External Server'),
              ),
            ),
            const SizedBox(height: MeeraiSpacing.md),
          ],
          MeeraiStatStrip(
            items: [
              MeeraiStatItem(
                label: 'Status',
                value: controller.status.name,
                tone: _statusTone(controller.status),
              ),
              MeeraiStatItem(
                label: 'Port',
                value: ':${controller.activePort}',
                tone: controller.isRunning
                    ? MeeraiTone.success
                    : MeeraiTone.neutral,
              ),
              MeeraiStatItem(
                label: 'PID',
                value: '${controller.activePid ?? "n/a"}',
                tone: MeeraiTone.info,
              ),
              MeeraiStatItem(
                label: 'Pending Hub',
                value: controller.pendingHubCount.toString(),
                tone: controller.pendingHubCount > 0
                    ? MeeraiTone.warning
                    : MeeraiTone.neutral,
              ),
            ],
          ),
          const SizedBox(height: MeeraiSpacing.md),
          MeeraiCard(
            padding: const EdgeInsets.symmetric(
              horizontal: MeeraiSpacing.lg,
              vertical: 6,
            ),
            child: Column(
              children: [
                MeeraiKeyValueRow(
                  label: 'Version',
                  value: info?.version ?? 'n/a',
                  monospace: true,
                  showDivider: true,
                ),
                MeeraiKeyValueRow(
                  label: 'Workspace',
                  value: info?.workspaceRoot ??
                      controller.config.defaultWorkspace ??
                      'n/a',
                  monospace: true,
                  showDivider: true,
                ),
                MeeraiKeyValueRow(
                  label: 'Config directory',
                  value: info?.configDir ?? controller.paths.configDir,
                  monospace: true,
                  showDivider: true,
                ),
                MeeraiKeyValueRow(
                  label: 'Agent / Hub data',
                  value:
                      '${info?.agentDataDir ?? controller.paths.dataDir}  |  ${info?.hubDataDir ?? controller.paths.hubDataDir}',
                  monospace: true,
                  showDivider: true,
                ),
                MeeraiKeyValueRow(
                  label: 'Vault state (Agent / Hub)',
                  value:
                      '${info?.agentVaultMode ?? "unknown"} / ${info?.hubVaultMode ?? "unknown"}',
                ),
              ],
            ),
          ),
          const SizedBox(height: MeeraiSpacing.md),
          Wrap(
            spacing: MeeraiSpacing.sm,
            runSpacing: MeeraiSpacing.sm,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              OutlinedButton.icon(
                onPressed: controller.openLogsFolder,
                icon: const Icon(Icons.folder_outlined, size: 14),
                label: const Text('Open Logs Folder'),
              ),
              OutlinedButton.icon(
                onPressed: () {
                  final base = controller.buildDiagnosticsText();
                  final pluginLines =
                      widget.pluginManager?.buildEnabledDiagnostics() ??
                          const <String>[];
                  final text = pluginLines.isEmpty
                      ? base
                      : '$base\n${pluginLines.join('\n')}';
                  Clipboard.setData(ClipboardData(text: text));
                },
                icon: const Icon(Icons.copy_all_outlined, size: 14),
                label: const Text('Copy Diagnostics'),
              ),
              TextButton(
                onPressed: controller.clearLogsView,
                child: const Text('Clear View'),
              ),
              InkWell(
                onTap: () => setState(() => _autoScroll = !_autoScroll),
                borderRadius: MeeraiRadii.radiusMd,
                child: Container(
                  height: MeeraiControlSize.toolbar,
                  padding: const EdgeInsets.symmetric(horizontal: 6),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      SizedBox(
                        width: 20,
                        height: 20,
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
                          fontSize: 12,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: MeeraiSpacing.sm),
          Expanded(
            child: MeeraiLogBox(
              lines: logs,
              scrollController: _scrollController,
              emptyText: 'No daemon logs captured yet.',
            ),
          ),
        ],
      ),
    );
  }
}
