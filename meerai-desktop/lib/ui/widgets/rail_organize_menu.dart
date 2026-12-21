import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'fade_menu.dart';
import 'app_icons.dart';
import 'shells.dart';
import 'status_badge.dart';
import 'app_switch.dart';

enum RailGroupBy { directory, flat }

enum RailSortBy { manual, recent, name }

enum RailFilter { all, working, attention }

class ManagedDirectoryItem {
  const ManagedDirectoryItem({
    required this.path,
    required this.label,
    required this.sessionCount,
    this.runningCount = 0,
    this.isActive = false,
    this.isHidden = false,
    this.branch,
  });

  final String path;
  final String label;
  final int sessionCount;
  final int runningCount;
  final bool isActive;
  final bool isHidden;
  final String? branch;
}

class RailOrganizeState {
  const RailOrganizeState({
    required this.directoryGroupLabel,
    required this.flatGroupLabel,
    required this.groupBy,
    required this.sortBy,
    required this.filter,
    required this.toggleLabel,
    required this.toggleValue,
    required this.addDirectoryLabel,
    this.secondaryAddDirectoryLabel,
    required this.allCollapsed,
  });

  final String directoryGroupLabel;
  final String flatGroupLabel;
  final RailGroupBy groupBy;
  final RailSortBy sortBy;
  final RailFilter filter;
  final String toggleLabel;
  final bool toggleValue;
  final String addDirectoryLabel;
  final String? secondaryAddDirectoryLabel;
  final bool allCollapsed;

  bool get hasActiveCustomization =>
      groupBy != RailGroupBy.directory ||
      sortBy != RailSortBy.manual ||
      filter != RailFilter.all ||
      toggleValue;
}

class RailOrganizeActions {
  const RailOrganizeActions({
    required this.onGroupByChanged,
    required this.onSortByChanged,
    required this.onFilterChanged,
    required this.onToggleChanged,
    required this.onManageDirectories,
    required this.onAddDirectory,
    this.onSecondaryAddDirectory,
    required this.onToggleCollapseAll,
  });

  final ValueChanged<RailGroupBy> onGroupByChanged;
  final ValueChanged<RailSortBy> onSortByChanged;
  final ValueChanged<RailFilter> onFilterChanged;
  final ValueChanged<bool> onToggleChanged;
  final VoidCallback onManageDirectories;
  final VoidCallback onAddDirectory;
  final VoidCallback? onSecondaryAddDirectory;
  final VoidCallback onToggleCollapseAll;

  RailOrganizeActions withDismiss(VoidCallback dismiss) {
    return RailOrganizeActions(
      onGroupByChanged: onGroupByChanged,
      onSortByChanged: onSortByChanged,
      onFilterChanged: onFilterChanged,
      onToggleChanged: onToggleChanged,
      onManageDirectories: () {
        dismiss();
        onManageDirectories();
      },
      onAddDirectory: () {
        dismiss();
        onAddDirectory();
      },
      onSecondaryAddDirectory: onSecondaryAddDirectory == null
          ? null
          : () {
              dismiss();
              onSecondaryAddDirectory!();
            },
      onToggleCollapseAll: () {
        dismiss();
        onToggleCollapseAll();
      },
    );
  }
}

class RailOrganizeButton extends StatefulWidget {
  const RailOrganizeButton({
    super.key,
    required this.buttonKey,
    required this.state,
    required this.actions,
    this.enabled = true,
  });

  final Key buttonKey;
  final RailOrganizeState state;
  final RailOrganizeActions actions;
  final bool enabled;

  @override
  State<RailOrganizeButton> createState() => _RailOrganizeButtonState();
}

class _RailOrganizeButtonState extends State<RailOrganizeButton> {
  bool _hovered = false;
  bool _open = false;

  bool get _hasActiveCustomization => widget.state.hasActiveCustomization;

  Future<void> _openMenu(BuildContext btnContext) async {
    if (!widget.enabled) return;
    final anchorRect = anchorRectForContext(btnContext);
    if (anchorRect == null) return;
    if (mounted) setState(() => _open = true);
    await showFadeMenu<void>(
      context: btnContext,
      anchorRect: anchorRect,
      fixedWidth: 264,
      maxHeight: 420,
      offset: const Offset(0, 6),
      builder: (menuContext) => _RailOrganizeMenuContent(
        state: widget.state,
        actions: widget.actions.withDismiss(
          () => Navigator.of(menuContext).pop(),
        ),
      ),
    );
    if (mounted) setState(() => _open = false);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final activeHover = (_hovered || _open) && widget.enabled;
    return Tooltip(
      message: 'Organize & manage folders',
      waitDuration: const Duration(milliseconds: 400),
      child: Builder(
        builder: (btnContext) => MouseRegion(
          cursor:
              widget.enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: GestureDetector(
            key: widget.buttonKey,
            behavior: HitTestBehavior.opaque,
            onTap: widget.enabled ? () => unawaited(_openMenu(btnContext)) : null,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              width: 24,
              height: 24,
              decoration: BoxDecoration(
                color: activeHover ? colors.hoverSurface : Colors.transparent,
                borderRadius: AppRadii.radiusSm,
              ),
              child: Stack(
                alignment: Alignment.center,
                children: [
                  Icon(
                    Icons.tune,
                    size: 14.5,
                    color: widget.enabled
                        ? ((_hasActiveCustomization || activeHover)
                              ? colors.foreground
                              : colors.mutedForeground)
                        : colors.mutedForeground.withValues(alpha: 0.4),
                  ),
                  if (_hasActiveCustomization && widget.enabled)
                    Positioned(
                      top: 3,
                      right: 3,
                      child: Container(
                        width: 4.5,
                        height: 4.5,
                        decoration: BoxDecoration(
                          color: colors.activeAccent,
                          shape: BoxShape.circle,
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

class _RailOrganizeMenuContent extends StatefulWidget {
  const _RailOrganizeMenuContent({
    required this.state,
    required this.actions,
  });

  final RailOrganizeState state;
  final RailOrganizeActions actions;

  @override
  State<_RailOrganizeMenuContent> createState() =>
      _RailOrganizeMenuContentState();
}

enum _ExpandedMenuSection { groupBy, sortBy, filters }

class _RailOrganizeMenuContentState
    extends State<_RailOrganizeMenuContent> {
  late RailGroupBy _groupBy = widget.state.groupBy;
  late RailSortBy _sortBy = widget.state.sortBy;
  late RailFilter _filter = widget.state.filter;
  late bool _toggleValue = widget.state.toggleValue;
  _ExpandedMenuSection? _expanded;

  String get _groupLabel => _groupBy == RailGroupBy.directory
      ? widget.state.directoryGroupLabel
      : widget.state.flatGroupLabel;

  String get _sortLabel => switch (_sortBy) {
    RailSortBy.manual => 'Manual Order',
    RailSortBy.recent => 'Recently Updated',
    RailSortBy.name => 'Name (A–Z)',
  };

  String get _filterLabel => switch (_filter) {
    RailFilter.all => 'All',
    RailFilter.working => 'Working',
    RailFilter.attention => 'Needs Attention',
  };

  void _toggleSection(_ExpandedMenuSection section) {
    setState(() {
      _expanded = _expanded == section ? null : section;
    });
  }

  Widget _accordionRow(
    AppColors colors, {
    required Key key,
    required String label,
    required String valueLabel,
    required _ExpandedMenuSection section,
  }) {
    final open = _expanded == section;
    return Material(
      color: Colors.transparent,
      child: InkWell(
        key: key,
        hoverColor: colors.hoverSurface,
        onTap: () => _toggleSection(section),
        child: Container(
          height: 34,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Row(
            children: [
              Text(
                label,
                style: TextStyle(
                  fontSize: 13.0,
                  fontWeight: FontWeight.w400,
                  color: colors.foreground,
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Align(
                  alignment: Alignment.centerRight,
                  child: Text(
                    valueLabel,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 12.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 4),
              ChevronIcon.disclosure(
                expanded: open,
                size: 15,
                color: colors.mutedForeground,
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _optionRow(
    AppColors colors, {
    required Key key,
    required String label,
    required bool selected,
    required VoidCallback onTap,
  }) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        key: key,
        hoverColor: colors.hoverSurface,
        onTap: onTap,
        child: Container(
          height: 30,
          padding: const EdgeInsets.fromLTRB(24, 0, 12, 0),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: selected ? FontWeight.w500 : FontWeight.w400,
                    color: selected
                        ? colors.foreground
                        : colors.secondaryForeground,
                  ),
                ),
              ),
              if (selected)
                Icon(Icons.check, size: 14, color: colors.foreground),
            ],
          ),
        ),
      ),
    );
  }

  Widget _actionRow(
    AppColors colors, {
    required Key key,
    required IconData icon,
    required String label,
    required VoidCallback onTap,
  }) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        key: key,
        hoverColor: colors.hoverSurface,
        onTap: onTap,
        child: Container(
          height: 34,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Row(
            children: [
              Icon(icon, size: 15, color: colors.mutedForeground),
              const SizedBox(width: 9),
              Expanded(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 13.0,
                    fontWeight: FontWeight.w400,
                    color: colors.foreground,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _accordionRow(
          colors,
          key: const Key('rail-menu-group-by'),
          label: 'Group By',
          valueLabel: _groupLabel,
          section: _ExpandedMenuSection.groupBy,
        ),
        if (_expanded == _ExpandedMenuSection.groupBy) ...[
          _optionRow(
            colors,
            key: const Key('rail-menu-group-directory'),
            label: widget.state.directoryGroupLabel,
            selected: _groupBy == RailGroupBy.directory,
            onTap: () {
              setState(() => _groupBy = RailGroupBy.directory);
              widget.actions.onGroupByChanged(RailGroupBy.directory);
            },
          ),
          _optionRow(
            colors,
            key: const Key('rail-menu-group-flat'),
            label: widget.state.flatGroupLabel,
            selected: _groupBy == RailGroupBy.flat,
            onTap: () {
              setState(() => _groupBy = RailGroupBy.flat);
              widget.actions.onGroupByChanged(RailGroupBy.flat);
            },
          ),
        ],
        _accordionRow(
          colors,
          key: const Key('rail-menu-sort-by'),
          label: 'Sort By',
          valueLabel: _sortLabel,
          section: _ExpandedMenuSection.sortBy,
        ),
        if (_expanded == _ExpandedMenuSection.sortBy) ...[
          _optionRow(
            colors,
            key: const Key('rail-menu-sort-manual'),
            label: 'Manual Order',
            selected: _sortBy == RailSortBy.manual,
            onTap: () {
              setState(() => _sortBy = RailSortBy.manual);
              widget.actions.onSortByChanged(RailSortBy.manual);
            },
          ),
          _optionRow(
            colors,
            key: const Key('rail-menu-sort-recent'),
            label: 'Recently Updated',
            selected: _sortBy == RailSortBy.recent,
            onTap: () {
              setState(() => _sortBy = RailSortBy.recent);
              widget.actions.onSortByChanged(RailSortBy.recent);
            },
          ),
          _optionRow(
            colors,
            key: const Key('rail-menu-sort-name'),
            label: 'Name (A–Z)',
            selected: _sortBy == RailSortBy.name,
            onTap: () {
              setState(() => _sortBy = RailSortBy.name);
              widget.actions.onSortByChanged(RailSortBy.name);
            },
          ),
        ],
        _accordionRow(
          colors,
          key: const Key('rail-menu-filters'),
          label: 'Filters',
          valueLabel: _filter == RailFilter.all ? '' : _filterLabel,
          section: _ExpandedMenuSection.filters,
        ),
        if (_expanded == _ExpandedMenuSection.filters) ...[
          _optionRow(
            colors,
            key: const Key('rail-menu-filter-all'),
            label: 'All',
            selected: _filter == RailFilter.all,
            onTap: () {
              setState(() => _filter = RailFilter.all);
              widget.actions.onFilterChanged(RailFilter.all);
            },
          ),
          _optionRow(
            colors,
            key: const Key('rail-menu-filter-working'),
            label: 'Working',
            selected: _filter == RailFilter.working,
            onTap: () {
              setState(() => _filter = RailFilter.working);
              widget.actions.onFilterChanged(RailFilter.working);
            },
          ),
          _optionRow(
            colors,
            key: const Key('rail-menu-filter-attention'),
            label: 'Needs Attention',
            selected: _filter == RailFilter.attention,
            onTap: () {
              setState(() => _filter = RailFilter.attention);
              widget.actions.onFilterChanged(RailFilter.attention);
            },
          ),
        ],
        Material(
          color: Colors.transparent,
          child: InkWell(
            key: const Key('rail-menu-toggle'),
            hoverColor: colors.hoverSurface,
            onTap: () {
              final next = !_toggleValue;
              setState(() => _toggleValue = next);
              widget.actions.onToggleChanged(next);
            },
            child: Container(
              height: 36,
              padding: const EdgeInsets.symmetric(horizontal: 12),
              child: Row(
                children: [
                  Expanded(
                    child: Text(
                      widget.state.toggleLabel,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.0,
                        fontWeight: FontWeight.w400,
                        color: colors.foreground,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  AppSwitch(
                    value: _toggleValue,
                    label: widget.state.toggleLabel,
                    onChanged: (next) {
                      setState(() => _toggleValue = next);
                      widget.actions.onToggleChanged(next);
                    },
                  ),
                ],
              ),
            ),
          ),
        ),
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Divider(height: 1, thickness: 1, color: colors.hairline),
        ),
        _actionRow(
          colors,
          key: const Key('rail-menu-manage-dirs'),
          icon: Icons.folder_outlined,
          label: 'Manage working directories…',
          onTap: widget.actions.onManageDirectories,
        ),
        _actionRow(
          colors,
          key: const Key('rail-menu-add-dir'),
          icon: Icons.create_new_folder_outlined,
          label: widget.state.addDirectoryLabel,
          onTap: widget.actions.onAddDirectory,
        ),
        if (widget.state.secondaryAddDirectoryLabel != null &&
            widget.actions.onSecondaryAddDirectory != null)
          _actionRow(
            colors,
            key: const Key('rail-menu-add-dir-secondary'),
            icon: Icons.drive_folder_upload_outlined,
            label: widget.state.secondaryAddDirectoryLabel!,
            onTap: widget.actions.onSecondaryAddDirectory!,
          ),
        _actionRow(
          colors,
          key: const Key('rail-menu-collapse-all'),
          icon: widget.state.allCollapsed
              ? Icons.unfold_more_outlined
              : Icons.unfold_less_outlined,
          label: widget.state.allCollapsed ? 'Expand all' : 'Collapse all',
          onTap: widget.actions.onToggleCollapseAll,
        ),
      ],
    );
  }
}

Future<void> showManageDirectoriesDialog(
  BuildContext context, {
  required String title,
  required String description,
  required String emptyTitle,
  required String emptyDescription,
  required String countUnitSingular,
  required String countUnitPlural,
  required List<ManagedDirectoryItem> Function() itemsBuilder,
  Listenable? listenable,
  required Future<void> Function(ManagedDirectoryItem item) onOpen,
  Future<void> Function(ManagedDirectoryItem item)? onSettings,
  Future<void> Function(ManagedDirectoryItem item)? onToggleHidden,
  Future<void> Function(ManagedDirectoryItem item)? onRemove,
  String removeTooltip = 'Remove',
  String? primaryAddLabel,
  Future<void> Function()? onPrimaryAdd,
  String? secondaryAddLabel,
  Future<void> Function()? onSecondaryAdd,
}) {
  return showDialog<void>(
    context: context,
    builder: (dialogContext) => _ManageDirectoriesDialog(
      title: title,
      description: description,
      emptyTitle: emptyTitle,
      emptyDescription: emptyDescription,
      countUnitSingular: countUnitSingular,
      countUnitPlural: countUnitPlural,
      itemsBuilder: itemsBuilder,
      listenable: listenable,
      onOpen: onOpen,
      onSettings: onSettings,
      onToggleHidden: onToggleHidden,
      onRemove: onRemove,
      removeTooltip: removeTooltip,
      primaryAddLabel: primaryAddLabel,
      onPrimaryAdd: onPrimaryAdd,
      secondaryAddLabel: secondaryAddLabel,
      onSecondaryAdd: onSecondaryAdd,
    ),
  );
}

class _ManageDirectoriesDialog extends StatefulWidget {
  const _ManageDirectoriesDialog({
    required this.title,
    required this.description,
    required this.emptyTitle,
    required this.emptyDescription,
    required this.countUnitSingular,
    required this.countUnitPlural,
    required this.itemsBuilder,
    this.listenable,
    required this.onOpen,
    this.onSettings,
    this.onToggleHidden,
    this.onRemove,
    required this.removeTooltip,
    this.primaryAddLabel,
    this.onPrimaryAdd,
    this.secondaryAddLabel,
    this.onSecondaryAdd,
  });

  final String title;
  final String description;
  final String emptyTitle;
  final String emptyDescription;
  final String countUnitSingular;
  final String countUnitPlural;
  final List<ManagedDirectoryItem> Function() itemsBuilder;
  final Listenable? listenable;
  final Future<void> Function(ManagedDirectoryItem item) onOpen;
  final Future<void> Function(ManagedDirectoryItem item)? onSettings;
  final Future<void> Function(ManagedDirectoryItem item)? onToggleHidden;
  final Future<void> Function(ManagedDirectoryItem item)? onRemove;
  final String removeTooltip;
  final String? primaryAddLabel;
  final Future<void> Function()? onPrimaryAdd;
  final String? secondaryAddLabel;
  final Future<void> Function()? onSecondaryAdd;

  @override
  State<_ManageDirectoriesDialog> createState() =>
      _ManageDirectoriesDialogState();
}

class _ManageDirectoriesDialogState
    extends State<_ManageDirectoriesDialog> {
  void _onChanged() {
    if (mounted) setState(() {});
  }

  @override
  void initState() {
    super.initState();
    widget.listenable?.addListener(_onChanged);
  }

  @override
  void dispose() {
    widget.listenable?.removeListener(_onChanged);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final items = widget.itemsBuilder();

    return DialogShell(
      key: const Key('manage-working-dirs-dialog'),
      title: widget.title,
      subtitle: widget.description,
      icon: Icons.folder_outlined,
      maxWidth: 560,
      maxHeight: 520,
      footer: Row(
        children: [
          if (widget.primaryAddLabel != null && widget.onPrimaryAdd != null)
            OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () async {
                await widget.onPrimaryAdd!();
                if (mounted) setState(() {});
              },
              icon: const Icon(Icons.add, size: 14),
              label: Text(widget.primaryAddLabel!),
            ),
          if (widget.secondaryAddLabel != null &&
              widget.onSecondaryAdd != null) ...[
            const SizedBox(width: 8),
            TextButton(
              style: AppButtonStyles.compactText(context),
              onPressed: () async {
                await widget.onSecondaryAdd!();
                if (mounted) setState(() {});
              },
              child: Text(widget.secondaryAddLabel!),
            ),
          ],
          const Spacer(),
          FilledButton(
            style: AppButtonStyles.compactFilled(context),
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Done'),
          ),
        ],
      ),
      child: items.isEmpty
          ? Center(
              child: SingleChildScrollView(
                padding: const EdgeInsets.all(28),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      Icons.folder_off_outlined,
                      size: 28,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(height: 8),
                    Text(
                      widget.emptyTitle,
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w600,
                        color: colors.foreground,
                      ),
                    ),
                    const SizedBox(height: 4),
                    Text(
                      widget.emptyDescription,
                      textAlign: TextAlign.center,
                      style: AppTypography.bodySecondary(
                        colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
            )
          : ListView.separated(
              padding: const EdgeInsets.symmetric(
                horizontal: 14,
                vertical: 10,
              ),
              itemCount: items.length,
              separatorBuilder: (_, _) => const SizedBox(height: 6),
              itemBuilder: (context, index) {
                        final item = items[index];
                        final countLabel = item.sessionCount == 1
                            ? '1 ${widget.countUnitSingular}'
                            : '${item.sessionCount} ${widget.countUnitPlural}';
                        return Container(
                          key: Key('managed-dir-row-${item.label}'),
                          padding: const EdgeInsets.symmetric(
                            horizontal: 12,
                            vertical: 10,
                          ),
                          decoration: BoxDecoration(
                            color: colors.card,
                            borderRadius: AppRadii.radiusMd,
                            border: Border.all(color: colors.hairline),
                          ),
                          child: Row(
                            children: [
                              FolderIcon(
                                size: 16,
                                color: item.isActive
                                    ? colors.foreground
                                    : colors.mutedForeground,
                              ),
                              const SizedBox(width: 10),
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    Row(
                                      children: [
                                        Flexible(
                                          child: Text(
                                            item.label,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: TextStyle(
                                              fontSize: 13.0,
                                              fontWeight: FontWeight.w600,
                                              color: item.isHidden
                                                  ? colors.mutedForeground
                                                  : colors.foreground,
                                            ),
                                          ),
                                        ),
                                        if (item.isActive) ...[
                                          const SizedBox(width: 6),
                                          const StatusBadge(
                                            label: 'Active',
                                            tone: AppTone.success,
                                          ),
                                        ],
                                        if (item.isHidden) ...[
                                          const SizedBox(width: 6),
                                          const StatusBadge(
                                            label: 'Hidden',
                                            tone: AppTone.neutral,
                                          ),
                                        ],
                                        if (item.branch != null &&
                                            item.branch!.isNotEmpty) ...[
                                          const SizedBox(width: 6),
                                          BranchIcon(
                                            size: 11,
                                            color: colors.mutedForeground,
                                          ),
                                          const SizedBox(width: 2),
                                          Flexible(
                                            child: Text(
                                              item.branch!,
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: AppTypography.monoStyle(
                                                11,
                                                color: colors.mutedForeground,
                                              ),
                                            ),
                                          ),
                                        ],
                                        if (item.runningCount > 0) ...[
                                          const SizedBox(width: 8),
                                          const WorkingDotsIndicator(
                                            size: 10,
                                          ),
                                        ],
                                      ],
                                    ),
                                    const SizedBox(height: 2),
                                    Text(
                                      item.path.isEmpty
                                          ? 'No folder path'
                                          : item.path,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: AppTypography.monoStyle(
                                        11,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                    const SizedBox(height: 2),
                                    Text(
                                      countLabel,
                                      style: TextStyle(
                                        fontSize: 11.5,
                                        color: colors.secondaryForeground,
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                              const SizedBox(width: 8),
                              IconButton(
                                tooltip: item.isActive
                                    ? 'Current folder'
                                    : 'Switch to folder',
                                onPressed: () async {
                                  await widget.onOpen(item);
                                  if (mounted) setState(() {});
                                },
                                icon: Icon(
                                  Icons.open_in_new,
                                  size: 15,
                                  color: colors.mutedForeground,
                                ),
                                constraints: const BoxConstraints.tightFor(
                                  width: 28,
                                  height: 28,
                                ),
                                padding: EdgeInsets.zero,
                              ),
                              if (widget.onSettings != null)
                                IconButton(
                                  tooltip: 'Workspace settings',
                                  onPressed: () async {
                                    await widget.onSettings!(item);
                                    if (mounted) setState(() {});
                                  },
                                  icon: Icon(
                                    Icons.settings_outlined,
                                    size: 15,
                                    color: colors.mutedForeground,
                                  ),
                                  constraints: const BoxConstraints.tightFor(
                                    width: 28,
                                    height: 28,
                                  ),
                                  padding: EdgeInsets.zero,
                                ),
                              if (widget.onToggleHidden != null &&
                                  !item.isActive)
                                IconButton(
                                  key: Key('toggle-hide-dir-${item.label}'),
                                  tooltip: item.isHidden
                                      ? 'Show in sidebar'
                                      : 'Hide from sidebar',
                                  onPressed: () async {
                                    await widget.onToggleHidden!(item);
                                    if (mounted) setState(() {});
                                  },
                                  icon: Icon(
                                    item.isHidden
                                        ? Icons.visibility_outlined
                                        : Icons.visibility_off_outlined,
                                    size: 15,
                                    color: colors.mutedForeground,
                                  ),
                                  constraints: const BoxConstraints.tightFor(
                                    width: 28,
                                    height: 28,
                                  ),
                                  padding: EdgeInsets.zero,
                                ),
                              if (widget.onRemove != null)
                                IconButton(
                                  key: Key('remove-dir-${item.label}'),
                                  tooltip: widget.removeTooltip,
                                  onPressed: () async {
                                    await widget.onRemove!(item);
                                    if (mounted) setState(() {});
                                  },
                                  icon: Icon(
                                    Icons.delete_outline,
                                    size: 15,
                                    color: colors.destructiveText,
                                  ),
                                  constraints: const BoxConstraints.tightFor(
                                    width: 28,
                                    height: 28,
                                  ),
                                  padding: EdgeInsets.zero,
                                ),
                            ],
                          ),
                        );
                      },
                    ),
    );
  }
}
