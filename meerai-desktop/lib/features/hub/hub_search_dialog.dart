import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import '../../ui/widgets/command_palette_dialog.dart';
import 'hub_controller.dart';
import 'hub_workspace_settings_dialog.dart';

class HubSearchDialog extends StatelessWidget {
  const HubSearchDialog({
    super.key,
    required this.controller,
    required this.onNewChat,
    required this.onOpenWorkspaceSettings,
    required this.onOpenAttention,
  });

  final HubController controller;
  final VoidCallback onNewChat;
  final ValueChanged<HubWorkspaceSection?> onOpenWorkspaceSettings;
  final VoidCallback onOpenAttention;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final wsName = controller.currentWorkspace?.name;
    final scopeTag = (wsName != null && wsName.isNotEmpty)
        ? ' (${wsName.toUpperCase()})'
        : '';
    final hasWorkspace = controller.currentWorkspace != null;

    final entries = <PaletteEntry<VoidCallback>>[
      for (final ws in controller.workspaces)
        for (
          var i = 0;
          i < controller.threadsForWorkspace(ws.workspace).length;
          i++
        )
          PaletteEntry<VoidCallback>(
            group: 'CHATS',
            label:
                controller
                        .threadsForWorkspace(ws.workspace)[i]
                        .title
                        ?.trim()
                        .isNotEmpty ==
                    true
                ? controller.threadsForWorkspace(ws.workspace)[i].title!.trim()
                : 'Chat ${i + 1}',
            subtitle: ws.name,
            icon: Icons.chat_bubble_outline,
            value: () {
              final thread = controller.threadsForWorkspace(ws.workspace)[i];
              unawaited(
                controller.selectWorkspaceThread(
                  ws.workspace,
                  thread.sessionId,
                  agentId: thread.agentId.isNotEmpty ? thread.agentId : null,
                ),
              );
            },
          ),
      for (final ws in controller.workspaces)
        PaletteEntry<VoidCallback>(
          group: 'ALL WORKSPACES',
          label: ws.name,
          subtitle: ws.workspace,
          icon: Icons.folder_outlined,
          value: () => unawaited(controller.selectWorkspace(ws.workspace)),
        ),
      for (final agent in controller.agents)
        PaletteEntry<VoidCallback>(
          group: 'HELPERS$scopeTag',
          label: agent.isTerminated ? '${agent.name} (stopped)' : agent.name,
          subtitle: agent.isOrchestrator
              ? 'Assistant'
              : (agent.workerType ?? agent.role),
          icon: agent.isOrchestrator
              ? Icons.auto_awesome_outlined
              : (agent.isTerminated ? Icons.history : Icons.smart_toy_outlined),
          value: () => unawaited(controller.selectChatAgent(agent.id)),
        ),
      if (hasWorkspace) ...[
        PaletteEntry<VoidCallback>(
          group: 'ACTIONS',
          label: 'New chat',
          subtitle: 'Start a fresh conversation',
          icon: Icons.add,
          value: onNewChat,
        ),
        PaletteEntry<VoidCallback>(
          group: 'ACTIONS',
          label: 'Workspace Settings',
          subtitle: 'Configure workspace, models, and worker roles',
          icon: Icons.tune_outlined,
          value: () => onOpenWorkspaceSettings(null),
        ),
        PaletteEntry<VoidCallback>(
          group: 'ACTIONS',
          label: 'Automations',
          subtitle: 'Manage scheduled runs and triggers',
          icon: Icons.schedule_outlined,
          value: () => onOpenWorkspaceSettings(HubWorkspaceSection.automations),
        ),
      ],
      PaletteEntry<VoidCallback>(
        group: 'ACTIONS',
        label: 'Needs Review',
        subtitle: 'Open pending approvals and requests',
        icon: Icons.inbox_outlined,
        value: onOpenAttention,
      ),
    ];

    return GroupedSearchPaletteDialog<VoidCallback>(
      dialogKey: const Key('hub-search-dialog'),
      searchKey: const Key('hub-search-input'),
      title: 'Search Hub',
      subtitle: wsName != null && wsName.isNotEmpty
          ? 'Chats & helpers in $wsName · all workspaces'
          : 'All workspaces',
      searchHint: wsName != null && wsName.isNotEmpty
          ? 'Search $wsName chats, helpers, or switch workspace…'
          : 'Search workspaces or actions…',
      emptyTitle: 'No matching results.',
      maxWidth: 580,
      maxHeight: 520,
      footer: Text(
        '↑↓ navigate · Enter open · Esc close',
        style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
      ),
      entries: entries,
      onSelected: (fn) => fn(),
    );
  }
}
