import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/shells.dart';
import 'hub_controller.dart';
import 'hub_workspace_settings_dialog.dart';

enum _HubSearchKind { thread, workspace, agent, action }

class _HubSearchEntry {
  const _HubSearchEntry({
    required this.kind,
    required this.title,
    required this.subtitle,
    required this.icon,
    required this.onActivate,
  });

  final _HubSearchKind kind;
  final String title;
  final String subtitle;
  final IconData icon;
  final VoidCallback onActivate;
}

class HubSearchDialog extends StatefulWidget {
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
  State<HubSearchDialog> createState() => _HubSearchDialogState();
}

class _HubSearchDialogState extends State<HubSearchDialog> {
  final TextEditingController _queryCtrl = TextEditingController();
  final Map<int, GlobalKey> _entryKeys = {};
  int _selectedIndex = 0;

  @override
  void dispose() {
    _queryCtrl.dispose();
    super.dispose();
  }

  void _selectIndex(int next) {
    setState(() => _selectedIndex = next);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final ctx = _entryKeys[next]?.currentContext;
      if (ctx != null) {
        Scrollable.ensureVisible(
          ctx,
          alignment: 0.5,
          duration: const Duration(milliseconds: 80),
        );
      }
    });
  }

  void _activate(_HubSearchEntry entry) {
    Navigator.of(context).pop();
    entry.onActivate();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final q = _queryCtrl.text.trim().toLowerCase();

    bool matches(String a, [String b = '']) =>
        q.isEmpty || a.toLowerCase().contains(q) || b.toLowerCase().contains(q);

    final threads = <_HubSearchEntry>[
      for (final ws in controller.workspaces)
        for (var i = 0; i < controller.threadsForWorkspace(ws.workspace).length; i++)
          if (matches(
            controller.threadsForWorkspace(ws.workspace)[i].title?.trim().isNotEmpty == true
                ? controller.threadsForWorkspace(ws.workspace)[i].title!.trim()
                : 'Chat ${i + 1}',
            '${ws.name} ${controller.threadsForWorkspace(ws.workspace)[i].sessionId}',
          ))
            _HubSearchEntry(
              kind: _HubSearchKind.thread,
              title: controller.threadsForWorkspace(ws.workspace)[i].title?.trim().isNotEmpty == true
                  ? controller.threadsForWorkspace(ws.workspace)[i].title!.trim()
                  : 'Chat ${i + 1}',
              subtitle: ws.name,
              icon: Icons.chat_bubble_outline,
              onActivate: () => unawaited(
                controller.selectWorkspaceThread(
                  ws.workspace,
                  controller.threadsForWorkspace(ws.workspace)[i].sessionId,
                  agentId: controller.threadsForWorkspace(ws.workspace)[i].agentId.isNotEmpty
                      ? controller.threadsForWorkspace(ws.workspace)[i].agentId
                      : null,
                ),
              ),
            ),
    ];

    final workspaces = <_HubSearchEntry>[
      for (final ws in controller.workspaces)
        if (matches(ws.name, ws.workspace))
          _HubSearchEntry(
            kind: _HubSearchKind.workspace,
            title: ws.name,
            subtitle: ws.workspace,
            icon: Icons.folder_outlined,
            onActivate: () => unawaited(controller.selectWorkspace(ws.workspace)),
          ),
    ];

    final agents = <_HubSearchEntry>[
      for (final agent in controller.agents)
        if (matches(agent.name, agent.workerType ?? agent.role))
          _HubSearchEntry(
            kind: _HubSearchKind.agent,
            title: agent.isTerminated ? '${agent.name} (stopped)' : agent.name,
            subtitle: agent.isOrchestrator
                ? 'Assistant'
                : (agent.workerType ?? agent.role),
            icon: agent.isOrchestrator
                ? Icons.auto_awesome_outlined
                : (agent.isTerminated
                    ? Icons.history
                    : Icons.smart_toy_outlined),
            onActivate: () => unawaited(controller.selectChatAgent(agent.id)),
          ),
    ];

    final hasWorkspace = controller.currentWorkspace != null;
    final allActions = <_HubSearchEntry>[
      if (hasWorkspace) ...[
        _HubSearchEntry(
          kind: _HubSearchKind.action,
          title: 'New chat',
          subtitle: 'Start a fresh conversation',
          icon: Icons.add,
          onActivate: widget.onNewChat,
        ),
        _HubSearchEntry(
          kind: _HubSearchKind.action,
          title: 'Workspace & Team',
          subtitle: 'Configure workspace and helpers',
          icon: Icons.group_outlined,
          onActivate: () => widget.onOpenWorkspaceSettings(null),
        ),
        _HubSearchEntry(
          kind: _HubSearchKind.action,
          title: 'Automations',
          subtitle: 'Manage scheduled runs and triggers',
          icon: Icons.schedule_outlined,
          onActivate: () =>
              widget.onOpenWorkspaceSettings(HubWorkspaceSection.automations),
        ),
      ],
      _HubSearchEntry(
        kind: _HubSearchKind.action,
        title: 'Needs Review',
        subtitle: 'Open pending approvals and requests',
        icon: Icons.inbox_outlined,
        onActivate: widget.onOpenAttention,
      ),
    ];
    final actions = [
      for (final action in allActions)
        if (matches(action.title, action.subtitle)) action,
    ];

    final entries = <_HubSearchEntry>[
      ...threads,
      ...workspaces,
      ...agents,
      ...actions,
    ];
    final activeIndex = entries.isEmpty
        ? 0
        : _selectedIndex.clamp(0, entries.length - 1);

    Widget buildSection(
      String label,
      List<_HubSearchEntry> items,
      int startIndex,
    ) {
      if (items.isEmpty) return const SizedBox.shrink();
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: EdgeInsets.fromLTRB(8, startIndex == 0 ? 4 : 10, 8, 4),
            child: Text(
              label,
              style: TextStyle(
                fontSize: 11.5,
                fontWeight: FontWeight.w600,
                letterSpacing: 0.6,
                color: colors.mutedForeground,
              ),
            ),
          ),
          for (var i = 0; i < items.length; i++)
            ListTile(
              key: _entryKeys.putIfAbsent(startIndex + i, GlobalKey.new),
              dense: true,
              selected: (startIndex + i) == activeIndex,
              selectedTileColor: colors.sidebarAccent,
              shape: RoundedRectangleBorder(borderRadius: AppRadii.radiusMd),
              leading: Icon(
                items[i].icon,
                size: 16,
                color: colors.mutedForeground,
              ),
              title: Text(
                items[i].title,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontSize: 13.5),
              ),
              trailing: items[i].subtitle.isEmpty
                  ? null
                  : ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 180),
                      child: Text(
                        items[i].subtitle,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
              onTap: () => _activate(items[i]),
            ),
        ],
      );
    }

    final wsName = controller.currentWorkspace?.name;
    final scopeTag = (wsName != null && wsName.isNotEmpty)
        ? ' (${wsName.toUpperCase()})'
        : '';

    return DialogShell(
      key: const Key('hub-search-dialog'),
      title: 'Search Hub',
      subtitle: wsName != null && wsName.isNotEmpty
          ? 'Chats & helpers in $wsName · all workspaces'
          : 'All workspaces',
      icon: Icons.search,
      maxWidth: 580,
      maxHeight: 520,
      footer: Text(
        '↑↓ navigate · Enter open · Esc close',
        style: TextStyle(fontSize: 12, color: colors.mutedForeground),
      ),
      child: Focus(
        onKeyEvent: (node, event) {
          if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
            return KeyEventResult.ignored;
          }
          if (entries.isNotEmpty) {
            if (event.logicalKey == LogicalKeyboardKey.arrowDown) {
              _selectIndex((activeIndex + 1) % entries.length);
              return KeyEventResult.handled;
            }
            if (event.logicalKey == LogicalKeyboardKey.arrowUp) {
              _selectIndex((activeIndex - 1 + entries.length) % entries.length);
              return KeyEventResult.handled;
            }
            if (event.logicalKey == LogicalKeyboardKey.enter ||
                event.logicalKey == LogicalKeyboardKey.numpadEnter) {
              _activate(entries[activeIndex]);
              return KeyEventResult.handled;
            }
          }
          return KeyEventResult.ignored;
        },
        child: Column(
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(
                AppSpacing.lg,
                AppSpacing.md,
                AppSpacing.lg,
                AppSpacing.md,
              ),
              child: SearchField(
                fieldKey: const Key('hub-search-input'),
                controller: _queryCtrl,
                autofocus: true,
                hintText: wsName != null && wsName.isNotEmpty
                    ? 'Search $wsName chats, helpers, or switch workspace…'
                    : 'Search workspaces or actions…',
                onChanged: (_) => _selectIndex(0),
              ),
            ),
            Expanded(
              child: entries.isEmpty
                  ? Center(
                      child: Text(
                        'No matching results.',
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    )
                  : ListView(
                      padding: const EdgeInsets.all(AppSpacing.sm),
                      children: [
                        buildSection('CHATS', threads, 0),
                        buildSection(
                          'ALL WORKSPACES',
                          workspaces,
                          threads.length,
                        ),
                        buildSection(
                          'HELPERS$scopeTag',
                          agents,
                          threads.length + workspaces.length,
                        ),
                        buildSection(
                          'ACTIONS',
                          actions,
                          threads.length + workspaces.length + agents.length,
                        ),
                      ],
                    ),
            ),
          ],
        ),
      ),
    );
  }
}
