import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'search_field.dart';
import 'tap_surface.dart';

final BorderRadius _drawerTabPillRadius = AppRadii.radiusMd;

class DrawerTabSpec {
  const DrawerTabSpec({
    required this.id,
    required this.title,
    required this.icon,
    this.tooltip,
    this.chipKey,
    this.closeKey,
  });

  final String id;
  final String title;
  final IconData icon;
  final String? tooltip;
  final Key? chipKey;
  final Key? closeKey;
}

class DrawerTabBar extends StatelessWidget {
  const DrawerTabBar({
    super.key,
    this.barKey,
    required this.tabs,
    required this.activeTabId,
    required this.onSelectTab,
    required this.onCloseTab,
    this.onNewTab,
    this.newTabButtonKey,
    this.quickActions = const [],
    this.moreMenu,
    required this.onClosePane,
    this.closePaneButtonKey,
  });

  final Key? barKey;
  final List<DrawerTabSpec> tabs;
  final String? activeTabId;
  final ValueChanged<String> onSelectTab;
  final ValueChanged<String> onCloseTab;
  final VoidCallback? onNewTab;
  final Key? newTabButtonKey;
  final List<Widget> quickActions;
  final Widget? moreMenu;
  final VoidCallback onClosePane;
  final Key? closePaneButtonKey;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final showUtilityDivider = moreMenu != null || quickActions.isNotEmpty;
    return Container(
      key: barKey,
      color: Colors.transparent,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(
            key: const Key('drawer-quick-actions-row'),
            height: 32,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(8, 4, 8, 2),
              child: Row(
                children: [
                  Expanded(
                    child: quickActions.isEmpty
                        ? const SizedBox.shrink()
                        : SingleChildScrollView(
                            scrollDirection: Axis.horizontal,
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                for (
                                  var i = 0;
                                  i < quickActions.length;
                                  i++
                                ) ...[
                                  if (i > 0) const SizedBox(width: 2),
                                  quickActions[i],
                                ],
                              ],
                            ),
                          ),
                  ),
                  if (moreMenu != null) ...[
                    const SizedBox(width: 4),
                    moreMenu!,
                  ],
                  if (showUtilityDivider)
                    Container(
                      width: 1,
                      height: 14,
                      color: colors.hairline,
                      margin: const EdgeInsets.symmetric(horizontal: 4),
                    ),
                  DrawerTabIconButton(
                    buttonKey: closePaneButtonKey,
                    tooltip: 'Hide pane',
                    icon: Icons.close,
                    iconSize: 14.5,
                    active: false,
                    onPressed: onClosePane,
                  ),
                ],
              ),
            ),
          ),
          SizedBox(
            key: const Key('drawer-tab-strip-row'),
            height: 34,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(8, 2, 8, 4),
              child: Row(
                children: [
                  Flexible(
                    child: SingleChildScrollView(
                      scrollDirection: Axis.horizontal,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          for (final tab in tabs)
                            DrawerTabChip(
                              tab: tab,
                              selected: tab.id == activeTabId,
                              onSelect: () => onSelectTab(tab.id),
                              onClose: () => onCloseTab(tab.id),
                            ),
                        ],
                      ),
                    ),
                  ),
                  if (onNewTab != null) ...[
                    const SizedBox(width: 2),
                    DrawerTabIconButton(
                      buttonKey: newTabButtonKey,
                      tooltip: 'New tab',
                      icon: Icons.add,
                      iconSize: 15,
                      active: false,
                      onPressed: onNewTab!,
                    ),
                  ],
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class DrawerTabIconButton extends StatefulWidget {
  const DrawerTabIconButton({
    super.key,
    this.buttonKey,
    required this.tooltip,
    required this.icon,
    required this.iconSize,
    required this.active,
    required this.onPressed,
  });

  final Key? buttonKey;
  final String tooltip;
  final IconData icon;
  final double iconSize;
  final bool active;
  final VoidCallback onPressed;

  @override
  State<DrawerTabIconButton> createState() => _DrawerTabIconButtonState();
}

class _DrawerTabIconButtonState extends State<DrawerTabIconButton> {
  bool _hovered = false;
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final bg = widget.active
        ? colors.sidebarAccent
        : _hovered
        ? colors.hoverSurface
        : Colors.transparent;
    final fg = (widget.active || _hovered)
        ? colors.foreground
        : colors.mutedForeground;
    return Tooltip(
      message: widget.tooltip,
      waitDuration: const Duration(milliseconds: 400),
      child: MouseRegion(
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: Material(
          color: Colors.transparent,
          borderRadius: _drawerTabPillRadius,
          child: InkWell(
            key: widget.buttonKey,
            borderRadius: _drawerTabPillRadius,
            hoverColor: Colors.transparent,
            onFocusChange: (focused) => setState(() => _focused = focused),
            onTap: widget.onPressed,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              width: 26,
              height: 26,
              decoration: BoxDecoration(
                color: bg,
                borderRadius: _drawerTabPillRadius,
              ),
              foregroundDecoration: _focused
                  ? BoxDecoration(
                      borderRadius: _drawerTabPillRadius,
                      border: Border.all(color: colors.focusRing, width: 1.25),
                    )
                  : null,
              child: Icon(widget.icon, size: widget.iconSize, color: fg),
            ),
          ),
        ),
      ),
    );
  }
}

class DrawerTabChip extends StatefulWidget {
  const DrawerTabChip({
    super.key,
    required this.tab,
    required this.selected,
    required this.onSelect,
    required this.onClose,
  });

  final DrawerTabSpec tab;
  final bool selected;
  final VoidCallback onSelect;
  final VoidCallback onClose;

  @override
  State<DrawerTabChip> createState() => _DrawerTabChipState();
}

class _DrawerTabChipState extends State<DrawerTabChip> {
  bool _hovered = false;
  bool _focused = false;
  bool _closeHovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final selected = widget.selected;
    final tab = widget.tab;
    final tooltipText = tab.tooltip?.isNotEmpty == true
        ? tab.tooltip!
        : tab.title;
    final bg = selected
        ? colors.sidebarAccent
        : _hovered
        ? colors.hoverSurface
        : Colors.transparent;
    final fg = selected || _hovered
        ? colors.foreground
        : colors.mutedForeground;
    final showClose = _hovered || _closeHovered || _focused;

    return Padding(
      padding: const EdgeInsets.only(right: 4),
      child: Tooltip(
        message: tooltipText,
        waitDuration: const Duration(milliseconds: 500),
        child: Listener(
          onPointerDown: (event) {
            if (event.kind == PointerDeviceKind.mouse &&
                event.buttons == kMiddleMouseButton) {
              widget.onClose();
            }
          },
          child: MouseRegion(
            onEnter: (_) => setState(() => _hovered = true),
            onExit: (_) => setState(() => _hovered = false),
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              decoration: BoxDecoration(
                color: bg,
                borderRadius: _drawerTabPillRadius,
              ),
              foregroundDecoration: _focused
                  ? BoxDecoration(
                      borderRadius: _drawerTabPillRadius,
                      border: Border.all(color: colors.focusRing, width: 1.25),
                    )
                  : null,
              child: Material(
                color: Colors.transparent,
                borderRadius: _drawerTabPillRadius,
                child: InkWell(
                  key: tab.chipKey,
                  borderRadius: _drawerTabPillRadius,
                  hoverColor: Colors.transparent,
                  onFocusChange: (focused) =>
                      setState(() => _focused = focused),
                  onTap: widget.onSelect,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 180),
                    child: SizedBox(
                      height: 28,
                      child: Padding(
                        padding: const EdgeInsets.only(left: 8, right: 4),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(tab.icon, size: 13, color: fg),
                            const SizedBox(width: 5.5),
                            Flexible(
                              child: Text(
                                tab.title,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 13.0,
                                  fontWeight: selected
                                      ? FontWeight.w500
                                      : FontWeight.w400,
                                  color: fg,
                                ),
                              ),
                            ),
                            const SizedBox(width: 4),
                            AnimatedOpacity(
                              duration: const Duration(milliseconds: 120),
                              opacity: showClose ? 1.0 : 0.0,
                              child: Tooltip(
                                message: 'Close ${tab.title}',
                                waitDuration: const Duration(milliseconds: 500),
                                child: MouseRegion(
                                  onEnter: (_) =>
                                      setState(() => _closeHovered = true),
                                  onExit: (_) =>
                                      setState(() => _closeHovered = false),
                                  child: InkWell(
                                    key: tab.closeKey,
                                    borderRadius: AppRadii.radiusSm,
                                    hoverColor: Colors.transparent,
                                    onTap: widget.onClose,
                                    child: AnimatedContainer(
                                      duration: const Duration(
                                        milliseconds: 120,
                                      ),
                                      curve: Curves.easeOut,
                                      width: 18,
                                      height: 18,
                                      decoration: BoxDecoration(
                                        color: _closeHovered
                                            ? colors.accent
                                            : Colors.transparent,
                                        borderRadius: AppRadii.radiusSm,
                                      ),
                                      child: Icon(
                                        Icons.close,
                                        size: 11.5,
                                        color: _closeHovered || selected
                                            ? colors.foreground.withValues(
                                                alpha: 0.85,
                                              )
                                            : colors.mutedForeground.withValues(
                                                alpha: 0.8,
                                              ),
                                      ),
                                    ),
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
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class DrawerLauncherAction {
  const DrawerLauncherAction({
    this.tileKey,
    required this.icon,
    required this.title,
    required this.subtitle,
    this.badge,
    required this.onTap,
  });

  final Key? tileKey;
  final IconData icon;
  final String title;
  final String subtitle;
  final String? badge;
  final VoidCallback onTap;
}

class DrawerLauncherContextItem {
  const DrawerLauncherContextItem({
    this.itemKey,
    required this.icon,
    required this.title,
    this.subtitle,
    this.trailing,
    this.trailingColor,
    required this.onTap,
  });

  final Key? itemKey;
  final IconData icon;
  final String title;
  final String? subtitle;
  final String? trailing;
  final Color? trailingColor;
  final VoidCallback onTap;
}

class DrawerLauncherSection {
  const DrawerLauncherSection({required this.title, required this.items});

  final String title;
  final List<DrawerLauncherContextItem> items;
}

class DrawerLauncher extends StatefulWidget {
  const DrawerLauncher({
    super.key,
    this.searchKey,
    required this.searchHint,
    required this.actions,
    this.sections = const [],
  });

  final Key? searchKey;
  final String searchHint;
  final List<DrawerLauncherAction> actions;
  final List<DrawerLauncherSection> sections;

  @override
  State<DrawerLauncher> createState() => _DrawerLauncherState();
}

class _DrawerLauncherState extends State<DrawerLauncher> {
  final TextEditingController _searchCtrl = TextEditingController();

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final query = _searchCtrl.text.trim().toLowerCase();
    final filteredActions = widget.actions
        .where(
          (a) =>
              query.isEmpty ||
              a.title.toLowerCase().contains(query) ||
              a.subtitle.toLowerCase().contains(query),
        )
        .toList(growable: false);

    final filteredSections = [
      for (final section in widget.sections)
        DrawerLauncherSection(
          title: section.title,
          items: section.items
              .where(
                (item) =>
                    query.isEmpty ||
                    item.title.toLowerCase().contains(query) ||
                    (item.subtitle?.toLowerCase().contains(query) ?? false) ||
                    (item.trailing?.toLowerCase().contains(query) ?? false),
              )
              .toList(growable: false),
        ),
    ].where((s) => s.items.isNotEmpty).toList(growable: false);

    return ListView(
      padding: const EdgeInsets.all(24),
      children: [
        Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 460),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const SizedBox(height: 8),
                SearchField(
                  fieldKey: widget.searchKey,
                  controller: _searchCtrl,
                  hintText: widget.searchHint,
                  onChanged: (_) => setState(() {}),
                ),
                const SizedBox(height: 14),
                for (final action in filteredActions)
                  DrawerLauncherTile(
                    tileKey: action.tileKey,
                    icon: action.icon,
                    title: action.title,
                    subtitle: action.subtitle,
                    badge: action.badge,
                    onTap: action.onTap,
                  ),
                for (final section in filteredSections) ...[
                  const SizedBox(height: 18),
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    child: Text(
                      section.title,
                      style: AppTypography.sectionLabelStyle(
                        colors.mutedForeground,
                      ),
                    ),
                  ),
                  const SizedBox(height: 6),
                  for (final item in section.items)
                    KeyedSubtree(
                      key: item.itemKey,
                      child: TapSurface(
                        borderRadius: AppRadii.radiusMd,
                        tooltip: item.subtitle,
                        onTap: item.onTap,
                        child: SizedBox(
                          height: 30,
                          child: Padding(
                            padding: const EdgeInsets.symmetric(horizontal: 10),
                            child: Row(
                              children: [
                                Icon(
                                  item.icon,
                                  size: 13.5,
                                  color: colors.mutedForeground,
                                ),
                                const SizedBox(width: 8),
                                Expanded(
                                  child: Text(
                                    item.title,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 13.5,
                                      color: colors.foreground,
                                    ),
                                  ),
                                ),
                                if (item.trailing != null &&
                                    item.trailing!.isNotEmpty) ...[
                                  const SizedBox(width: 8),
                                  Text(
                                    item.trailing!,
                                    style: AppTypography.monoStyle(
                                      12.0,
                                      color:
                                          item.trailingColor ??
                                          colors.mutedForeground,
                                      height: 1.1,
                                    ),
                                  ),
                                ],
                              ],
                            ),
                          ),
                        ),
                      ),
                    ),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class DrawerLauncherTile extends StatelessWidget {
  const DrawerLauncherTile({
    super.key,
    this.tileKey,
    required this.icon,
    required this.title,
    required this.subtitle,
    this.badge,
    required this.onTap,
  });

  final Key? tileKey;
  final IconData icon;
  final String title;
  final String subtitle;
  final String? badge;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 2),
      child: KeyedSubtree(
        key: tileKey,
        child: TapSurface(
          borderRadius: AppRadii.radiusMd,
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
            child: Row(
              children: [
                Icon(icon, size: 15.5, color: colors.mutedForeground),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        title,
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w500,
                          color: colors.foreground,
                        ),
                      ),
                      Text(
                        subtitle,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                ),
                if (badge != null && badge!.isNotEmpty) ...[
                  const SizedBox(width: 8),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 1.5,
                    ),
                    decoration: BoxDecoration(
                      color: colors.secondary,
                      borderRadius: AppRadii.radiusFull,
                    ),
                    child: Text(
                      badge!,
                      style: AppTypography.monoStyle(
                        12.0,
                        color: colors.mutedForeground,
                        height: 1.1,
                      ),
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
