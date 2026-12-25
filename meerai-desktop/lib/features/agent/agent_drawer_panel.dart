import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/workspace_files_panel.dart';
import '../../ui/widgets/drawer_tab_bar.dart';
import '../../ui/widgets/drawer_tab_controller.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/tabbed_drawer_shell.dart';
import 'agent_controller.dart';
import 'drawer/agent_artifact_tab.dart';
import 'drawer/agent_context_tab.dart';
import 'drawer/agent_diff_tab.dart';
import 'drawer/agent_drawer_paths.dart';
import 'drawer/agent_mcp_tab.dart';
import 'drawer/agent_memory_tab.dart';
import 'drawer/agent_runs_tab.dart';

enum AgentDrawerTab {
  launcher('New Tab', Icons.search),
  files('Files', Icons.folder_outlined),
  diff('Changes', Icons.difference_outlined),
  artifact('Artifacts', Icons.article_outlined),
  terminal('Terminal', Icons.terminal),
  context('Context', Icons.donut_large_outlined),
  memory('Memory', Icons.psychology_outlined),
  mcp('MCP', Icons.extension_outlined),
  runs('Activity', Icons.play_circle_outline);

  const AgentDrawerTab(this.label, this.icon);
  final String label;
  final IconData icon;
}

class AgentRightTabInstance {
  const AgentRightTabInstance({
    required this.id,
    required this.kind,
    required this.title,
    this.artifactPath,
    this.artifactContent,
  });

  final String id;
  final AgentDrawerTab kind;
  final String title;
  final String? artifactPath;
  final String? artifactContent;
}

enum _MoreToolChoice {
  files,
  diff,
  artifact,
  newTerminal,
  context,
  memory,
  mcp,
  runs,
}

class AgentDrawerPanel extends StatefulWidget {
  const AgentDrawerPanel({
    super.key,
    required this.controller,
    required this.tabs,
    required this.activeTabId,
    required this.onSelectTab,
    required this.onCloseTab,
    required this.onNewLauncherTab,
    required this.onOpenKind,
    this.onNewTerminal,
    required this.onOpenFile,
    required this.onClose,
    this.onOpenArtifact,
    this.highlightedLine,
    this.fileOpenRequest,
    this.bridge,
    this.terminalKeys,
    this.ideLauncher,
  });

  final AgentController controller;
  final List<AgentRightTabInstance> tabs;
  final String? activeTabId;
  final ValueChanged<String> onSelectTab;
  final ValueChanged<String> onCloseTab;
  final VoidCallback onNewLauncherTab;
  final ValueChanged<AgentDrawerTab> onOpenKind;
  final VoidCallback? onNewTerminal;
  final ValueChanged<String> onOpenFile;
  final ValueChanged<String>? onOpenArtifact;
  final VoidCallback onClose;
  final int? highlightedLine;
  final WorkspaceFileOpenRequest? fileOpenRequest;
  final MeeraiRustBridge? bridge;
  final Map<String, GlobalKey>? terminalKeys;
  final IdeLauncher? ideLauncher;

  @override
  State<AgentDrawerPanel> createState() => _AgentDrawerPanelState();
}

class _AgentDrawerPanelState extends State<AgentDrawerPanel> {
  List<String> _overviewArtifacts = const [];
  String _lastArtifactsRoot = '';
  String? _lastArtifactsSessionId;
  int _lastFileChangesLen = -1;
  int _artifactScanSeq = 0;

  @override
  void initState() {
    super.initState();
    _syncOverviewArtifacts(force: true);
  }

  @override
  void didUpdateWidget(covariant AgentDrawerPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncOverviewArtifacts();
  }

  void _syncOverviewArtifacts({bool force = false}) {
    final root = widget.controller.workspaceRoot;
    final sessionId = widget.controller.activeSessionId;
    final changes = widget.controller.fileChanges;
    final changesLen = changes.length;
    if (!force &&
        root == _lastArtifactsRoot &&
        sessionId == _lastArtifactsSessionId &&
        changesLen == _lastFileChangesLen) {
      return;
    }
    _lastArtifactsRoot = root;
    _lastArtifactsSessionId = sessionId;
    _lastFileChangesLen = changesLen;
    final seq = ++_artifactScanSeq;
    final changesCopy = List<AgentFileChange>.of(changes);
    unawaited(
      discoverWorkspaceArtifactsAsync(
        root,
        changesCopy,
        sessionId: sessionId,
      ).then((found) {
        if (!mounted || seq != _artifactScanSeq) return;
        setState(() => _overviewArtifacts = found);
      }),
    );
  }

  Future<void> _showCreatePrDialog(BuildContext context) async {
    final currentBranch = widget.controller.hostInfo?.gitBranch?.trim() ?? '';
    final defaultBase = currentBranch == 'master' ? 'master' : 'main';
    final result = await showDialog<({String title, String body, String base})>(
      context: context,
      builder: (_) => CreatePrDialog(
        initialTitle: widget.controller.activeSession?.summary.title ?? '',
        initialBase: defaultBase,
      ),
    );
    if (result == null) return;
    final title = result.title.trim().replaceAll("'", "'\\''");
    final body = result.body.trim().replaceAll("'", "'\\''");
    final base = result.base.trim().replaceAll("'", "'\\''");
    widget.onOpenKind(AgentDrawerTab.terminal);
    final baseArg = base.isNotEmpty ? " --base '$base'" : '';
    final cmd = title.isNotEmpty
        ? "gh pr create --title '$title' --body '$body'$baseArg"
        : "gh pr create --fill$baseArg";
    unawaited(widget.controller.runShell(cmd));
  }

  AgentRightTabInstance? get _activeTab {
    final activeId = widget.activeTabId;
    if (activeId == null || widget.tabs.isEmpty) return null;
    for (final t in widget.tabs) {
      if (t.id == activeId) return t;
    }
    return null;
  }

  Widget _buildLauncher() {
    final controller = widget.controller;
    final changes = controller.fileChanges;
    final mcpCount = controller.hostInfo?.mcpServers.length ?? 0;
    final memCount = controller.memories.length;
    final recentCmds = controller.terminalLines;
    return DrawerLauncher(
      searchKey: const Key('agent-drawer-launcher-search'),
      searchHint: 'Jump to tool, file, or artifact…',
      actions: [
        DrawerLauncherAction(
          tileKey: const Key('launcher-open-files'),
          icon: Icons.folder_outlined,
          title: 'Files',
          subtitle: 'Browse workspace directory tree and preview files.',
          onTap: () => widget.onOpenKind(AgentDrawerTab.files),
        ),
        DrawerLauncherAction(
          tileKey: const Key('launcher-open-diff'),
          icon: Icons.difference_outlined,
          title: 'Changes',
          subtitle: 'Review git diffs, stage files, or revert edits.',
          badge: changes.isNotEmpty ? '${changes.length}' : null,
          onTap: () => widget.onOpenKind(AgentDrawerTab.diff),
        ),
        DrawerLauncherAction(
          tileKey: const Key('launcher-open-artifact'),
          icon: Icons.article_outlined,
          title: 'Artifacts',
          subtitle: 'Inspect markdown plans, reports, and review comments.',
          badge: _overviewArtifacts.isNotEmpty
              ? '${_overviewArtifacts.length}'
              : null,
          onTap: () => widget.onOpenKind(AgentDrawerTab.artifact),
        ),
        DrawerLauncherAction(
          tileKey: const Key('launcher-open-terminal'),
          icon: Icons.terminal,
          title: 'Terminal',
          subtitle: 'Open an interactive local shell in this workspace.',
          onTap: () => widget.onOpenKind(AgentDrawerTab.terminal),
        ),
        DrawerLauncherAction(
          tileKey: const Key('launcher-open-context'),
          icon: Icons.donut_large_outlined,
          title: 'Context',
          subtitle: 'Inspect token usage breakdown and window pressure.',
          onTap: () => widget.onOpenKind(AgentDrawerTab.context),
        ),
        DrawerLauncherAction(
          tileKey: const Key('launcher-open-memory'),
          icon: Icons.psychology_outlined,
          title: 'Memory',
          subtitle: 'Browse and curate saved project memory.',
          badge: memCount > 0 ? '$memCount' : null,
          onTap: () => widget.onOpenKind(AgentDrawerTab.memory),
        ),
        DrawerLauncherAction(
          tileKey: const Key('launcher-open-mcp'),
          icon: Icons.extension_outlined,
          title: 'MCP Servers',
          subtitle: 'View connected tool servers, auth, and tool counts.',
          badge: mcpCount > 0 ? '$mcpCount' : null,
          onTap: () => widget.onOpenKind(AgentDrawerTab.mcp),
        ),
        DrawerLauncherAction(
          tileKey: const Key('launcher-open-runs'),
          icon: Icons.play_circle_outline,
          title: 'Activity & Session',
          subtitle: 'Inspect subagents, session metadata, and turn metrics.',
          onTap: () => widget.onOpenKind(AgentDrawerTab.runs),
        ),
      ],
      sections: [
        if (changes.isNotEmpty)
          DrawerLauncherSection(
            title: 'CHANGED FILES (${changes.length})',
            items: [
              for (final change in changes.take(8))
                DrawerLauncherContextItem(
                  icon: Icons.insert_drive_file_outlined,
                  title: change.path,
                  trailing: change.status,
                  onTap: () => widget.onOpenFile(change.path),
                ),
            ],
          ),
        if (_overviewArtifacts.isNotEmpty)
          DrawerLauncherSection(
            title: 'ARTIFACTS (${_overviewArtifacts.length})',
            items: [
              for (final art in _overviewArtifacts.take(6))
                DrawerLauncherContextItem(
                  icon: Icons.article_outlined,
                  title: art,
                  onTap: () => widget.onOpenArtifact != null
                      ? widget.onOpenArtifact!(art)
                      : widget.onOpenKind(AgentDrawerTab.artifact),
                ),
            ],
          ),
        if (recentCmds.isNotEmpty)
          DrawerLauncherSection(
            title: 'RECENT COMMANDS',
            items: [
              for (final line in recentCmds.reversed.take(5))
                DrawerLauncherContextItem(
                  icon: Icons.terminal,
                  title: line,
                  onTap: () => widget.onOpenKind(AgentDrawerTab.terminal),
                ),
            ],
          ),
      ],
    );
  }

  Widget _buildTabContent(
    BuildContext context,
    DrawerTabInstance<AgentDrawerTab> tab,
    bool isActive,
  ) {
    return switch (tab.kind) {
      AgentDrawerTab.launcher => _buildLauncher(),
      AgentDrawerTab.files => WorkspaceFilesPanel(
        workspaceRoot: widget.controller.workspaceRoot,
        gitChanges: widget.controller.fileChanges,
        openRequest: widget.fileOpenRequest,
        onOpenInDiff: widget.onOpenFile,
        onRefreshGit: () => unawaited(widget.controller.refresh()),
        bridge: widget.bridge,
        ideLauncher: widget.ideLauncher,
      ),
      AgentDrawerTab.diff => AgentDiffTab(
        controller: widget.controller,
        highlightedLine: widget.highlightedLine,
        bridge: widget.bridge,
        onCreatePr: () => unawaited(_showCreatePrDialog(context)),
        onOpenArtifact: widget.onOpenArtifact,
        ideLauncher: widget.ideLauncher,
      ),
      AgentDrawerTab.artifact => AgentArtifactTab(
        controller: widget.controller,
        initialPath: tab.extraPath,
        fallbackContent: tab.extraContent,
        bridge: widget.bridge,
      ),
      AgentDrawerTab.terminal => const SizedBox.shrink(),
      AgentDrawerTab.context => AgentContextTab(controller: widget.controller),
      AgentDrawerTab.memory => AgentMemoryTab(controller: widget.controller),
      AgentDrawerTab.mcp => AgentMcpTab(controller: widget.controller),
      AgentDrawerTab.runs => AgentRunsTab(controller: widget.controller),
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final active = _activeTab;
    _syncOverviewArtifacts();
    final mcpCount = widget.controller.hostInfo?.mcpServers.length ?? 0;
    final memoriesCount = widget.controller.memories.length;
    final tabInstances = [
      for (final tab in widget.tabs)
        DrawerTabInstance<AgentDrawerTab>(
          id: tab.id,
          kind: tab.kind,
          title: tab.title,
          extraPath: tab.artifactPath,
          extraContent: tab.artifactContent,
        ),
    ];

    return Container(
      key: const Key('agent-drawer-panel'),
      color: Colors.transparent,
      child: TabbedDrawerShell<AgentDrawerTab>(
        tabBarKey: const Key('agent-drawer-tab-bar'),
        newTabButtonKey: const Key('agent-drawer-new-tab'),
        tabs: tabInstances,
        activeTabId: active?.id,
        onSelectTab: widget.onSelectTab,
        onCloseTab: widget.onCloseTab,
        onNewLauncherTab: widget.onNewLauncherTab,
        onClosePane: widget.onClose,
        iconForKind: (kind) => kind.icon,
        terminalKind: AgentDrawerTab.terminal,
        workingDirectory: widget.controller.workspaceRoot,
        bridge: widget.bridge,
        terminalKeys: widget.terminalKeys,
        chipKeyBuilder: (tab) =>
            Key('agent-drawer-tab-${tab.kind.name}-${tab.id}'),
        closeKeyBuilder: (tab) => Key('close-drawer-tab-${tab.id}'),
        launcherBuilder: (_) => _buildLauncher(),
        tabContentBuilder: _buildTabContent,
        quickActions: [
          DrawerTabIconButton(
            buttonKey: const Key('agent-drawer-tab-files'),
            tooltip: 'Files',
            icon: Icons.folder_outlined,
            iconSize: 14.5,
            active: active?.kind == AgentDrawerTab.files,
            onPressed: () => widget.onOpenKind(AgentDrawerTab.files),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('agent-drawer-tab-artifact'),
            tooltip: 'Artifacts',
            icon: Icons.article_outlined,
            iconSize: 14.5,
            active: active?.kind == AgentDrawerTab.artifact,
            onPressed: () => widget.onOpenKind(AgentDrawerTab.artifact),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('agent-drawer-tab-terminal'),
            tooltip: 'Terminal',
            icon: Icons.terminal,
            iconSize: 14.5,
            active: active?.kind == AgentDrawerTab.terminal,
            onPressed: () => widget.onOpenKind(AgentDrawerTab.terminal),
          ),
        ],
        moreMenu: PopupMenu<_MoreToolChoice>(
          key: const Key('agent-drawer-more-tools'),
          tooltip: 'Open tool',
          onSelected: (choice) {
            switch (choice) {
              case _MoreToolChoice.files:
                widget.onOpenKind(AgentDrawerTab.files);
              case _MoreToolChoice.diff:
                widget.onOpenKind(AgentDrawerTab.diff);
              case _MoreToolChoice.artifact:
                widget.onOpenKind(AgentDrawerTab.artifact);
              case _MoreToolChoice.newTerminal:
                if (widget.onNewTerminal != null) {
                  widget.onNewTerminal!();
                } else {
                  widget.onOpenKind(AgentDrawerTab.terminal);
                }
              case _MoreToolChoice.context:
                widget.onOpenKind(AgentDrawerTab.context);
              case _MoreToolChoice.memory:
                widget.onOpenKind(AgentDrawerTab.memory);
              case _MoreToolChoice.mcp:
                widget.onOpenKind(AgentDrawerTab.mcp);
              case _MoreToolChoice.runs:
                widget.onOpenKind(AgentDrawerTab.runs);
            }
          },
          items: [
            MenuItem(
              value: _MoreToolChoice.files,
              label: 'Files',
              selected: active?.kind == AgentDrawerTab.files,
            ),
            MenuItem(
              value: _MoreToolChoice.diff,
              label: 'Changes',
              selected: active?.kind == AgentDrawerTab.diff,
            ),
            MenuItem(
              value: _MoreToolChoice.artifact,
              label: 'Artifacts',
              selected: active?.kind == AgentDrawerTab.artifact,
            ),
            const MenuItem(
              value: _MoreToolChoice.newTerminal,
              label: 'New Terminal',
            ),
            MenuItem(
              value: _MoreToolChoice.context,
              label: 'Context',
              selected: active?.kind == AgentDrawerTab.context,
              dividerBefore: true,
            ),
            MenuItem(
              value: _MoreToolChoice.memory,
              label: memoriesCount > 0 ? 'Memory ($memoriesCount)' : 'Memory',
              selected: active?.kind == AgentDrawerTab.memory,
            ),
            MenuItem(
              value: _MoreToolChoice.mcp,
              label: mcpCount > 0 ? 'MCP Servers ($mcpCount)' : 'MCP Servers',
              selected: active?.kind == AgentDrawerTab.mcp,
            ),
            MenuItem(
              value: _MoreToolChoice.runs,
              label: 'Activity & Session',
              selected: active?.kind == AgentDrawerTab.runs,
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
