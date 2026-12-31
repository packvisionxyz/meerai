import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../theme/app_theme.dart';
import '../../../ui/widgets/app_divider.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/status_badge.dart';
import '../agent_controller.dart';
import '../agent_dialogs.dart';

class AgentMcpTab extends StatelessWidget {
  const AgentMcpTab({super.key, required this.controller});

  final AgentController controller;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final servers = controller.hostInfo?.mcpServers ?? const [];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(
            AppSpacing.md,
            AppSpacing.sm,
            AppSpacing.md,
            AppSpacing.xs,
          ),
          child: Row(
            children: [
              Text(
                'MCP Servers (${servers.length})',
                style: Theme.of(context).textTheme.titleSmall,
              ),
              const Spacer(),
              IconButton(
                tooltip: 'Refresh MCP servers',
                onPressed: () => unawaited(controller.refresh()),
                icon: const Icon(Icons.refresh, size: 15),
                constraints: const BoxConstraints.tightFor(
                  width: 26,
                  height: 26,
                ),
                padding: EdgeInsets.zero,
              ),
              const SizedBox(width: 4),
              OutlinedButton.icon(
                key: const Key('agent-drawer-manage-mcp-button'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () {
                  showDialog<void>(
                    context: context,
                    builder: (_) => McpServersDialog(controller: controller),
                  );
                },
                icon: const Icon(Icons.open_in_new, size: 13),
                label: const Text('Manage'),
              ),
            ],
          ),
        ),
        if (servers.isNotEmpty) const AppDivider(),
        Expanded(
          child: servers.isEmpty
              ? const SidebarEmptyState(
                  icon: Icons.extension_outlined,
                  title: 'No MCP servers configured',
                  description: 'Connect external tools from Manage.',
                )
              : ListView.separated(
                  padding: const EdgeInsets.all(AppSpacing.md),
                  itemCount: servers.length,
                  separatorBuilder: (_, _) => const AppDivider(),
                  itemBuilder: (context, index) {
                    final server = servers[index];
                    final statusLower = server.status.toLowerCase();
                    final isConnected = statusLower == 'connected';
                    final isWarn =
                        statusLower.contains('auth') ||
                        statusLower.contains('expired') ||
                        statusLower.contains('trust');
                    final dotColor = isConnected
                        ? colors.success
                        : isWarn
                        ? colors.warning
                        : server.enabled
                        ? colors.success
                        : colors.mutedForeground;
                    final tone = isConnected
                        ? AppTone.success
                        : isWarn
                        ? AppTone.warning
                        : server.enabled
                        ? AppTone.success
                        : AppTone.neutral;
                    return Padding(
                      padding: const EdgeInsets.symmetric(vertical: 8),
                      child: Row(
                        children: [
                          Container(
                            width: 7,
                            height: 7,
                            decoration: BoxDecoration(
                              color: dotColor,
                              shape: BoxShape.circle,
                            ),
                          ),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  server.name,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontSize: 13.5,
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                                Text(
                                  '${server.kind} · ${server.tools.length} ${server.tools.length == 1 ? "tool" : "tools"}',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: Theme.of(context).textTheme.bodySmall,
                                ),
                              ],
                            ),
                          ),
                          const SizedBox(width: 8),
                          StatusBadge(
                            label: server.status.isNotEmpty
                                ? server.status
                                : (server.enabled ? 'enabled' : 'disabled'),
                            tone: tone,
                          ),
                        ],
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}
