import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/workspace_changes_panel.dart';
import '../../ui/shared/workspace_files_panel.dart';
import '../../ui/widgets/drawer_tab_bar.dart';
import '../../ui/widgets/drawer_tab_controller.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/tabbed_drawer_shell.dart';
import 'hub_agent_inspector.dart';
import 'hub_attention_drawer.dart';
import 'hub_controller.dart';

enum HubDrawerTab {
  launcher('New Tab', Icons.search),
  review('Needs Review', Icons.inbox_outlined),
  files('Files', Icons.folder_outlined),
  changes('Changes', Icons.difference_outlined),
  sessions('Sessions', Icons.chat_bubble_outline),
  behaviors('Behaviors', Icons.tune_outlined),
  memory('Memory', Icons.psychology_outlined),
  terminal('Terminal', Icons.terminal);

  const HubDrawerTab(this.label, this.icon);
  final String label;
  final IconData icon;
}

class HubRightTabInstance {
  const HubRightTabInstance({
    required this.id,
    required this.kind,
    required this.title,
  });

  final String id;
  final HubDrawerTab kind;
  final String title;
}

enum _HubMoreChoice {
  review,
  files,
  changes,
  sessions,
  behaviors,
  memory,
  newTerminal,
}

class HubDrawerPanel extends StatefulWidget {
  const HubDrawerPanel({
    super.key,
    required this.controller,
    required this.activeAgent,
    required this.tabs,
    required this.activeTabId,
    required this.onSelectTab,
    required this.onCloseTab,
    required this.onNewLauncherTab,
    required this.onOpenKind,
    this.onNewTerminal,
    this.onOpenFileInDrawer,
    this.fileOpenRequest,
    required this.onClose,
    this.bridge,
    this.terminalKeys,
    this.ideLauncher,
  });

  final HubController controller;
  final HubAgent? activeAgent;
  final List<HubRightTabInstance> tabs;
  final String? activeTabId;
  final ValueChanged<String> onSelectTab;
  final ValueChanged<String> onCloseTab;
  final VoidCallback onNewLauncherTab;
  final ValueChanged<HubDrawerTab> onOpenKind;
  final VoidCallback? onNewTerminal;
  final ValueChanged<String>? onOpenFileInDrawer;
  final WorkspaceFileOpenRequest? fileOpenRequest;
  final VoidCallback onClose;
  final MeeraiRustBridge? bridge;
  final Map<String, GlobalKey>? terminalKeys;
  final IdeLauncher? ideLauncher;

  @override
  State<HubDrawerPanel> createState() => _HubDrawerPanelState();
}

class _HubDrawerPanelState extends State<HubDrawerPanel> {
  List<AgentFileChange> _gitChanges = const [];
  String? _loadedGitWorkspace;
  String? _requestedDiffPath;

  @override
  void initState() {
    super.initState();
    _maybeLoadGitChanges();
  }

  @override
  void didUpdateWidget(covariant HubDrawerPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    final ws = widget.controller.currentWorkspace?.workspace;
    if (ws != _loadedGitWorkspace) {
      _gitChanges = const [];
      _loadedGitWorkspace = null;
      _requestedDiffPath = null;
    }
    _maybeLoadGitChanges();
  }

  void _maybeLoadGitChanges() {
    final active = _activeTab;
    final ws = widget.controller.currentWorkspace?.workspace;
    if ((active?.kind == HubDrawerTab.files ||
            active?.kind == HubDrawerTab.changes) &&
        ws != null &&
        ws.isNotEmpty &&
        _loadedGitWorkspace != ws) {
      unawaited(_loadGitChanges(ws));
    }
  }

  Future<void> _loadGitChanges(String workspace) async {
    _loadedGitWorkspace = workspace;
    final client = widget.controller.client;
    try {
      final info = await client.listWorkspaceGitChanges(workspace);
      if (!mounted ||
          widget.controller.currentWorkspace?.workspace != workspace) {
        return;
      }
      setState(() => _gitChanges = workspaceGitChangesToAgentChanges(info));
    } catch (_) {}
  }

  HubRightTabInstance? get _activeTab {
    final activeId = widget.activeTabId;
    if (activeId == null || widget.tabs.isEmpty) return null;
    for (final t in widget.tabs) {
      if (t.id == activeId) return t;
    }
    return null;
  }

  ({int sessionCount, int memCount}) _agentCounts() {
    final agent = widget.activeAgent;
    if (agent == null) return (sessionCount: 0, memCount: 0);
    final sessionCount = widget.controller.threadsForAgent(agent.id).length;
    final memScope =
        (!agent.isOrchestrator && (agent.workerType?.trim().isNotEmpty == true))
        ? 'worker_type:${agent.workerType!.trim()}'
        : 'workspace';
    final memCount = widget.controller.memoriesForScope(memScope).length;
    return (sessionCount: sessionCount, memCount: memCount);
  }

  Widget _buildLauncher(BuildContext context) {
    final total = widget.controller.totalAttentionCount;
    final hasAgent = widget.activeAgent != null;
    final counts = _agentCounts();
    final wsPath = widget.controller.currentWorkspace?.workspace ?? '';
    final agents = widget.controller.agents
        .where((a) => wsPath.isEmpty || a.workspace == wsPath)
        .take(8)
        .toList(growable: false);

    return DrawerLauncher(
      searchKey: const Key('hub-drawer-launcher-search'),
      searchHint: 'Jump to tool, agent, or review item…',
      actions: [
        DrawerLauncherAction(
          tileKey: const Key('hub-launcher-open-review'),
          icon: Icons.inbox_outlined,
          title: 'Needs Review',
          subtitle: 'Approvals, access, secrets, and updates.',
          badge: total > 0 ? '$total' : null,
          onTap: () => widget.onOpenKind(HubDrawerTab.review),
        ),
        DrawerLauncherAction(
          tileKey: const Key('hub-launcher-open-files'),
          icon: Icons.folder_outlined,
          title: 'Files',
          subtitle: 'Browse workspace folders, files, and markdown.',
          onTap: () => widget.onOpenKind(HubDrawerTab.files),
        ),
        DrawerLauncherAction(
          tileKey: const Key('hub-launcher-open-changes'),
          icon: Icons.difference_outlined,
          title: 'Changes',
          subtitle: 'Review git diffs and stage workspace changes.',
          badge: _gitChanges.isNotEmpty ? '${_gitChanges.length}' : null,
          onTap: () => widget.onOpenKind(HubDrawerTab.changes),
        ),
        DrawerLauncherAction(
          tileKey: const Key('hub-launcher-open-sessions'),
          icon: Icons.chat_bubble_outline,
          title: 'Sessions',
          subtitle: hasAgent
              ? 'Switch or manage threads for this agent.'
              : 'Select a workspace agent to inspect sessions.',
          badge: counts.sessionCount > 0 ? '${counts.sessionCount}' : null,
          onTap: () => widget.onOpenKind(HubDrawerTab.sessions),
        ),
        DrawerLauncherAction(
          tileKey: const Key('hub-launcher-open-behaviors'),
          icon: Icons.tune_outlined,
          title: 'Behaviors',
          subtitle: 'Configure model, prompts, and capabilities.',
          onTap: () => widget.onOpenKind(HubDrawerTab.behaviors),
        ),
        DrawerLauncherAction(
          tileKey: const Key('hub-launcher-open-memory'),
          icon: Icons.psychology_outlined,
          title: 'Memory',
          subtitle: 'Inspect workspace or role memory entries.',
          badge: counts.memCount > 0 ? '${counts.memCount}' : null,
          onTap: () => widget.onOpenKind(HubDrawerTab.memory),
        ),
        DrawerLauncherAction(
          tileKey: const Key('hub-launcher-open-terminal'),
          icon: Icons.terminal,
          title: 'Terminal',
          subtitle: 'Open a local shell in the active workspace.',
          onTap: () => widget.onOpenKind(HubDrawerTab.terminal),
        ),
      ],
      sections: [
        if (agents.isNotEmpty)
          DrawerLauncherSection(
            title: 'WORKSPACE AGENTS (${agents.length})',
            items: [
              for (final agent in agents)
                DrawerLauncherContextItem(
                  icon: Icons.smart_toy_outlined,
                  title: agent.name.isNotEmpty ? agent.name : agent.id,
                  subtitle: agent.role,
                  trailing: agent.state,
                  onTap: () {
                    unawaited(widget.controller.selectChatAgent(agent.id));
                    widget.onOpenKind(HubDrawerTab.sessions);
                  },
                ),
            ],
          ),
      ],
    );
  }

  Widget _buildInspectorBody(HubInspectorTab tab) {
    final agent = widget.activeAgent;
    if (agent == null) {
      return const SidebarEmptyState(
        icon: Icons.smart_toy_outlined,
        title: 'No active agent',
        description: 'Select a workspace or agent to inspect details.',
      );
    }
    return HubAgentInspectorPanel(
      controller: widget.controller,
      agent: agent,
      tab: tab,
      embedded: true,
      onTabChanged: (next) {
        widget.onOpenKind(switch (next) {
          HubInspectorTab.sessions => HubDrawerTab.sessions,
          HubInspectorTab.behaviors => HubDrawerTab.behaviors,
          HubInspectorTab.memory => HubDrawerTab.memory,
        });
      },
      onClose: widget.onClose,
    );
  }

  Widget _buildTabContent(
    BuildContext context,
    DrawerTabInstance<HubDrawerTab> tab,
    bool isActive,
  ) {
    return switch (tab.kind) {
      HubDrawerTab.launcher => _buildLauncher(context),
      HubDrawerTab.review => HubAttentionDrawer(
        controller: widget.controller,
        embedded: true,
        onClose: widget.onClose,
      ),
      HubDrawerTab.files => WorkspaceFilesPanel(
        workspaceRoot: widget.controller.currentWorkspace?.workspace ?? '',
        gitChanges: _gitChanges,
        openRequest: widget.fileOpenRequest,
        onOpenInDiff: (path) {
          setState(() => _requestedDiffPath = path);
          widget.onOpenKind(HubDrawerTab.changes);
        },
        onRefreshGit: () {
          final ws = widget.controller.currentWorkspace?.workspace;
          if (ws != null && ws.isNotEmpty) {
            unawaited(_loadGitChanges(ws));
          }
        },
        bridge: widget.bridge,
        ideLauncher: widget.ideLauncher,
      ),
      HubDrawerTab.changes => () {
        final ws = widget.controller.currentWorkspace?.workspace ?? '';
        if (ws.isEmpty) {
          return const SidebarEmptyState(
            icon: Icons.difference_outlined,
            title: 'No workspace selected',
            description: 'Select a workspace to review git changes.',
          );
        }
        return WorkspaceChangesPanel(
          adapter: widget.controller.client.toChangesAdapter(ws),
          workspaceRoot: ws,
          initialPath: _requestedDiffPath,
          keyPrefix: 'hub',
          bridge: widget.bridge,
          ideLauncher: widget.ideLauncher,
          onOpenInFiles: widget.onOpenFileInDrawer,
        );
      }(),
      HubDrawerTab.sessions => _buildInspectorBody(HubInspectorTab.sessions),
      HubDrawerTab.behaviors => _buildInspectorBody(HubInspectorTab.behaviors),
      HubDrawerTab.memory => _buildInspectorBody(HubInspectorTab.memory),
      HubDrawerTab.terminal => const SizedBox.shrink(),
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final active = _activeTab;
    final tabInstances = [
      for (final tab in widget.tabs)
        DrawerTabInstance<HubDrawerTab>(
          id: tab.id,
          kind: tab.kind,
          title: tab.title,
        ),
    ];

    final counts = _agentCounts();
    final sessionsLabel = counts.sessionCount > 0
        ? 'Sessions (${counts.sessionCount})'
        : 'Sessions';
    final memoryLabel = counts.memCount > 0
        ? 'Memory (${counts.memCount})'
        : 'Memory';
    return Container(
      key: const Key('hub-drawer-panel'),
      color: Colors.transparent,
      child: TabbedDrawerShell<HubDrawerTab>(
        tabBarKey: const Key('hub-drawer-tab-bar'),
        newTabButtonKey: const Key('hub-drawer-new-tab'),
        closePaneButtonKey: const Key('hub-drawer-close'),
        tabs: tabInstances,
        activeTabId: active?.id,
        onSelectTab: widget.onSelectTab,
        onCloseTab: widget.onCloseTab,
        onNewLauncherTab: widget.onNewLauncherTab,
        onClosePane: widget.onClose,
        iconForKind: (kind) => kind.icon,
        terminalKind: HubDrawerTab.terminal,
        workingDirectory: widget.controller.currentWorkspace?.workspace ?? '',
        bridge: widget.bridge,
        terminalKeys: widget.terminalKeys,
        chipKeyBuilder: (tab) =>
            Key('hub-drawer-tab-${tab.kind.name}-${tab.id}'),
        closeKeyBuilder: (tab) => Key('close-hub-drawer-tab-${tab.id}'),
        launcherBuilder: _buildLauncher,
        tabContentBuilder: _buildTabContent,
        quickActions: [
          DrawerTabIconButton(
            buttonKey: const Key('hub-drawer-tab-review'),
            tooltip: 'Needs Review',
            icon: Icons.inbox_outlined,
            iconSize: 15,
            active: active?.kind == HubDrawerTab.review,
            onPressed: () => widget.onOpenKind(HubDrawerTab.review),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('hub-drawer-tab-files'),
            tooltip: 'Files',
            icon: Icons.folder_outlined,
            iconSize: 15,
            active: active?.kind == HubDrawerTab.files,
            onPressed: () => widget.onOpenKind(HubDrawerTab.files),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('hub-drawer-tab-changes'),
            tooltip: 'Changes',
            icon: Icons.difference_outlined,
            iconSize: 15,
            active: active?.kind == HubDrawerTab.changes,
            onPressed: () => widget.onOpenKind(HubDrawerTab.changes),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('hub-drawer-tab-sessions'),
            tooltip: sessionsLabel,
            icon: Icons.chat_bubble_outline,
            iconSize: 15,
            active: active?.kind == HubDrawerTab.sessions,
            onPressed: () => widget.onOpenKind(HubDrawerTab.sessions),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('hub-drawer-tab-behaviors'),
            tooltip: 'Behaviors',
            icon: Icons.tune_outlined,
            iconSize: 15,
            active: active?.kind == HubDrawerTab.behaviors,
            onPressed: () => widget.onOpenKind(HubDrawerTab.behaviors),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('hub-drawer-tab-memory'),
            tooltip: memoryLabel,
            icon: Icons.psychology_outlined,
            iconSize: 15,
            active: active?.kind == HubDrawerTab.memory,
            onPressed: () => widget.onOpenKind(HubDrawerTab.memory),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('hub-drawer-tab-terminal'),
            tooltip: 'Terminal',
            icon: Icons.terminal,
            iconSize: 15,
            active: active?.kind == HubDrawerTab.terminal,
            onPressed: () => widget.onOpenKind(HubDrawerTab.terminal),
          ),
        ],
        moreMenu: PopupMenu<_HubMoreChoice>(
          key: const Key('hub-drawer-more-tools'),
          tooltip: 'Open tool',
          onSelected: (choice) {
            switch (choice) {
              case _HubMoreChoice.review:
                widget.onOpenKind(HubDrawerTab.review);
              case _HubMoreChoice.files:
                widget.onOpenKind(HubDrawerTab.files);
              case _HubMoreChoice.changes:
                widget.onOpenKind(HubDrawerTab.changes);
              case _HubMoreChoice.sessions:
                widget.onOpenKind(HubDrawerTab.sessions);
              case _HubMoreChoice.behaviors:
                widget.onOpenKind(HubDrawerTab.behaviors);
              case _HubMoreChoice.memory:
                widget.onOpenKind(HubDrawerTab.memory);
              case _HubMoreChoice.newTerminal:
                if (widget.onNewTerminal != null) {
                  widget.onNewTerminal!();
                } else {
                  widget.onOpenKind(HubDrawerTab.terminal);
                }
            }
          },
          items: [
            MenuItem(
              value: _HubMoreChoice.review,
              label: 'Needs Review',
              selected: active?.kind == HubDrawerTab.review,
            ),
            MenuItem(
              value: _HubMoreChoice.files,
              label: 'Files',
              selected: active?.kind == HubDrawerTab.files,
            ),
            MenuItem(
              value: _HubMoreChoice.changes,
              label: 'Changes',
              selected: active?.kind == HubDrawerTab.changes,
            ),
            MenuItem(
              value: _HubMoreChoice.sessions,
              label: sessionsLabel,
              selected: active?.kind == HubDrawerTab.sessions,
            ),
            MenuItem(
              value: _HubMoreChoice.behaviors,
              label: 'Behaviors',
              selected: active?.kind == HubDrawerTab.behaviors,
            ),
            MenuItem(
              value: _HubMoreChoice.memory,
              label: memoryLabel,
              selected: active?.kind == HubDrawerTab.memory,
            ),
            const MenuItem(
              value: _HubMoreChoice.newTerminal,
              label: 'New Terminal',
              dividerBefore: true,
            ),
          ],
          child: SizedBox(
            width: 26,
            height: 26,
            child: Icon(
              Icons.more_horiz,
              size: 16,
              color: colors.mutedForeground,
            ),
          ),
        ),
      ),
    );
  }
}
