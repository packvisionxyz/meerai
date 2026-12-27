import 'package:material_ui/material_ui.dart';

import '../api/protocol_models.dart';
import '../daemon/daemon_controller.dart';
import '../theme/app_theme.dart';
import '../ui/widgets/confirm_dialog.dart';
import '../ui/widgets/empty_state.dart';
import '../ui/widgets/shells.dart';
import '../ui/widgets/tap_surface.dart';
import 'shell_chrome_state.dart';

class NotificationsCenterDialog extends StatelessWidget {
  const NotificationsCenterDialog({
    super.key,
    required this.chrome,
    required this.daemonController,
    required this.onOpenAgent,
    required this.onOpenStudioReview,
    required this.onOpenHubAttention,
    required this.onOpenHubNotification,
  });

  final ShellChromeState chrome;
  final DaemonController daemonController;
  final VoidCallback onOpenAgent;
  final VoidCallback onOpenStudioReview;
  final VoidCallback onOpenHubAttention;
  final ValueChanged<HubNotification> onOpenHubNotification;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final agentCount =
        chrome.agentPendingApprovals.length +
        chrome.agentPendingQuestions.length;
    final hubPending = daemonController.pendingHubCount > 0
        ? daemonController.pendingHubCount
        : chrome.hubAttentionCount;
    final studioPending = chrome.studioNeedsReviewCount;
    final notifications = chrome.hubNotifications;
    final hasUnread = notifications.any((n) => !n.acknowledged);
    final hasAny =
        agentCount > 0 ||
        hubPending > 0 ||
        studioPending > 0 ||
        notifications.isNotEmpty;

    return DialogShell(
      key: const Key('shell-notifications-dialog'),
      title: 'Notifications',
      icon: Icons.notifications_outlined,
      maxWidth: 460,
      maxHeight: 520,
      footer: notifications.isEmpty
          ? null
          : Row(
              children: [
                TextButton(
                  key: const Key('notifications-ack-all'),
                  onPressed: hasUnread
                      ? () {
                          chrome.onHubAckAllNotifications?.call();
                          Navigator.of(context).pop();
                        }
                      : null,
                  child: const Text('Mark all read'),
                ),
                const Spacer(),
                TextButton(
                  key: const Key('notifications-clear'),
                  onPressed: () async {
                    final confirmed = await showConfirmDialog(
                      context,
                      title: 'Clear notifications?',
                      message: 'Remove all notifications for this workspace?',
                      confirmLabel: 'Clear',
                    );
                    if (!confirmed || !context.mounted) return;
                    chrome.onHubClearNotifications?.call();
                    Navigator.of(context).pop();
                  },
                  child: const Text('Clear'),
                ),
              ],
            ),
      child: !hasAny
          ? const EmptyState(
              icon: Icons.notifications_none_outlined,
              title: 'All caught up',
              description: 'No pending approvals or recent updates.',
            )
          : ListView(
              padding: const EdgeInsets.all(AppSpacing.md),
              children: [
                if (agentCount > 0 || hubPending > 0 || studioPending > 0) ...[
                  const ModalNavGroupLabel(label: 'NEEDS ACTION'),
                  if (agentCount > 0)
                    _NotificationRow(
                      icon: Icons.code,
                      accentColor: colors.warning,
                      title: agentCount == 1
                          ? '1 Agent request waiting'
                          : '$agentCount Agent requests waiting',
                      subtitle: 'Review pending approval or question in Agent.',
                      unread: true,
                      onTap: () {
                        Navigator.of(context).pop();
                        onOpenAgent();
                      },
                    ),
                  if (studioPending > 0)
                    _NotificationRow(
                      key: const Key('notifications-studio-review-row'),
                      icon: Icons.workspaces_outlined,
                      accentColor: colors.warning,
                      title: studioPending == 1
                          ? '1 Studio item needs review'
                          : '$studioPending Studio items need review',
                      subtitle:
                          'Review pending approval or question in Studio.',
                      unread: true,
                      onTap: () {
                        Navigator.of(context).pop();
                        onOpenStudioReview();
                      },
                    ),
                  if (hubPending > 0)
                    _NotificationRow(
                      icon: Icons.inbox_outlined,
                      accentColor: colors.warning,
                      title: hubPending == 1
                          ? '1 Hub item needs review'
                          : '$hubPending Hub items need review',
                      subtitle: 'Open Needs Review in Hub.',
                      unread: true,
                      onTap: () {
                        Navigator.of(context).pop();
                        onOpenHubAttention();
                      },
                    ),
                  if (notifications.isNotEmpty) const SizedBox(height: 12),
                ],
                if (notifications.isNotEmpty) ...[
                  const ModalNavGroupLabel(label: 'RECENT UPDATES'),
                  for (final notif in notifications)
                    _NotificationRow(
                      icon: notif.state == 'failed'
                          ? Icons.error_outline
                          : Icons.check_circle_outline,
                      accentColor: notif.state == 'failed'
                          ? colors.destructive
                          : colors.success,
                      title: notif.agentName,
                      subtitle: notif.summary,
                      unread: !notif.acknowledged,
                      onTap: () {
                        Navigator.of(context).pop();
                        onOpenHubNotification(notif);
                      },
                    ),
                ],
              ],
            ),
    );
  }
}

class _NotificationRow extends StatelessWidget {
  const _NotificationRow({
    super.key,
    required this.icon,
    required this.accentColor,
    required this.title,
    required this.subtitle,
    required this.unread,
    required this.onTap,
  });

  final IconData icon;
  final Color accentColor;
  final String title;
  final String subtitle;
  final bool unread;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: TapSurface(
        semanticLabel: title,
        semanticHint: subtitle,
        onTap: onTap,
        color: unread ? colors.surfaceElevated : null,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Icon(icon, size: 16, color: accentColor),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: unread ? FontWeight.w600 : FontWeight.w400,
                        color: colors.foreground,
                      ),
                    ),
                    const SizedBox(height: 1),
                    Text(
                      subtitle,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
              if (unread) ...[
                const SizedBox(width: 8),
                Padding(
                  padding: const EdgeInsets.only(top: 5),
                  child: Container(
                    width: 6,
                    height: 6,
                    decoration: BoxDecoration(
                      color: colors.warning,
                      shape: BoxShape.circle,
                    ),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
