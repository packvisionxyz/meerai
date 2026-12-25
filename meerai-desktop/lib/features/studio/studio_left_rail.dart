import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/studio_api_client.dart';
import '../../shell/file_ops_service.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/workspace_files_panel.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/list_row.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/rail_chrome.dart';
import '../../ui/widgets/rail_session_summary.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/segmented_control.dart';
import 'studio_controller.dart';
import 'studio_thread_scope.dart';

class StudioLeftRail extends StatefulWidget {
  const StudioLeftRail({
    super.key,
    required this.controller,
    required this.project,
    this.sidebarHeader,
    required this.assetSearchController,
    required this.explorerTab,
    required this.onExplorerTabChanged,
    required this.threadsForScope,
    required this.activeThreadByScope,
    required this.splitDeskEnabled,
    required this.onNewProject,
    required this.onOpenExistingProject,
    required this.onRevealFolder,
    required this.onRenameProject,
    required this.onConfirmRemoveProject,
    required this.onCreateSession,
    required this.onSelectSession,
    required this.onDeleteSession,
    this.onCompactSession,
    required this.onOpenProjectSettings,
    this.onOpenGlobalSettings,
    required this.categoryIconFor,
    this.ideLauncher,
    this.fileOps,
  });

  final StudioController controller;
  final StudioProjectInfo? project;
  final Widget? sidebarHeader;
  final TextEditingController assetSearchController;
  final int explorerTab;
  final ValueChanged<int> onExplorerTabChanged;
  final List<StudioThreadInfo> Function(String scope) threadsForScope;
  final Map<String, String?> activeThreadByScope;
  final bool splitDeskEnabled;
  final VoidCallback onNewProject;
  final VoidCallback onOpenExistingProject;
  final ValueChanged<String> onRevealFolder;
  final ValueChanged<StudioProjectInfo> onRenameProject;
  final ValueChanged<StudioProjectInfo> onConfirmRemoveProject;
  final ValueChanged<String> onCreateSession;
  final void Function(String scope, String threadId) onSelectSession;
  final void Function(String scope, StudioThreadInfo thread) onDeleteSession;
  final void Function(String scope, StudioThreadInfo thread)? onCompactSession;
  final VoidCallback onOpenProjectSettings;
  final VoidCallback? onOpenGlobalSettings;
  final IconData Function(String id) categoryIconFor;
  final IdeLauncher? ideLauncher;
  final DesktopFileOpsService? fileOps;

  @override
  State<StudioLeftRail> createState() => _StudioLeftRailState();
}

class _StudioLeftRailState extends State<StudioLeftRail> {
  final Set<String> _expandedScopes = {};

  bool _isThreadSelected(String scope, StudioThreadInfo thread) {
    return widget.controller.activeTab == scope &&
        widget.activeThreadByScope[scope] == thread.id &&
        (scope == 'chat' || widget.splitDeskEnabled);
  }

  Widget _buildSessionRow(
    BuildContext context,
    String scope,
    StudioThreadInfo thread,
  ) {
    final enabled = widget.controller.client != null;
    final isWorking = thread.status == 'running';
    final hasAttention =
        thread.status == 'waiting_approval' ||
        thread.status == 'waiting_question';
    final title = studioDisplayTitleForThread(thread, scope);
    final summaryStatus = isWorking
        ? RailSessionStatus.working
        : (hasAttention
            ? RailSessionStatus.attention
            : RailSessionStatus.idle);
    final statusDetail = isWorking
        ? 'Working'
        : (thread.status == 'waiting_approval'
            ? 'Waiting for approval'
            : (thread.status == 'waiting_question'
                ? 'Waiting for answer'
                : 'Idle'));
    final scopeLabel = switch (scope) {
      'board' => 'Board',
      'changes' => 'Git Changes',
      _ => 'Chat',
    };
    return RailSessionRow(
      rowKey: Key('studio-sidebar-thread-${thread.id}'),
      title: title,
      selected: _isThreadSelected(scope, thread),
      updatedAtMs: thread.updatedAtMs,
      isWorking: isWorking,
      workingIndicatorKey: Key('studio-sidebar-thread-loading-${thread.id}'),
      hasPendingAttention: hasAttention,
      enabled: enabled,
      onTap: () => widget.onSelectSession(scope, thread.id),
      summary: RailSessionSummary(
        id: thread.sessionId ?? thread.id,
        title: title,
        modeLabel: 'Studio',
        status: summaryStatus,
        statusDetail: statusDetail,
        workspaceLabel: widget.project?.name,
        workspacePath: widget.project?.rootPath,
        contextLabel: scopeLabel,
        roleLabel: thread.roleId,
        createdAtMs: thread.createdAtMs,
        updatedAtMs: thread.updatedAtMs,
      ),
      menuKey: Key('studio-sidebar-thread-menu-${thread.id}'),
      menuTooltip: 'Session actions',
      onMenuSelected: (choice) {
        switch (choice) {
          case 'open':
            if (enabled) widget.onSelectSession(scope, thread.id);
          case 'compact':
            if (enabled) widget.onCompactSession?.call(scope, thread);
          case 'copy_id':
            unawaited(
              Clipboard.setData(
                ClipboardData(text: thread.sessionId ?? thread.id),
              ),
            );
          case 'delete':
            if (enabled) widget.onDeleteSession(scope, thread);
        }
      },
      menuItems: [
        MenuItem(value: 'open', label: 'Open session', enabled: enabled),
        if (widget.onCompactSession != null)
          MenuItem(
            value: 'compact',
            label: 'Compact & new session…',
            enabled: enabled,
          ),
        const MenuItem(value: 'copy_id', label: 'Copy session ID'),
        MenuItem(
          value: 'delete',
          label: 'Delete session',
          enabled: enabled,
          destructive: true,
          dividerBefore: true,
        ),
      ],
      deleteKey: Key('studio-sidebar-thread-delete-${thread.id}'),
      deleteTooltip: 'Delete session',
      onDelete: () => widget.onDeleteSession(scope, thread),
      indent: 23,
      bottomSpacing: 2,
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final current = widget.project;
    return ColoredBox(
      color: colors.sidebar,
      child: Padding(
        padding: const EdgeInsets.only(top: 4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (widget.sidebarHeader != null) ...[
                    widget.sidebarHeader!,
                    const SizedBox(height: 6),
                  ],
                  RailPrimaryAction(
                    key: const Key('studio-new-project-btn'),
                    label: 'New project',
                    icon: Icons.add,
                    height: 32,
                    tooltip: 'Create a new Studio project',
                    onTap: controller.client == null
                        ? null
                        : widget.onNewProject,
                  ),
                  const SizedBox(height: 14),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(10, 0, 10, 2),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(
                            'Projects',
                            style: TextStyle(
                              fontSize: 11.5,
                              fontWeight: FontWeight.w500,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                        PopupMenu<String>(
                          key: const Key('studio-add-project-menu'),
                          enabled: controller.client != null,
                          tooltip: 'Add or open project',
                          onSelected: (choice) {
                            if (choice == 'new') {
                              widget.onNewProject();
                            } else {
                              widget.onOpenExistingProject();
                            }
                          },
                          items: const [
                            MenuItem(value: 'new', label: 'New project…'),
                            MenuItem(
                              value: 'open',
                              label: 'Open existing folder…',
                            ),
                          ],
                          child: SizedBox(
                            width: 22,
                            height: 22,
                            child: Icon(
                              Icons.add,
                              size: 14,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
            if (controller.projects.isNotEmpty) ...[
              const SizedBox(height: 4),
              ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 150),
                child: ListView(
                  shrinkWrap: true,
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  children: [
                    for (final item in controller.projects)
                      _ProjectRow(
                        project: item,
                        selected: item.id == current?.id,
                        onTap: () => unawaited(
                          controller.selectProject(item.id),
                        ),
                        onOpenFolder: () => widget.onRevealFolder(item.rootPath),
                        onRename: () => widget.onRenameProject(item),
                        onCopyPath: () {
                          Clipboard.setData(ClipboardData(text: item.rootPath));
                          ScaffoldMessenger.of(context).showSnackBar(
                            const SnackBar(
                              content: Text('Copied project path.'),
                            ),
                          );
                        },
                        onRemove: () => widget.onConfirmRemoveProject(item),
                      ),
                  ],
                ),
              ),
            ],
            if (current != null) ...[
              const SizedBox(height: 12),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 0, 14, 4),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        current.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 11.5,
                          fontWeight: FontWeight.w500,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                    Tooltip(
                      message: 'Open project folder',
                      child: InkWell(
                        key: const Key('studio-open-folder-btn'),
                        borderRadius: AppRadii.radiusSm,
                        onTap: () => widget.onRevealFolder(current.rootPath),
                        child: SizedBox(
                          width: 22,
                          height: 22,
                          child: Icon(
                            Icons.folder_open_outlined,
                            size: 13.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ),
                    Tooltip(
                      message: 'Copy project path',
                      child: InkWell(
                        key: const Key('studio-copy-path-btn'),
                        borderRadius: AppRadii.radiusSm,
                        onTap: () {
                          Clipboard.setData(
                            ClipboardData(text: current.rootPath),
                          );
                          ScaffoldMessenger.of(context).showSnackBar(
                            const SnackBar(
                              content: Text('Copied project path.'),
                            ),
                          );
                        },
                        child: SizedBox(
                          width: 22,
                          height: 22,
                          child: Icon(
                            Icons.copy_outlined,
                            size: 13,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ),
                    Tooltip(
                      message: 'Reindex project assets',
                      child: InkWell(
                        key: const Key('studio-reindex-btn'),
                        borderRadius: AppRadii.radiusSm,
                        onTap: controller.reindexing
                            ? null
                            : () => unawaited(
                                controller.reindexActiveProject(),
                              ),
                        child: SizedBox(
                          width: 22,
                          height: 22,
                          child: Icon(
                            Icons.refresh,
                            size: 13.5,
                            color: controller.reindexing
                                ? colors.mutedForeground.withValues(alpha: 0.4)
                                : colors.mutedForeground,
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 280),
                child: SingleChildScrollView(
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      for (final nav in const [
                        (
                          scope: 'chat',
                          title: 'Chat',
                          tooltip:
                              'Talk to Director, Product Manager, Critic QA, or specialist workers',
                          icon: Icons.chat_bubble_outline,
                          key: Key('studio-nav-threads'),
                        ),
                        (
                          scope: 'board',
                          title: 'Board',
                          tooltip:
                              'Scope milestones and Change Requests with Product Manager',
                          icon: Icons.view_kanban_outlined,
                          key: Key('studio-nav-board'),
                        ),
                        (
                          scope: 'changes',
                          title: 'Git Changes',
                          tooltip:
                              'Review uncommitted Git diffs and stage files',
                          icon: Icons.difference_outlined,
                          key: Key('studio-nav-changes'),
                        ),
                      ])
                        ...() {
                          final scopedThreads = widget.threadsForScope(
                            nav.scope,
                          );
                          final visibleThreads = scopedThreads
                              .take(kRailVisibleLimit)
                              .toList(growable: false);
                          final overflowThreads = scopedThreads
                              .skip(kRailVisibleLimit)
                              .toList(growable: false);
                          final scopeKey = '${current.id}:${nav.scope}';
                          final expanded = _expandedScopes.contains(scopeKey);
                          final hasVisibleSelectedChild =
                              (expanded ? scopedThreads : visibleThreads).any(
                                (thread) => _isThreadSelected(nav.scope, thread),
                              );
                          final hasActiveHidden = overflowThreads.any(
                            (thread) =>
                                _isThreadSelected(nav.scope, thread) ||
                                thread.status == 'running' ||
                                thread.status == 'waiting_approval' ||
                                thread.status == 'waiting_question',
                          );
                          return [
                            Tooltip(
                              message: nav.tooltip,
                              child: RailRow(
                                key: nav.key,
                                title: nav.title,
                                icon: nav.icon,
                                selected:
                                    controller.activeTab == nav.scope &&
                                    !hasVisibleSelectedChild,
                                revealTrailingOnHover: true,
                                onTap: () => controller.selectTab(nav.scope),
                                trailing: Tooltip(
                                  message: 'New ${nav.title} session',
                                  child: InkWell(
                                    key: Key('studio-new-session-${nav.scope}'),
                                    borderRadius: AppRadii.radiusSm,
                                    onTap: controller.client == null
                                        ? null
                                        : () =>
                                              widget.onCreateSession(nav.scope),
                                    child: SizedBox(
                                      width: 22,
                                      height: 22,
                                      child: Icon(
                                        Icons.add,
                                        size: 14,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                            for (final thread in visibleThreads)
                              _buildSessionRow(context, nav.scope, thread),
                            if (overflowThreads.isNotEmpty)
                              CollapsibleOverflow(
                                toggleKey: Key('studio-show-more-${nav.scope}'),
                                expanded: expanded,
                                hiddenCount: overflowThreads.length,
                                hasActiveHidden: hasActiveHidden,
                                onToggle: () => setState(() {
                                  if (expanded) {
                                    _expandedScopes.remove(scopeKey);
                                  } else {
                                    _expandedScopes.add(scopeKey);
                                  }
                                }),
                                children: [
                                  for (final thread in overflowThreads)
                                    _buildSessionRow(
                                      context,
                                      nav.scope,
                                      thread,
                                    ),
                                ],
                              ),
                          ];
                        }(),
                      Tooltip(
                        message:
                            'Constitution, team roles, models, MCPs, budgets, and modules',
                        child: RailRow(
                          key: const Key('studio-project-settings-btn'),
                          title: 'Project Settings',
                          icon: Icons.tune_outlined,
                          selected: false,
                          onTap: widget.onOpenProjectSettings,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(height: 10),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 10),
                child: SegmentedControl<int>(
                  expand: true,
                  value: widget.explorerTab,
                  onChanged: widget.onExplorerTabChanged,
                  options: const [
                    SegmentOption(
                      value: 0,
                      label: 'Files',
                      optionKey: Key('studio-explorer-tab-files'),
                    ),
                    SegmentOption(
                      value: 1,
                      label: 'Assets',
                      optionKey: Key('studio-explorer-tab-assets'),
                    ),
                    SegmentOption(
                      value: 2,
                      label: 'Tools',
                      optionKey: Key('studio-explorer-tab-tools'),
                    ),
                  ],
                ),
              ),
              const SizedBox(height: 6),
              Expanded(
                child: switch (widget.explorerTab) {
                  0 => (current.rootPath.trim().isNotEmpty &&
                          Directory(current.rootPath).existsSync())
                      ? WorkspaceFilesPanel(
                          key: ValueKey('studio-rail-files-${current.id}'),
                          workspaceRoot: current.rootPath,
                          displayMode: WorkspaceFilesDisplayMode.treeOnly,
                          selectedFilePath: controller.activeTab == 'files'
                              ? controller.selectedFilePath
                              : null,
                          onFileSelected: (relPath) =>
                              unawaited(controller.openFilePreview(relPath)),
                          onOpenInDiff: (_) => controller.selectTab('changes'),
                          ideLauncher: widget.ideLauncher,
                          fileOps: widget.fileOps,
                        )
                      : StudioFileTreeSection(controller: controller),
                  1 => _AssetTreeSection(
                    controller: controller,
                    searchController: widget.assetSearchController,
                  ),
                  _ => _ModuleCategoryRail(
                    categories: controller.activeCategories
                        .where((c) => c.moduleId != null)
                        .toList(growable: false),
                    activeTab: controller.activeTab,
                    onSelect: controller.selectTab,
                    categoryIconFor: widget.categoryIconFor,
                  ),
                },
              ),
            ] else
              const Spacer(),
            RailSettingsFooter(onTap: widget.onOpenGlobalSettings),
          ],
        ),
      ),
    );
  }
}

class _ProjectRow extends StatelessWidget {
  const _ProjectRow({
    required this.project,
    required this.selected,
    required this.onTap,
    required this.onOpenFolder,
    required this.onRename,
    required this.onCopyPath,
    required this.onRemove,
  });

  final StudioProjectInfo project;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback onOpenFolder;
  final VoidCallback onRename;
  final VoidCallback onCopyPath;
  final VoidCallback onRemove;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 1),
      child: RailRow(
        key: Key('studio-project-${project.id}'),
        title: project.name,
        icon: Icons.folder_outlined,
        selected: selected,
        revealTrailingOnHover: !selected,
        onTap: onTap,
        metaText: studioModuleLabel(project.studioKind),
        trailing: PopupMenu<String>(
          tooltip: 'Project actions',
          onSelected: (choice) {
            switch (choice) {
              case 'rename':
                onRename();
              case 'open_folder':
                onOpenFolder();
              case 'copy_path':
                onCopyPath();
              case 'remove':
                onRemove();
            }
          },
          items: [
            MenuItem(
              itemKey: Key('studio-project-rename-${project.id}'),
              value: 'rename',
              label: 'Rename project…',
              icon: Icons.drive_file_rename_outline,
            ),
            const MenuItem(
              value: 'open_folder',
              label: 'Open folder',
              icon: Icons.folder_open_outlined,
            ),
            const MenuItem(
              value: 'copy_path',
              label: 'Copy project path',
              icon: Icons.copy_outlined,
            ),
            const MenuItem(
              value: 'remove',
              label: 'Remove from registry',
              icon: Icons.delete_outline,
              destructive: true,
              dividerBefore: true,
            ),
          ],
          child: SizedBox(
            width: 22,
            height: 22,
            child: Icon(
              Icons.more_horiz,
              size: 14,
              color: colors.mutedForeground,
            ),
          ),
        ),
      ),
    );
  }
}

class _ModuleCategoryRail extends StatelessWidget {
  const _ModuleCategoryRail({
    required this.categories,
    required this.activeTab,
    required this.onSelect,
    required this.categoryIconFor,
  });

  final List<StudioNavCategory> categories;
  final String activeTab;
  final ValueChanged<String> onSelect;
  final IconData Function(String id) categoryIconFor;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (categories.isEmpty) {
      return const SidebarEmptyState(
        icon: Icons.extension_outlined,
        title: 'No module tools',
        description: 'Enable modules in Project Settings.',
      );
    }
    final sections = <String, List<StudioNavCategory>>{};
    for (final cat in categories) {
      sections.putIfAbsent(cat.section, () => []).add(cat);
    }
    return ListView(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 2),
      children: [
        for (final entry in sections.entries) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(6, 8, 6, 4),
            child: Text(
              entry.key,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontSize: 11.5,
                fontWeight: FontWeight.w500,
                color: colors.mutedForeground,
              ),
            ),
          ),
          for (final cat in entry.value)
            Padding(
              padding: const EdgeInsets.only(bottom: 1),
              child: RailRow(
                key: Key('studio-rail-${cat.id}'),
                title: cat.label,
                icon: categoryIconFor(cat.id),
                selected: activeTab == cat.id,
                metaText: cat.phaseLabel,
                onTap: () => onSelect(cat.id),
              ),
            ),
        ],
      ],
    );
  }
}

class _AssetTreeSection extends StatelessWidget {
  const _AssetTreeSection({
    required this.controller,
    required this.searchController,
  });

  final StudioController controller;
  final TextEditingController searchController;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final items = controller.filteredAssets;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 2, 8, 4),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  'Assets (${items.length})',
                  style: TextStyle(
                    fontSize: 11.5,
                    fontWeight: FontWeight.w500,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              IconButton(
                key: const Key('studio-reindex-assets-btn'),
                tooltip: 'Reindex project assets',
                iconSize: 14,
                visualDensity: VisualDensity.compact,
                onPressed: controller.reindexing
                    ? null
                    : () => unawaited(controller.reindexActiveProject()),
                icon: const Icon(Icons.refresh),
              ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(10, 0, 10, 6),
          child: SearchField(
            fieldKey: const Key('studio-asset-search'),
            controller: searchController,
            hintText: 'Filter assets…',
            compact: true,
            pill: false,
            onChanged: controller.setAssetFilter,
            onClear: () {
              searchController.clear();
              controller.setAssetFilter('');
            },
          ),
        ),
        Expanded(
          child: items.isEmpty
              ? Padding(
                  padding: const EdgeInsets.all(12),
                  child: Text(
                    'No indexed assets yet.',
                    style: TextStyle(
                      fontSize: 11.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                )
              : ListView.builder(
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  itemCount: items.length,
                  itemBuilder: (context, idx) {
                    final asset = items[idx];
                    final active =
                        controller.activeTab == 'asset_preview' &&
                        controller.activeAssetId == asset.id;
                    return GestureDetector(
                      key: Key('studio-asset-row-${asset.id}'),
                      onTap: () => controller.openAsset(asset, pin: false),
                      onDoubleTap: () => controller.openAsset(asset, pin: true),
                      child: Container(
                        height: 28,
                        padding: const EdgeInsets.symmetric(horizontal: 8),
                        decoration: BoxDecoration(
                          color: active
                              ? colors.sidebarAccent
                              : Colors.transparent,
                          borderRadius: AppRadii.radiusSm,
                        ),
                        child: Row(
                          children: [
                            Icon(
                              Icons.perm_media_outlined,
                              size: 13.5,
                              color: colors.mutedForeground,
                            ),
                            const SizedBox(width: 6),
                            Expanded(
                              child: Text(
                                asset.fileName,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 12,
                                  color: active
                                      ? colors.foregroundStrong
                                      : colors.foreground,
                                ),
                              ),
                            ),
                            Text(
                              asset.kind,
                              style: TextStyle(
                                fontSize: 10,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ],
                        ),
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}

class StudioFileTreeSection extends StatelessWidget {
  const StudioFileTreeSection({super.key, required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 2, 6, 2),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  controller.currentDir.isEmpty
                      ? '/'
                      : '/${controller.currentDir}',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              IconButton(
                tooltip: controller.showHiddenFiles
                    ? 'Hide dotfiles'
                    : 'Show dotfiles',
                iconSize: 13.5,
                visualDensity: VisualDensity.compact,
                onPressed: () => unawaited(controller.toggleShowHiddenFiles()),
                icon: Icon(
                  controller.showHiddenFiles
                      ? Icons.visibility_outlined
                      : Icons.visibility_off_outlined,
                ),
              ),
              IconButton(
                tooltip: 'Refresh directory',
                iconSize: 13.5,
                visualDensity: VisualDensity.compact,
                onPressed: controller.dirLoading
                    ? null
                    : () => unawaited(
                        controller.navigateDir(controller.currentDir),
                      ),
                icon: const Icon(Icons.refresh),
              ),
            ],
          ),
        ),
        Expanded(
          child: controller.dirLoading && controller.dirEntries.isEmpty
              ? const Center(
                  child: SizedBox(
                    width: 16,
                    height: 16,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  ),
                )
              : controller.dirError != null
              ? Padding(
                  padding: const EdgeInsets.all(10),
                  child: Text(
                    controller.dirError!,
                    style: TextStyle(
                      fontSize: 11.5,
                      color: colors.destructive,
                    ),
                  ),
                )
              : ListView(
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  children: [
                    if (controller.parentDir != null)
                      InkWell(
                        key: const Key('studio-file-parent'),
                        onTap: () => unawaited(controller.navigateUp()),
                        borderRadius: AppRadii.radiusSm,
                        child: Container(
                          height: 26,
                          padding: const EdgeInsets.symmetric(horizontal: 6),
                          child: Row(
                            children: [
                              Icon(
                                Icons.arrow_upward,
                                size: 12.5,
                                color: colors.mutedForeground,
                              ),
                              const SizedBox(width: 6),
                              Text(
                                '..',
                                style: TextStyle(
                                  fontSize: 12,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    for (final entry in controller.dirEntries)
                      InkWell(
                        key: Key('studio-file-entry-${entry.relPath}'),
                        onTap: () => entry.isDir
                            ? unawaited(controller.navigateDir(entry.relPath))
                            : unawaited(
                                controller.openFilePreview(entry.relPath),
                              ),
                        borderRadius: AppRadii.radiusSm,
                        child: Container(
                          height: 26,
                          padding: const EdgeInsets.symmetric(horizontal: 6),
                          decoration: BoxDecoration(
                            color:
                                controller.selectedFilePath == entry.relPath &&
                                    controller.activeTab == 'files'
                                ? colors.sidebarAccent
                                : Colors.transparent,
                            borderRadius: AppRadii.radiusSm,
                          ),
                          child: Row(
                            children: [
                              Icon(
                                entry.isDir
                                    ? Icons.folder_outlined
                                    : Icons.insert_drive_file_outlined,
                                size: 13.5,
                                color: entry.isDir
                                    ? colors.primary
                                    : colors.mutedForeground,
                              ),
                              const SizedBox(width: 6),
                              Expanded(
                                child: Text(
                                  entry.name,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 12,
                                    color: colors.foreground,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                  ],
                ),
        ),
      ],
    );
  }
}
