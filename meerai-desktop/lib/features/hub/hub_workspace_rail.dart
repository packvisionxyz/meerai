import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/widgets/app_toast.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/copy_button.dart';
import '../../ui/widgets/drag_auto_scroller.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/list_row.dart';
import '../../ui/widgets/merge_context_dialog.dart';
import '../../ui/widgets/path_picker_dialog.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/rail_chrome.dart';
import '../../ui/widgets/rail_organize_menu.dart';
import '../../ui/widgets/rail_session_summary.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';
import 'hub_controller.dart';
import 'hub_dialogs.dart';
import 'hub_worker_card.dart';
import 'hub_workspace_settings_dialog.dart';

class HubWorkspaceRail extends StatefulWidget {
  const HubWorkspaceRail({
    super.key,
    required this.controller,
    required this.onOpenSettings,
    this.onOpenFiles,
    this.onRevealFolder,
    this.header,
    this.enabled = true,
    this.onOpenGlobalSettings,
    this.pickDirectory,
    this.sessionOrder = const <String, List<String>>{},
    this.onReorderSessions,
  });

  final HubController controller;
  final ValueChanged<HubWorkspaceSection?> onOpenSettings;
  final VoidCallback? onOpenFiles;
  final ValueChanged<String>? onRevealFolder;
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
  final Set<String> _expandedWorkerOverflowIds = {};
  bool _showStoppedWorkers = false;
  bool _clearingStoppedWorkers = false;
  bool _flatExpanded = false;
  final Map<String, List<String>> _localOrderOverrides = {};
  final Map<String, GlobalKey> _groupHeaderKeys = {};
  RailGroupBy _groupBy = RailGroupBy.directory;
  RailSortBy _sortBy = RailSortBy.manual;
  RailFilter _filter = RailFilter.all;

  bool _hasPendingAttention(String sessionId) {
    final controller = widget.controller;
    return controller.allInboxItems.any((i) => i.sessionId == sessionId) ||
        controller.allPermissionRequests.any((r) => r.sessionId == sessionId) ||
        controller.allEnvRequests.any((r) => r.sessionId == sessionId);
  }

  bool _threadMatchesFilter(HubThreadSummary thread) {
    return switch (_filter) {
      RailFilter.all => true,
      RailFilter.working => widget.controller.isSessionRunning(
        thread.sessionId,
      ),
      RailFilter.attention => _hasPendingAttention(thread.sessionId),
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
      description: 'Select active Hub workspaces, open workspace settings, or remove them from Hub.',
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
              runningCount: runningCount > 0 ? runningCount : ws.runningRuns,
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
    settleScrollAfterCollapse(_railScrollCtrl, _groupHeaderKeys[workspace]);
  }

  Future<void> _showAddWorkspaceDialog(BuildContext context) async {
    final path = await showPathPickerDialog(
      context,
      title: 'Add Existing Folder',
      confirmLabel: 'Add',
      hintText: '/path/to/folder',
      inputKey: const Key('hub-add-workspace-path'),
      confirmKey: const Key('confirm-add-workspace-button'),
      pickDirectory: resolvePickDirectory(widget.pickDirectory),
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
        pickDirectory: resolvePickDirectory(widget.pickDirectory),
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
      workerRoleLabel: wt.isNotEmpty ? friendlyWorkerRole(wt) : 'Worker',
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
          MergeContextTarget(id: target.sessionId, label: _labelFor(target)),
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
    return formatRailSessionTitle(thread.title, fallback: 'New chat');
  }

  Future<void> _confirmDeleteWorkspace(
    BuildContext context,
    HubWorkspace ws,
  ) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove workspace from Hub?',
      message:
          'Remove "${ws.name}" (${ws.workspace}) from Hub? Active workers will stop and Hub history for this workspace will be deleted. Files on disk are kept.',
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
        widget.controller.allPermissionRequests.any(
          (r) => r.workspace == path,
        ) ||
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
        '${ws.runningRuns} ${ws.runningRuns == 1 ? "worker working" : "workers working"}',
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
    final controller = widget.controller;
    final isSelectedWorkspace = workspace == controller.selectedWorkspace;
    final isSelected =
        isSelectedWorkspace && thread.sessionId == controller.activeSessionId;
    final title = _labelFor(thread);
    final displayTitle = thread.isInternalOps ? '$title · Ops' : title;
    final isWorking = controller.isSessionRunning(thread.sessionId);
    final hasAttention = _hasPendingAttention(thread.sessionId);
    final summaryStatus = isWorking
        ? RailSessionStatus.working
        : (hasAttention ? RailSessionStatus.attention : RailSessionStatus.idle);
    final mergeTargets = wsThreads
        .where((t) => t.sessionId != thread.sessionId)
        .toList(growable: false);
    final targetAgentId = thread.agentId.isNotEmpty
        ? thread.agentId
        : (ownerAgent?.id ?? fallbackAgentId);
    final row = RailSessionRow(
      title: displayTitle,
      selected: isSelected,
      updatedAtMs: thread.updatedAtMs,
      isWorking: isWorking,
      workingIndicatorKey: Key('thread-loading-${thread.sessionId}'),
      hasPendingAttention: hasAttention,
      enabled: widget.enabled,
      indent: indent,
      bottomSpacing: 2,
      summary: RailSessionSummary(
        id: thread.sessionId,
        title: displayTitle,
        modeLabel: 'Hub',
        status: summaryStatus,
        workspaceLabel: workspace.isEmpty ? null : p.basename(workspace),
        workspacePath: workspace.isEmpty ? null : workspace,
        contextLabel: ownerAgent?.name,
        roleLabel: thread.isInternalOps ? 'Internal Ops' : null,
        model: thread.model,
        provider: thread.provider,
        approvalMode: thread.approvalMode,
        createdAtMs: thread.createdAtMs,
        updatedAtMs: thread.updatedAtMs,
      ),
      onTap: () => controller.selectWorkspaceThread(
        workspace,
        thread.sessionId,
        agentId: targetAgentId,
      ),
      menuKey: Key('thread-menu-${thread.sessionId}'),
      menuTooltip: 'Chat actions',
      onMenuSelected: (choice) {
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
                _showCompactThreadDialog(context, thread.sessionId, title),
              );
            }
          case 'merge':
            if (widget.enabled && mergeTargets.isNotEmpty) {
              unawaited(
                _showMergeThreadDialog(context, thread, title, mergeTargets),
              );
            }
          case 'copy_id':
            unawaited(Clipboard.setData(ClipboardData(text: thread.sessionId)));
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
      menuItems: [
        MenuItem(value: 'open', label: 'Open chat', enabled: widget.enabled),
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
      deleteKey: Key('delete-thread-${thread.sessionId}'),
      deleteTooltip: 'Delete conversation',
      onDelete: () => _showRemoveThreadDialog(
        context,
        workspace,
        thread.sessionId,
        title,
        agent: ownerAgent,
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
      final expandedOverflow = _expandedWorkerOverflowIds.contains(worker.id);
      final displayedWorkerThreads = expandedOverflow
          ? workerThreads
          : workerThreads.take(kRailVisibleLimit);
      final hasVisibleSelectedChild =
          expandedWorker &&
          workspace == controller.selectedWorkspace &&
          displayedWorkerThreads.any(
            (t) => t.sessionId == controller.activeSessionId,
          );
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
              selected: isWorkerSelected && !hasVisibleSelectedChild,
              revealTrailingOnHover: true,
              leading: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Semantics(
                    button: true,
                    expanded: expandedWorker,
                    label: expandedWorker
                        ? 'Collapse ${worker.name} sessions'
                        : 'Expand ${worker.name} sessions',
                    child: TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      tooltip: expandedWorker
                          ? 'Collapse sessions'
                          : 'Expand sessions',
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
                      style: const ButtonStyle(
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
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
                            title: 'Stop worker?',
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
                            title: 'Delete stopped worker?',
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
                      const MenuItem(value: 'copy_id', label: 'Copy worker ID'),
                      if (!worker.isTerminated)
                        const MenuItem(
                          value: 'stop',
                          label: 'Stop worker',
                          destructive: true,
                          dividerBefore: true,
                        )
                      else
                        const MenuItem(
                          value: 'delete',
                          label: 'Delete worker',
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
                    fontSize: 12.5,
                    color: colors.mutedForeground.withValues(alpha: 0.72),
                  ),
                ),
              )
            else ...[
              for (
                var j = 0;
                j < workerThreads.length && j < kRailVisibleLimit;
                j++
              )
                _buildThreadRow(
                  context,
                  workspace,
                  wsThreads,
                  workerThreads[j],
                  j,
                  ownerAgent: worker,
                  indent: 20,
                ),
              if (workerThreads.length > kRailVisibleLimit)
                CollapsibleOverflow(
                  toggleKey: Key('hub-worker-show-more-${worker.id}'),
                  expanded: _expandedWorkerOverflowIds.contains(worker.id),
                  hiddenCount: workerThreads.length - kRailVisibleLimit,
                  hasActiveHidden: workerThreads
                      .skip(kRailVisibleLimit)
                      .any(
                        (t) =>
                            t.sessionId == controller.activeSessionId ||
                            controller.isSessionRunning(t.sessionId) ||
                            _hasPendingAttention(t.sessionId),
                      ),
                  onToggle: () => setState(() {
                    if (_expandedWorkerOverflowIds.contains(worker.id)) {
                      _expandedWorkerOverflowIds.remove(worker.id);
                    } else {
                      _expandedWorkerOverflowIds.add(worker.id);
                    }
                  }),
                  children: [
                    for (
                      var j = kRailVisibleLimit;
                      j < workerThreads.length;
                      j++
                    )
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
                ),
            ],
          ],
        ],
      );
    }

    Future<void> clearAllStopped() async {
      if (_clearingStoppedWorkers || stoppedWorkers.isEmpty) return;
      final ok = await showConfirmDialog(
        context,
        title: 'Clear all stopped workers?',
        message:
            'Delete ${stoppedWorkers.length} stopped ${stoppedWorkers.length == 1 ? "worker" : "workers"} and their saved sessions?',
        confirmLabel: 'Clear all',
      );
      if (!ok || !mounted) return;
      setState(() => _clearingStoppedWorkers = true);
      try {
        for (final w in stoppedWorkers) {
          await controller.deleteAgent(w.id);
        }
        if (mounted) {
          setState(() => _showStoppedWorkers = false);
        }
      } finally {
        if (mounted) setState(() => _clearingStoppedWorkers = false);
      }
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(10, 10, 4, 2),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  'Workers',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12.5,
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
        if (liveWorkers.isEmpty && stoppedWorkers.isEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 2, 8, 4),
            child: Text(
              'No workers yet.',
              style: TextStyle(
                fontSize: 12.5,
                color: colors.mutedForeground.withValues(alpha: 0.7),
              ),
            ),
          ),
        for (final worker in liveWorkers) buildWorkerRow(worker),
        if (stoppedWorkers.isNotEmpty) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(6, 2, 4, 2),
            child: Row(
              children: [
                Expanded(
                  child: TapSurface(
                    borderRadius: AppRadii.radiusSm,
                    onTap: () => setState(
                      () => _showStoppedWorkers = !_showStoppedWorkers,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 4,
                        vertical: 3,
                      ),
                      child: Text(
                        _showStoppedWorkers
                            ? 'Hide stopped (${stoppedWorkers.length})'
                            : 'Show stopped (${stoppedWorkers.length})',
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                  ),
                ),
                TapSurface(
                  key: const Key('hub-rail-clear-stopped-btn'),
                  borderRadius: AppRadii.radiusSm,
                  tooltip: 'Clear all stopped workers',
                  onTap: (!widget.enabled || _clearingStoppedWorkers)
                      ? null
                      : () => unawaited(clearAllStopped()),
                  child: SizedBox(
                    width: 22,
                    height: 22,
                    child: Icon(
                      Icons.delete_sweep_outlined,
                      size: 13.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
              ],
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
          indent: 23,
        );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        KeyedSubtree(
          key: _headerKeyFor(ws.workspace),
          child: RailDirectoryGroupHeader(
            groupKey: Key('hub-workspace-group-${ws.name}'),
            addButtonKey: Key('hub-new-chat-in-${ws.name}'),
            menuKey: Key('workspace-menu-${ws.name}'),
            label: ws.name,
            fullPath: ws.workspace,
            collapsed: collapsed,
            isActive: isSelectedWorkspace,
            onToggle: !widget.enabled
                ? () {}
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
            addTooltip: 'New chat in ${ws.name}',
            onAdd: !widget.enabled
                ? null
                : () {
                    setState(() => _collapsedWorkspaces.remove(ws.workspace));
                    controller.startNewChatInWorkspace(ws.workspace);
                  },
            menuTooltip: 'Workspace actions',
            menuItems: [
              MenuItem(
                value: 'new_chat',
                label: 'New chat',
                enabled: widget.enabled,
              ),
              MenuItem(
                value: 'settings',
                label: 'Workspace settings',
                enabled: widget.enabled,
              ),
              MenuItem(
                value: 'copy_path',
                label: 'Copy workspace path',
                enabled: ws.workspace.isNotEmpty,
              ),
              MenuItem(
                value: 'remove_workspace',
                label: 'Remove workspace',
                enabled: widget.enabled,
                destructive: true,
                dividerBefore: true,
              ),
            ],
            onMenuSelected: (choice) {
              if (!widget.enabled) return;
              switch (choice) {
                case 'new_chat':
                  setState(() => _collapsedWorkspaces.remove(ws.workspace));
                  controller.startNewChatInWorkspace(ws.workspace);
                case 'settings':
                  unawaited(() async {
                    if (!isSelectedWorkspace) {
                      await controller.selectWorkspace(ws.workspace);
                    }
                    if (!mounted) return;
                    widget.onOpenSettings(null);
                  }());
                case 'copy_path':
                  if (ws.workspace.isNotEmpty) {
                    unawaited(
                      Clipboard.setData(ClipboardData(text: ws.workspace)),
                    );
                  }
                case 'remove_workspace':
                  unawaited(_confirmDeleteWorkspace(context, ws));
              }
            },
          ),
        ),
        if (!collapsed) ...[
          if (badge != null) ...[
            const SizedBox(height: 2),
            Padding(
              padding: const EdgeInsets.fromLTRB(22, 0, 6, 3),
              child: Align(
                alignment: Alignment.centerLeft,
                child: TapSurface(
                  borderRadius: AppRadii.radiusFull,
                  foregroundHover: true,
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
              child: TapSurface(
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
                      fontSize: 13.0,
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
                    buildThreadRow(overflowThreads[j], kRailVisibleLimit + j),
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
    final visibleWorkspaces = workspaces
        .where((ws) {
          if (_filter == RailFilter.all) return true;
          if (_filter == RailFilter.attention) {
            return _workspaceNeedsAttention(ws);
          }
          return ws.runningRuns > 0 ||
              controller
                  .threadsForWorkspace(ws.workspace)
                  .any((t) => controller.isSessionRunning(t.sessionId));
        })
        .toList(growable: false);
    final flatEntries =
        <
          ({String workspace, HubThreadSummary thread, String? fallbackAgentId})
        >[];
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
        (a, b) =>
            _labelFor(a.thread)
                .toLowerCase()
                .compareTo(_labelFor(b.thread).toLowerCase()),
      );
    } else {
      flatEntries.sort(
        (a, b) => b.thread.updatedAtMs.compareTo(a.thread.updatedAtMs),
      );
    }

    final currentWs = controller.currentWorkspace;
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
                  Builder(
                    builder: (_) {
                      final runningThreads = controller.workspaces
                          .expand(
                            (ws) =>
                                controller.threadsForWorkspace(ws.workspace),
                          )
                          .where(
                            (t) => controller.isSessionRunning(t.sessionId),
                          )
                          .toList(growable: false);
                      final wsRunningRuns = controller.workspaces.fold<int>(
                        0,
                        (sum, ws) => sum + ws.runningRuns,
                      );
                      final totalRunning = runningThreads.length > wsRunningRuns
                          ? runningThreads.length
                          : wsRunningRuns;
                      if (totalRunning <= 0) {
                        return const SizedBox.shrink();
                      }
                      final title = totalRunning == 1
                          ? '1 run active'
                          : '$totalRunning runs active';
                      final activeTool = controller.activeEvents?.activeTool;
                      final detail =
                          (activeTool != null && activeTool.isNotEmpty)
                          ? 'Running $activeTool'
                          : (runningThreads.isNotEmpty
                                ? _labelFor(runningThreads.first)
                                : 'Assistant or worker running…');
                      return Padding(
                        padding: const EdgeInsets.only(top: 8),
                        child: RailActiveActivityBanner(
                          key: const Key('hub-rail-activity-banner'),
                          title: title,
                          detail: detail,
                          tooltip: 'Filter workspaces to running runs',
                          onTap: () =>
                              setState(() => _filter = RailFilter.working),
                        ),
                      );
                    },
                  ),
                  const SizedBox(height: 14),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(10, 0, 4, 2),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(
                            'Workspaces',
                            style: TextStyle(
                              fontSize: 12.5,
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
                            toggleLabel: 'Show Stopped Workers',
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
            const SizedBox(height: 4),
            if (_groupBy == RailGroupBy.flat)
              Expanded(
                child: flatEntries.isEmpty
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
                    : DragAutoScrollArea(
                        verticalController: _railScrollCtrl,
                        child: ListView(
                          controller: _railScrollCtrl,
                          padding: const EdgeInsets.symmetric(horizontal: 10),
                          children: [
                            for (
                              var i = 0;
                              i < flatEntries.length &&
                                  i <
                                      (_flatExpanded
                                          ? flatEntries.length
                                          : kRailVisibleLimit * 2);
                              i++
                            )
                              _buildThreadRow(
                                context,
                                flatEntries[i].workspace,
                                controller.threadsForWorkspace(
                                  flatEntries[i].workspace,
                                ),
                                flatEntries[i].thread,
                                i,
                                fallbackAgentId: flatEntries[i].fallbackAgentId,
                                indent: 10,
                              ),
                            if (flatEntries.length > kRailVisibleLimit * 2)
                              CollapsibleOverflow(
                                toggleKey: const Key('hub-flat-show-more'),
                                expanded: _flatExpanded,
                                hiddenCount:
                                    flatEntries.length - kRailVisibleLimit * 2,
                                hasActiveHidden: flatEntries
                                    .skip(kRailVisibleLimit * 2)
                                    .any(
                                      (e) =>
                                          e.thread.sessionId ==
                                              controller.activeSessionId ||
                                          controller.isSessionRunning(
                                            e.thread.sessionId,
                                          ) ||
                                          _hasPendingAttention(
                                            e.thread.sessionId,
                                          ),
                                    ),
                                onToggle: () => setState(
                                  () => _flatExpanded = !_flatExpanded,
                                ),
                                children: const [],
                              ),
                          ],
                        ),
                      ),
              )
            else ...[
              if (visibleWorkspaces.isEmpty)
                Expanded(
                  child: SidebarEmptyState(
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
                  ),
                )
              else ...[
                ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 220),
                  child: DragAutoScrollArea(
                    verticalController: _railScrollCtrl,
                    child: ListView(
                      controller: _railScrollCtrl,
                      shrinkWrap: true,
                      padding: const EdgeInsets.symmetric(horizontal: 10),
                      children: [
                        for (var i = 0; i < visibleWorkspaces.length; i++) ...[
                          if (i > 0) const SizedBox(height: 6),
                          _buildWorkspaceSection(context, visibleWorkspaces[i]),
                        ],
                      ],
                    ),
                  ),
                ),
                if (currentWs != null && selected != null) ...[
                  const SizedBox(height: 12),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(20, 0, 14, 4),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(
                            currentWs.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 12.5,
                              fontWeight: FontWeight.w500,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                        if (widget.onRevealFolder != null &&
                            currentWs.workspace.isNotEmpty)
                          TapSurface(
                            key: const Key('hub-open-folder-btn'),
                            borderRadius: AppRadii.radiusSm,
                            tooltip: 'Open workspace folder',
                            onTap: widget.enabled
                                ? () => widget.onRevealFolder!(
                                    currentWs.workspace,
                                  )
                                : null,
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
                        TapSurface(
                          key: const Key('hub-copy-path-btn'),
                          borderRadius: AppRadii.radiusSm,
                          tooltip: 'Copy workspace path',
                          onTap: currentWs.workspace.isNotEmpty
                              ? () {
                                  unawaited(
                                    Clipboard.setData(
                                      ClipboardData(text: currentWs.workspace),
                                    ),
                                  );
                                  AppToast.info(
                                    context,
                                    'Copied workspace path.',
                                  );
                                }
                              : null,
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
                        TapSurface(
                          key: const Key('hub-active-ws-new-chat-btn'),
                          borderRadius: AppRadii.radiusSm,
                          tooltip: 'New chat in ${currentWs.name}',
                          onTap: widget.enabled
                              ? () => controller.startNewChatInWorkspace(
                                  currentWs.workspace,
                                )
                              : null,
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
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        if (widget.onOpenFiles != null)
                          RailRow(
                            key: const Key('hub-open-files-button'),
                            title: 'Files',
                            icon: Icons.folder_outlined,
                            onTap: !widget.enabled ? null : widget.onOpenFiles,
                          ),
                        RailRow(
                          title: 'Team & Roles',
                          icon: Icons.group_outlined,
                          onTap: !widget.enabled
                              ? null
                              : () => widget.onOpenSettings(
                                  HubWorkspaceSection.team,
                                ),
                        ),
                        RailRow(
                          title: 'Automations',
                          icon: Icons.schedule_outlined,
                          onTap: !widget.enabled
                              ? null
                              : () => widget.onOpenSettings(
                                  HubWorkspaceSection.automations,
                                ),
                        ),
                        Tooltip(
                          message: 'General, model, instructions, budget, and safety',
                          child: RailRow(
                            key: const Key('hub-workspace-settings-button'),
                            title: 'Workspace Settings',
                            icon: Icons.tune_outlined,
                            onTap: !widget.enabled
                                ? null
                                : () => widget.onOpenSettings(null),
                          ),
                        ),
                      ],
                    ),
                  ),
                  Expanded(
                    child: ListView(
                      padding: const EdgeInsets.symmetric(horizontal: 10),
                      children: [_buildWorkersSection(context, selected)],
                    ),
                  ),
                ] else
                  const Spacer(),
              ],
            ],
            RailSettingsFooter(onTap: widget.onOpenGlobalSettings),
          ],
        ),
      ),
    );
  }
}
