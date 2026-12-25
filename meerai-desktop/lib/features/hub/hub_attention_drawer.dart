import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/segmented_control.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';
import 'hub_controller.dart';
import 'hub_inline_cards.dart';

enum _AttentionFilter { all, approvals, access, secrets }

class HubAttentionDrawer extends StatefulWidget {
  const HubAttentionDrawer({
    super.key,
    required this.controller,
    required this.onClose,
  });

  final HubController controller;
  final VoidCallback onClose;

  @override
  State<HubAttentionDrawer> createState() => _HubAttentionDrawerState();
}

class _HubAttentionDrawerState extends State<HubAttentionDrawer> {
  _AttentionFilter _filter = _AttentionFilter.all;
  bool _notificationsExpanded = false;
  bool _ackingAll = false;

  Future<void> _ackAll() async {
    if (_ackingAll) return;
    setState(() => _ackingAll = true);
    try {
      await widget.controller.ackAllNotifications(allWorkspaces: true);
    } finally {
      if (mounted) setState(() => _ackingAll = false);
    }
  }

  Future<void> _clearNotifications() async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Clear notifications?',
      message: 'Remove all notifications across all workspaces?',
      confirmLabel: 'Clear',
    );
    if (!confirmed || !mounted) return;
    await widget.controller.clearNotifications(allWorkspaces: true);
  }

  String _workspaceName(String path) {
    if (path.isEmpty) return '';
    for (final ws in widget.controller.workspaces) {
      if (ws.workspace == path) return ws.name;
    }
    return path.split('/').last;
  }

  Widget _wrapWithWorkspaceHeader(
    BuildContext context,
    String workspace,
    Widget card,
  ) {
    final current = widget.controller.selectedWorkspace;
    if (workspace.isEmpty || workspace == current) return card;
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Row(
            children: [
              StatusBadge(
                label: _workspaceName(workspace),
                tone: AppTone.neutral,
              ),
              const Spacer(),
              TextButton(
                style: AppButtonStyles.compactText(context),
                onPressed: () =>
                    unawaited(widget.controller.selectWorkspace(workspace)),
                child: Text(
                  'Open workspace',
                  style: TextStyle(fontSize: 11.5, color: colors.info),
                ),
              ),
            ],
          ),
        ),
        card,
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final inbox = controller.allInboxItems;
    final permissions = controller.allPermissionRequests;
    final envs = controller.allEnvRequests;
    final notifications = controller.notifications;
    final unreadCount = notifications.where((n) => !n.acknowledged).length;
    final total = inbox.length + permissions.length + envs.length;

    final showInbox =
        _filter == _AttentionFilter.all ||
        _filter == _AttentionFilter.approvals;
    final showPerms =
        _filter == _AttentionFilter.all || _filter == _AttentionFilter.access;
    final showEnv =
        _filter == _AttentionFilter.all || _filter == _AttentionFilter.secrets;

    final visibleCount =
        (showInbox ? inbox.length : 0) +
        (showPerms ? permissions.length : 0) +
        (showEnv ? envs.length : 0);

    return Container(
      key: const Key('hub-attention-drawer'),
      color: Colors.transparent,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 40,
            padding: const EdgeInsets.fromLTRB(AppSpacing.md, 4, AppSpacing.md, 0),
            color: Colors.transparent,
            child: Row(
              children: [
                Icon(
                  Icons.inbox_outlined,
                  size: 16,
                  color: total > 0 ? colors.warning : colors.mutedForeground,
                ),
                const SizedBox(width: 7),
                Text(
                  'Needs Review ($total)',
                  style: const TextStyle(
                    fontSize: 13.5,
                    fontWeight: FontWeight.w600,
                  ),
                ),
                const Spacer(),
                IconButton(
                  tooltip: 'Close',
                  onPressed: widget.onClose,
                  icon: const Icon(Icons.close, size: 16),
                  constraints: const BoxConstraints.tightFor(
                    width: 28,
                    height: 28,
                  ),
                  padding: EdgeInsets.zero,
                ),
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(
              AppSpacing.sm,
              AppSpacing.sm,
              AppSpacing.sm,
              0,
            ),
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: SegmentedControl<_AttentionFilter>(
                value: _filter,
                onChanged: (next) => setState(() => _filter = next),
                options: [
                  SegmentOption(
                    value: _AttentionFilter.all,
                    label: 'All',
                  ),
                  SegmentOption(
                    value: _AttentionFilter.approvals,
                    label: 'Approvals',
                  ),
                  SegmentOption(
                    value: _AttentionFilter.access,
                    label: 'Access',
                  ),
                  SegmentOption(
                    value: _AttentionFilter.secrets,
                    label: 'Secrets',
                  ),
                ],
              ),
            ),
          ),
          Expanded(
            child: (visibleCount == 0 && notifications.isEmpty)
                ? const SidebarEmptyState(
                    icon: Icons.check_circle_outline,
                    title: 'All caught up',
                    description: 'Nothing needs your review right now.',
                  )
                : ListView(
                    padding: const EdgeInsets.all(AppSpacing.md),
                    children: [
                      if (visibleCount == 0)
                        const SidebarEmptyState(
                          expand: false,
                          margin: EdgeInsets.only(bottom: AppSpacing.md),
                          icon: Icons.check_circle_outline,
                          title: 'All caught up',
                          description: 'Nothing needs your review right now.',
                        ),
                if (showInbox)
                  for (final item in inbox) ...[
                    _wrapWithWorkspaceHeader(
                      context,
                      item.workspace,
                      InlineApprovalCard(item: item, controller: controller),
                    ),
                    const SizedBox(height: AppSpacing.sm),
                  ],
                if (showPerms)
                  for (final req in permissions) ...[
                    _wrapWithWorkspaceHeader(
                      context,
                      req.workspace,
                      InlinePermissionCard(
                        request: req,
                        controller: controller,
                      ),
                    ),
                    const SizedBox(height: AppSpacing.sm),
                  ],
                if (showEnv)
                  for (final req in envs) ...[
                    _wrapWithWorkspaceHeader(
                      context,
                      req.workspace,
                      InlineEnvCard(request: req, controller: controller),
                    ),
                    const SizedBox(height: AppSpacing.sm),
                  ],
                if (notifications.isNotEmpty) ...[
                  const SizedBox(height: AppSpacing.md),
                  TapSurface(
                    borderRadius: AppRadii.radiusSm,
                    onTap: () => setState(
                      () => _notificationsExpanded = !_notificationsExpanded,
                    ),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 4,
                        vertical: 4,
                      ),
                      child: Row(
                        children: [
                          ChevronIcon.disclosure(
                            expanded: _notificationsExpanded,
                            size: 16,
                            color: colors.mutedForeground,
                          ),
                          const SizedBox(width: 4),
                          Expanded(
                            child: Text(
                              unreadCount > 0
                                  ? 'Updates ($unreadCount unread)'
                                  : 'Updates (${notifications.length})',
                              style: const TextStyle(
                                fontSize: 13.5,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                          if (unreadCount > 0)
                            TextButton(
                              style: AppButtonStyles.compactText(context),
                              onPressed: _ackingAll ? null : _ackAll,
                              child: const Text('Mark all read'),
                            ),
                          TextButton(
                            style: AppButtonStyles.compactText(context),
                            onPressed: _clearNotifications,
                            child: const Text('Clear'),
                          ),
                        ],
                      ),
                    ),
                  ),
                  if (_notificationsExpanded) ...[
                    const SizedBox(height: 6),
                    for (final n in notifications)
                      _buildNotificationCard(
                        context,
                        n,
                        reserveMarkReadSlot: unreadCount > 0,
                      ),
                  ],
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildNotificationCard(
    BuildContext context,
    HubNotification n, {
    required bool reserveMarkReadSlot,
  }) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    return Container(
      margin: const EdgeInsets.only(bottom: 6),
      decoration: BoxDecoration(
        color: n.acknowledged
            ? colors.surfaceElevated.withValues(alpha: 0.7)
            : colors.surfaceElevated,
        borderRadius: AppRadii.radiusMd,
      ),
      child: TapSurface(
        borderRadius: AppRadii.radiusMd,
        onTap: () {
          if (!n.acknowledged) unawaited(controller.ackNotification(n.id));
          if (n.workspace.isEmpty) return;
          unawaited(() async {
            if (controller.selectedWorkspace != n.workspace) {
              await controller.selectWorkspace(n.workspace);
            }
            String? sessionId;
            for (final run in controller.runs) {
              if (run.id == n.runId && run.sessionId.isNotEmpty) {
                sessionId = run.sessionId;
                break;
              }
            }
            if (sessionId != null) {
              await controller.selectWorkspaceThread(
                n.workspace,
                sessionId,
                agentId: n.agentId,
              );
            } else if (n.agentId.isNotEmpty) {
              await controller.selectChatAgent(n.agentId);
            }
          }());
        },
        child: Padding(
          padding: const EdgeInsets.all(10),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  Expanded(
                    child: Text(
                      n.agentName,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                  const SizedBox(width: 6),
                  StatusBadge(
                    label: n.state,
                    tone: n.state == 'done'
                        ? AppTone.success
                        : n.state == 'failed'
                        ? AppTone.destructive
                        : AppTone.neutral,
                  ),
                  const SizedBox(width: 4),
                  if (!n.acknowledged)
                    IconButton(
                      tooltip: 'Mark read',
                      constraints: const BoxConstraints.tightFor(
                        width: 24,
                        height: 24,
                      ),
                      padding: EdgeInsets.zero,
                      onPressed: () =>
                          unawaited(controller.ackNotification(n.id)),
                      icon: Icon(
                        Icons.done,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                    )
                  else if (reserveMarkReadSlot)
                    const SizedBox(width: 24),
                  IconButton(
                    tooltip: 'Dismiss',
                    constraints: const BoxConstraints.tightFor(
                      width: 24,
                      height: 24,
                    ),
                    padding: EdgeInsets.zero,
                    onPressed: () =>
                        unawaited(controller.deleteNotification(n.id)),
                    icon: Icon(
                      Icons.close,
                      size: 14,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 2),
              Text(
                n.summary,
                maxLines: 3,
                overflow: TextOverflow.ellipsis,
                style: Theme.of(context).textTheme.bodySmall,
              ),
            ],
          ),
        ),
      ),
    );
  }
}
