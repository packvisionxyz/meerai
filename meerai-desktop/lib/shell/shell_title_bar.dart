import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:window_manager/window_manager.dart';

import '../config/desktop_config.dart';
import '../daemon/daemon_controller.dart';
import '../theme/app_theme.dart';
import '../ui/widgets/app_icons.dart';
import '../ui/widgets/copy_button.dart';
import '../ui/widgets/open_ide_button.dart';
import 'ide_launcher.dart';
import 'shell_chrome_state.dart';
import 'shell_overview_menu.dart';
import 'sidebar_mode_header.dart';

export 'sidebar_mode_header.dart' show SidebarModeHeader;

class WindowTitleBar extends StatelessWidget {
  const WindowTitleBar({
    super.key,
    required this.controller,
    required this.mode,
    required this.chrome,
    required this.leftOpen,
    required this.leftWidth,
    required this.canGoBack,
    required this.canGoForward,
    required this.notificationCount,
    required this.onGoBack,
    required this.onGoForward,
    required this.onNotificationsTap,
    required this.onSearchTap,
    required this.onModeChanged,
    required this.onAttentionTap,
    required this.onReconnect,
    required this.onOpenSettings,
    this.ideLauncher,
  });

  final DaemonController controller;
  final DesktopAppMode mode;
  final ShellChromeState chrome;
  final bool leftOpen;
  final double leftWidth;
  final bool canGoBack;
  final bool canGoForward;
  final int notificationCount;
  final VoidCallback onGoBack;
  final VoidCallback onGoForward;
  final VoidCallback? onNotificationsTap;
  final VoidCallback? onSearchTap;
  final ValueChanged<DesktopAppMode> onModeChanged;
  final VoidCallback onAttentionTap;
  final VoidCallback onReconnect;
  final VoidCallback onOpenSettings;
  final IdeLauncher? ideLauncher;

  static final RegExp _rawSessionIdPattern = RegExp(r'^ses-[a-f0-9-]+$');

  String _cleanSessionTitle(String? raw, {required String fallback}) {
    final trimmed = raw?.trim() ?? '';
    if (trimmed.isEmpty || _rawSessionIdPattern.hasMatch(trimmed)) {
      return fallback;
    }
    return trimmed;
  }

  String _workspaceBasename(String? raw) {
    var path = raw?.trim() ?? '';
    while (path.length > 1 && (path.endsWith('/') || path.endsWith('\\'))) {
      path = path.substring(0, path.length - 1);
    }
    if (path.isEmpty) return '';
    final lastSlash = path.lastIndexOf(RegExp(r'[/\\]'));
    if (lastSlash < 0) return path;
    final name = path.substring(lastSlash + 1).trim();
    return name.isEmpty ? path : name;
  }

  Widget _buildRightRailToggle(
    AppColors colors, {
    required DesktopAppMode mode,
    required bool ready,
    required bool rightOpen,
  }) {
    final Key key;
    final String tooltip;
    final bool enabled;
    final VoidCallback? onPressed;

    switch (mode) {
      case DesktopAppMode.agent:
        key = const Key('shell-toggle-right-rail');
        tooltip = Platform.isMacOS
            ? 'Toggle side pane (⌘⌥G)'
            : 'Toggle side pane (Alt+G)';
        enabled = ready;
        onPressed = ready ? chrome.toggleAgentRightRail : null;
      case DesktopAppMode.hub:
        key = const Key('shell-toggle-right-rail');
        tooltip = Platform.isMacOS
            ? 'Toggle side pane (⌘⌥G)'
            : 'Toggle side pane (Alt+G)';
        enabled = ready;
        onPressed = ready ? chrome.toggleHubRightRail : null;
      case DesktopAppMode.studio:
        key = const Key('shell-toggle-right-rail');
        tooltip = Platform.isMacOS
            ? 'Toggle side pane (⌘⌥G)'
            : 'Toggle side pane (Alt+G)';
        enabled = ready && chrome.studioActiveProjectId != null;
        onPressed = enabled ? chrome.toggleStudioRightRail : null;
    }

    return IconButton(
      key: key,
      tooltip: tooltip,
      onPressed: onPressed,
      icon: InspectorIcon(
        size: 15.5,
        active: rightOpen,
        color: rightOpen
            ? colors.foreground
            : colors.mutedForeground.withValues(alpha: enabled ? 1.0 : 0.4),
      ),
      constraints: const BoxConstraints.tightFor(width: 26, height: 26),
      padding: EdgeInsets.zero,
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final pending = controller.pendingHubCount > 0
        ? controller.pendingHubCount
        : chrome.hubAttentionCount;
    final rightOpen = chrome.railLayoutFor(mode).rightOpen;
    final showTrafficLightPad =
        Platform.isMacOS && !Platform.environment.containsKey('FLUTTER_TEST');
    final ready = controller.isRunning;
    final showOfflinePill =
        !controller.isInitializing &&
        (controller.status == DaemonStatus.error ||
            controller.status == DaemonStatus.stopped);
    final offlineLabel = controller.status == DaemonStatus.error
        ? 'Offline · Retry'
        : 'Offline · Connect';

    final projectLabel = !ready
        ? ''
        : mode == DesktopAppMode.agent
        ? _workspaceBasename(
            chrome.agentActiveSession?.cwd ?? chrome.agentWorkspaceRoot,
          )
        : mode == DesktopAppMode.studio
        ? (chrome.studioActiveProjectName ?? 'Studio')
        : (chrome.hubWorkspaceName?.trim().isNotEmpty == true
              ? chrome.hubWorkspaceName!.trim()
              : _workspaceBasename(chrome.hubWorkspacePath));
    final title = !ready
        ? ''
        : mode == DesktopAppMode.agent
        ? (chrome.agentActiveSession != null
              ? _cleanSessionTitle(
                  chrome.agentActiveSession!.title,
                  fallback: 'New task',
                )
              : '')
        : mode == DesktopAppMode.studio
        ? (chrome.studioActiveTabLabel ?? chrome.studioActiveTab ?? '')
        : _cleanSessionTitle(
            chrome.hubActiveChatTitle,
            fallback: chrome.hubActiveAgentName?.trim().isNotEmpty == true
                ? chrome.hubActiveAgentName!.trim()
                : '',
          );

    final leftSidebarToggle = IconButton(
      key: const Key('shell-toggle-left-rail'),
      tooltip: leftOpen
          ? (Platform.isMacOS ? 'Hide sidebar (⌘B)' : 'Hide sidebar (Ctrl+B)')
          : (Platform.isMacOS ? 'Show sidebar (⌘B)' : 'Show sidebar (Ctrl+B)'),
      onPressed: () => chrome.toggleLeftRailFor(mode),
      icon: SidebarIcon(
        size: 16,
        active: leftOpen,
        color: leftOpen ? colors.foreground : colors.mutedForeground,
      ),
      constraints: const BoxConstraints.tightFor(width: 26, height: 26),
      padding: EdgeInsets.zero,
    );

    final navArrows = Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        _NavArrowButton(
          buttonKey: const Key('shell-nav-back'),
          direction: ChevronDirection.left,
          tooltip: Platform.isMacOS ? 'Go back (⌘[)' : 'Go back (Alt+←)',
          onPressed: canGoBack ? onGoBack : null,
        ),
        _NavArrowButton(
          buttonKey: const Key('shell-nav-forward'),
          direction: ChevronDirection.right,
          tooltip: Platform.isMacOS ? 'Go forward (⌘])' : 'Go forward (Alt+→)',
          onPressed: canGoForward ? onGoForward : null,
        ),
      ],
    );

    return LayoutBuilder(
      builder: (context, constraints) {
        final compact = constraints.maxWidth < 760;
        return SizedBox(
          height: 38,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (leftOpen)
                Container(
                  width: leftWidth.clamp(200.0, 420.0),
                  color: colors.sidebar,
                  padding: EdgeInsets.only(
                    left: showTrafficLightPad ? 80 : 10,
                    right: 8,
                  ),
                  child: Row(
                    children: [
                      leftSidebarToggle,
                      const Expanded(
                        child: _WindowDragArea(child: SizedBox.expand()),
                      ),
                      navArrows,
                    ],
                  ),
                )
              else
                Container(
                  decoration: BoxDecoration(color: colors.topBar),
                  padding: EdgeInsets.only(
                    left: showTrafficLightPad ? 80 : 10,
                    right: 6,
                  ),
                  alignment: Alignment.centerLeft,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      leftSidebarToggle,
                      const SizedBox(width: 4),
                      navArrows,
                      const SizedBox(width: 8),
                      ModeDropdownButton(
                        buttonKey: const Key('mode-switcher'),
                        mode: mode,
                        compact: true,
                        onChanged: onModeChanged,
                      ),
                      const SizedBox(width: 4),
                      NotificationBellButton(
                        count: notificationCount,
                        onTap: onNotificationsTap,
                      ),
                      SearchIconButton(onTap: onSearchTap),
                    ],
                  ),
                ),
              Expanded(
                child: Container(
                  key: const Key('shell-top-bar'),
                  decoration: BoxDecoration(color: colors.topBar),
                  padding: const EdgeInsets.symmetric(horizontal: 14),
                  child: Row(
                    children: [
                      Expanded(
                        child: _WindowDragArea(
                          child: Align(
                            alignment: Alignment.centerLeft,
                            child: compact
                                ? const SizedBox.expand()
                                : (projectLabel.isNotEmpty && title.isNotEmpty)
                                ? Text.rich(
                                    TextSpan(
                                      style: const TextStyle(
                                        fontSize: 13.5,
                                        fontWeight: FontWeight.w500,
                                      ),
                                      children: [
                                        TextSpan(
                                          text: projectLabel,
                                          style: TextStyle(
                                            color: colors.secondaryForeground,
                                          ),
                                        ),
                                        TextSpan(
                                          text: ' / ',
                                          style: TextStyle(
                                            color: colors.mutedForeground
                                                .withValues(alpha: 0.6),
                                          ),
                                        ),
                                        TextSpan(
                                          text: title,
                                          style: TextStyle(
                                            color: colors.foreground,
                                          ),
                                        ),
                                      ],
                                    ),
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                  )
                                : projectLabel.isNotEmpty
                                ? Text(
                                    projectLabel,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 13.5,
                                      fontWeight: FontWeight.w500,
                                      color: colors.mutedForeground,
                                    ),
                                  )
                                : title.isEmpty
                                ? const SizedBox.expand()
                                : Text(
                                    title,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 13.5,
                                      fontWeight: FontWeight.w400,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      OpenIdeButton(
                        buttonKey: const Key('shell-open-ide-button'),
                        targetPath: switch (mode) {
                          DesktopAppMode.agent =>
                            chrome.agentActiveSession?.cwd ??
                                chrome.agentWorkspaceRoot,
                          DesktopAppMode.hub => chrome.hubWorkspacePath,
                          DesktopAppMode.studio =>
                            chrome.studioActiveProjectPath,
                        },
                        launcher: ideLauncher,
                      ),
                      const SizedBox(width: 6),
                      OverviewMenuButton(
                        mode: mode,
                        chrome: chrome,
                        pendingCount: mode == DesktopAppMode.studio
                            ? chrome.studioNeedsReviewCount
                            : pending,
                        enabled: mode == DesktopAppMode.studio
                            ? (ready && chrome.studioActiveProjectId != null)
                            : ready,
                        onAttentionTap: mode == DesktopAppMode.studio
                            ? () => chrome.onStudioOpenReview?.call()
                            : onAttentionTap,
                      ),
                      const SizedBox(width: 4),
                      if (mode == DesktopAppMode.hub && ready && pending > 0)
                        Tooltip(
                          message: '$pending item(s) waiting for review',
                          child: _HoverPillSurface(
                            surfaceKey: const Key('hub-attention-pill'),
                            onTap: onAttentionTap,
                            color: colors.tintFill(colors.warning),
                            hoverColor: Color.alphaBlend(
                              colors.warning.withValues(alpha: 0.12),
                              colors.tintFill(colors.warning),
                            ),
                            padding: EdgeInsets.symmetric(
                              horizontal: compact ? 9 : 11,
                              vertical: 4,
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Icon(
                                  Icons.notifications_active_outlined,
                                  size: 13,
                                  color: colors.warning,
                                ),
                                const SizedBox(width: 5),
                                Text(
                                  compact ? '$pending' : '$pending Attention',
                                  style: TextStyle(
                                    fontSize: 13.5,
                                    fontWeight: FontWeight.w600,
                                    color: colors.warning,
                                    fontFeatures:
                                        AppTypography.tabularFeatures,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        )
                      else
                        _buildRightRailToggle(
                          colors,
                          mode: mode,
                          ready: ready,
                          rightOpen: rightOpen,
                        ),
                      if (showOfflinePill) ...[
                        const SizedBox(width: 6),
                        Tooltip(
                          message: controller.lastError ?? offlineLabel,
                          child: _HoverPillSurface(
                            surfaceKey: const Key('shell-reconnect-button'),
                            onTap: onReconnect,
                            color: controller.status == DaemonStatus.error
                                ? colors.tintFill(colors.destructive)
                                : colors.hoverSurface,
                            hoverColor: controller.status == DaemonStatus.error
                                ? Color.alphaBlend(
                                    colors.destructive.withValues(alpha: 0.12),
                                    colors.tintFill(colors.destructive),
                                  )
                                : colors.hoverSurface,
                            padding: const EdgeInsets.symmetric(
                              horizontal: 9,
                              vertical: 3,
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                PulsingDot(
                                  color:
                                      controller.status == DaemonStatus.error
                                      ? colors.destructive
                                      : colors.mutedForeground,
                                  size: 5.5,
                                  pulse: false,
                                ),
                                const SizedBox(width: 5),
                                Text(
                                  offlineLabel,
                                  style: TextStyle(
                                    fontSize: 12.5,
                                    fontWeight: FontWeight.w500,
                                    color:
                                        controller.status == DaemonStatus.error
                                        ? colors.destructive
                                        : colors.mutedForeground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ],
                      if (!leftOpen) ...[
                        const SizedBox(width: 2),
                        IconButton(
                          key: const Key('open-settings-button'),
                          tooltip: Platform.isMacOS
                              ? 'Settings (⌘,)'
                              : 'Settings (Ctrl+,)',
                          onPressed: onOpenSettings,
                          icon: Icon(
                            Icons.settings_outlined,
                            size: 15.5,
                            color: colors.mutedForeground,
                          ),
                          constraints: const BoxConstraints.tightFor(
                            width: 26,
                            height: 26,
                          ),
                          padding: EdgeInsets.zero,
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

class _WindowDragArea extends StatelessWidget {
  const _WindowDragArea({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (Platform.environment.containsKey('FLUTTER_TEST')) {
      return child;
    }
    return DragToMoveArea(child: child);
  }
}

class _HoverPillSurface extends StatefulWidget {
  const _HoverPillSurface({
    this.surfaceKey,
    required this.onTap,
    required this.color,
    required this.hoverColor,
    required this.padding,
    required this.child,
  });

  final Key? surfaceKey;
  final VoidCallback onTap;
  final Color color;
  final Color hoverColor;
  final EdgeInsetsGeometry padding;
  final Widget child;

  @override
  State<_HoverPillSurface> createState() => _HoverPillSurfaceState();
}

class _HoverPillSurfaceState extends State<_HoverPillSurface> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        key: widget.surfaceKey,
        behavior: HitTestBehavior.opaque,
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          curve: Curves.easeOut,
          padding: widget.padding,
          decoration: BoxDecoration(
            color: _hovered ? widget.hoverColor : widget.color,
            borderRadius: AppRadii.radiusFull,
          ),
          child: widget.child,
        ),
      ),
    );
  }
}

class _NavArrowButton extends StatelessWidget {
  const _NavArrowButton({
    required this.buttonKey,
    required this.direction,
    required this.tooltip,
    required this.onPressed,
  });

  final Key buttonKey;
  final ChevronDirection direction;
  final String tooltip;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final enabled = onPressed != null;
    return IconButton(
      key: buttonKey,
      tooltip: tooltip,
      onPressed: onPressed,
      icon: ChevronIcon(
        direction: direction,
        size: 16,
        opticalOffsetY: 0,
        color: enabled
            ? colors.foreground
            : colors.mutedForeground.withValues(alpha: 0.30),
      ),
      constraints: const BoxConstraints.tightFor(width: 26, height: 26),
      padding: EdgeInsets.zero,
    );
  }
}
