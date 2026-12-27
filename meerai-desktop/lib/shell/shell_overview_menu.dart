import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../config/desktop_config.dart';
import '../theme/app_theme.dart';
import '../ui/widgets/app_divider.dart';
import '../ui/widgets/app_icons.dart';
import '../ui/widgets/fade_menu.dart';
import '../ui/widgets/tap_surface.dart';
import 'shell_chrome_state.dart';

class _OverviewItemSpec {
  const _OverviewItemSpec({
    required this.key,
    required this.icon,
    required this.label,
    required this.onSelect,
    this.trailing,
  });

  final Key key;
  final IconData icon;
  final String label;
  final VoidCallback onSelect;
  final Widget? trailing;
}

class OverviewMenuButton extends StatefulWidget {
  const OverviewMenuButton({
    super.key,
    required this.mode,
    required this.chrome,
    required this.pendingCount,
    required this.enabled,
    required this.onAttentionTap,
  });

  final DesktopAppMode mode;
  final ShellChromeState chrome;
  final int pendingCount;
  final bool enabled;
  final VoidCallback onAttentionTap;

  @override
  State<OverviewMenuButton> createState() => _OverviewMenuButtonState();
}

class _OverviewMenuButtonState extends State<OverviewMenuButton> {
  bool _open = false;
  bool _hovered = false;

  Widget _countPill(AppColors colors, int count) {
    return Container(
      constraints: const BoxConstraints(minWidth: 20, minHeight: 18),
      padding: const EdgeInsets.symmetric(horizontal: 6),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: colors.secondary,
        borderRadius: AppRadii.radiusFull,
      ),
      child: Text(
        '$count',
        style: TextStyle(
          fontSize: 12.0,
          fontWeight: FontWeight.w500,
          color: colors.mutedForeground,
          fontFeatures: AppTypography.tabularFeatures,
        ),
      ),
    );
  }

  Widget _menuRow(BuildContext menuContext, _OverviewItemSpec spec) {
    final colors = AppColors.of(menuContext);
    return TapSurface(
      key: spec.key,
      borderRadius: BorderRadius.zero,
      onTap: () =>
          Navigator.of(menuContext)
              .pop(MenuResult<VoidCallback>(spec.onSelect)),
      child: Container(
        height: 34,
        padding: const EdgeInsets.symmetric(horizontal: 12),
        alignment: Alignment.centerLeft,
        child: Row(
          children: [
            Icon(spec.icon, size: 15, color: colors.mutedForeground),
            const SizedBox(width: 9),
            Flexible(
              child: Text(
                spec.label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w400,
                  color: colors.foreground,
                ),
              ),
            ),
            if (spec.trailing != null) ...[
              const SizedBox(width: 8),
              spec.trailing!,
            ] else
              const Spacer(),
          ],
        ),
      ),
    );
  }

  Widget _divider() => const Padding(
    padding: EdgeInsets.symmetric(vertical: 4),
    child: AppDivider(),
  );

  List<Widget> _buildItems(BuildContext menuContext, AppColors colors) {
    final chrome = widget.chrome;
    final header = Container(
      height: 30,
      padding: const EdgeInsets.symmetric(horizontal: 12),
      alignment: Alignment.centerLeft,
      child: Text(
        'Overview',
        style: TextStyle(
          fontSize: 13.0,
          fontWeight: FontWeight.w500,
          color: colors.mutedForeground,
        ),
      ),
    );

    if (widget.mode == DesktopAppMode.agent) {
      final Widget? reviewTrailing = chrome.agentHasDiffTotals
          ? Expanded(
              child: Row(
                children: [
                  Text(
                    '+${chrome.agentDiffAdditions}',
                    style: AppTypography.monoStyle(
                      13.0,
                      color: colors.successText,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  const SizedBox(width: 6),
                  Text(
                    '-${chrome.agentDiffDeletions}',
                    style: AppTypography.monoStyle(
                      13.0,
                      color: colors.destructiveText,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                ],
              ),
            )
          : (chrome.agentChangedFilesCount > 0
                ? Expanded(
                    child: Align(
                      alignment: Alignment.centerRight,
                      child: _countPill(colors, chrome.agentChangedFilesCount),
                    ),
                  )
                : null);

      final items = [
        _OverviewItemSpec(
          key: const Key('overview-menu-files'),
          icon: Icons.folder_outlined,
          label: 'Files',
          onSelect: () => chrome.onAgentOpenFiles?.call(),
        ),
        _OverviewItemSpec(
          key: const Key('overview-menu-review'),
          icon: Icons.difference_outlined,
          label: 'Review',
          trailing: reviewTrailing,
          onSelect: () =>
              (chrome.onAgentOpenReview ?? chrome.onAgentOpenDiff)?.call(),
        ),
        _OverviewItemSpec(
          key: const Key('overview-menu-artifacts'),
          icon: Icons.article_outlined,
          label: 'Artifacts',
          onSelect: () => chrome.onAgentOpenArtifacts?.call(),
        ),
        _OverviewItemSpec(
          key: const Key('overview-menu-terminal'),
          icon: Icons.terminal,
          label: 'Terminal',
          onSelect: () => chrome.onAgentOpenTerminal?.call(),
        ),
        _OverviewItemSpec(
          key: const Key('overview-menu-context'),
          icon: Icons.donut_large_outlined,
          label: 'Context',
          onSelect: () => chrome.onAgentOpenContext?.call(),
        ),
        _OverviewItemSpec(
          key: const Key('overview-menu-memory'),
          icon: Icons.psychology_outlined,
          label: 'Memory',
          onSelect: () => chrome.onAgentOpenMemory?.call(),
        ),
        _OverviewItemSpec(
          key: const Key('overview-menu-mcp'),
          icon: Icons.extension_outlined,
          label: 'MCP Servers',
          trailing: Expanded(
            child: Align(
              alignment: Alignment.centerRight,
              child: ChevronIcon(
                direction: ChevronDirection.right,
                size: 15,
                color: colors.mutedForeground,
              ),
            ),
          ),
          onSelect: () => chrome.onAgentOpenMcp?.call(),
        ),
      ];

      return [
        header,
        for (final item in items) _menuRow(menuContext, item),
        _divider(),
        TapSurface(
          key: const Key('overview-menu-runs'),
          borderRadius: BorderRadius.zero,
          onTap: () => Navigator.of(
            menuContext,
          ).pop(MenuResult<VoidCallback>(() => chrome.onAgentOpenRuns?.call())),
          child: Container(
            height: 36,
            padding: const EdgeInsets.symmetric(horizontal: 12),
            alignment: Alignment.centerLeft,
            child: Row(
              children: [
                Flexible(
                  child: Text(
                    'Background Tasks',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w400,
                      color: colors.foreground,
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                _countPill(colors, chrome.agentActiveTasksCount),
              ],
            ),
          ),
        ),
      ];
    }

    if (widget.mode == DesktopAppMode.studio) {
      return [
        header,
        if (chrome.studioActiveTab != 'chat')
          _menuRow(
            menuContext,
            _OverviewItemSpec(
              key: const Key('overview-menu-studio-chat'),
              icon: Icons.chat_bubble_outline,
              label: 'Chat',
              onSelect: () => chrome.onStudioOpenChat?.call(),
            ),
          ),
        _menuRow(
          menuContext,
          _OverviewItemSpec(
            key: const Key('overview-menu-studio-review'),
            icon: Icons.inbox_outlined,
            label: 'Review',
            trailing: widget.pendingCount > 0
                ? Expanded(
                    child: Align(
                      alignment: Alignment.centerRight,
                      child: _countPill(colors, widget.pendingCount),
                    ),
                  )
                : null,
            onSelect: () => chrome.onStudioOpenReview?.call(),
          ),
        ),
        _menuRow(
          menuContext,
          _OverviewItemSpec(
            key: const Key('overview-menu-studio-files'),
            icon: Icons.folder_outlined,
            label: 'Files',
            onSelect: () => chrome.onStudioOpenFiles?.call(),
          ),
        ),
        _menuRow(
          menuContext,
          _OverviewItemSpec(
            key: const Key('overview-menu-studio-workers'),
            icon: Icons.groups_outlined,
            label: 'Workers & Models',
            onSelect: () => chrome.onStudioOpenWorkers?.call(),
          ),
        ),
        _menuRow(
          menuContext,
          _OverviewItemSpec(
            key: const Key('overview-menu-studio-runs'),
            icon: Icons.play_circle_outline,
            label: 'Worker Runs',
            onSelect: () => chrome.onStudioOpenRuns?.call(),
          ),
        ),
        _menuRow(
          menuContext,
          _OverviewItemSpec(
            key: const Key('overview-menu-studio-project'),
            icon: Icons.workspaces_outlined,
            label: 'Project',
            onSelect: () => chrome.onStudioOpenProjectTab?.call(),
          ),
        ),
        _menuRow(
          menuContext,
          _OverviewItemSpec(
            key: const Key('overview-menu-studio-terminal'),
            icon: Icons.terminal,
            label: 'Terminal',
            onSelect: () => chrome.onStudioToggleTerminal?.call(),
          ),
        ),
        _divider(),
        _menuRow(
          menuContext,
          _OverviewItemSpec(
            key: const Key('overview-menu-studio-settings'),
            icon: Icons.tune_outlined,
            label: 'Project Settings',
            onSelect: () => chrome.onStudioOpenProjectSettings?.call(),
          ),
        ),
      ];
    }

    return [
      header,
      _menuRow(
        menuContext,
        _OverviewItemSpec(
          key: const Key('overview-menu-hub-review'),
          icon: Icons.notifications_active_outlined,
          label: 'Needs Review',
          trailing: widget.pendingCount > 0
              ? Expanded(
                  child: Align(
                    alignment: Alignment.centerRight,
                    child: _countPill(colors, widget.pendingCount),
                  ),
                )
              : null,
          onSelect: widget.onAttentionTap,
        ),
      ),
      _menuRow(
        menuContext,
        _OverviewItemSpec(
          key: const Key('overview-menu-hub-team'),
          icon: Icons.tune_outlined,
          label: 'Workspace Settings',
          onSelect: () => chrome.onHubOpenWorkspaceSettingsSection?.call(1),
        ),
      ),
      _menuRow(
        menuContext,
        _OverviewItemSpec(
          key: const Key('overview-menu-hub-automations'),
          icon: Icons.schedule_outlined,
          label: 'Automations',
          onSelect: () => chrome.onHubOpenWorkspaceSettingsSection?.call(3),
        ),
      ),
      _menuRow(
        menuContext,
        _OverviewItemSpec(
          key: const Key('overview-menu-hub-vault'),
          icon: Icons.key_outlined,
          label: 'Secrets Vault',
          onSelect: () => chrome.onHubOpenVault?.call(),
        ),
      ),
    ];
  }

  Future<void> _openMenu(BuildContext btnContext) async {
    if (!widget.enabled) return;
    final anchorRect = anchorRectForContext(btnContext);
    if (anchorRect == null) return;
    setState(() => _open = true);
    final result = await showFadeMenu<VoidCallback>(
      context: btnContext,
      anchorRect: anchorRect,
      fixedWidth: 264,
      offset: const Offset(0, 6),
      builder: (menuContext) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: _buildItems(menuContext, AppColors.of(menuContext)),
      ),
    );
    if (mounted) setState(() => _open = false);
    result?.value();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final activeHover = _hovered && widget.enabled;
    return Tooltip(
      message: 'Overview',
      waitDuration: const Duration(milliseconds: 400),
      child: Builder(
        builder: (btnContext) => MouseRegion(
          cursor: widget.enabled
              ? SystemMouseCursors.click
              : SystemMouseCursors.basic,
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: GestureDetector(
            key: const Key('shell-overview-menu-button'),
            behavior: HitTestBehavior.opaque,
            onTap: widget.enabled
                ? () => unawaited(_openMenu(btnContext))
                : null,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              width: 28,
              height: 28,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: _open
                    ? colors.secondary
                    : (activeHover ? colors.hoverSurface : Colors.transparent),
                shape: BoxShape.circle,
              ),
              child: Icon(
                Icons.article_outlined,
                size: 15.5,
                color: widget.enabled
                    ? ((_open || activeHover)
                          ? colors.foreground
                          : colors.mutedForeground)
                    : colors.mutedForeground.withValues(alpha: 0.4),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
