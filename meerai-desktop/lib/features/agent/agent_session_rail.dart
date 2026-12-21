import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../theme/app_theme.dart';
import '../../ui/format/relative_time.dart';
import '../../ui/settings_window.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/copy_button.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/list_row.dart';
import '../../ui/widgets/merge_context_dialog.dart';
import '../../ui/widgets/path_picker_dialog.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/rail_organize_menu.dart';
import '../../ui/widgets/status_badge.dart';
import 'agent_controller.dart';

final RegExp _rawSessionIdPattern = RegExp(r'^ses-[a-f0-9-]+$');

class _AgentRailRow {
  const _AgentRailRow({
    required this.id,
    required this.title,
    required this.cwd,
    this.status,
    this.updatedAtMs = 0,
  });

  final String id;
  final String title;
  final String cwd;
  final String? status;
  final int updatedAtMs;
}

class _ProjectGroup {
  const _ProjectGroup({
    required this.cwd,
    required this.label,
    required this.isActiveWorkspace,
    required this.rows,
    required this.latestUpdatedAtMs,
  });

  final String cwd;
  final String label;
  final bool isActiveWorkspace;
  final List<_AgentRailRow> rows;
  final int latestUpdatedAtMs;
}

String _normalizeCwd(String raw) {
  var path = raw.trim();
  while (path.length > 1 && (path.endsWith('/') || path.endsWith('\\'))) {
    path = path.substring(0, path.length - 1);
  }
  return path;
}

String _displayTaskTitle(String? rawTitle, String id) {
  final trimmed = rawTitle?.trim() ?? '';
  if (trimmed.isEmpty || _rawSessionIdPattern.hasMatch(trimmed)) {
    return 'New task';
  }
  return trimmed;
}

class AgentSessionRail extends StatefulWidget {
  const AgentSessionRail({
    super.key,
    required this.controller,
    this.header,
    this.enabled = true,
    this.pickDirectory,
    this.onOpenFiles,
    this.onOpenInspector,
    this.onOpenArtifacts,
    this.onOpenMcp,
    this.onOpenSettings,
    this.changedFilesCount = 0,
    this.sessionOrder = const <String, List<String>>{},
    this.onReorderSessions,
    this.hiddenWorkspaces = const <String>[],
    this.onSetWorkspaceHidden,
  });

  final AgentController controller;
  final Widget? header;
  final bool enabled;
  final PickDirectoryCallback? pickDirectory;
  final VoidCallback? onOpenFiles;
  final VoidCallback? onOpenInspector;
  final VoidCallback? onOpenArtifacts;
  final VoidCallback? onOpenMcp;
  final VoidCallback? onOpenSettings;
  final int changedFilesCount;
  final Map<String, List<String>> sessionOrder;
  final void Function(String groupKey, List<String> orderedIds)?
  onReorderSessions;
  final List<String> hiddenWorkspaces;
  final Future<void> Function(String path, bool hidden)? onSetWorkspaceHidden;

  @override
  State<AgentSessionRail> createState() => _AgentSessionRailState();
}

class _AgentSessionRailState extends State<AgentSessionRail> {
  final ScrollController _railScrollCtrl = ScrollController();
  final Set<String> _collapsedProjects = {};
  final Set<String> _expandedProjects = {};
  final Map<String, List<String>> _localOrderOverrides = {};
  final Set<String> _localHiddenWorkspaces = {};
  final Map<String, GlobalKey> _groupHeaderKeys = {};
  RailGroupBy _groupBy = RailGroupBy.directory;
  RailSortBy _sortBy = RailSortBy.manual;
  RailFilter _filter = RailFilter.all;
  bool _showHiddenFolders = false;
  bool _flatExpanded = false;

  Set<String> get _effectiveHiddenWorkspaces {
    if (widget.onSetWorkspaceHidden != null) {
      return widget.hiddenWorkspaces.map(_normalizeCwd).toSet();
    }
    return {
      ...widget.hiddenWorkspaces.map(_normalizeCwd),
      ..._localHiddenWorkspaces.map(_normalizeCwd),
    };
  }

  Future<void> _setWorkspaceHidden(String rawPath, bool hidden) async {
    final normalized = _normalizeCwd(rawPath);
    if (normalized.isEmpty) return;
    if (widget.onSetWorkspaceHidden != null) {
      await widget.onSetWorkspaceHidden!(normalized, hidden);
    } else {
      setState(() {
        if (hidden) {
          _localHiddenWorkspaces.add(normalized);
        } else {
          _localHiddenWorkspaces.remove(normalized);
        }
      });
    }
  }

  bool _isRowWorking(_AgentRailRow row, String? activeSessionId) {
    if (row.status == 'running') return true;
    if (row.id != activeSessionId) return false;
    final active = widget.controller.activeSession;
    return (active?.streamingText.isNotEmpty ?? false) ||
        (active?.streamingReasoning.isNotEmpty ?? false);
  }

  bool _isRowAttention(_AgentRailRow row, String? activeSessionId) {
    if (widget.controller.hasPendingAttention(row.id)) return true;
    if (row.id != activeSessionId) return false;
    final active = widget.controller.activeSession;
    return (active?.pendingApprovals.isNotEmpty ?? false) ||
        (active?.pendingQuestions.isNotEmpty ?? false);
  }

  bool _matchesFilter(_AgentRailRow row, String? activeSessionId) {
    return switch (_filter) {
      RailFilter.all => true,
      RailFilter.working => _isRowWorking(row, activeSessionId),
      RailFilter.attention => _isRowAttention(row, activeSessionId),
    };
  }

  List<_AgentRailRow> _sortRows(
    List<_AgentRailRow> rows, {
    required String orderKey,
  }) {
    final copy = rows.toList();
    switch (_sortBy) {
      case RailSortBy.manual:
        copy.sort((a, b) {
          final timeCmp = b.updatedAtMs.compareTo(a.updatedAtMs);
          if (timeCmp != 0) return timeCmp;
          return a.id.compareTo(b.id);
        });
        final savedOrder =
            _localOrderOverrides[orderKey] ?? widget.sessionOrder[orderKey];
        return applySessionOrder(
          copy,
          idOf: (row) => row.id,
          savedOrder: savedOrder,
        );
      case RailSortBy.recent:
        copy.sort((a, b) {
          final timeCmp = b.updatedAtMs.compareTo(a.updatedAtMs);
          if (timeCmp != 0) return timeCmp;
          return a.id.compareTo(b.id);
        });
        return copy;
      case RailSortBy.name:
        copy.sort((a, b) {
          final nameCmp = a.title.toLowerCase().compareTo(
            b.title.toLowerCase(),
          );
          if (nameCmp != 0) return nameCmp;
          return a.id.compareTo(b.id);
        });
        return copy;
    }
  }

  List<_AgentRailRow> _collectAllRows() {
    final controller = widget.controller;
    final byId = <String, _AgentRailRow>{};
    for (final stored in controller.history) {
      final storedCwd = _normalizeCwd(stored.cwd ?? '');
      byId[stored.id] = _AgentRailRow(
        id: stored.id,
        title: _displayTaskTitle(stored.title, stored.id),
        cwd: storedCwd,
        updatedAtMs: stored.updatedAtMs,
      );
    }
    for (final live in controller.sessions) {
      if (live.transient) continue;
      final liveCwd = _normalizeCwd(live.cwd ?? '');
      final prev = byId[live.id];
      final resolvedCwd = liveCwd.isNotEmpty ? liveCwd : (prev?.cwd ?? '');
      byId[live.id] = _AgentRailRow(
        id: live.id,
        title: _displayTaskTitle(live.title, live.id),
        cwd: resolvedCwd,
        status: live.status,
        updatedAtMs: live.updatedAtMs > 0
            ? live.updatedAtMs
            : (prev?.updatedAtMs ?? 0),
      );
    }
    return byId.values.toList(growable: false);
  }

  Future<void> _showManageDirectoriesDialog(BuildContext context) async {
    await showManageDirectoriesDialog(
      context,
      title: 'Manage Working Directories',
      description:
          'Switch active folders, hide inactive projects from the sidebar, or remove their tasks.',
      emptyTitle: 'No working directories yet',
      emptyDescription: 'Open a repository folder to start organizing tasks.',
      countUnitSingular: 'task',
      countUnitPlural: 'tasks',
      listenable: widget.controller,
      itemsBuilder: () {
        final controller = widget.controller;
        final activeRoot = _normalizeCwd(
          controller.activeSession?.summary.cwd ?? '',
        );
        final activeId = controller.activeSessionId;
        final branch = controller.hostInfo?.gitBranch;
        final hiddenSet = _effectiveHiddenWorkspaces;
        final grouped = <String, List<_AgentRailRow>>{};
        if (activeRoot.isNotEmpty) {
          grouped[activeRoot] = <_AgentRailRow>[];
        }
        for (final row in _collectAllRows()) {
          grouped.putIfAbsent(row.cwd, () => <_AgentRailRow>[]).add(row);
        }
        final items = <ManagedDirectoryItem>[];
        for (final entry in grouped.entries) {
          final isActive = entry.key == activeRoot && activeRoot.isNotEmpty;
          final runningCount = entry.value
              .where((r) => _isRowWorking(r, activeId))
              .length;
          items.add(
            ManagedDirectoryItem(
              path: entry.key,
              label: entry.key.isEmpty ? 'No workspace' : p.basename(entry.key),
              sessionCount: entry.value.length,
              runningCount: runningCount,
              isActive: isActive,
              isHidden: !isActive && hiddenSet.contains(entry.key),
              branch: isActive ? branch : null,
            ),
          );
        }
        items.sort((a, b) {
          if (a.isActive != b.isActive) return a.isActive ? -1 : 1;
          return a.label.toLowerCase().compareTo(b.label.toLowerCase());
        });
        return items;
      },
      onOpen: (item) async {
        if (item.path.isEmpty || item.isActive) return;
        if (widget.controller.isRunning) {
          if (!context.mounted) return;
          final confirmed = await showConfirmDialog(
            context,
            title: 'Switch workspace?',
            message:
                'A turn is currently running. Switch workspace to "${item.path}"?',
            confirmLabel: 'Switch',
            confirmKey: const Key('confirm-switch-workspace-button'),
          );
          if (!confirmed) return;
        }
        await widget.controller.switchWorkspace(item.path);
      },
      onToggleHidden: (item) => _setWorkspaceHidden(item.path, !item.isHidden),
      onRemove: (item) async {
        final rows = _collectAllRows()
            .where((r) => r.cwd == item.path)
            .toList(growable: false);
        if (rows.isEmpty) {
          await _setWorkspaceHidden(item.path, true);
          return;
        }
        if (!context.mounted) return;
        final confirmed = await showConfirmDialog(
          context,
          title: 'Remove "${item.label}" tasks?',
          message:
              'Delete ${rows.length} ${rows.length == 1 ? "task" : "tasks"} associated with "${item.path}"? Files on disk are not deleted.',
          confirmLabel: 'Delete tasks',
          confirmKey: Key('confirm-remove-dir-${item.label}'),
        );
        if (!confirmed) return;
        for (final row in rows) {
          await widget.controller.deleteSession(row.id);
        }
      },
      removeTooltip: 'Delete tasks for this folder',
      primaryAddLabel: 'Open folder…',
      onPrimaryAdd: () => _showOpenFolderDialog(context),
    );
  }

  @override
  void dispose() {
    _railScrollCtrl.dispose();
    super.dispose();
  }

  GlobalKey _headerKeyFor(String cwd) {
    return _groupHeaderKeys.putIfAbsent(cwd, GlobalKey.new);
  }

  void _settleScrollAfterCollapse(String cwd) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      if (_railScrollCtrl.positions.length == 1) {
        final pos = _railScrollCtrl.position;
        if (pos.pixels > pos.maxScrollExtent) {
          pos.jumpTo(pos.maxScrollExtent);
        }
      }
      final headerCtx = _groupHeaderKeys[cwd]?.currentContext;
      if (headerCtx != null) {
        unawaited(
          Scrollable.ensureVisible(
            headerCtx,
            alignment: 0.0,
            duration: Duration.zero,
          ),
        );
      }
    });
  }

  String _formatRelativeTime(int updatedAtMs) =>
      formatRelativeTime(updatedAtMs);

  Future<void> _showOpenFolderDialog(BuildContext context) async {
    final path = await showPathPickerDialog(
      context,
      title: 'Open Workspace Folder',
      confirmLabel: 'Open',
      hintText: '/path/to/repository',
      inputKey: const Key('agent-workspace-path-input'),
      confirmKey: const Key('confirm-open-workspace-button'),
      initialPath: widget.controller.workspaceRoot,
      pickDirectory: widget.pickDirectory,
    );
    if (path != null && path.isNotEmpty) {
      if (widget.controller.isRunning) {
        if (!context.mounted) return;
        final confirmed = await showConfirmDialog(
          context,
          title: 'Switch workspace?',
          message: 'A turn is currently running. Switch workspace to "$path"?',
          confirmLabel: 'Switch',
          confirmKey: const Key('confirm-switch-workspace-button'),
        );
        if (!confirmed) return;
      }
      await widget.controller.switchWorkspace(path);
    }
  }

  Future<void> _confirmDeleteSession(
    BuildContext context,
    String sessionId,
    String title,
  ) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Delete task?',
      message: 'Delete "$title"? This removes the task transcript.',
      confirmLabel: 'Delete',
      confirmKey: const Key('confirm-delete-session-button'),
    );
    if (confirmed) {
      await widget.controller.deleteSession(sessionId);
    }
  }

  Future<void> _showCompactDialog(
    BuildContext context,
    String sessionId,
    String title,
  ) async {
    final focus = await showTextPromptDialog(
      context,
      title: 'Compact context',
      message: 'Summarize older messages in "$title" to free context space.',
      label: 'Focus (optional)',
      hintText: 'Preserve decisions, API names, or failing tests…',
      confirmLabel: 'Compact',
      confirmKey: const Key('confirm-compact-session-button'),
      icon: Icons.compress_outlined,
    );
    if (focus != null) {
      await widget.controller.compactSessionById(
        sessionId,
        focus: focus.isEmpty ? null : focus,
      );
    }
  }

  Future<void> _showMergeDialog(
    BuildContext context,
    _AgentRailRow source,
    List<_AgentRailRow> candidates,
  ) async {
    if (candidates.isEmpty) return;
    final result = await showMergeContextDialog(
      context,
      targets: [
        for (final row in candidates)
          MergeContextTarget(id: row.id, label: row.title),
      ],
      targetLabel: 'Target task',
      description:
          'Send a concise handoff summary from "${source.title}" to another task.',
      confirmKey: const Key('confirm-merge-session-button'),
    );
    if (result != null) {
      await widget.controller.mergeSessionContext(
        sourceSessionId: source.id,
        targetSessionId: result.targetId,
        compactTargetFirst: result.compactFirst,
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final activeRoot = _normalizeCwd(
      controller.activeSession?.summary.cwd ?? '',
    );
    final branch = controller.hostInfo?.gitBranch;
    final activeHasPending =
        (controller.activeSession?.pendingApprovals.isNotEmpty ?? false) ||
        (controller.activeSession?.pendingQuestions.isNotEmpty ?? false);

    final hiddenSet = _effectiveHiddenWorkspaces;
    final activeId = controller.activeSessionId;
    final allRows = _collectAllRows()
      ..sort((a, b) {
        final timeCmp = b.updatedAtMs.compareTo(a.updatedAtMs);
        if (timeCmp != 0) return timeCmp;
        return a.id.compareTo(b.id);
      });
    final filteredRows = allRows
        .where((row) => _matchesFilter(row, activeId))
        .toList(growable: false);

    final groupedMap = <String, List<_AgentRailRow>>{};
    if (activeRoot.isNotEmpty && _filter == RailFilter.all) {
      groupedMap[activeRoot] = <_AgentRailRow>[];
    }
    for (final row in filteredRows) {
      final isHidden =
          row.cwd != activeRoot && hiddenSet.contains(row.cwd);
      if (isHidden && !_showHiddenFolders) continue;
      groupedMap.putIfAbsent(row.cwd, () => <_AgentRailRow>[]).add(row);
    }

    final groups = <_ProjectGroup>[];
    for (final entry in groupedMap.entries) {
      final orderKey = 'agent:${entry.key}';
      final orderedRows = _sortRows(entry.value, orderKey: orderKey);
      final latest = orderedRows.isEmpty
          ? 0
          : orderedRows
                .map((r) => r.updatedAtMs)
                .reduce((a, b) => a > b ? a : b);
      final label = entry.key.isEmpty ? 'No workspace' : p.basename(entry.key);
      groups.add(
        _ProjectGroup(
          cwd: entry.key,
          label: label,
          isActiveWorkspace: entry.key == activeRoot && activeRoot.isNotEmpty,
          rows: orderedRows,
          latestUpdatedAtMs: latest,
        ),
      );
    }

    groups.sort((a, b) {
      if (_sortBy == RailSortBy.name) {
        return a.label.toLowerCase().compareTo(b.label.toLowerCase());
      }
      final timeCmp = b.latestUpdatedAtMs.compareTo(a.latestUpdatedAtMs);
      if (timeCmp != 0) return timeCmp;
      return a.label.toLowerCase().compareTo(b.label.toLowerCase());
    });

    final allCollapsed =
        groups.isNotEmpty &&
        groups.every((g) => _collapsedProjects.contains(g.cwd));
    final flatRows = _sortRows(
      filteredRows
          .where(
            (row) =>
                _showHiddenFolders ||
                row.cwd == activeRoot ||
                !hiddenSet.contains(row.cwd),
          )
          .toList(growable: false),
      orderKey: 'agent:flat',
    );

    return Container(
      color: Colors.transparent,
      padding: const EdgeInsets.only(top: 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 10),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (widget.header != null) ...[
                  widget.header!,
                  const SizedBox(height: 6),
                ],
                RailPrimaryAction(
                  key: const Key('agent-new-session-button'),
                  label: 'New task',
                  icon: Icons.add,
                  tooltip: 'Start a new task in this workspace',
                  onTap: widget.enabled ? () => controller.createSession() : null,
                ),
                if (widget.onOpenFiles != null ||
                    widget.onOpenInspector != null ||
                    widget.onOpenArtifacts != null ||
                    widget.onOpenMcp != null) ...[
                  const SizedBox(height: 6),
                  if (widget.onOpenFiles != null)
                    RailRow(
                      key: const Key('agent-open-files-button'),
                      title: 'Files',
                      icon: Icons.folder_outlined,
                      onTap: widget.onOpenFiles,
                    ),
                  if (widget.onOpenInspector != null) ...[
                    if (widget.onOpenFiles != null) const SizedBox(height: 1),
                    RailRow(
                      key: const Key('agent-open-diff-button'),
                      title: widget.changedFilesCount > 0
                          ? 'Changes (${widget.changedFilesCount})'
                          : 'Review',
                      icon: Icons.difference_outlined,
                      onTap: widget.onOpenInspector,
                    ),
                  ],
                  if (widget.onOpenArtifacts != null) ...[
                    if (widget.onOpenFiles != null ||
                        widget.onOpenInspector != null)
                      const SizedBox(height: 1),
                    RailRow(
                      key: const Key('agent-open-artifacts-button'),
                      title: 'Artifacts',
                      icon: Icons.article_outlined,
                      onTap: widget.onOpenArtifacts,
                    ),
                  ],
                  if (widget.onOpenMcp != null) ...[
                    if (widget.onOpenFiles != null ||
                        widget.onOpenInspector != null ||
                        widget.onOpenArtifacts != null)
                      const SizedBox(height: 1),
                    RailRow(
                      key: const Key('agent-open-mcp-button'),
                      title: 'MCP & Plugins',
                      icon: Icons.extension_outlined,
                      onTap: widget.onOpenMcp,
                    ),
                  ],
                ],
                const SizedBox(height: 12),
                Padding(
                  padding: const EdgeInsets.fromLTRB(6, 0, 2, 4),
                  child: Row(
                    children: [
                      Expanded(
                        child: Text(
                          'Projects',
                          style: TextStyle(
                            fontSize: 11.0,
                            fontWeight: FontWeight.w500,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      RailOrganizeButton(
                        buttonKey: const Key('agent-projects-manage-button'),
                        state: RailOrganizeState(
                          directoryGroupLabel: 'Project',
                          flatGroupLabel: 'All tasks',
                          groupBy: _groupBy,
                          sortBy: _sortBy,
                          filter: _filter,
                          toggleLabel: 'Show Hidden Folders',
                          toggleValue: _showHiddenFolders,
                          addDirectoryLabel: 'Open folder…',
                          allCollapsed: allCollapsed,
                        ),
                        actions: RailOrganizeActions(
                          onGroupByChanged: (next) =>
                              setState(() => _groupBy = next),
                          onSortByChanged: (next) =>
                              setState(() => _sortBy = next),
                          onFilterChanged: (next) =>
                              setState(() => _filter = next),
                          onToggleChanged: (next) =>
                              setState(() => _showHiddenFolders = next),
                          onManageDirectories: () =>
                              unawaited(_showManageDirectoriesDialog(context)),
                          onAddDirectory: () =>
                              unawaited(_showOpenFolderDialog(context)),
                          onToggleCollapseAll: () {
                            setState(() {
                              if (allCollapsed) {
                                _collapsedProjects.clear();
                              } else {
                                _collapsedProjects.addAll(
                                  groups.map((g) => g.cwd),
                                );
                              }
                            });
                          },
                        ),
                        enabled: widget.enabled,
                      ),
                      const SizedBox(width: 2),
                      IconButton(
                        key: const Key('agent-open-folder-button'),
                        tooltip: 'Open folder',
                        onPressed: widget.enabled
                            ? () => _showOpenFolderDialog(context)
                            : null,
                        icon: Icon(
                          Icons.drive_folder_upload_outlined,
                          size: 14.5,
                          color: colors.mutedForeground,
                        ),
                        constraints: const BoxConstraints.tightFor(
                          width: 24,
                          height: 24,
                        ),
                        padding: EdgeInsets.zero,
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
          Expanded(
            child: _groupBy == RailGroupBy.flat
                ? (flatRows.isEmpty
                      ? SidebarEmptyState(
                          icon: Icons.chat_bubble_outline,
                          title: _filter == RailFilter.all
                              ? 'No tasks yet'
                              : 'No matching tasks',
                          description: _filter == RailFilter.all
                              ? 'Start a new task or open a workspace folder.'
                              : 'Try changing the active sidebar filter.',
                          margin: const EdgeInsets.symmetric(
                            horizontal: 12,
                            vertical: AppSpacing.sm,
                          ),
                        )
                      : ListView(
                          controller: _railScrollCtrl,
                          padding: const EdgeInsets.symmetric(horizontal: 10),
                          children: [
                            for (final row in flatRows.take(
                              _flatExpanded
                                  ? flatRows.length
                                  : kRailVisibleLimit * 2,
                            ))
                              _buildRow(
                                context,
                                row,
                                allRows: allRows,
                                activeHasPending: activeHasPending,
                              ),
                            if (flatRows.length > kRailVisibleLimit * 2)
                              CollapsibleOverflow(
                                toggleKey: const Key('agent-flat-show-more'),
                                expanded: _flatExpanded,
                                hiddenCount:
                                    flatRows.length -
                                    kRailVisibleLimit * 2,
                                hasActiveHidden: false,
                                onToggle: () => setState(
                                  () => _flatExpanded = !_flatExpanded,
                                ),
                                children: const [],
                              ),
                          ],
                        ))
                : (groups.isEmpty
                      ? SidebarEmptyState(
                          icon: Icons.chat_bubble_outline,
                          title: _filter == RailFilter.all
                              ? 'No tasks yet'
                              : 'No matching tasks',
                          description: _filter == RailFilter.all
                              ? 'Start a new task or open a workspace folder.'
                              : 'Try changing the active sidebar filter.',
                          margin: const EdgeInsets.symmetric(
                            horizontal: 12,
                            vertical: AppSpacing.sm,
                          ),
                        )
                      : ListView(
                          controller: _railScrollCtrl,
                          padding: const EdgeInsets.symmetric(horizontal: 10),
                          children: [
                            for (var i = 0; i < groups.length; i++) ...[
                              if (i > 0) const SizedBox(height: 8),
                              _buildProjectSection(
                                context,
                                groups[i],
                                allRows: allRows,
                                branch: groups[i].isActiveWorkspace
                                    ? branch
                                    : null,
                                activeHasPending: activeHasPending,
                              ),
                            ],
                          ],
                        )),
          ),
          if (widget.onOpenSettings != null) ...[
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
              child: Material(
                color: Colors.transparent,
                borderRadius: AppRadii.radiusMd,
                child: InkWell(
                  key: const Key('open-settings-button'),
                  borderRadius: AppRadii.radiusMd,
                  hoverColor: colors.hoverSurface,
                  onTap: widget.onOpenSettings,
                  child: Container(
                    height: 32,
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    child: Row(
                      children: [
                        Icon(
                          Icons.settings_outlined,
                          size: 15,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 8),
                        Text(
                          'Settings',
                          style: TextStyle(
                            fontSize: 13.0,
                            fontWeight: FontWeight.w400,
                            color: colors.sidebarForeground,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ] else
            const SizedBox(height: 8),
        ],
      ),
    );
  }

  Widget _buildProjectSection(
    BuildContext context,
    _ProjectGroup group, {
    required List<_AgentRailRow> allRows,
    String? branch,
    required bool activeHasPending,
  }) {
    final colors = AppColors.of(context);
    final collapsed = _collapsedProjects.contains(group.cwd);
    final expanded = _expandedProjects.contains(group.cwd);
    final orderKey = 'agent:${group.cwd}';
    final allIds = group.rows.map((r) => r.id).toList(growable: false);
    final visibleRows = group.rows
        .take(kRailVisibleLimit)
        .toList(growable: false);
    final overflowRows = group.rows
        .skip(kRailVisibleLimit)
        .toList(growable: false);
    final hasActiveHidden = overflowRows.any(
      (row) =>
          row.id == widget.controller.activeSessionId ||
          row.status == 'running' ||
          widget.controller.hasPendingAttention(row.id) ||
          (row.id == widget.controller.activeSessionId && activeHasPending),
    );

    void handleReorder(String draggedId, String targetId) {
      final nextOrder = computeReorderedSessionIds(allIds, draggedId, targetId);
      if (identical(nextOrder, allIds)) return;
      setState(() => _localOrderOverrides[orderKey] = nextOrder);
      widget.onReorderSessions?.call(orderKey, nextOrder);
    }

    Widget buildDraggableRow(_AgentRailRow row, int index) {
      return DraggableSessionRow(
        key: Key('session-row-${row.id}'),
        groupKey: orderKey,
        itemId: row.id,
        index: index,
        dragLabel: row.title,
        enabled: widget.enabled && group.rows.length > 1,
        onReorder: handleReorder,
        child: _buildRow(
          context,
          row,
          allRows: allRows,
          activeHasPending: activeHasPending,
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        KeyedSubtree(
          key: _headerKeyFor(group.cwd),
          child: _ProjectGroupHeader(
            groupKey: Key('agent-project-group-${group.label}'),
            addButtonKey: Key('agent-new-session-in-${group.label}'),
            menuKey: Key('project-menu-${group.label}'),
            label: group.label,
            fullPath: group.cwd,
            branch: branch,
            collapsed: collapsed,
            isActive: group.isActiveWorkspace,
            onToggle: () {
              setState(() {
                if (collapsed) {
                  _collapsedProjects.remove(group.cwd);
                } else {
                  _collapsedProjects.add(group.cwd);
                }
              });
            },
            onNewSession: !widget.enabled || group.cwd.isEmpty
                ? null
                : () => widget.controller.createSession(cwd: group.cwd),
            onOpenInspector: widget.onOpenInspector,
          ),
        ),
        if (!collapsed) ...[
          if (group.rows.isEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(24, 3, 8, 4),
              child: Text(
                'No tasks yet.',
                style: TextStyle(
                  fontSize: 12.0,
                  color: colors.mutedForeground.withValues(alpha: 0.72),
                ),
              ),
            )
          else ...[
            for (var i = 0; i < visibleRows.length; i++)
              buildDraggableRow(visibleRows[i], i),
            if (overflowRows.isNotEmpty)
              CollapsibleOverflow(
                toggleKey: Key('agent-show-more-${group.label}'),
                expanded: expanded,
                hiddenCount: overflowRows.length,
                hasActiveHidden: hasActiveHidden,
                onToggle: () {
                  final collapsing = expanded;
                  setState(() {
                    if (expanded) {
                      _expandedProjects.remove(group.cwd);
                    } else {
                      _expandedProjects.add(group.cwd);
                    }
                  });
                  if (collapsing) {
                    _settleScrollAfterCollapse(group.cwd);
                  }
                },
                children: [
                  for (var j = 0; j < overflowRows.length; j++)
                    buildDraggableRow(
                      overflowRows[j],
                      kRailVisibleLimit + j,
                    ),
                ],
              ),
          ],
        ],
      ],
    );
  }

  Widget _buildRow(
    BuildContext context,
    _AgentRailRow row, {
    required List<_AgentRailRow> allRows,
    required bool activeHasPending,
  }) {
    final colors = AppColors.of(context);
    final isSelected = row.id == widget.controller.activeSessionId;
    final isPending =
        widget.controller.hasPendingAttention(row.id) ||
        (isSelected && activeHasPending);
    final isWorking = _isRowWorking(row, widget.controller.activeSessionId);
    final dotColor = isPending && !isWorking ? colors.warning : null;
    final meta = _formatRelativeTime(row.updatedAtMs);
    final mergeTargets = allRows
        .where((candidate) => candidate.id != row.id)
        .toList(growable: false);

    final rowWidget = RailRow(
      title: row.title,
      selected: isSelected,
      metaText: meta.isEmpty ? null : meta,
      metaWidget: isWorking
          ? Tooltip(
              message: 'Working…',
              waitDuration: const Duration(milliseconds: 350),
              child: WorkingDotsIndicator(
                key: Key('session-loading-${row.id}'),
              ),
            )
          : null,
      leading: dotColor == null
          ? null
          : PulsingDot(color: dotColor, pulse: false, size: 5.5),
      onTap: widget.enabled
          ? () => widget.controller.selectSession(row.id)
          : null,
      revealTrailingOnHover: !isSelected,
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          PopupMenu<String>(
            key: Key('session-menu-${row.id}'),
            tooltip: 'Task actions',
            onSelected: (choice) {
              switch (choice) {
                case 'open':
                  if (widget.enabled) {
                    unawaited(widget.controller.selectSession(row.id));
                  }
                case 'compact':
                  if (widget.enabled) {
                    unawaited(_showCompactDialog(context, row.id, row.title));
                  }
                case 'merge':
                  if (widget.enabled && mergeTargets.isNotEmpty) {
                    unawaited(_showMergeDialog(context, row, mergeTargets));
                  }
                case 'fork':
                  if (widget.enabled) {
                    unawaited(widget.controller.forkSessionById(row.id));
                  }
                case 'copy_id':
                  unawaited(Clipboard.setData(ClipboardData(text: row.id)));
                case 'remove':
                  if (widget.enabled) {
                    unawaited(
                      _confirmDeleteSession(context, row.id, row.title),
                    );
                  }
              }
            },
            items: [
              MenuItem(
                value: 'open',
                label: 'Open task',
                enabled: widget.enabled,
              ),
              MenuItem(
                value: 'compact',
                label: 'Compact context…',
                enabled: widget.enabled,
              ),
              MenuItem(
                value: 'merge',
                label: 'Merge context into…',
                enabled: widget.enabled && mergeTargets.isNotEmpty,
              ),
              MenuItem(
                value: 'fork',
                label: 'Fork task',
                enabled: widget.enabled,
              ),
              const MenuItem(value: 'copy_id', label: 'Copy session ID'),
              MenuItem(
                value: 'remove',
                label: 'Remove task',
                enabled: widget.enabled,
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
          IconButton(
            key: Key('delete-session-${row.id}'),
            tooltip: 'Delete task',
            onPressed: widget.enabled
                ? () => _confirmDeleteSession(context, row.id, row.title)
                : null,
            icon: Icon(
              Icons.delete_outline,
              size: 13.5,
              color: colors.mutedForeground,
            ),
            constraints: const BoxConstraints.tightFor(width: 22, height: 22),
            padding: EdgeInsets.zero,
          ),
        ],
      ),
    );

    return Padding(
      padding: const EdgeInsets.only(left: 10, bottom: 2),
      child: isSelected
          ? DecoratedBox(
              position: DecorationPosition.foreground,
              decoration: BoxDecoration(
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.border),
              ),
              child: rowWidget,
            )
          : rowWidget,
    );
  }
}

class _ProjectGroupHeader extends StatefulWidget {
  const _ProjectGroupHeader({
    required this.groupKey,
    required this.addButtonKey,
    required this.menuKey,
    required this.label,
    required this.fullPath,
    required this.collapsed,
    required this.isActive,
    required this.onToggle,
    this.branch,
    this.onNewSession,
    this.onOpenInspector,
  });

  final Key groupKey;
  final Key addButtonKey;
  final Key menuKey;
  final String label;
  final String fullPath;
  final String? branch;
  final bool collapsed;
  final bool isActive;
  final VoidCallback onToggle;
  final VoidCallback? onNewSession;
  final VoidCallback? onOpenInspector;

  @override
  State<_ProjectGroupHeader> createState() => _ProjectGroupHeaderState();
}

class _ProjectGroupHeaderState extends State<_ProjectGroupHeader> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final showMenuIcon = _hovered || widget.isActive;
    return MouseRegion(
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: Tooltip(
        message: widget.fullPath,
        child: Material(
          color: Colors.transparent,
          borderRadius: AppRadii.radiusMd,
          child: InkWell(
            key: widget.groupKey,
            borderRadius: AppRadii.radiusMd,
            hoverColor: colors.hoverSurface,
            onTap: widget.onToggle,
            child: Container(
              height: 28,
              padding: const EdgeInsets.fromLTRB(4, 0, 2, 0),
              child: Row(
                children: [
                  ChevronIcon.disclosure(
                    expanded: !widget.collapsed,
                    size: 13,
                    color: colors.mutedForeground,
                  ),
                  const SizedBox(width: 2),
                  FolderIcon(
                    size: 13.5,
                    color: widget.isActive
                        ? colors.foreground
                        : colors.mutedForeground,
                  ),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Row(
                      children: [
                        Flexible(
                          child: Text(
                            widget.label,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 12.5,
                              fontWeight: FontWeight.w500,
                              color: widget.isActive
                                  ? colors.foreground
                                  : colors.mutedForeground,
                            ),
                          ),
                        ),
                        if (widget.branch != null &&
                            widget.branch!.isNotEmpty) ...[
                          const SizedBox(width: 6),
                          Tooltip(
                            message: 'Git branch: ${widget.branch!}',
                            waitDuration: const Duration(milliseconds: 350),
                            child: ConstrainedBox(
                              constraints: const BoxConstraints(maxWidth: 76),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  BranchIcon(
                                    size: 11.0,
                                    color: colors.mutedForeground.withValues(
                                      alpha: 0.72,
                                    ),
                                  ),
                                  const SizedBox(width: 3),
                                  Flexible(
                                    child: Text(
                                      widget.branch!,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: AppTypography.monoStyle(
                                        11,
                                        color: colors.mutedForeground
                                            .withValues(alpha: 0.72),
                                        height: 1.1,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                  if (widget.onNewSession != null)
                    IgnorePointer(
                      ignoring: !_hovered,
                      child: AnimatedOpacity(
                        duration: const Duration(milliseconds: 110),
                        opacity: _hovered ? 1.0 : 0.0,
                        child: IconButton(
                          key: widget.addButtonKey,
                          tooltip: 'New task in ${widget.label}',
                          onPressed: widget.onNewSession,
                          icon: Icon(
                            Icons.add,
                            size: 14,
                            color: colors.mutedForeground,
                          ),
                          constraints: const BoxConstraints.tightFor(
                            width: 22,
                            height: 22,
                          ),
                          padding: EdgeInsets.zero,
                        ),
                      ),
                    ),
                  PopupMenu<String>(
                    key: widget.menuKey,
                    tooltip: 'Folder actions',
                    onSelected: (choice) {
                      switch (choice) {
                        case 'new_task':
                          widget.onNewSession?.call();
                        case 'copy_path':
                          if (widget.fullPath.isNotEmpty) {
                            unawaited(
                              Clipboard.setData(
                                ClipboardData(text: widget.fullPath),
                              ),
                            );
                          }
                        case 'inspector':
                          widget.onOpenInspector?.call();
                      }
                    },
                    items: [
                      MenuItem(
                        value: 'new_task',
                        label: 'New task in folder',
                        enabled: widget.onNewSession != null,
                      ),
                      MenuItem(
                        value: 'copy_path',
                        label: 'Copy folder path',
                        enabled: widget.fullPath.isNotEmpty,
                      ),
                      MenuItem(
                        value: 'inspector',
                        label: 'Open in Inspector',
                        enabled: widget.onOpenInspector != null,
                      ),
                    ],
                    child: SizedBox(
                      width: 20,
                      height: 22,
                      child: Icon(
                        Icons.more_horiz,
                        size: 13.5,
                        color: colors.mutedForeground.withValues(
                          alpha: showMenuIcon ? 0.9 : 0.0,
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
