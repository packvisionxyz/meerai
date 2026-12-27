import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_divider.dart';
import 'empty_state.dart';
import 'search_field.dart';
import 'shells.dart';
import 'tap_surface.dart';

class PaletteEntry<T> {
  const PaletteEntry({
    required this.value,
    required this.group,
    required this.label,
    required this.icon,
    this.itemKey,
    this.subtitle,
    this.trailing,
  });

  final T value;
  final String group;
  final String label;
  final IconData icon;
  final Key? itemKey;
  final String? subtitle;
  final String? trailing;
}

class GroupedSearchPaletteDialog<T> extends StatefulWidget {
  const GroupedSearchPaletteDialog({
    super.key,
    required this.entries,
    required this.onSelected,
    this.dialogKey,
    this.searchKey,
    this.title,
    this.subtitle,
    this.icon = Icons.search,
    this.footer,
    this.searchHint = 'Search…',
    this.emptyTitle = 'No matches',
    this.maxWidth = 560,
    this.maxHeight = 460,
    this.onQueryChanged,
    this.loading = false,
  });

  final List<PaletteEntry<T>> entries;
  final ValueChanged<T> onSelected;
  final Key? dialogKey;
  final Key? searchKey;
  final String? title;
  final String? subtitle;
  final IconData icon;
  final Widget? footer;
  final String searchHint;
  final String emptyTitle;
  final double maxWidth;
  final double maxHeight;
  final ValueChanged<String>? onQueryChanged;
  final bool loading;

  @override
  State<GroupedSearchPaletteDialog<T>> createState() =>
      _GroupedSearchPaletteDialogState<T>();
}

class _GroupedSearchPaletteDialogState<T>
    extends State<GroupedSearchPaletteDialog<T>> {
  final TextEditingController _searchCtrl = TextEditingController();
  final List<GlobalKey> _rowKeys = [];
  int _activeIndex = 0;

  List<PaletteEntry<T>> get _filtered {
    final q = _searchCtrl.text.trim().toLowerCase();
    if (q.isEmpty) return widget.entries;
    return widget.entries
        .where((item) {
          return item.label.toLowerCase().contains(q) ||
              item.group.toLowerCase().contains(q) ||
              (item.subtitle?.toLowerCase().contains(q) ?? false);
        })
        .toList(growable: false);
  }

  void _ensureVisible(int index) {
    if (index < 0 || index >= _rowKeys.length) return;
    final ctx = _rowKeys[index].currentContext;
    if (ctx != null) {
      Scrollable.ensureVisible(
        ctx,
        alignmentPolicy: ScrollPositionAlignmentPolicy.keepVisibleAtEnd,
        duration: const Duration(milliseconds: 90),
      );
    }
  }

  void _moveSelection(int delta, int count) {
    if (count == 0) return;
    final next = (_activeIndex + delta).clamp(0, count - 1);
    setState(() => _activeIndex = next);
    WidgetsBinding.instance.addPostFrameCallback((_) => _ensureVisible(next));
  }

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final filtered = _filtered;
    if (_activeIndex >= filtered.length) {
      _activeIndex = filtered.isEmpty ? 0 : filtered.length - 1;
    }
    while (_rowKeys.length < filtered.length) {
      _rowKeys.add(GlobalKey());
    }

    final body = Focus(
      onKeyEvent: (_, event) {
        if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
          return KeyEventResult.ignored;
        }
        if (event.logicalKey == LogicalKeyboardKey.arrowDown) {
          _moveSelection(1, filtered.length);
          return KeyEventResult.handled;
        }
        if (event.logicalKey == LogicalKeyboardKey.arrowUp) {
          _moveSelection(-1, filtered.length);
          return KeyEventResult.handled;
        }
        if ((event.logicalKey == LogicalKeyboardKey.enter ||
                event.logicalKey == LogicalKeyboardKey.numpadEnter) &&
            filtered.isNotEmpty) {
          final chosen = filtered[_activeIndex].value;
          Navigator.of(context).pop();
          widget.onSelected(chosen);
          return KeyEventResult.handled;
        }
        return KeyEventResult.ignored;
      },
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.all(10),
            child: SearchField(
              fieldKey: widget.searchKey,
              controller: _searchCtrl,
              autofocus: true,
              hintText: widget.searchHint,
              onChanged: (q) {
                setState(() => _activeIndex = 0);
                widget.onQueryChanged?.call(q);
              },
            ),
          ),
          const AppDivider(),
          Flexible(
            child: widget.loading && filtered.isEmpty
                ? const Padding(
                    padding: EdgeInsets.all(24),
                    child: Center(child: CircularProgressIndicator()),
                  )
                : filtered.isEmpty
                ? EmptyState(
                    icon: Icons.search_off_outlined,
                    title: widget.emptyTitle,
                  )
                : ListView.builder(
                    shrinkWrap: true,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 6,
                      vertical: 6,
                    ),
                    itemCount: filtered.length,
                    itemBuilder: (context, idx) {
                      final item = filtered[idx];
                      final showHeader =
                          idx == 0 || filtered[idx - 1].group != item.group;
                      final selected = idx == _activeIndex;
                      return Column(
                        key: _rowKeys[idx],
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          if (showHeader)
                            ModalNavGroupLabel(
                              label: item.group,
                              first: idx == 0,
                            ),
                          TapSurface(
                            key: item.itemKey,
                            borderRadius: AppRadii.radiusMd,
                            selected: selected,
                            selectedColor: colors.sidebarAccent,
                            onTap: () {
                              Navigator.of(context).pop();
                              widget.onSelected(item.value);
                            },
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 10,
                                vertical: 8,
                              ),
                              child: Row(
                                children: [
                                  Icon(
                                    item.icon,
                                    size: 15,
                                    color: selected
                                        ? colors.foreground
                                        : colors.mutedForeground,
                                  ),
                                  const SizedBox(width: 9),
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: [
                                        Text(
                                          item.label,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 13.5,
                                            fontWeight: FontWeight.w500,
                                            color: colors.foreground,
                                          ),
                                        ),
                                        if (item.subtitle != null &&
                                            item.subtitle!.isNotEmpty)
                                          Text(
                                            item.subtitle!,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: TextStyle(
                                              fontSize: 13.0,
                                              color: colors.mutedForeground,
                                            ),
                                          ),
                                      ],
                                    ),
                                  ),
                                  if (item.trailing != null &&
                                      item.trailing!.isNotEmpty) ...[
                                    const SizedBox(width: 8),
                                    Text(
                                      item.trailing!,
                                      style: TextStyle(
                                        fontSize: 12.5,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ],
                                ],
                              ),
                            ),
                          ),
                        ],
                      );
                    },
                  ),
          ),
        ],
      ),
    );

    if (widget.title != null) {
      return DialogShell(
        key: widget.dialogKey,
        title: widget.title!,
        subtitle: widget.subtitle,
        icon: widget.icon,
        maxWidth: widget.maxWidth,
        maxHeight: widget.maxHeight,
        footer: widget.footer,
        child: body,
      );
    }

    return Dialog(
      key: widget.dialogKey,
      backgroundColor: colors.popover,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: BoxConstraints(
          maxWidth: widget.maxWidth,
          maxHeight: widget.maxHeight,
        ),
        child: body,
      ),
    );
  }
}
