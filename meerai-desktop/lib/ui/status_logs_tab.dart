import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../daemon/daemon_controller.dart';
import '../plugins/plugin_manager.dart';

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

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final theme = Theme.of(context);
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

    return Padding(
      padding: const EdgeInsets.all(24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text('Status & Logs', style: theme.textTheme.titleLarge),
          const SizedBox(height: 12),
          if (controller.status == DaemonStatus.error &&
              controller.lastError != null) ...[
            Card(
              color: theme.colorScheme.errorContainer,
              child: Padding(
                padding: const EdgeInsets.all(14),
                child: Row(
                  children: [
                    Icon(
                      Icons.error_outline,
                      color: theme.colorScheme.onErrorContainer,
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: SelectableText(
                        controller.lastError!,
                        style: theme.textTheme.bodyMedium?.copyWith(
                          color: theme.colorScheme.onErrorContainer,
                        ),
                      ),
                    ),
                    const SizedBox(width: 12),
                    FilledButton(
                      onPressed: controller.startServer,
                      child: const Text('Retry Start'),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 12),
          ],
          if (controller.ownership == DaemonOwnership.external) ...[
            Card(
              color: theme.colorScheme.secondaryContainer,
              child: Padding(
                padding: const EdgeInsets.all(14),
                child: Row(
                  children: [
                    Icon(
                      Icons.link,
                      color: theme.colorScheme.onSecondaryContainer,
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Text(
                        'Attached to an external meerai server started outside the tray app (PID ${controller.activePid ?? "?"}, port ${controller.activePort}).',
                        style: theme.textTheme.bodyMedium?.copyWith(
                          color: theme.colorScheme.onSecondaryContainer,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    OutlinedButton(
                      onPressed: controller.stopExternalServer,
                      child: const Text('Stop External Server'),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 12),
          ],
          Card.outlined(
            child: Padding(
              padding: const EdgeInsets.all(14),
              child: Column(
                children: [
                  _InfoRow('Status', controller.status.name),
                  _InfoRow('PID / Port',
                      '${controller.activePid ?? "n/a"} / :${controller.activePort}'),
                  _InfoRow('Version', info?.version ?? 'n/a'),
                  _InfoRow(
                    'Workspace',
                    info?.workspaceRoot ??
                        controller.config.defaultWorkspace ??
                        'n/a',
                  ),
                  _InfoRow(
                    'Config directory',
                    info?.configDir ?? controller.paths.configDir,
                  ),
                  _InfoRow(
                    'Agent / Hub data',
                    '${info?.agentDataDir ?? controller.paths.dataDir}  |  ${info?.hubDataDir ?? controller.paths.hubDataDir}',
                  ),
                  _InfoRow(
                    'Vault state (Agent / Hub)',
                    '${info?.agentVaultMode ?? "unknown"} / ${info?.hubVaultMode ?? "unknown"}',
                  ),
                  _InfoRow(
                    'Pending Hub items',
                    controller.pendingHubCount.toString(),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 12),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              OutlinedButton.icon(
                onPressed: controller.openLogsFolder,
                icon: const Icon(Icons.folder_outlined, size: 16),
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
                icon: const Icon(Icons.copy_all_outlined, size: 16),
                label: const Text('Copy Diagnostics'),
              ),
              TextButton(
                onPressed: controller.clearLogsView,
                child: const Text('Clear View'),
              ),
              Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Checkbox(
                    value: _autoScroll,
                    onChanged: (v) => setState(() => _autoScroll = v ?? true),
                  ),
                  const Text('Auto-scroll'),
                ],
              ),
            ],
          ),
          const SizedBox(height: 8),
          Expanded(
            child: Container(
              width: double.infinity,
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: theme.colorScheme.surfaceContainerLowest,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: theme.dividerColor),
              ),
              child: logs.isEmpty
                  ? Center(
                      child: Text(
                        'No daemon logs captured yet.',
                        style: theme.textTheme.bodySmall?.copyWith(
                          color: theme.colorScheme.onSurfaceVariant,
                        ),
                      ),
                    )
                  : SelectableRegion(
                      selectionControls: materialTextSelectionControls,
                      child: ListView.builder(
                        controller: _scrollController,
                        itemCount: logs.length,
                        itemBuilder: (context, index) {
                          return Text(
                            logs[index],
                            style: const TextStyle(
                              fontFamily: 'monospace',
                              fontSize: 12,
                              height: 1.4,
                            ),
                          );
                        },
                      ),
                    ),
            ),
          ),
        ],
      ),
    );
  }
}

class _InfoRow extends StatelessWidget {
  const _InfoRow(this.label, this.value);

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 170,
            child: Text(
              label,
              style: theme.textTheme.bodySmall?.copyWith(
                color: theme.colorScheme.onSurfaceVariant,
              ),
            ),
          ),
          Expanded(
            child: SelectableText(
              value,
              style: theme.textTheme.bodySmall,
            ),
          ),
        ],
      ),
    );
  }
}
