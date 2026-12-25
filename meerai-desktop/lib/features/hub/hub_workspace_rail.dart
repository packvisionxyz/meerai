import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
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
import 'hub_controller.dart';
import 'hub_dialogs.dart';
import 'hub_workspace_settings_dialog.dart';

class HubWorkspaceRail extends StatefulWidget {
  const HubWorkspaceRail({
    super.key,
    required this.controller,
    required this.onOpenSettings,
    this.header,
    this.enabled = true,
    this.onOpenGlobalSettings,
    this.pickDirectory,
    this.sessionOrder = const <String, List<String>>{},
    this.onReorderSessions,
  });

  final HubController controller;
  final ValueChanged<HubWorkspaceSection?> onOpenSettings;
  final Widget? header;
  final bool enabled;
  final VoidCallback? onOpenGlobalSettings;
  final PickDirectoryCallback? pickDirectory;
  final Map<String, List<String>> sessionOrder;
  final void Function(String groupKey, List<String> orderedIds)?
  onReorderSessions;

  @override
  State<HubWorkspaceRail> createState() => _HubWorkspaceRailState();
}

class _HubWorkspaceRailState extends State<HubWorkspaceRail> {
  final ScrollController _railScrollCtrl = ScrollController();
  final Set<String> _collapsedWorkspaces = {};
  final Set<String> _expandedWorkspaces = {};
  final Set<String> _expandedWorkerIds = {};
  bool _showStoppedWorkers = false;
  final Map<String, List<String>> _localOrderOverrides = {};
  final Map<String, GlobalKey> _groupHeaderKeys = {};
  RailGroupBy _groupBy = RailGroupBy.directory;
  RailSortBy _sortBy = RailSortBy.manual;
  RailFilter _filter = RailFilter.all;

  bool _threadMatchesFilter(HubThreadSummary thread) {
    return switch (_filter) {
      RailFilter.all => true,
      RailFilter.working => widget.controller.isSessionRunning(
        thread.sessionId,
      ),
      RailFilter.attention => widget.controller.allInboxItems.any(
        (item) => item.sessionId == thread.sessionId,
      ),
    };
  }

  List<HubThreadSummary> _sortThreads(
    List<HubThreadSummary> threads, {
    required String orderKey,
  }) {
    final copy = threads.toList();
    switch (_sortBy) {
      case RailSortBy.manual:
        final savedOrder =
            _localOrderOverrides[orderKey] ?? widget.sessionOrder[orderKey];
        return applySessionOrder(
          copy,
          idOf: (t) => t.sessionId,
          savedOrder: savedOrder,
        );
      case RailSortBy.recent:
        copy.sort((a, b) {
          final cmp = b.updatedAtMs.compareTo(a.updatedAtMs);
          if (cmp != 0) return cmp;
          return a.sessionId.compareTo(b.sessionId);
        });
        return copy;
      case RailSortBy.name:
        copy.sort((a, b) {
          final nameA = _labelFor(a).toLowerCase();
          final nameB = _labelFor(b).toLowerCase();
          final cmp = nameA.compareTo(nameB);
          if (cmp != 0) return cmp;
          return a.sessionId.compareTo(b.sessionId);
        });
        return copy;
    }
  }

  Future<void> _showManageWorkspacesDialog(BuildContext context) async {
    await showManageDirectoriesDialog(
      context,
      title: 'Manage Workspaces',
      description:
          'Select active Hub workspaces, open workspace settings, or remove them from Hub.',
      emptyTitle: 'No workspaces yet',
      emptyDescription: 'Create a workspace or add an existing folder.',
      countUnitSingular: 'chat',
      countUnitPlural: 'chats',
      listenable: widget.controller,
      itemsBuilder: () {
        final controller = widget.controller;
        final selected = controller.selectedWorkspace;
        final items = <ManagedDirectoryItem>[];
        for (final ws in controller.workspaces) {
          final wsThreads = controller.threadsForWorkspace(ws.workspace);
          final runningCount = wsThreads
              .where((t) => controller.isSessionRunning(t.sessionId))
              .length;
          items.add(
            ManagedDirectoryItem(
              path: ws.workspace,
              label: ws.name,
              sessionCount: wsThreads.length,
              runningCount:
                  runningCount > 0 ? runningCount : ws.runningRuns,
              isActive: ws.workspace == selected,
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
        await widget.controller.selectWorkspace(item.path);
      },
      onSettings: (item) async {
        if (item.path != widget.controller.selectedWorkspace) {
          await widget.controller.selectWorkspace(item.path);
        }
        if (!mounted) return;
        widget.onOpenSettings(null);
      },
      onRemove: (item) async {
        HubWorkspace? target;
        for (final ws in widget.controller.workspaces) {
          if (ws.workspace == item.path) {
            target = ws;
            break;
          }
        }
        if (target == null || !context.mounted) return;
        await _confirmDeleteWorkspace(context, target);
      },
      removeTooltip: 'Remove workspace from Hub',
      primaryAddLabel: 'Create workspace…',
      onPrimaryAdd: () => _showCreateWorkspaceDialog(context),
      secondaryAddLabel: 'Add folder…',
      onSecondaryAdd: () => _showAddWorkspaceDialog(context),
    );
  }

  @override
  void dispose() {
    _railScrollCtrl.dispose();
    super.dispose();
  }

  GlobalKey _headerKeyFor(String workspace) {
    return _groupHeaderKeys.putIfAbsent(workspace, GlobalKey.new);
  }

  void _settleScrollAfterCollapse(String workspace) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      if (_railScrollCtrl.positions.length == 1) {
        final pos = _railScrollCtrl.position;
        if (pos.pixels > pos.maxScrollExtent) {
          pos.jumpTo(pos.maxScrollExtent);
        }
      }
      final headerCtx = _groupHeaderKeys[workspace]?.currentContext;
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

  Future<void> _showAddWorkspaceDialog(BuildContext context) async {
    final path = await showPathPickerDialog(
      context,
      title: 'Add Existing Folder',
      confirmLabel: 'Add',
      hintText: '/path/to/folder',
      inputKey: const Key('hub-add-workspace-path'),
      confirmKey: const Key('confirm-add-workspace-button'),
      pickDirectory: widget.pickDirectory,
    );
    if (path != null && path.isNotEmpty) {
      await widget.controller.registerWorkspace(path);
    }
  }

  Future<void> _showCreateWorkspaceDialog(BuildContext context) async {
    await showDialog<bool>(
      context: context,
      builder: (_) => CreateWorkspaceWizardDialog(
        controller: widget.controller,
        pickDirectory: widget.pickDirectory,
      ),
    );
  }

  Future<void> _showRemoveThreadDialog(
    BuildContext context,
    String workspace,
    String sessionId,
    String title, {
    HubAgent? agent,
  }) async {
    final isWorker = agent != null && !agent.isOrchestrator;
    final wt = agent?.workerType?.trim() ?? '';
    final choice = await showHubRemoveSessionDialog(
      context,
      title: title,
      isWorker: isWorker,
      workerRoleLabel: wt.isNotEmpty ? _friendlyRole(wt) : 'Worker',
      workerScope: (isWorker && wt.isNotEmpty) ? 'worker_type:$wt' : null,
    );
    if (choice == null) return;
    if (choice.action == HubRemoveSessionAction.summarizeAndDelete) {
      await widget.controller.summarizeAndDeleteThread(
        sessionId,
        focus: choice.focus,
        scope: choice.scope,
      );
    } else {
      await widget.controller.deleteThreadInWorkspace(workspace, sessionId);
    }
  }

  String _friendlyRole(String raw) {
    final value = raw.trim();
    if (value.isEmpty) return 'Helper';
    return value
        .split(RegExp(r'[_-]+'))
        .where((p) => p.isNotEmpty)
        .map((p) => '${p[0].toUpperCase()}${p.substring(1)}')
        .join(' ');
  }

  Future<void> _showCompactThreadDialog(
    BuildContext context,
    String sessionId,
    String title,
  ) async {
    final focus = await showTextPromptDialog(
      context,
      title: 'Compact context',
      message: 'Summarize older messages in "$title" to free context space.',
      label: 'Focus (optional)',
      hintText: 'Preserve decisions, API names, or follow-ups…',
      confirmLabel: 'Compact',
      confirmKey: const Key('confirm-compact-thread-button'),
      icon: Icons.compress_outlined,
    );
    if (focus != null) {
      await widget.controller.compactThread(
        sessionId,
        focus: focus.isEmpty ? null : focus,
      );
    }
  }

  Future<void> _showMergeThreadDialog(
    BuildContext context,
    HubThreadSummary source,
    String sourceTitle,
    List<HubThreadSummary> targets,
  ) async {
    if (targets.isEmpty) return;
    final choice = await showMergeContextDialog(
      context,
      targets: [
        for (final target in targets)
          MergeContextTarget(
            id: target.sessionId,
            label: _labelFor(target),
          ),
      ],
      targetLabel: 'Target chat',
      description:
          'Send a concise handoff summary from "$sourceTitle" to another chat in this workspace.',
      confirmKey: const Key('confirm-merge-thread-button'),
    );
    if (choice != null) {
      await widget.controller.mergeThreadContext(
        sourceSessionId: source.sessionId,
        targetSessionId: choice.targetId,
        compactTargetFirst: choice.compactFirst,
      );
    }
  }

  String _labelFor(HubThreadSummary thread) {
    final title = thread.title?.trim() ?? '';
    return title.isNotEmpty ? title : thread.sessionId;
  }

  Future<void> _confirmDeleteWorkspace(
    BuildContext context,
    HubWorkspace ws,
  ) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove workspace from Hub?',
      message:
          'Remove "${ws.name}" (${ws.workspace}) from Hub? Active helpers will stop and Hub history for this workspace will be deleted. Files on disk are kept.',
      confirmLabel: 'Remove',
      confirmKey: const Key('confirm-delete-workspace-button'),
    );
    if (confirmed && mounted) {
      await widget.controller.deleteWorkspace(ws.workspace);
    }
  }

  bool _workspaceNeedsAttention(HubWorkspace ws) {
    if (_statusBadgeFor(ws) != null) return true;
    final path = ws.workspace;
    return widget.controller.allInboxItems.any((i) => i.workspace == path) ||
        widget.controller.allPermissionRequests
            .any((r) => r.workspace == path) ||
        widget.controller.allEnvRequests.any((r) => r.workspace == path);
  }

  (String, AppTone, HubWorkspaceSection, bool)? _statusBadgeFor(
    HubWorkspace ws,
  ) {
    final discovery = ws.discovery;
    final needsTrust =
        discovery != null &&
        (discovery.mcpTrust == 'needs_trust' ||
            discovery.hooksTrust == 'needs_trust' ||
            discovery.toolsTrust == 'needs_trust' ||
            discovery.cronsTrust == 'needs_trust' ||
            discovery.connectorsTrust == 'needs_trust');
    if (needsTrust) {
      return (
        'Safety review',
        AppTone.warning,
        HubWorkspaceSection.safety,
        false,
      );
    }
    if (ws.failedRuns > 0) {
      return (
        '${ws.failedRuns} ${ws.failedRuns == 1 ? "issue" : "issues"}',
        AppTone.destructive,
        HubWorkspaceSection.tasks,
        false,
      );
    }
    if (ws.runningRuns > 0) {
      return (
        '${ws.runningRuns} ${ws.runningRuns == 1 ? "helper working" : "helpers working"}',
        AppTone.info,
        HubWorkspaceSection.team,
        true,
      );
    }
    return null;
  }

  Widget _buildThreadRow(
    BuildContext context,
    String workspace,
    List<HubThreadSummary> wsThreads,
    HubThreadSummary thread,
    int index, {
    String? orderKey,
    void Function(String draggedId, String targetId)? onReorder,
    HubAgent? ownerAgent,
    String? fallbackAgentId,
    double indent = 10,
  }) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final isSelectedWorkspace = workspace == controller.selectedWorkspace;
    final isSelected =
        isSelectedWorkspace && thread.sessionId == controller.activeSessionId;
    final title = (thread.title?.trim().isNotEmpty ?? false)
        ? thread.title!.trim()
        : 'Chat ${index + 1}';
    final meta = _formatRelativeTime(thread.updatedAtMs);
    final isWorking = controller.isSessionRunning(thread.sessionId);
    final mergeTargets = wsThreads
        .where((t) => t.sessionId != thread.sessionId)
        .toList(growable: false);
    final targetAgentId = thread.agentId.isNotEmpty
        ? thread.agentId
        : (ownerAgent?.id ?? fallbackAgentId);
    final row = Padding(
      padding: EdgeInsets.only(left: indent, bottom: 1),
      child: RailRow(
        title: thread.isInternalOps ? '$title · Ops' : title,
        selected: isSelected,
        metaText: meta.isEmpty ? null : meta,
        metaWidget: isWorking
            ? Tooltip(
                message: 'Working…',
                waitDuration: const Duration(milliseconds: 350),
                child: WorkingDotsIndicator(
                  key: Key('thread-loading-${thread.sessionId}'),
                ),
              )
            : null,
        revealTrailingOnHover: !isSelected,
        onTap: widget.enabled
            ? () => controller.selectWorkspaceThread(
                workspace,
                thread.sessionId,
                agentId: targetAgentId,
              )
            : null,
        trailing: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            PopupMenu<String>(
              key: Key('thread-menu-${thread.sessionId}'),
              tooltip: 'Chat actions',
              onSelected: (choice) {
                switch (choice) {
                  case 'open':
                    if (widget.enabled) {
                      unawaited(
                        controller.selectWorkspaceThread(
                          workspace,
                          thread.sessionId,
                          agentId: targetAgentId,
                        ),
                      );
                    }
                  case 'compact':
                    if (widget.enabled) {
                      unawaited(
                        _showCompactThreadDialog(
                          context,
                          thread.sessionId,
                          title,
                        ),
                      );
                    }
                  case 'merge':
                    if (widget.enabled && mergeTargets.isNotEmpty) {
                      unawaited(
                        _showMergeThreadDialog(
                          context,
                          thread,
                          title,
                          mergeTargets,
                        ),
                      );
                    }
                  case 'copy_id':
                    unawaited(
                      Clipboard.setData(ClipboardData(text: thread.sessionId)),
                    );
                  case 'remove':
                    if (widget.enabled) {
                      unawaited(
                        _showRemoveThreadDialog(
                          context,
                          workspace,
                          thread.sessionId,
                          title,
                          agent: ownerAgent,
                        ),
                      );
                    }
                }
              },
              items: [
                MenuItem(
                  value: 'open',
                  label: 'Open chat',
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
                const MenuItem(value: 'copy_id', label: 'Copy chat ID'),
                MenuItem(
                  value: 'remove',
                  label: 'Delete or summarize…',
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
              key: Key('delete-thread-${thread.sessionId}'),
              tooltip: 'Delete conversation',
              onPressed: widget.enabled
                  ? () => _showRemoveThreadDialog(
                      context,
                      workspace,
                      thread.sessionId,
                      title,
                      agent: ownerAgent,
                    )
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
      ),
    );
    if (ownerAgent != null || orderKey == null || onReorder == null) {
      return KeyedSubtree(
        key: Key('thread-row-${thread.sessionId}'),
        child: row,
      );
    }
    return DraggableSessionRow(
      key: Key('thread-row-${thread.sessionId}'),
      groupKey: orderKey,
      itemId: thread.sessionId,
      index: index,
      dragLabel: title,
      enabled: widget.enabled && wsThreads.length > 1,
      onReorder: onReorder,
      child: row,
    );
  }

  Widget _buildWorkersSection(BuildContext context, String workspace) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final liveWorkers = controller.workers
        .where((w) => !w.isTerminated)
        .toList(growable: false);
    final stoppedWorkers = controller.workers
        .where((w) => w.isTerminated)
        .toList(growable: false);
    final workerTypes = controller.workerTypes;
    final wsThreads = controller.threadsForWorkspace(workspace);

    Widget buildWorkerRow(HubAgent worker) {
      final isWorkerSelected = controller.selectedAgentId == worker.id;
      final workerThreads = controller.threadsForAgent(worker.id);
      final expandedWorker = _expandedWorkerIds.contains(worker.id);
      final roleLabel = _friendlyRole(worker.workerType ?? 'worker');
      final dotColor = worker.isTerminated
          ? colors.mutedForeground.withValues(alpha: 0.45)
          : (worker.isPaused ? colors.warning : colors.success);
      final latestRun = controller.latestRunForAgent(worker.id);
      final running = !worker.isTerminated && latestRun?.isActive == true;

      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.only(left: 4, bottom: 1),
            child: RailRow(
              key: Key('rail-worker-${worker.id}'),
              title: worker.name,
              selected: isWorkerSelected,
              metaText: workerThreads.isEmpty
                  ? roleLabel
                  : '$roleLabel · ${workerThreads.length}',
              leading: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Semantics(
                    button: true,
                    expanded: expandedWorker,
                    label: expandedWorker
                        ? 'Collapse ${worker.name} sessions'
                        : 'Expand ${worker.name} sessions',
                    child: Tooltip(
                      message: expandedWorker
                          ? 'Collapse sessions'
                          : 'Expand sessions',
                      child: InkWell(
                        onTap: () => setState(() {
                          if (expandedWorker) {
                            _expandedWorkerIds.remove(worker.id);
                          } else {
                            _expandedWorkerIds.add(worker.id);
                          }
                        }),
                        child: ChevronIcon.disclosure(
                          expanded: expandedWorker,
                          size: 13,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(width: 2),
                  PulsingDot(
                    color: running ? colors.info : dotColor,
                    size: 5.5,
                    pulse: running,
                  ),
                ],
              ),
              onTap: widget.enabled
                  ? () => unawaited(controller.selectChatAgent(worker.id))
                  : null,
              trailing: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (!worker.isTerminated)
                    IconButton(
                      key: Key('rail-worker-new-chat-${worker.id}'),
                      tooltip: 'New session with ${worker.name}',
                      onPressed: widget.enabled
                          ? () {
                              setState(() => _expandedWorkerIds.add(worker.id));
                              unawaited(
                                controller.createNewChat(
                                  workspace: workspace,
                                  agentId: worker.id,
                                ),
                              );
                            }
                          : null,
                      icon: Icon(
                        Icons.add,
                        size: 13.5,
                        color: colors.mutedForeground,
                      ),
                      constraints: const BoxConstraints.tightFor(
                        width: 22,
                        height: 22,
                      ),
                      padding: EdgeInsets.zero,
                    ),
                  PopupMenu<String>(
                    tooltip: 'Worker actions',
                    onSelected: (choice) async {
                      switch (choice) {
                        case 'open':
                          unawaited(controller.selectChatAgent(worker.id));
                        case 'pause':
                          unawaited(controller.pauseAgent(worker.id));
                        case 'resume':
                          unawaited(controller.resumeAgent(worker.id));
                        case 'copy_id':
                          unawaited(
                            Clipboard.setData(ClipboardData(text: worker.id)),
                          );
                        case 'stop':
                          final ok = await showConfirmDialog(
                            context,
                            title: 'Stop helper?',
                            message:
                                'Stop "${worker.name}" and end active tasks?',
                            confirmLabel: 'Stop',
                          );
                          if (ok && mounted) {
                            await controller.terminateWorker(worker.id);
                          }
                        case 'delete':
                          final ok = await showConfirmDialog(
                            context,
                            title: 'Delete stopped helper?',
                            message:
                                'Delete "${worker.name}" and its saved sessions?',
                            confirmLabel: 'Delete',
                          );
                          if (ok && mounted) {
                            await controller.deleteAgent(worker.id);
                          }
                      }
                    },
                    items: [
                      const MenuItem(value: 'open', label: 'Open chat'),
                      if (!worker.isTerminated && worker.isPaused)
                        const MenuItem(value: 'resume', label: 'Resume'),
                      if (!worker.isTerminated && !worker.isPaused)
                        const MenuItem(value: 'pause', label: 'Pause'),
                      const MenuItem(value: 'copy_id', label: 'Copy helper ID'),
                      if (!worker.isTerminated)
                        const MenuItem(
                          value: 'stop',
                          label: 'Stop helper',
                          destructive: true,
                          dividerBefore: true,
                        )
                      else
                        const MenuItem(
                          value: 'delete',
                          label: 'Delete helper',
                          destructive: true,
                          dividerBefore: true,
                        ),
                    ],
                    child: SizedBox(
                      width: 22,
                      height: 22,
                      child: Icon(
                        Icons.more_horiz,
                        size: 13.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
          if (expandedWorker) ...[
            if (workerThreads.isEmpty)
              Padding(
                padding: const EdgeInsets.fromLTRB(28, 2, 8, 4),
                child: Text(
                  'No sessions yet.',
                  style: TextStyle(
                    fontSize: 11.5,
                    color: colors.mutedForeground.withValues(alpha: 0.72),
                  ),
                ),
              )
            else
              for (var j = 0; j < workerThreads.length; j++)
                _buildThreadRow(
                  context,
                  workspace,
                  wsThreads,
                  workerThreads[j],
                  j,
                  ownerAgent: worker,
                  indent: 20,
                ),
          ],
        ],
      );
    }

    final wsName = controller.currentWorkspace?.name;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(6, 14, 2, 2),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  wsName != null && wsName.isNotEmpty
                      ? 'Workers · $wsName'
                      : 'Workers',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11.5,
                    fontWeight: FontWeight.w500,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              if (workerTypes.isNotEmpty)
                PopupMenu<String>(
                  key: const Key('hub-spawn-worker-button'),
                  enabled: widget.enabled,
                  tooltip: 'Spawn worker',
                  onSelected: (workerType) =>
                      unawaited(controller.spawnAndSelectWorker(workerType)),
                  items: [
                    for (final wt in workerTypes)
                      MenuItem(value: wt.id, label: wt.title),
                  ],
                  child: SizedBox(
                    width: 24,
                    height: 24,
                    child: Icon(
                      Icons.add,
                      size: 15,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
            ],
          ),
        ),
        if (liveWorkers.isEmpty && stoppedWorkers.isEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 2, 8, 4),
            child: Text(
              'No workers yet.',
              style: TextStyle(
                fontSize: 11.5,
                color: colors.mutedForeground.withValues(alpha: 0.7),
              ),
            ),
          ),
        for (final worker in liveWorkers) buildWorkerRow(worker),
        if (stoppedWorkers.isNotEmpty) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 2, 8, 2),
            child: InkWell(
              borderRadius: AppRadii.radiusSm,
              onTap: () =>
                  setState(() => _showStoppedWorkers = !_showStoppedWorkers),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 2),
                child: Text(
                  _showStoppedWorkers
                      ? 'Hide stopped (${stoppedWorkers.length})'
                      : 'Show stopped (${stoppedWorkers.length})',
                  style: TextStyle(
                    fontSize: 11.5,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            ),
          ),
          if (_showStoppedWorkers)
            for (final worker in stoppedWorkers) buildWorkerRow(worker),
        ],
      ],
    );
  }

  Widget _buildWorkspaceSection(BuildContext context, HubWorkspace ws) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final isSelectedWorkspace = ws.workspace == controller.selectedWorkspace;
    final isActive = isSelectedWorkspace
        ? controller.orchestrator?.state == 'active'
        : ws.orchestrator?.state == 'active';
    final collapsed = _collapsedWorkspaces.contains(ws.workspace);
    final expanded = _expandedWorkspaces.contains(ws.workspace);
    final orderKey = 'hub:${ws.workspace}';
    final rawThreads = controller.threadsForWorkspace(ws.workspace);
    final filteredThreads = rawThreads
        .where(_threadMatchesFilter)
        .toList(growable: false);
    final wsThreads = _sortThreads(filteredThreads, orderKey: orderKey);
    final allIds = wsThreads.map((t) => t.sessionId).toList(growable: false);
    final visibleThreads = wsThreads
        .take(kRailVisibleLimit)
        .toList(growable: false);
    final overflowThreads = wsThreads
        .skip(kRailVisibleLimit)
        .toList(growable: false);
    final hasActiveHidden =
        isSelectedWorkspace &&
        overflowThreads.any(
          (thread) => thread.sessionId == controller.activeSessionId,
        );
    final badge = _statusBadgeFor(ws);

    void handleReorder(String draggedId, String targetId) {
      final nextOrder = computeReorderedSessionIds(allIds, draggedId, targetId);
      if (identical(nextOrder, allIds)) return;
      setState(() => _localOrderOverrides[orderKey] = nextOrder);
      widget.onReorderSessions?.call(orderKey, nextOrder);
    }

    Widget buildThreadRow(HubThreadSummary thread, int index) =>
        _buildThreadRow(
          context,
          ws.workspace,
          wsThreads,
          thread,
          index,
          orderKey: orderKey,
          onReorder: handleReorder,
          fallbackAgentId: ws.orchestrator?.id,
        );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        KeyedSubtree(
          key: _headerKeyFor(ws.workspace),
          child: _HubWorkspaceGroupHeader(
            groupKey: Key('hub-workspace-group-${ws.name}'),
            addButtonKey: Key('hub-new-chat-in-${ws.name}'),
            menuKey: Key('workspace-menu-${ws.name}'),
            label: ws.name,
            fullPath: ws.workspace,
            collapsed: collapsed,
            isSelected: isSelectedWorkspace,
            isActive: isActive,
            onTap: !widget.enabled
                ? null
                : () {
                    if (!isSelectedWorkspace) {
                      setState(() => _collapsedWorkspaces.remove(ws.workspace));
                      controller.selectWorkspace(ws.workspace);
                      return;
                    }
                    setState(() {
                      if (collapsed) {
                        _collapsedWorkspaces.remove(ws.workspace);
                      } else {
                        _collapsedWorkspaces.add(ws.workspace);
                      }
                    });
                  },
            onNewChat: !widget.enabled
                ? null
                : () {
                    setState(() => _collapsedWorkspaces.remove(ws.workspace));
                    controller.startNewChatInWorkspace(ws.workspace);
                  },
            onOpenSettings: !widget.enabled
                ? null
                : () async {
                    if (!isSelectedWorkspace) {
                      await controller.selectWorkspace(ws.workspace);
                    }
                    if (!mounted) return;
                    widget.onOpenSettings(null);
                  },
            onRemoveWorkspace: !widget.enabled
                ? null
                : () => unawaited(_confirmDeleteWorkspace(context, ws)),
          ),
        ),
        if (!collapsed) ...[
          if (badge != null) ...[
            const SizedBox(height: 2),
            Padding(
              padding: const EdgeInsets.fromLTRB(22, 0, 6, 3),
              child: Align(
                alignment: Alignment.centerLeft,
                child: InkWell(
                  borderRadius: AppRadii.radiusFull,
                  onTap: !widget.enabled
                      ? null
                      : () async {
                          if (!isSelectedWorkspace) {
                            await controller.selectWorkspace(ws.workspace);
                          }
                          if (!mounted) return;
                          widget.onOpenSettings(badge.$3);
                        },
                  child: StatusBadge(
                    label: badge.$1,
                    tone: badge.$2,
                    pulse: badge.$4,
                  ),
                ),
              ),
            ),
          ],
          if (wsThreads.isEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(22, 3, 8, 4),
              child: InkWell(
                borderRadius: AppRadii.radiusSm,
                onTap: !widget.enabled
                    ? null
                    : () => unawaited(
                        controller.createNewChat(workspace: ws.workspace),
                      ),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 2,
                    vertical: 2,
                  ),
                  child: Text(
                    'No chats yet · Start a chat',
                    style: TextStyle(
                      fontSize: 12.0,
                      color: colors.mutedForeground.withValues(alpha: 0.85),
                    ),
                  ),
                ),
              ),
            )
          else ...[
            for (var i = 0; i < visibleThreads.length; i++)
              buildThreadRow(visibleThreads[i], i),
            if (overflowThreads.isNotEmpty)
              CollapsibleOverflow(
                toggleKey: Key('hub-show-more-${ws.name}'),
                expanded: expanded,
                hiddenCount: overflowThreads.length,
                hasActiveHidden: hasActiveHidden,
                onToggle: () {
                  final collapsing = expanded;
                  setState(() {
                    if (expanded) {
                      _expandedWorkspaces.remove(ws.workspace);
                    } else {
                      _expandedWorkspaces.add(ws.workspace);
                    }
                  });
                  if (collapsing) {
                    _settleScrollAfterCollapse(ws.workspace);
                  }
                },
                children: [
                  for (var j = 0; j < overflowThreads.length; j++)
                    buildThreadRow(
                      overflowThreads[j],
                      kRailVisibleLimit + j,
                    ),
                ],
              ),
          ],
        ],
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final workspaces = controller.workspaces;
    final selected = controller.selectedWorkspace;
    final allCollapsed =
        workspaces.isNotEmpty &&
        workspaces.every((ws) => _collapsedWorkspaces.contains(ws.workspace));
    final visibleWorkspaces = workspaces.where((ws) {
      if (_filter == RailFilter.all) return true;
      if (_filter == RailFilter.attention) {
        return _workspaceNeedsAttention(ws);
      }
      return ws.runningRuns > 0 ||
          controller
              .threadsForWorkspace(ws.workspace)
              .any((t) => controller.isSessionRunning(t.sessionId));
    }).toList(growable: false);
    final flatEntries =
        <({String workspace, HubThreadSummary thread, String? fallbackAgentId})>[];
    for (final ws in workspaces) {
      for (final thread in controller.threadsForWorkspace(ws.workspace)) {
        if (!_threadMatchesFilter(thread)) continue;
        flatEntries.add((
          workspace: ws.workspace,
          thread: thread,
          fallbackAgentId: ws.orchestrator?.id,
        ));
      }
    }
    if (_sortBy == RailSortBy.name) {
      flatEntries.sort(
        (a, b) => _labelFor(
          a.thread,
        ).toLowerCase().compareTo(_labelFor(b.thread).toLowerCase()),
      );
    } else {
      flatEntries.sort(
        (a, b) => b.thread.updatedAtMs.compareTo(a.thread.updatedAtMs),
      );
    }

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
                  key: const Key('hub-new-chat-button'),
                  label: 'New chat',
                  icon: Icons.add,
                  height: 32,
                  tooltip: 'Start a new chat with your Assistant',
                  onTap: !widget.enabled || selected == null
                      ? null
                      : () => controller.startNewChat(forOrchestrator: true),
                ),
                const SizedBox(height: 6),
                RailRow(
                  key: const Key('hub-workspace-settings-button'),
                  title: 'Workspace & Team',
                  icon: Icons.group_outlined,
                  onTap: !widget.enabled || selected == null
                      ? null
                      : () => widget.onOpenSettings(null),
                ),
                RailRow(
                  title: 'Automations',
                  icon: Icons.schedule_outlined,
                  onTap: !widget.enabled || selected == null
                      ? null
                      : () => widget.onOpenSettings(
                          HubWorkspaceSection.automations,
                        ),
                ),
                const SizedBox(height: 14),
                Padding(
                  padding: const EdgeInsets.fromLTRB(6, 0, 2, 2),
                  child: Row(
                    children: [
                      Expanded(
                        child: Text(
                          'Workspaces',
                          style: TextStyle(
                            fontSize: 11.5,
                            fontWeight: FontWeight.w500,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      RailOrganizeButton(
                        buttonKey: const Key('hub-workspaces-manage-button'),
                        state: RailOrganizeState(
                          directoryGroupLabel: 'Workspace',
                          flatGroupLabel: 'All chats',
                          groupBy: _groupBy,
                          sortBy: _sortBy,
                          filter: _filter,
                          toggleLabel: 'Show Stopped Helpers',
                          toggleValue: _showStoppedWorkers,
                          addDirectoryLabel: 'Create workspace…',
                          secondaryAddDirectoryLabel: 'Add existing folder…',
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
                              setState(() => _showStoppedWorkers = next),
                          onManageDirectories: () =>
                              unawaited(_showManageWorkspacesDialog(context)),
                          onAddDirectory: () =>
                              unawaited(_showCreateWorkspaceDialog(context)),
                          onSecondaryAddDirectory: () =>
                              unawaited(_showAddWorkspaceDialog(context)),
                          onToggleCollapseAll: () {
                            setState(() {
                              if (allCollapsed) {
                                _collapsedWorkspaces.clear();
                              } else {
                                _collapsedWorkspaces.addAll(
                                  workspaces.map((ws) => ws.workspace),
                                );
                              }
                            });
                          },
                        ),
                        enabled: widget.enabled,
                      ),
                      const SizedBox(width: 2),
                      PopupMenu<String>(
                        key: const Key('hub-add-workspace-button'),
                        enabled: widget.enabled,
                        tooltip: 'Add or create workspace',
                        onSelected: (choice) {
                          if (choice == 'create') {
                            _showCreateWorkspaceDialog(context);
                          } else {
                            _showAddWorkspaceDialog(context);
                          }
                        },
                        items: const [
                          MenuItem(
                            value: 'create',
                            label: 'Create workspace…',
                          ),
                          MenuItem(
                            value: 'register',
                            label: 'Add existing folder…',
                          ),
                        ],
                        child: SizedBox(
                          width: 24,
                          height: 24,
                          child: Icon(
                            Icons.add,
                            size: 15,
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
          const SizedBox(height: 4),
          Expanded(
            child: _groupBy == RailGroupBy.flat
                ? (flatEntries.isEmpty
                      ? SidebarEmptyState(
                          icon: Icons.hub_outlined,
                          title: _filter == RailFilter.all
                              ? 'No chats yet'
                              : 'No matching chats',
                          description: _filter == RailFilter.all
                              ? 'Start a new chat in any workspace.'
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
                            for (var i = 0; i < flatEntries.length; i++)
                              _buildThreadRow(
                                context,
                                flatEntries[i].workspace,
                                controller.threadsForWorkspace(
                                  flatEntries[i].workspace,
                                ),
                                flatEntries[i].thread,
                                i,
                                fallbackAgentId: flatEntries[i].fallbackAgentId,
                                indent: 0,
                              ),
                          ],
                        ))
                : (visibleWorkspaces.isEmpty
                      ? SidebarEmptyState(
                          icon: Icons.hub_outlined,
                          title: workspaces.isEmpty
                              ? 'No workspaces yet'
                              : 'No matching workspaces',
                          description: workspaces.isEmpty
                              ? 'Create a workspace or add an existing folder.'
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
                            for (var i = 0; i < visibleWorkspaces.length; i++) ...[
                              if (i > 0) const SizedBox(height: 8),
                              _buildWorkspaceSection(
                                context,
                                visibleWorkspaces[i],
                              ),
                            ],
                            if (selected != null)
                              _buildWorkersSection(context, selected),
                          ],
                        )),
          ),
          if (widget.onOpenGlobalSettings != null) ...[
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
              child: Material(
                color: Colors.transparent,
                borderRadius: AppRadii.radiusMd,
                child: InkWell(
                  key: const Key('open-settings-button'),
                  borderRadius: AppRadii.radiusMd,
                  hoverColor: colors.hoverSurface,
                  onTap: widget.onOpenGlobalSettings,
                  child: Container(
                    height: 34,
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    child: Row(
                      children: [
                        Icon(
                          Icons.settings_outlined,
                          size: 15.5,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 8),
                        Text(
                          'Settings',
                          style: TextStyle(
                            fontSize: 13.5,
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
}

class _HubWorkspaceGroupHeader extends StatefulWidget {
  const _HubWorkspaceGroupHeader({
    required this.groupKey,
    required this.addButtonKey,
    required this.menuKey,
    required this.label,
    required this.fullPath,
    required this.collapsed,
    required this.isSelected,
    required this.isActive,
    this.onTap,
    this.onNewChat,
    this.onOpenSettings,
    this.onRemoveWorkspace,
  });

  final Key groupKey;
  final Key addButtonKey;
  final Key menuKey;
  final String label;
  final String fullPath;
  final bool collapsed;
  final bool isSelected;
  final bool isActive;
  final VoidCallback? onTap;
  final VoidCallback? onNewChat;
  final VoidCallback? onOpenSettings;
  final VoidCallback? onRemoveWorkspace;

  @override
  State<_HubWorkspaceGroupHeader> createState() =>
      _HubWorkspaceGroupHeaderState();
}

class _HubWorkspaceGroupHeaderState extends State<_HubWorkspaceGroupHeader> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final showMenuIcon = _hovered || widget.isSelected;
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
            onTap: widget.onTap,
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
                    color: widget.isSelected
                        ? colors.foreground
                        : colors.mutedForeground,
                  ),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Text(
                      widget.label,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w500,
                        color: widget.isSelected
                            ? colors.foreground
                            : colors.mutedForeground,
                      ),
                    ),
                  ),
                  if (widget.onNewChat != null && _hovered)
                    IconButton(
                      key: widget.addButtonKey,
                      tooltip: 'New chat in ${widget.label}',
                      onPressed: widget.onNewChat,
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
                    )
                  else
                    Padding(
                      padding: const EdgeInsets.only(right: 4),
                      child: PulsingDot(
                        color: widget.isActive
                            ? colors.success
                            : colors.warning,
                        size: 5,
                        pulse: false,
                      ),
                    ),
                  PopupMenu<String>(
                    key: widget.menuKey,
                    tooltip: 'Workspace actions',
                    onSelected: (choice) {
                      switch (choice) {
                        case 'new_chat':
                          widget.onNewChat?.call();
                        case 'settings':
                          widget.onOpenSettings?.call();
                        case 'copy_path':
                          if (widget.fullPath.isNotEmpty) {
                            unawaited(
                              Clipboard.setData(
                                ClipboardData(text: widget.fullPath),
                              ),
                            );
                          }
                        case 'remove_workspace':
                          widget.onRemoveWorkspace?.call();
                      }
                    },
                    items: [
                      MenuItem(
                        value: 'new_chat',
                        label: 'New chat',
                        enabled: widget.onNewChat != null,
                      ),
                      MenuItem(
                        value: 'settings',
                        label: 'Workspace settings',
                        enabled: widget.onOpenSettings != null,
                      ),
                      MenuItem(
                        value: 'copy_path',
                        label: 'Copy workspace path',
                        enabled: widget.fullPath.isNotEmpty,
                      ),
                      MenuItem(
                        value: 'remove_workspace',
                        label: 'Remove workspace',
                        enabled: widget.onRemoveWorkspace != null,
                        destructive: true,
                        dividerBefore: true,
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
