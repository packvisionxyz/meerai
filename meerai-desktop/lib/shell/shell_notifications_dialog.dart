import 'package:material_ui/material_ui.dart';

import '../api/protocol_models.dart';
import '../config/desktop_config.dart';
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
    return ListenableBuilder(
      listenable: Listenable.merge([chrome, daemonController]),
      builder: (context, _) {
        final agentCount = chrome.agentPendingRequestCount;
        final hubPending = daemonController.pendingHubCount;
        final studioPending = chrome.studioNeedsReviewCount;
        final notifications = chrome.hubNotifications;
        final hasUnread = notifications.any((n) => !n.acknowledged);
        final hasAny =
            agentCount > 0 ||
            hubPending > 0 ||
            studioPending > 0 ||
            notifications.isNotEmpty;
        final workspaceSet = <String>{
          for (final n in notifications)
            if (n.workspace.isNotEmpty) n.workspace,
        };
        final showWorkspace = workspaceSet.length > 1;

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
                          message: 'Remove all notifications?',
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
                    if (agentCount > 0 ||
                        hubPending > 0 ||
                        studioPending > 0) ...[
                      const ModalNavGroupLabel(label: 'NEEDS ACTION'),
                      if (agentCount > 0)
                        _NotificationRow(
                          icon: Icons.code,
                          accentColor: colors.warning,
                          title: agentCount == 1
                              ? '1 Agent request waiting'
                              : '$agentCount Agent requests waiting',
                          subtitle:
                              chrome.attentionDetailFor(DesktopAppMode.agent) ??
                              'Review pending approval or question in Agent.',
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
                              chrome.attentionDetailFor(
                                DesktopAppMode.studio,
                              ) ??
                              'Open Review in Studio.',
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
                          subtitle:
                              chrome.attentionDetailFor(DesktopAppMode.hub) ??
                              'Open Needs Review in Hub.',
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
                          icon: switch (notif.state) {
                            'failed' => Icons.error_outline,
                            'parked' => Icons.info_outline,
                            'cancelled' ||
                            'interrupted' => Icons.warning_amber_rounded,
                            _ => Icons.check_circle_outline,
                          },
                          accentColor: switch (notif.state) {
                            'failed' => colors.destructive,
                            'parked' => colors.info,
                            'cancelled' || 'interrupted' => colors.warning,
                            _ => colors.success,
                          },
                          title: notif.agentName,
                          subtitle: notif.summary,
                          meta: _notificationMeta(
                            notif,
                            showWorkspace: showWorkspace,
                          ),
                          unread: !notif.acknowledged,
                          onDismiss: chrome.onHubDismissNotification != null
                              ? () => chrome.onHubDismissNotification!(notif.id)
                              : null,
                          onTap: () {
                            Navigator.of(context).pop();
                            onOpenHubNotification(notif);
                          },
                        ),
                    ],
                  ],
                ),
        );
      },
    );
  }

  static String? _notificationMeta(
    HubNotification notif, {
    required bool showWorkspace,
  }) {
    final parts = <String>[];
    if (showWorkspace && notif.workspace.isNotEmpty) {
      final segments = notif.workspace.split(RegExp(r'[/\\]'));
      final base = segments.lastWhere(
        (s) => s.isNotEmpty,
        orElse: () => notif.workspace,
      );
      if (base.isNotEmpty) parts.add(base);
    }
    if (notif.createdAtMs > 0) {
      final age = _relativeTime(notif.createdAtMs);
      if (age.isNotEmpty) parts.add(age);
    }
    return parts.isEmpty ? null : parts.join(' · ');
  }

  static String _relativeTime(int timestampMs) {
    final diffMs = DateTime.now().millisecondsSinceEpoch - timestampMs;
    if (diffMs < 60000) return 'Just now';
    final minutes = diffMs ~/ 60000;
    if (minutes < 60) return '${minutes}m ago';
    final hours = minutes ~/ 60;
    if (hours < 24) return '${hours}h ago';
    final days = hours ~/ 24;
    return '${days}d ago';
  }
}

class _NotificationRow extends StatelessWidget {
  const _NotificationRow({
    super.key,
    required this.icon,
    required this.accentColor,
    required this.title,
    required this.subtitle,
    this.meta,
    required this.unread,
    this.onDismiss,
    required this.onTap,
  });

  final IconData icon;
  final Color accentColor;
  final String title;
  final String subtitle;
  final String? meta;
  final bool unread;
  final VoidCallback? onDismiss;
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
                    if (meta != null && meta!.isNotEmpty) ...[
                      const SizedBox(height: 2),
                      Text(
                        meta!,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 11.5,
                          color: colors.mutedForeground.withValues(alpha: 0.8),
                        ),
                      ),
                    ],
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
              if (onDismiss != null) ...[
                const SizedBox(width: 4),
                IconButton(
                  tooltip: 'Dismiss',
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                  onPressed: onDismiss,
                  icon: Icon(
                    Icons.close,
                    size: 14,
                    color: colors.mutedForeground,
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
