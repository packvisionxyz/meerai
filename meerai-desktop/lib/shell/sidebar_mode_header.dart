import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../config/desktop_config.dart';
import '../theme/app_theme.dart';
import '../ui/widgets/app_icons.dart';
import '../ui/widgets/popup_menu.dart';

class SidebarModeHeader extends StatelessWidget {
  const SidebarModeHeader({
    super.key,
    required this.mode,
    required this.notificationCount,
    required this.onModeChanged,
    required this.onNotificationsTap,
    required this.onSearchTap,
  });

  final DesktopAppMode mode;
  final int notificationCount;
  final ValueChanged<DesktopAppMode> onModeChanged;
  final VoidCallback? onNotificationsTap;
  final VoidCallback? onSearchTap;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 42,
      child: Row(
        children: [
          Expanded(
            child: Align(
              alignment: Alignment.centerLeft,
              child: ModeDropdownButton(
                buttonKey: const Key('mode-switcher'),
                mode: mode,
                compact: false,
                onChanged: onModeChanged,
              ),
            ),
          ),
          const SizedBox(width: 4),
          NotificationBellButton(
            count: notificationCount,
            onTap: onNotificationsTap,
          ),
          const SizedBox(width: 2),
          SearchIconButton(onTap: onSearchTap),
        ],
      ),
    );
  }
}

class ModeDropdownButton extends StatelessWidget {
  const ModeDropdownButton({
    super.key,
    required this.buttonKey,
    required this.mode,
    required this.compact,
    required this.onChanged,
  });

  final Key buttonKey;
  final DesktopAppMode mode;
  final bool compact;
  final ValueChanged<DesktopAppMode> onChanged;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return PopupMenu<DesktopAppMode>(
      key: buttonKey,
      tooltip: Platform.isMacOS
          ? 'Switch mode (⌘1 / ⌘2 / ⌘3)'
          : 'Switch mode (Alt+1 / Alt+2 / Alt+3)',
      offset: Offset(0, compact ? 4 : 6),
      menuWidth: 250,
      onSelected: onChanged,
      items: [
        MenuItem<DesktopAppMode>(
          itemKey: const Key('mode-switcher-agent'),
          value: DesktopAppMode.agent,
          label: 'Agent',
          subtitle: 'Code & chat in one workspace',
          selected: mode == DesktopAppMode.agent,
        ),
        MenuItem<DesktopAppMode>(
          itemKey: const Key('mode-switcher-hub'),
          value: DesktopAppMode.hub,
          label: 'Hub',
          subtitle: 'Automate teams, schedules & channels',
          selected: mode == DesktopAppMode.hub,
        ),
        MenuItem<DesktopAppMode>(
          itemKey: const Key('mode-switcher-studio'),
          value: DesktopAppMode.studio,
          label: 'Studio',
          subtitle: 'Orchestrate games, video, audio, design & dev',
          selected: mode == DesktopAppMode.studio,
        ),
      ],
      child: Container(
        height: compact ? 28 : 34,
        padding: EdgeInsets.symmetric(horizontal: compact ? 4 : 6),
        decoration: const BoxDecoration(color: Colors.transparent),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Flexible(
              child: Text(
                mode.label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: compact ? 14.5 : 18.0,
                  fontWeight: FontWeight.w700,
                  letterSpacing: compact ? -0.25 : -0.45,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            const SizedBox(width: 2),
            ChevronIcon(
              direction: ChevronDirection.down,
              size: compact ? 15 : 18,
              color: colors.mutedForeground,
            ),
          ],
        ),
      ),
    );
  }
}

class NotificationBellButton extends StatelessWidget {
  const NotificationBellButton({
    super.key,
    required this.count,
    required this.onTap,
  });

  final int count;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return IconButton(
      key: const Key('shell-notifications-button'),
      tooltip: count > 0 ? 'Notifications ($count)' : 'Notifications',
      onPressed: onTap,
      style: IconButton.styleFrom(
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      constraints: const BoxConstraints.tightFor(width: 28, height: 28),
      padding: EdgeInsets.zero,
      icon: Stack(
        clipBehavior: Clip.none,
        children: [
          Icon(
            Icons.notifications_outlined,
            size: 16.5,
            color: count > 0 ? colors.foreground : colors.mutedForeground,
          ),
          if (count > 0)
            Positioned(
              right: -2,
              top: -2,
              child: Container(
                width: 7,
                height: 7,
                decoration: BoxDecoration(
                  color: colors.warning,
                  shape: BoxShape.circle,
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class SearchIconButton extends StatelessWidget {
  const SearchIconButton({super.key, required this.onTap});

  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return IconButton(
      key: const Key('shell-search-button'),
      tooltip: Platform.isMacOS ? 'Search (⌘K)' : 'Search (Ctrl+K)',
      onPressed: onTap,
      style: IconButton.styleFrom(
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      constraints: const BoxConstraints.tightFor(width: 28, height: 28),
      padding: EdgeInsets.zero,
      icon: Icon(Icons.search, size: 16.5, color: colors.mutedForeground),
    );
  }
}
