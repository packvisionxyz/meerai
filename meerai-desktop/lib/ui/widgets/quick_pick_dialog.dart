import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'search_field.dart';
import 'shells.dart';
import 'tap_surface.dart';

class QuickPickDialog<T> extends StatefulWidget {
  const QuickPickDialog({
    super.key,
    this.dialogKey,
    this.searchKey,
    required this.title,
    required this.searchHint,
    required this.emptyText,
    required this.items,
    required this.filter,
    required this.titleOf,
    this.subtitleOf,
    this.iconOf,
    this.itemKeyOf,
    this.footer,
    this.maxWidth = 520,
    this.maxHeight = 460,
  });

  final Key? dialogKey;
  final Key? searchKey;
  final String title;
  final String searchHint;
  final String emptyText;
  final List<T> items;
  final bool Function(T item, String query) filter;
  final String Function(T item) titleOf;
  final String? Function(T item)? subtitleOf;
  final IconData Function(T item)? iconOf;
  final Key? Function(T item)? itemKeyOf;
  final Widget? footer;
  final double maxWidth;
  final double maxHeight;

  @override
  State<QuickPickDialog<T>> createState() => _QuickPickDialogState<T>();
}

class _QuickPickDialogState<T> extends State<QuickPickDialog<T>> {
  final TextEditingController _ctrl = TextEditingController();

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final query = _ctrl.text.trim().toLowerCase();
    final matches = widget.items
        .where((item) => query.isEmpty || widget.filter(item, query))
        .toList(growable: false);
    return DialogShell(
      key: widget.dialogKey,
      title: widget.title,
      icon: Icons.search,
      maxWidth: widget.maxWidth,
      maxHeight: widget.maxHeight,
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          children: [
            SearchField(
              fieldKey: widget.searchKey,
              controller: _ctrl,
              hintText: widget.searchHint,
              autofocus: true,
              onChanged: (_) => setState(() {}),
            ),
            const SizedBox(height: 10),
            Expanded(
              child: matches.isEmpty
                  ? Center(
                      child: Text(
                        widget.emptyText,
                        style: TextStyle(
                          fontSize: 13.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    )
                  : ListView.builder(
                      itemCount: matches.length,
                      itemBuilder: (context, index) {
                        final item = matches[index];
                        final subtitle = widget.subtitleOf?.call(item);
                        final icon = widget.iconOf?.call(item);
                        return KeyedSubtree(
                          key: widget.itemKeyOf?.call(item),
                          child: TapSurface(
                            borderRadius: AppRadii.radiusMd,
                            onTap: () => Navigator.of(context).pop(item),
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 10,
                                vertical: 8,
                              ),
                              child: Row(
                                children: [
                                  if (icon != null) ...[
                                    Icon(
                                      icon,
                                      size: 15,
                                      color: colors.mutedForeground,
                                    ),
                                    const SizedBox(width: 8),
                                  ],
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Text(
                                          widget.titleOf(item),
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 13.5,
                                            fontWeight: FontWeight.w500,
                                            color: colors.foreground,
                                          ),
                                        ),
                                        if (subtitle != null &&
                                            subtitle.isNotEmpty)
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
                                ],
                              ),
                            ),
                          ),
                        );
                      },
                    ),
            ),
            if (widget.footer != null) ...[
              const SizedBox(height: 8),
              Divider(height: 1, color: colors.hairline),
              const SizedBox(height: 6),
              widget.footer!,
            ],
          ],
        ),
      ),
    );
  }
}
