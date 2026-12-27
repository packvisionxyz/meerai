import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_divider.dart';
import 'page_body.dart';
import 'resizable_pane.dart';
import 'search_field.dart';
import 'section_header.dart';
import 'tap_surface.dart';

class PageScaffold extends StatelessWidget {
  const PageScaffold({
    super.key,
    required this.title,
    this.description,
    this.icon,
    this.iconTone = AppTone.neutral,
    this.headerTrailing,
    required this.children,
    this.maxWidth = 820,
  });

  final String title;
  final String? description;
  final IconData? icon;
  final AppTone iconTone;
  final Widget? headerTrailing;
  final List<Widget> children;
  final double maxWidth;

  @override
  Widget build(BuildContext context) {
    return PageBody(
      maxWidth: maxWidth,
      children: [
        SectionHeader(
          title: title,
          description: description,
          icon: icon,
          iconTone: iconTone,
          trailing: headerTrailing,
        ),
        const SizedBox(height: AppSpacing.xl),
        ...children,
      ],
    );
  }
}

class ComposerShell extends StatelessWidget {
  const ComposerShell({
    super.key,
    this.headerBar,
    required this.input,
    this.controls,
    this.hint,
    this.maxWidth = 760,
    this.focused = false,
    this.dropHighlighted = false,
  });

  final Widget? headerBar;
  final Widget input;
  final Widget? controls;
  final String? hint;
  final double maxWidth;
  final bool focused;
  final bool dropHighlighted;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isLight = colors.brightness == Brightness.light;
    final hasHeader = headerBar != null;

    final innerContent = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        input,
        if (controls != null) ...[const SizedBox(height: 10), controls!],
      ],
    );

    final composerSurface = isLight ? colors.surfaceElevated : colors.card;
    final effectiveSurface = dropHighlighted
        ? Color.alphaBlend(
            colors.activeAccent.withValues(alpha: isLight ? 0.10 : 0.14),
            composerSurface,
          )
        : composerSurface;

    return Container(
      color: Colors.transparent,
      padding: const EdgeInsets.fromLTRB(
        AppSpacing.xl,
        AppSpacing.xs,
        AppSpacing.xl,
        AppSpacing.lg,
      ),
      child: Center(
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: maxWidth),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                key: const Key('composer-outer-frame'),
                padding: const EdgeInsets.all(4),
                decoration: BoxDecoration(
                  color: colors.composerOuter,
                  borderRadius: BorderRadius.circular(24),
                  border: Border.all(color: colors.border),
                  boxShadow: [
                    BoxShadow(
                      blurRadius: isLight ? 14 : 22,
                      offset: const Offset(0, 4),
                      color: colors.composerShadow,
                    ),
                  ],
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (hasHeader)
                      Padding(
                        padding: const EdgeInsets.fromLTRB(12, 3, 12, 5),
                        child: headerBar!,
                      ),
                    AnimatedContainer(
                      key: dropHighlighted
                          ? const Key('composer-drop-highlight')
                          : null,
                      duration: const Duration(milliseconds: 140),
                      decoration: BoxDecoration(
                        color: effectiveSurface,
                        borderRadius: AppRadii.radiusXxl,
                        border: Border.all(
                          color: dropHighlighted
                              ? colors.activeAccent
                              : (focused
                                    ? colors.focusRing
                                    : (isLight ? colors.border : colors.input)),
                          width: dropHighlighted ? 1.5 : 1.0,
                        ),
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: Padding(
                        padding: const EdgeInsets.fromLTRB(16, 12, 12, 10),
                        child: innerContent,
                      ),
                    ),
                  ],
                ),
              ),
              if (hint != null) ...[
                const SizedBox(height: 6),
                Text(
                  hint!,
                  textAlign: TextAlign.center,
                  style: TextStyle(
                    fontSize: 13.5,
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

class DialogShell extends StatelessWidget {
  const DialogShell({
    super.key,
    required this.title,
    this.subtitle,
    this.icon = Icons.key_outlined,
    required this.child,
    this.maxWidth = 880,
    this.maxHeight = 640,
    this.headerCenter,
    this.trailing,
    this.footer,
    this.closeButtonKey,
  });

  final String title;
  final String? subtitle;
  final IconData icon;
  final Widget child;
  final double maxWidth;
  final double maxHeight;
  final Widget? headerCenter;
  final Widget? trailing;
  final Widget? footer;
  final Key? closeButtonKey;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final viewport = MediaQuery.sizeOf(context);
    final isNarrow = viewport.width < 960;
    final inset = isNarrow ? 16.0 : 28.0;
    final clampedWidth = maxWidth
        .clamp(0.0, viewport.width - inset * 2)
        .floorToDouble();
    final clampedHeight = maxHeight
        .clamp(0.0, viewport.height - inset * 2)
        .floorToDouble();

    return Dialog(
      insetPadding: EdgeInsets.all(inset),
      backgroundColor: colors.popover,
      elevation: 16,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: BoxConstraints(
          maxWidth: clampedWidth,
          maxHeight: clampedHeight,
        ),
        child: ClipRRect(
          borderRadius: AppRadii.radiusXl,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                height: subtitle == null ? 52 : 62,
                padding: AppInsets.dialogHeader,
                color: colors.popover,
                child: Row(
                  children: [
                    if (headerCenter != null)
                      Expanded(child: headerCenter!)
                    else ...[
                      Icon(icon, size: 17, color: colors.foreground),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              title,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: AppTypography.dialogTitle(
                                colors.foreground,
                              ),
                            ),
                            if (subtitle != null)
                              Text(
                                subtitle!,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.bodySecondary(
                                  colors.mutedForeground,
                                ),
                              ),
                          ],
                        ),
                      ),
                    ],
                    if (trailing != null) ...[
                      const SizedBox(width: 8),
                      trailing!,
                    ],
                    const SizedBox(width: 6),
                    ModalCloseButton(
                      buttonKey: closeButtonKey,
                      onPressed: () => Navigator.of(context).pop(),
                    ),
                  ],
                ),
              ),
              const AppDivider(),
              Expanded(child: child),
              if (footer != null) ...[
                const AppDivider(),
                Container(
                  padding: AppInsets.dialogFooter,
                  color: colors.bandFooter,
                  child: Align(
                    alignment: Alignment.centerLeft,
                    heightFactor: 1.0,
                    child: footer!,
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

class SplitModalShell extends StatelessWidget {
  const SplitModalShell({
    super.key,
    required this.sidebarTitle,
    this.sidebarHeader,
    required this.sidebar,
    required this.body,
    this.sidebarWidth = AppLayout.settingsSidebarWidth,
    this.sidebarFooter,
    this.footer,
    this.maxWidth = AppLayout.settingsModalMaxWidth,
    this.maxHeight = AppLayout.settingsModalMaxHeight,
    this.closeButtonKey,
    this.onClose,
  });

  final String sidebarTitle;
  final Widget? sidebarHeader;
  final Widget sidebar;
  final Widget body;
  final double sidebarWidth;
  final Widget? sidebarFooter;
  final Widget? footer;
  final double maxWidth;
  final double maxHeight;
  final Key? closeButtonKey;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final viewport = MediaQuery.sizeOf(context);
    final isNarrow = viewport.width < 960;
    final inset = isNarrow ? 16.0 : 28.0;
    final clampedWidth = maxWidth
        .clamp(0.0, viewport.width - inset * 2)
        .floorToDouble();
    final clampedHeight = maxHeight
        .clamp(0.0, viewport.height - inset * 2)
        .floorToDouble();

    return Dialog(
      insetPadding: EdgeInsets.all(inset),
      backgroundColor: colors.popover,
      elevation: 16,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: BoxConstraints(
          maxWidth: clampedWidth,
          maxHeight: clampedHeight,
        ),
        child: ClipRRect(
          borderRadius: AppRadii.radiusXl,
          child: ColoredBox(
            color: colors.background,
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                ResizablePane(
                  persistenceKey: 'modal.sidebar',
                  handleKey: const Key('modal-sidebar-resize-handle'),
                  minWidth: 190,
                  maxWidth: 360,
                  defaultWidth: sidebarWidth,
                  edge: PaneEdge.left,
                  showDivider: true,
                  child: ColoredBox(
                    color: colors.sidebar,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        if (sidebarTitle.isNotEmpty)
                          Padding(
                            padding: EdgeInsets.fromLTRB(
                              16,
                              16,
                              14,
                              sidebarHeader != null ? 8 : 10,
                            ),
                            child: Text(
                              sidebarTitle,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 14.0,
                                fontWeight: FontWeight.w600,
                                letterSpacing: -0.2,
                                color: colors.foreground,
                              ),
                            ),
                          ),
                        if (sidebarHeader != null)
                          Padding(
                            padding: EdgeInsets.fromLTRB(
                              12,
                              sidebarTitle.isNotEmpty ? 0 : 14,
                              12,
                              8,
                            ),
                            child: sidebarHeader!,
                          ),
                        Expanded(
                          child: Padding(
                            padding: const EdgeInsets.fromLTRB(10, 4, 10, 10),
                            child: sidebar,
                          ),
                        ),
                        if (sidebarFooter != null) ...[
                          const AppDivider(),
                          Padding(
                            padding: const EdgeInsets.fromLTRB(12, 10, 12, 10),
                            child: sidebarFooter!,
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Padding(
                        padding: const EdgeInsets.fromLTRB(24, 12, 14, 0),
                        child: Row(
                          children: [
                            const Spacer(),
                            ModalCloseButton(
                              buttonKey: closeButtonKey,
                              onPressed:
                                  onClose ?? () => Navigator.of(context).pop(),
                            ),
                          ],
                        ),
                      ),
                      Expanded(child: body),
                      if (footer != null) ...[
                        const AppDivider(),
                        Container(
                          padding: AppInsets.dialogFooter,
                          color: colors.bandFooter,
                          child: Align(
                            alignment: Alignment.centerLeft,
                            heightFactor: 1.0,
                            child: footer!,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class ModalCloseButton extends StatefulWidget {
  const ModalCloseButton({super.key, this.buttonKey, required this.onPressed});

  final Key? buttonKey;
  final VoidCallback onPressed;

  @override
  State<ModalCloseButton> createState() => _ModalCloseButtonState();
}

class _ModalCloseButtonState extends State<ModalCloseButton> {
  bool _hovered = false;
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Tooltip(
      message: 'Close',
      child: FocusableActionDetector(
        mouseCursor: SystemMouseCursors.click,
        onShowHoverHighlight: (v) => setState(() => _hovered = v),
        onShowFocusHighlight: (v) => setState(() => _focused = v),
        actions: <Type, Action<Intent>>{
          ActivateIntent: CallbackAction<ActivateIntent>(
            onInvoke: (_) {
              widget.onPressed();
              return null;
            },
          ),
        },
        child: Semantics(
          button: true,
          label: 'Close',
          child: GestureDetector(
            key: widget.buttonKey,
            behavior: HitTestBehavior.opaque,
            onTap: widget.onPressed,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              width: 30,
              height: 30,
              decoration: BoxDecoration(
                color: _hovered ? colors.hoverSurface : Colors.transparent,
                shape: BoxShape.circle,
              ),
              foregroundDecoration: _focused
                  ? BoxDecoration(
                      shape: BoxShape.circle,
                      border: Border.all(color: colors.focusRing, width: 1.5),
                    )
                  : null,
              child: Icon(
                Icons.close,
                size: 15.5,
                color: _hovered ? colors.foreground : colors.mutedForeground,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class ModalNavGroupLabel extends StatelessWidget {
  const ModalNavGroupLabel({
    super.key,
    required this.label,
    this.first = false,
  });

  final String label;
  final bool first;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: EdgeInsets.fromLTRB(10, first ? 4 : 14, 10, 5),
      child: Text(
        label,
        style: AppTypography.sectionLabelStyle(colors.mutedForeground),
      ),
    );
  }
}

class ModalNavEntry<T> {
  const ModalNavEntry({
    required this.value,
    required this.label,
    required this.icon,
    this.selectedIcon,
    this.itemKey,
    this.keywords = const [],
    this.badgeColor,
  });

  final T value;
  final String label;
  final IconData icon;
  final IconData? selectedIcon;
  final Key? itemKey;
  final List<String> keywords;
  final Color? badgeColor;

  bool matches(String query) {
    if (query.isEmpty) return true;
    final lower = query.toLowerCase();
    if (label.toLowerCase().contains(lower)) return true;
    for (final kw in keywords) {
      if (kw.toLowerCase().contains(lower)) return true;
    }
    return false;
  }
}

class ModalNavGroup<T> {
  const ModalNavGroup({required this.label, required this.items});

  final String label;
  final List<ModalNavEntry<T>> items;
}

class SearchableSettingsModalShell<T> extends StatefulWidget {
  const SearchableSettingsModalShell({
    super.key,
    required this.sidebarTitle,
    required this.groups,
    required this.selected,
    required this.onSelect,
    required this.body,
    this.searchKey,
    this.searchHint = 'Search settings…',
    this.sidebarFooter,
    this.footer,
    this.closeButtonKey,
    this.onClose,
    this.maxWidth = AppLayout.settingsModalMaxWidth,
    this.maxHeight = AppLayout.settingsModalMaxHeight,
  });

  final String sidebarTitle;
  final List<ModalNavGroup<T>> groups;
  final T selected;
  final ValueChanged<T> onSelect;
  final Widget body;
  final Key? searchKey;
  final String searchHint;
  final Widget? sidebarFooter;
  final Widget? footer;
  final Key? closeButtonKey;
  final VoidCallback? onClose;
  final double maxWidth;
  final double maxHeight;

  @override
  State<SearchableSettingsModalShell<T>> createState() =>
      _SearchableSettingsModalShellState<T>();
}

class _SearchableSettingsModalShellState<T>
    extends State<SearchableSettingsModalShell<T>> {
  final TextEditingController _searchCtrl = TextEditingController();

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final query = _searchCtrl.text.trim();
    final filteredGroups = <ModalNavGroup<T>>[];
    for (final group in widget.groups) {
      final matches = group.items
          .where((item) => item.matches(query))
          .toList(growable: false);
      if (matches.isNotEmpty) {
        filteredGroups.add(
          ModalNavGroup<T>(label: group.label, items: matches),
        );
      }
    }

    return SplitModalShell(
      sidebarTitle: widget.sidebarTitle,
      sidebarHeader: SearchField(
        fieldKey: widget.searchKey,
        controller: _searchCtrl,
        hintText: widget.searchHint,
        compact: true,
        onChanged: (_) => setState(() {}),
      ),
      sidebar: filteredGroups.isEmpty
          ? Center(
              child: Text(
                'No matching sections',
                style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
              ),
            )
          : ListView(
              children: [
                for (var g = 0; g < filteredGroups.length; g++) ...[
                  ModalNavGroupLabel(
                    label: filteredGroups[g].label,
                    first: g == 0,
                  ),
                  for (final item in filteredGroups[g].items)
                    ModalNavItem(
                      itemKey: item.itemKey,
                      icon: item.icon,
                      selectedIcon: item.selectedIcon,
                      label: item.label,
                      selected: item.value == widget.selected,
                      badgeColor: item.badgeColor,
                      onTap: () => widget.onSelect(item.value),
                    ),
                ],
              ],
            ),
      sidebarFooter: widget.sidebarFooter,
      footer: widget.footer,
      maxWidth: widget.maxWidth,
      maxHeight: widget.maxHeight,
      closeButtonKey: widget.closeButtonKey,
      onClose: widget.onClose,
      body: widget.body,
    );
  }
}

class ModalNavItem extends StatelessWidget {
  const ModalNavItem({
    super.key,
    this.itemKey,
    required this.icon,
    this.selectedIcon,
    required this.label,
    required this.selected,
    required this.onTap,
    this.badgeColor,
  });

  final Key? itemKey;
  final IconData icon;
  final IconData? selectedIcon;
  final String label;
  final bool selected;
  final VoidCallback onTap;
  final Color? badgeColor;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 2),
      child: KeyedSubtree(
        key: itemKey,
        child: TapSurface(
          selected: selected,
          selectedColor: colors.sidebarAccent,
          borderRadius: AppRadii.radiusMd,
          semanticLabel: label,
          onTap: onTap,
          child: Container(
            height: 32,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            child: Row(
              children: [
                Icon(
                  selected ? (selectedIcon ?? icon) : icon,
                  size: 15,
                  color: selected ? colors.foreground : colors.mutedForeground,
                ),
                const SizedBox(width: 9),
                Expanded(
                  child: Text(
                    label,
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.controlLabel(
                      selected
                          ? colors.sidebarAccentForeground
                          : colors.sidebarForeground,
                      fontWeight: selected ? FontWeight.w500 : FontWeight.w400,
                    ),
                  ),
                ),
                if (badgeColor != null)
                  Container(
                    width: 6,
                    height: 6,
                    decoration: BoxDecoration(
                      color: badgeColor,
                      shape: BoxShape.circle,
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
