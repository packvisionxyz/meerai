import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../api/workspace_vcs_models.dart';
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
import 'drawer/studio_project_tab.dart';
import 'drawer/studio_review_tab.dart';
import 'drawer/studio_runs_tab.dart';
import 'viewports/worker_jobs_view.dart';

enum StudioDrawerTab {
  launcher('New Tab', Icons.search),
  chat('Chat', Icons.chat_bubble_outline),
  review('Review', Icons.inbox_outlined),
  files('Files', Icons.folder_outlined),
  changes('Changes', Icons.difference_outlined),
  workers('Workers & Models', Icons.groups_outlined),
  runs('Worker Runs', Icons.play_circle_outline),
  project('Project', Icons.workspaces_outlined),
  terminal('Terminal', Icons.terminal);

  const StudioDrawerTab(this.label, this.icon);
  final String label;
  final IconData icon;
}

class StudioRightTabInstance {
  const StudioRightTabInstance({
    required this.id,
    required this.kind,
    required this.title,
  });

  final String id;
  final StudioDrawerTab kind;
  final String title;
}

enum _StudioMoreChoice {
  chat,
  review,
  files,
  changes,
  workers,
  runs,
  project,
  newTerminal,
}

class StudioDrawerPanel extends StatefulWidget {
  const StudioDrawerPanel({
    super.key,
    required this.client,
    this.bridge,
    required this.project,
    required this.manifest,
    required this.tabs,
    required this.activeTabId,
    required this.onSelectTab,
    required this.onCloseTab,
    required this.onNewLauncherTab,
    required this.onOpenKind,
    this.onNewTerminal,
    this.onOpenFileInDrawer,
    this.fileOpenRequest,
    this.onOpenChanges,
    this.onOpenBoard,
    this.ideLauncher,
    this.refreshRevision = 0,
    this.providersRevision = 0,
    this.onNeedsReviewCountChanged,
    this.onNeedsReviewChanged,
    required this.onToggleModule,
    required this.onSaveDefaults,
    this.onOpenStudioDefaults,
    this.onOpenProviders,
    this.onOpenMcpVault,
    this.onOpenProjectSettings,
    required this.onClose,
    this.terminalKeys,
    this.chatTabContent,
    this.showChatTab = true,
  });

  final StudioApiClient? client;
  final MeeraiRustBridge? bridge;
  final StudioProjectInfo project;
  final StudioManifestDoc? manifest;
  final List<StudioRightTabInstance> tabs;
  final String? activeTabId;
  final ValueChanged<String> onSelectTab;
  final ValueChanged<String> onCloseTab;
  final VoidCallback onNewLauncherTab;
  final ValueChanged<StudioDrawerTab> onOpenKind;
  final VoidCallback? onNewTerminal;
  final ValueChanged<String>? onOpenFileInDrawer;
  final WorkspaceFileOpenRequest? fileOpenRequest;
  final VoidCallback? onOpenChanges;
  final VoidCallback? onOpenBoard;
  final IdeLauncher? ideLauncher;
  final int refreshRevision;
  final int providersRevision;
  final ValueChanged<int>? onNeedsReviewCountChanged;
  final ValueChanged<StudioNeedsReviewInfo>? onNeedsReviewChanged;
  final ValueChanged<String> onToggleModule;
  final Future<void> Function({String? provider, String? model, String? effort})
  onSaveDefaults;
  final VoidCallback? onOpenStudioDefaults;
  final VoidCallback? onOpenProviders;
  final VoidCallback? onOpenMcpVault;
  final VoidCallback? onOpenProjectSettings;
  final VoidCallback onClose;
  final Map<String, GlobalKey>? terminalKeys;
  final Widget? chatTabContent;
  final bool showChatTab;

  @override
  State<StudioDrawerPanel> createState() => _StudioDrawerPanelState();
}

class _StudioDrawerPanelState extends State<StudioDrawerPanel> {
  StudioNeedsReviewInfo _needsReview = const StudioNeedsReviewInfo();
  List<AgentFileChange> _gitChanges = const [];
  String? _loadedGitProjectId;
  String? _requestedDiffPath;

  @override
  void initState() {
    super.initState();
    unawaited(_loadNeedsReview());
    _maybeLoadGitChanges();
  }

  @override
  void didUpdateWidget(covariant StudioDrawerPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.project.id != widget.project.id) {
      _gitChanges = const [];
      _loadedGitProjectId = null;
      _requestedDiffPath = null;
      unawaited(_loadNeedsReview());
    } else if (oldWidget.refreshRevision != widget.refreshRevision ||
        !identical(oldWidget.client, widget.client)) {
      unawaited(_loadNeedsReview());
    }
    _maybeLoadGitChanges();
  }

  void _maybeLoadGitChanges() {
    final active = _activeTab;
    if ((active?.kind == StudioDrawerTab.files ||
            active?.kind == StudioDrawerTab.changes) &&
        _loadedGitProjectId != widget.project.id) {
      unawaited(_loadGitChanges(widget.project.id));
    }
  }

  Future<void> _loadGitChanges(String projectId) async {
    _loadedGitProjectId = projectId;
    final client = widget.client;
    if (client == null) return;
    try {
      final info = await client.listGitChanges(projectId);
      if (!mounted || widget.project.id != projectId) return;
      final normalized = WorkspaceGitChangesInfo(
        scopeId: info.projectId,
        isGitRepo: info.isGitRepo,
        entries: info.entries
            .map(
              (entry) => WorkspaceGitChangeEntryInfo(
                status: entry.status,
                path: entry.path,
                staged: entry.staged,
                unstaged: entry.unstaged,
              ),
            )
            .toList(growable: false),
      );
      setState(() {
        _gitChanges = workspaceGitChangesToAgentChanges(normalized);
      });
    } catch (_) {}
  }

  Future<void> _loadNeedsReview() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final nr = await client.fetchNeedsReview(widget.project.id);
      if (!mounted) return;
      setState(() => _needsReview = nr);
      widget.onNeedsReviewCountChanged?.call(nr.totalCount);
      widget.onNeedsReviewChanged?.call(nr);
    } catch (_) {}
  }

  StudioRightTabInstance? get _activeTab {
    final activeId = widget.activeTabId;
    if (activeId == null || widget.tabs.isEmpty) return null;
    for (final t in widget.tabs) {
      if (t.id == activeId) return t;
    }
    return null;
  }

  Widget _buildLauncher() {
    final total = _needsReview.totalCount;
    final reviewItems = <DrawerLauncherContextItem>[
      for (final item in _needsReview.approvals.take(6))
        DrawerLauncherContextItem(
          icon: Icons.gpp_maybe_outlined,
          title: '${item.roleId} · ${item.toolName}',
          subtitle: item.summary,
          trailing: 'APPROVAL',
          onTap: () => widget.onOpenKind(StudioDrawerTab.review),
        ),
      for (final q in _needsReview.questions.take(4))
        DrawerLauncherContextItem(
          icon: Icons.help_outline,
          title: '${q.roleId} question',
          trailing: 'QUESTION',
          onTap: () => widget.onOpenKind(StudioDrawerTab.review),
        ),
      for (final cr in _needsReview.changeRequests.take(4))
        DrawerLauncherContextItem(
          icon: Icons.difference_outlined,
          title: cr.issueKey.isNotEmpty
              ? '${cr.issueKey} · ${cr.title}'
              : cr.title,
          subtitle: cr.lastReviewSummary,
          trailing: cr.reviewerRunning ? 'REVIEWING' : 'CR',
          onTap: () => widget.onOpenKind(StudioDrawerTab.review),
        ),
      if (_needsReview.changeRequests.isEmpty)
        for (final crId in _needsReview.changeRequestsInReview.take(4))
          DrawerLauncherContextItem(
            icon: Icons.difference_outlined,
            title: crId,
            trailing: 'CR',
            onTap: () => widget.onOpenKind(StudioDrawerTab.review),
          ),
    ];

    return DrawerLauncher(
      searchKey: const Key('studio-drawer-launcher-search'),
      searchHint: 'Jump to tool or pending review item…',
      actions: [
        if (widget.showChatTab)
          DrawerLauncherAction(
            tileKey: const Key('studio-launcher-open-chat'),
            icon: Icons.chat_bubble_outline,
            title: 'Chat',
            subtitle: 'Talk to Director, Product Manager, or specialist workers about this view.',
            onTap: () => widget.onOpenKind(StudioDrawerTab.chat),
          ),
        DrawerLauncherAction(
          tileKey: const Key('studio-launcher-open-review'),
          icon: Icons.inbox_outlined,
          title: 'Review',
          subtitle: 'Pending approvals, worker questions, and CRs in review.',
          badge: total > 0 ? '$total' : null,
          onTap: () => widget.onOpenKind(StudioDrawerTab.review),
        ),
        DrawerLauncherAction(
          tileKey: const Key('studio-launcher-open-files'),
          icon: Icons.folder_outlined,
          title: 'Files',
          subtitle: 'Inspect and open project files with Git status.',
          onTap: () => widget.onOpenKind(StudioDrawerTab.files),
        ),
        DrawerLauncherAction(
          tileKey: const Key('studio-launcher-open-changes'),
          icon: Icons.difference_outlined,
          title: 'Changes',
          subtitle: 'Review git diffs and stage project changes.',
          badge: _gitChanges.isNotEmpty ? '${_gitChanges.length}' : null,
          onTap: () => widget.onOpenKind(StudioDrawerTab.changes),
        ),
        DrawerLauncherAction(
          tileKey: const Key('studio-launcher-open-workers'),
          icon: Icons.groups_outlined,
          title: 'Workers & Models',
          subtitle: 'Configure specialist roles, models, and spend caps.',
          onTap: () => widget.onOpenKind(StudioDrawerTab.workers),
        ),
        DrawerLauncherAction(
          tileKey: const Key('studio-launcher-open-runs'),
          icon: Icons.play_circle_outline,
          title: 'Worker Runs',
          subtitle: 'Monitor background worker runs, task outputs, and logs.',
          onTap: () => widget.onOpenKind(StudioDrawerTab.runs),
        ),
        DrawerLauncherAction(
          tileKey: const Key('studio-launcher-open-project'),
          icon: Icons.workspaces_outlined,
          title: 'Project',
          subtitle: 'Project summary, default model, and module toggles.',
          badge: widget.project.modules.isNotEmpty
              ? '${widget.project.modules.length}'
              : null,
          onTap: () => widget.onOpenKind(StudioDrawerTab.project),
        ),
        if (widget.onOpenProjectSettings != null)
          DrawerLauncherAction(
            tileKey: const Key('studio-launcher-open-settings'),
            icon: Icons.tune_outlined,
            title: 'Project Settings',
            subtitle: 'Constitution, budgets, MCPs, network, and custom roles.',
            onTap: widget.onOpenProjectSettings!,
          ),
        DrawerLauncherAction(
          tileKey: const Key('studio-launcher-open-terminal'),
          icon: Icons.terminal,
          title: 'Terminal',
          subtitle: 'Open a local shell inside ${widget.project.name}.',
          onTap: () => widget.onOpenKind(StudioDrawerTab.terminal),
        ),
      ],
      sections: [
        if (reviewItems.isNotEmpty)
          DrawerLauncherSection(
            title: 'NEEDS REVIEW ($total)',
            items: reviewItems,
          ),
      ],
    );
  }

  Widget _buildTerminalBridgeFallback(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      key: const Key('studio-drawer-terminal'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          margin: const EdgeInsets.fromLTRB(8, 4, 8, 4),
          padding: const EdgeInsets.all(8),
          decoration: BoxDecoration(
            color: colors.tintFill(colors.warning),
            borderRadius: AppRadii.radiusMd,
          ),
          child: Text(
            'Local terminal runs under your OS user account. This is NOT a sandbox.',
            style: TextStyle(
              fontSize: 12.0,
              fontWeight: FontWeight.w500,
              color: colors.warning,
            ),
          ),
        ),
        Expanded(
          child: Center(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Text(
                'Connect the desktop bridge to open a live PTY inside ${widget.project.rootPath}.',
                textAlign: TextAlign.center,
                style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildTabContent(
    BuildContext context,
    DrawerTabInstance<StudioDrawerTab> tab,
    bool isActive,
  ) {
    return switch (tab.kind) {
      StudioDrawerTab.launcher => _buildLauncher(),
      StudioDrawerTab.chat => widget.chatTabContent ?? const SizedBox.shrink(),
      StudioDrawerTab.review => StudioReviewDrawerTab(
        client: widget.client,
        projectId: widget.project.id,
        refreshRevision: widget.refreshRevision,
        onOpenBoard: widget.onOpenBoard,
        onNeedsReviewChanged: (nr) {
          _needsReview = nr;
          widget.onNeedsReviewCountChanged?.call(nr.totalCount);
          widget.onNeedsReviewChanged?.call(nr);
        },
      ),
      StudioDrawerTab.files => WorkspaceFilesPanel(
        workspaceRoot: widget.project.rootPath,
        gitChanges: _gitChanges,
        openRequest: widget.fileOpenRequest,
        onOpenInDiff: (path) {
          setState(() => _requestedDiffPath = path);
          widget.onOpenKind(StudioDrawerTab.changes);
        },
        onRefreshGit: () => unawaited(_loadGitChanges(widget.project.id)),
        bridge: widget.bridge,
        ideLauncher: widget.ideLauncher,
      ),
      StudioDrawerTab.changes =>
        widget.client == null
            ? const SidebarEmptyState(
                icon: Icons.difference_outlined,
                title: 'Daemon not connected',
                description: 'Connect the daemon to review git changes.',
              )
            : WorkspaceChangesPanel(
                adapter: widget.client!.toChangesAdapter(widget.project.id),
                workspaceRoot: widget.project.rootPath,
                initialPath: _requestedDiffPath,
                keyPrefix: 'studio',
                bridge: widget.bridge,
                ideLauncher: widget.ideLauncher,
                onOpenInFiles: widget.onOpenFileInDrawer,
              ),
      StudioDrawerTab.workers => Padding(
        padding: const EdgeInsets.all(12),
        child: WorkerJobsView(
          client: widget.client,
          project: widget.project,
          manifest: widget.manifest,
          showLaunchpad: false,
          showJobs: false,
          onOpenStudioDefaults: widget.onOpenStudioDefaults,
          onOpenProviders: widget.onOpenProviders,
          onOpenMcpVault: widget.onOpenMcpVault,
        ),
      ),
      StudioDrawerTab.runs => StudioRunsDrawerTab(
        client: widget.client,
        project: widget.project,
        refreshRevision: widget.refreshRevision,
        onOpenBoard: widget.onOpenBoard,
        onOpenWorkers: () => widget.onOpenKind(StudioDrawerTab.workers),
      ),
      StudioDrawerTab.project => StudioProjectDrawerTab(
        client: widget.client,
        project: widget.project,
        manifest: widget.manifest,
        onToggleModule: widget.onToggleModule,
        onSaveDefaults: widget.onSaveDefaults,
        onOpenProjectSettings: widget.onOpenProjectSettings,
        providersRevision: widget.providersRevision,
      ),
      StudioDrawerTab.terminal => const SizedBox.shrink(),
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final active = _activeTab;
    final tabInstances = [
      for (final tab in widget.tabs)
        DrawerTabInstance<StudioDrawerTab>(
          id: tab.id,
          kind: tab.kind,
          title: tab.title,
        ),
    ];

    return Container(
      key: const Key('studio-right-drawer'),
      color: Colors.transparent,
      child: TabbedDrawerShell<StudioDrawerTab>(
        tabBarKey: const Key('studio-drawer-tab-bar'),
        newTabButtonKey: const Key('studio-drawer-new-tab'),
        closePaneButtonKey: const Key('studio-right-drawer-close'),
        tabs: tabInstances,
        activeTabId: active?.id,
        onSelectTab: widget.onSelectTab,
        onCloseTab: widget.onCloseTab,
        onNewLauncherTab: widget.onNewLauncherTab,
        onClosePane: widget.onClose,
        iconForKind: (kind) => kind.icon,
        terminalKind: StudioDrawerTab.terminal,
        workingDirectory: widget.project.rootPath,
        bridge: widget.bridge,
        terminalKeys: widget.terminalKeys,
        extraTerminalCheck: () => widget.bridge == null,
        terminalFallbackBuilder: _buildTerminalBridgeFallback,
        chipKeyBuilder: (tab) =>
            Key('studio-drawer-tab-${tab.kind.name}-${tab.id}'),
        closeKeyBuilder: (tab) => Key('close-studio-drawer-tab-${tab.id}'),
        launcherBuilder: (_) => _buildLauncher(),
        tabContentBuilder: _buildTabContent,
        quickActions: [
          if (widget.showChatTab)
            DrawerTabIconButton(
              buttonKey: const Key('studio-drawer-tab-chat'),
              tooltip: 'Chat',
              icon: Icons.chat_bubble_outline,
              iconSize: 14.5,
              active: active?.kind == StudioDrawerTab.chat,
              onPressed: () => widget.onOpenKind(StudioDrawerTab.chat),
            ),
          DrawerTabIconButton(
            buttonKey: const Key('studio-drawer-tab-review'),
            tooltip: 'Review',
            icon: Icons.inbox_outlined,
            iconSize: 14.5,
            active: active?.kind == StudioDrawerTab.review,
            onPressed: () => widget.onOpenKind(StudioDrawerTab.review),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('studio-drawer-tab-files'),
            tooltip: 'Files',
            icon: Icons.folder_outlined,
            iconSize: 14.5,
            active: active?.kind == StudioDrawerTab.files,
            onPressed: () => widget.onOpenKind(StudioDrawerTab.files),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('studio-drawer-tab-changes'),
            tooltip: 'Changes',
            icon: Icons.difference_outlined,
            iconSize: 14.5,
            active: active?.kind == StudioDrawerTab.changes,
            onPressed: () => widget.onOpenKind(StudioDrawerTab.changes),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('studio-drawer-tab-workers'),
            tooltip: 'Workers & Models',
            icon: Icons.groups_outlined,
            iconSize: 14.5,
            active: active?.kind == StudioDrawerTab.workers,
            onPressed: () => widget.onOpenKind(StudioDrawerTab.workers),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('studio-drawer-tab-runs'),
            tooltip: 'Worker Runs',
            icon: Icons.play_circle_outline,
            iconSize: 14.5,
            active: active?.kind == StudioDrawerTab.runs,
            onPressed: () => widget.onOpenKind(StudioDrawerTab.runs),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('studio-drawer-tab-project'),
            tooltip: 'Project',
            icon: Icons.workspaces_outlined,
            iconSize: 14.5,
            active: active?.kind == StudioDrawerTab.project,
            onPressed: () => widget.onOpenKind(StudioDrawerTab.project),
          ),
          DrawerTabIconButton(
            buttonKey: const Key('studio-drawer-tab-terminal'),
            tooltip: 'Terminal',
            icon: Icons.terminal,
            iconSize: 14.5,
            active: active?.kind == StudioDrawerTab.terminal,
            onPressed: () => widget.onOpenKind(StudioDrawerTab.terminal),
          ),
        ],
        moreMenu: PopupMenu<_StudioMoreChoice>(
          key: const Key('studio-drawer-more-tools'),
          tooltip: 'Open tool',
          onSelected: (choice) {
            switch (choice) {
              case _StudioMoreChoice.chat:
                widget.onOpenKind(StudioDrawerTab.chat);
              case _StudioMoreChoice.review:
                widget.onOpenKind(StudioDrawerTab.review);
              case _StudioMoreChoice.files:
                widget.onOpenKind(StudioDrawerTab.files);
              case _StudioMoreChoice.changes:
                widget.onOpenKind(StudioDrawerTab.changes);
              case _StudioMoreChoice.workers:
                widget.onOpenKind(StudioDrawerTab.workers);
              case _StudioMoreChoice.runs:
                widget.onOpenKind(StudioDrawerTab.runs);
              case _StudioMoreChoice.project:
                widget.onOpenKind(StudioDrawerTab.project);
              case _StudioMoreChoice.newTerminal:
                if (widget.onNewTerminal != null) {
                  widget.onNewTerminal!();
                } else {
                  widget.onOpenKind(StudioDrawerTab.terminal);
                }
            }
          },
          items: [
            if (widget.showChatTab)
              MenuItem(
                value: _StudioMoreChoice.chat,
                label: 'Chat',
                selected: active?.kind == StudioDrawerTab.chat,
              ),
            MenuItem(
              value: _StudioMoreChoice.review,
              label: 'Review',
              selected: active?.kind == StudioDrawerTab.review,
            ),
            MenuItem(
              value: _StudioMoreChoice.files,
              label: 'Files',
              selected: active?.kind == StudioDrawerTab.files,
            ),
            MenuItem(
              value: _StudioMoreChoice.changes,
              label: 'Changes',
              selected: active?.kind == StudioDrawerTab.changes,
            ),
            MenuItem(
              value: _StudioMoreChoice.workers,
              label: 'Workers & Models',
              selected: active?.kind == StudioDrawerTab.workers,
            ),
            MenuItem(
              value: _StudioMoreChoice.runs,
              label: 'Worker Runs',
              selected: active?.kind == StudioDrawerTab.runs,
            ),
            MenuItem(
              value: _StudioMoreChoice.project,
              label: 'Project',
              selected: active?.kind == StudioDrawerTab.project,
            ),
            const MenuItem(
              value: _StudioMoreChoice.newTerminal,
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
