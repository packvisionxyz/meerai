import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import '../format/relative_time.dart';
import 'app_icons.dart';
import 'app_spinner.dart';
import 'list_row.dart';
import 'popup_menu.dart';
import 'rail_session_summary.dart';
import 'status_badge.dart';
import 'tap_surface.dart';
import 'transcript.dart' show formatElapsedShort;

final RegExp _rawRailSessionIdPattern = RegExp(r'^(?:ses|thr)[_-][a-f0-9-]+$');

const String _summaryMenuAction = '__view_summary__';
const Duration _hoverSummaryDelay = Duration(milliseconds: 380);

String formatRailSessionTitle(String? rawTitle, {required String fallback}) {
  final trimmed = rawTitle?.trim() ?? '';
  if (trimmed.isEmpty || _rawRailSessionIdPattern.hasMatch(trimmed)) {
    return fallback;
  }
  return trimmed;
}

class RailSessionRow extends StatefulWidget {
  const RailSessionRow({
    super.key,
    this.rowKey,
    required this.title,
    required this.selected,
    this.updatedAtMs = 0,
    this.isWorking = false,
    this.workingIndicatorKey,
    this.hasPendingAttention = false,
    this.enabled = true,
    this.onTap,
    required this.menuKey,
    required this.menuTooltip,
    required this.menuItems,
    required this.onMenuSelected,
    required this.deleteKey,
    required this.deleteTooltip,
    this.onDelete,
    this.summary,
    this.indent = 10,
    this.bottomSpacing = 2,
  });

  final Key? rowKey;
  final String title;
  final bool selected;
  final int updatedAtMs;
  final bool isWorking;
  final Key? workingIndicatorKey;
  final bool hasPendingAttention;
  final bool enabled;
  final VoidCallback? onTap;
  final Key menuKey;
  final String menuTooltip;
  final List<MenuItem<String>> menuItems;
  final ValueChanged<String> onMenuSelected;
  final Key deleteKey;
  final String deleteTooltip;
  final VoidCallback? onDelete;
  final RailSessionSummary? summary;
  final double indent;
  final double bottomSpacing;

  @override
  State<RailSessionRow> createState() => _RailSessionRowState();
}

class _RailSessionRowState extends State<RailSessionRow> {
  final OverlayPortalController _hoverPortal = OverlayPortalController();
  final GlobalKey _rowAnchorKey = GlobalKey();
  Timer? _hoverTimer;
  Rect? _anchorRect;
  bool _hovered = false;
  bool _menuOpen = false;

  @override
  void didUpdateWidget(covariant RailSessionRow oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.summary == null && oldWidget.summary != null) {
      _cancelAndHideHover();
    }
  }

  @override
  void dispose() {
    _hoverTimer?.cancel();
    _hoverTimer = null;
    if (_hoverPortal.isShowing) {
      _hoverPortal.hide();
    }
    super.dispose();
  }

  void _cancelAndHideHover() {
    _hoverTimer?.cancel();
    _hoverTimer = null;
    if (_hoverPortal.isShowing) {
      _hoverPortal.hide();
    }
  }

  void _handleHoverChanged(bool hovered) {
    _hovered = hovered;
    if (!hovered || widget.summary == null || _menuOpen) {
      _cancelAndHideHover();
      return;
    }
    _hoverTimer?.cancel();
    _hoverTimer = Timer(_hoverSummaryDelay, () {
      if (!mounted || !_hovered || _menuOpen || widget.summary == null) return;
      final renderBox =
          _rowAnchorKey.currentContext?.findRenderObject() as RenderBox?;
      if (renderBox == null || !renderBox.hasSize) return;
      final origin = renderBox.localToGlobal(Offset.zero);
      _anchorRect = origin & renderBox.size;
      if (!_hoverPortal.isShowing) {
        _hoverPortal.show();
      }
    });
  }

  void _handleMenuOpened() {
    _cancelAndHideHover();
    if (!_menuOpen && mounted) {
      setState(() => _menuOpen = true);
    }
  }

  void _handleMenuClosed() {
    if (_menuOpen && mounted) {
      setState(() => _menuOpen = false);
    }
  }

  List<MenuItem<String>> _effectiveMenuItems() {
    final summary = widget.summary;
    if (summary == null) return widget.menuItems;
    final item = MenuItem<String>(
      value: _summaryMenuAction,
      label: 'View summary…',
      itemKey: Key('session-summary-menu-${summary.id}'),
    );
    final items = List<MenuItem<String>>.from(widget.menuItems);
    final openIndex = items.indexWhere((m) => m.value == 'open');
    final insertIndex = openIndex >= 0 ? openIndex + 1 : 0;
    items.insert(insertIndex, item);
    return items;
  }

  void _handleMenuSelected(String choice) {
    _handleMenuClosed();
    _cancelAndHideHover();
    if (choice == _summaryMenuAction) {
      final summary = widget.summary;
      if (summary == null) return;
      unawaited(
        showRailSessionSummaryDialog(
          context,
          summary: summary,
          selected: widget.selected,
          onOpen: widget.enabled ? widget.onTap : null,
        ),
      );
      return;
    }
    widget.onMenuSelected(choice);
  }

  Widget _buildHoverOverlay(BuildContext overlayContext) {
    final summary = widget.summary;
    final anchorRect = _anchorRect;
    if (summary == null || anchorRect == null) {
      return const SizedBox.shrink();
    }
    final viewport = MediaQuery.sizeOf(overlayContext);
    const maxCardWidth = 280.0;
    const gap = 8.0;
    const edgePadding = 12.0;
    final fitsRight =
        anchorRect.right + gap + maxCardWidth <= viewport.width - edgePadding;
    final left = fitsRight
        ? anchorRect.right + gap
        : (anchorRect.left - gap - maxCardWidth).clamp(
            edgePadding,
            (viewport.width - edgePadding - maxCardWidth).clamp(
              edgePadding,
              double.infinity,
            ),
          );
    final top = anchorRect.top.clamp(
      edgePadding,
      (viewport.height - 160.0).clamp(edgePadding, double.infinity),
    );
    return Positioned(
      left: left,
      top: top,
      child: RailSessionHoverCard(summary: summary),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final meta = formatRelativeTime(widget.updatedAtMs);

    Widget? metaWidget;
    if (widget.isWorking) {
      metaWidget = WorkingDotsIndicator(
        key: widget.workingIndicatorKey,
        size: 11.5,
        color: colors.info,
      );
    } else if (widget.hasPendingAttention) {
      metaWidget = SessionStatusDot(color: colors.warning);
    }

    final rowWidget = Padding(
      padding: EdgeInsets.only(
        left: widget.indent,
        bottom: widget.bottomSpacing,
      ),
      child: KeyedSubtree(
        key: _rowAnchorKey,
        child: RailRow(
          key: widget.rowKey,
          title: widget.title,
          selected: widget.selected,
          metaText: meta.isEmpty ? null : meta,
          metaWidget: metaWidget,
          leading: null,
          onTap: widget.enabled
              ? () {
                  _cancelAndHideHover();
                  widget.onTap?.call();
                }
              : null,
          onHoverChanged: _handleHoverChanged,
          revealTrailingOnHover: true,
          overlayTrailingOnHover: true,
          forceShowTrailing: _menuOpen,
          trailing: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              PopupMenu<String>(
                key: widget.menuKey,
                tooltip: widget.menuTooltip,
                borderRadius: AppRadii.radiusFull,
                onOpened: _handleMenuOpened,
                onCanceled: _handleMenuClosed,
                onSelected: _handleMenuSelected,
                items: _effectiveMenuItems(),
                child: SizedBox(
                  width: 22,
                  height: 22,
                  child: Icon(
                    Icons.more_horiz,
                    size: 14,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              IconButton(
                key: widget.deleteKey,
                tooltip: widget.deleteTooltip,
                onPressed: widget.enabled
                    ? () {
                        _cancelAndHideHover();
                        widget.onDelete?.call();
                      }
                    : null,
                icon: Icon(
                  Icons.delete_outline,
                  size: 14,
                  color: colors.mutedForeground,
                ),
                style: const ButtonStyle(
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  shape: WidgetStatePropertyAll<OutlinedBorder>(CircleBorder()),
                ),
                constraints: const BoxConstraints.tightFor(
                  width: 22,
                  height: 22,
                ),
                padding: EdgeInsets.zero,
              ),
            ],
          ),
        ),
      ),
    );

    if (widget.summary == null) return rowWidget;
    return OverlayPortal(
      controller: _hoverPortal,
      overlayChildBuilder: _buildHoverOverlay,
      child: rowWidget,
    );
  }
}

class RailSettingsFooter extends StatelessWidget {
  const RailSettingsFooter({
    super.key,
    required this.onTap,
    this.buttonKey = const Key('open-settings-button'),
    this.label = 'Settings',
  });

  final VoidCallback? onTap;
  final Key buttonKey;
  final String label;

  @override
  Widget build(BuildContext context) {
    if (onTap == null) {
      return const SizedBox(height: 8);
    }
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      child: TapSurface(
        key: buttonKey,
        borderRadius: AppRadii.radiusMd,
        onTap: onTap,
        child: Container(
          height: 34,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          child: Row(
            children: [
              Icon(
                Icons.settings_outlined,
                size: 15.5,
                color: colors.mutedForeground,
              ),
              const SizedBox(width: 8),
              Text(
                label,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w400,
                  color: colors.sidebarForeground,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

void settleScrollAfterCollapse(
  ScrollController scrollController,
  GlobalKey? headerKey,
) {
  WidgetsBinding.instance.addPostFrameCallback((_) {
    if (scrollController.hasClients) {
      final pos = scrollController.position;
      if (pos.pixels > pos.maxScrollExtent) {
        pos.jumpTo(pos.maxScrollExtent);
      }
    }
    final headerCtx = headerKey?.currentContext;
    if (headerCtx != null) {
      Scrollable.ensureVisible(
        headerCtx,
        alignment: 0.0,
        duration: Duration.zero,
      );
    }
  });
}

class RailDirectoryGroupHeader extends StatefulWidget {
  const RailDirectoryGroupHeader({
    super.key,
    required this.groupKey,
    required this.addButtonKey,
    required this.menuKey,
    required this.label,
    required this.fullPath,
    required this.collapsed,
    required this.isActive,
    required this.onToggle,
    this.branch,
    this.addTooltip,
    this.onAdd,
    required this.menuTooltip,
    required this.menuItems,
    required this.onMenuSelected,
  });

  final Key groupKey;
  final Key addButtonKey;
  final Key menuKey;
  final String label;
  final String fullPath;
  final String? branch;
  final bool collapsed;
  final bool isActive;
  final VoidCallback onToggle;
  final String? addTooltip;
  final VoidCallback? onAdd;
  final String menuTooltip;
  final List<MenuItem<String>> menuItems;
  final ValueChanged<String> onMenuSelected;

  @override
  State<RailDirectoryGroupHeader> createState() =>
      _RailDirectoryGroupHeaderState();
}

class _RailDirectoryGroupHeaderState extends State<RailDirectoryGroupHeader> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);

    return TapSurface(
      key: widget.groupKey,
      borderRadius: AppRadii.radiusMd,
      tooltip: widget.fullPath,
      onHoverChanged: (hovered) {
        if (_hovered != hovered) setState(() => _hovered = hovered);
      },
      onTap: widget.onToggle,
      child: Container(
        height: 28,
        padding: const EdgeInsets.fromLTRB(4, 0, 2, 0),
        child: Row(
          children: [
            ChevronIcon.disclosure(
              expanded: !widget.collapsed,
              size: 13,
              color: colors.mutedForeground,
            ),
            const SizedBox(width: 2),
            FolderIcon(
              size: 13.5,
              color: widget.isActive
                  ? colors.foreground
                  : colors.mutedForeground,
            ),
            const SizedBox(width: 6),
            Expanded(
              child: Row(
                children: [
                  Flexible(
                    child: Text(
                      widget.label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w500,
                        color: widget.isActive
                            ? colors.foreground
                            : colors.mutedForeground,
                      ),
                    ),
                  ),
                  if (widget.branch != null && widget.branch!.isNotEmpty) ...[
                    const SizedBox(width: 6),
                    Tooltip(
                      message: 'Git branch: ${widget.branch!}',
                      waitDuration: const Duration(milliseconds: 350),
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 76),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            BranchIcon(
                              size: 11.0,
                              color: colors.mutedForeground.withValues(
                                alpha: 0.72,
                              ),
                            ),
                            const SizedBox(width: 3),
                            Flexible(
                              child: Text(
                                widget.branch!,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  12.0,
                                  color: colors.mutedForeground.withValues(
                                    alpha: 0.72,
                                  ),
                                  height: 1.1,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ],
                ],
              ),
            ),
            if (widget.onAdd != null)
              IgnorePointer(
                ignoring: !_hovered,
                child: AnimatedOpacity(
                  duration: const Duration(milliseconds: 110),
                  opacity: _hovered ? 1.0 : 0.0,
                  child: IconButton(
                    key: widget.addButtonKey,
                    tooltip: widget.addTooltip ?? 'New in ${widget.label}',
                    onPressed: widget.onAdd,
                    icon: Icon(
                      Icons.add,
                      size: 14,
                      color: colors.mutedForeground,
                    ),
                    style: const ButtonStyle(
                      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                    ),
                    constraints: const BoxConstraints.tightFor(
                      width: 22,
                      height: 22,
                    ),
                    padding: EdgeInsets.zero,
                  ),
                ),
              ),
            IgnorePointer(
              ignoring: !_hovered,
              child: AnimatedOpacity(
                duration: const Duration(milliseconds: 110),
                opacity: _hovered ? 1.0 : 0.0,
                child: PopupMenu<String>(
                  key: widget.menuKey,
                  tooltip: widget.menuTooltip,
                  onSelected: widget.onMenuSelected,
                  items: widget.menuItems,
                  child: SizedBox(
                    width: 20,
                    height: 22,
                    child: Icon(
                      Icons.more_horiz,
                      size: 13.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class RailActiveActivityBanner extends StatefulWidget {
  const RailActiveActivityBanner({
    super.key,
    required this.title,
    this.detail,
    this.startedAtMs,
    this.isRetrying = false,
    this.tooltip,
    this.onTap,
  });

  final String title;
  final String? detail;
  final int? startedAtMs;
  final bool isRetrying;
  final String? tooltip;
  final VoidCallback? onTap;

  @override
  State<RailActiveActivityBanner> createState() =>
      _RailActiveActivityBannerState();
}

class _RailActiveActivityBannerState extends State<RailActiveActivityBanner> {
  Timer? _timer;
  late int _fallbackStartMs;

  @override
  void initState() {
    super.initState();
    _fallbackStartMs = DateTime.now().millisecondsSinceEpoch;
    _timer = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void didUpdateWidget(covariant RailActiveActivityBanner oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.detail != widget.detail &&
        (widget.startedAtMs == null || widget.startedAtMs! <= 0)) {
      _fallbackStartMs = DateTime.now().millisecondsSinceEpoch;
    }
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final accent = widget.isRetrying ? colors.warning : colors.info;
    final start = (widget.startedAtMs != null && widget.startedAtMs! > 0)
        ? widget.startedAtMs!
        : _fallbackStartMs;
    final elapsedMs = (DateTime.now().millisecondsSinceEpoch - start).clamp(
      0,
      1 << 30,
    );
    final detail = widget.detail?.trim();

    Widget card = Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
      decoration: BoxDecoration(
        color: colors.tintFill(accent).withValues(alpha: 0.42),
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.tintBorder(accent)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: SizedBox(
              width: 12,
              height: 12,
              child: AppSpinner(size: 12, color: accent),
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        widget.title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12.0,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Text(
                      formatElapsedShort(elapsedMs),
                      style: AppTypography.monoStyle(
                        11.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
                if (detail != null && detail.isNotEmpty) ...[
                  const SizedBox(height: 1),
                  Text(
                    detail,
                    maxLines: 3,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 11.5,
                      height: 1.3,
                      color: colors.toneTextColor(
                        widget.isRetrying ? AppTone.warning : AppTone.info,
                      ),
                    ),
                  ),
                ],
              ],
            ),
          ),
        ],
      ),
    );

    if (widget.onTap != null) {
      card = TapSurface(
        borderRadius: AppRadii.radiusMd,
        onTap: widget.onTap,
        child: card,
      );
    }
    if (widget.tooltip != null && widget.tooltip!.isNotEmpty) {
      card = Tooltip(message: widget.tooltip!, child: card);
    }
    return card;
  }
}
