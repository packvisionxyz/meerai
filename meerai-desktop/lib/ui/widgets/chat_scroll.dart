import 'dart:async';

import 'package:flutter/rendering.dart' show ScrollDirection;
import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_selection_area.dart';
import 'tap_surface.dart';

class ChatMapEntry {
  const ChatMapEntry({required this.itemIndex, required this.preview});

  final int itemIndex;
  final String preview;
}

class ChatScrollView extends StatefulWidget {
  const ChatScrollView({
    super.key,
    required this.scrollController,
    required this.restoreKey,
    required this.itemCount,
    required this.itemBuilder,
    this.padding = const EdgeInsets.fromLTRB(28, 20, 28, 24),
    this.maxWidth = 760,
    this.onNearBottomChanged,
    this.mapEntries = const <ChatMapEntry>[],
  });

  final ScrollController scrollController;
  final String restoreKey;
  final int itemCount;
  final IndexedWidgetBuilder itemBuilder;
  final EdgeInsetsGeometry padding;
  final double maxWidth;
  final ValueChanged<bool>? onNearBottomChanged;
  final List<ChatMapEntry> mapEntries;

  @override
  State<ChatScrollView> createState() => _ChatScrollViewState();
}

class _ChatScrollViewState extends State<ChatScrollView> {
  static final Map<String, double> _offsets = {};
  static const double _nearBottomThreshold = 160;
  static const double _minMapViewportWidth = 360;
  static const int _maxInitialBottomPasses = 20;

  final Map<int, GlobalKey> _itemKeys = <int, GlobalKey>{};
  final GlobalKey _viewportKey = GlobalKey();

  final ValueNotifier<bool> _nearBottomNotifier = ValueNotifier<bool>(true);
  final ValueNotifier<int> _activeMapIndexNotifier = ValueNotifier<int>(-1);
  bool get _nearBottom => _nearBottomNotifier.value;
  set _nearBottom(bool value) => _nearBottomNotifier.value = value;
  int get _activeMapIndex => _activeMapIndexNotifier.value;
  set _activeMapIndex(int value) => _activeMapIndexNotifier.value = value;
  bool _restoring = false;
  bool _autoScrollQueued = false;
  bool _pendingInitialBottom = false;
  bool _initialBottomPassScheduled = false;
  int _initialBottomGeneration = 0;
  int _initialBottomStableFrames = 0;
  int _lastItemCount = 0;
  double _lastMaxScrollExtent = 0;
  int _jumpGeneration = 0;

  @override
  void initState() {
    super.initState();
    _lastItemCount = widget.itemCount;
    _pendingInitialBottom = !_offsets.containsKey(widget.restoreKey);
    widget.scrollController.addListener(_onScroll);
    WidgetsBinding.instance.addPostFrameCallback((_) => _restore());
  }

  @override
  void didUpdateWidget(covariant ChatScrollView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.scrollController != widget.scrollController) {
      oldWidget.scrollController.removeListener(_onScroll);
      widget.scrollController.addListener(_onScroll);
    }
    if (oldWidget.restoreKey != widget.restoreKey) {
      _saveOffset(oldWidget.restoreKey);
      _itemKeys.clear();
      _activeMapIndex = -1;
      _jumpGeneration++;
      _initialBottomGeneration++;
      _initialBottomStableFrames = 0;
      _initialBottomPassScheduled = false;
      _pendingInitialBottom = !_offsets.containsKey(widget.restoreKey);
      if (_pendingInitialBottom && !_nearBottom) {
        _nearBottom = true;
        widget.onNearBottomChanged?.call(true);
      }
      _lastItemCount = widget.itemCount;
      _lastMaxScrollExtent = 0;
      WidgetsBinding.instance.addPostFrameCallback((_) => _restore());
    } else {
      if (widget.itemCount < _lastItemCount) {
        _itemKeys.removeWhere((index, _) => index >= widget.itemCount);
      }
      if (widget.itemCount != _lastItemCount) {
        final grew = widget.itemCount > _lastItemCount;
        _lastItemCount = widget.itemCount;
        if (_pendingInitialBottom) {
          _scheduleInitialBottomPass(
            _initialBottomGeneration,
            _maxInitialBottomPasses,
          );
        } else if (grew && _nearBottom) {
          _scheduleFollowBottom(animate: true);
        }
      }
      if (widget.mapEntries.length != oldWidget.mapEntries.length) {
        WidgetsBinding.instance.addPostFrameCallback(
          (_) => _updateActiveMapIndex(),
        );
      }
    }
  }

  @override
  void dispose() {
    _saveOffset(widget.restoreKey);
    widget.scrollController.removeListener(_onScroll);
    _nearBottomNotifier.dispose();
    _activeMapIndexNotifier.dispose();
    super.dispose();
  }

  GlobalKey _keyForItem(int index) =>
      _itemKeys.putIfAbsent(index, GlobalKey.new);

  ScrollPosition? get _singlePosition {
    final positions = widget.scrollController.positions;
    return positions.length == 1 ? positions.first : null;
  }

  void _saveOffset(String key) {
    if (_pendingInitialBottom) return;
    final pos = _singlePosition;
    if (pos == null || !pos.hasContentDimensions) return;
    _offsets[key] = pos.pixels;
  }

  void _restore() {
    if (!mounted) return;
    final pos = _singlePosition;
    if (pos == null || !pos.hasContentDimensions) return;
    final saved = _offsets[widget.restoreKey];
    if (saved == null) {
      _pendingInitialBottom = true;
      _initialBottomStableFrames = 0;
      _convergeToBottom(
        _initialBottomGeneration,
        remainingPasses: _maxInitialBottomPasses,
      );
      return;
    }
    _pendingInitialBottom = false;
    _restoring = true;
    pos.jumpTo(saved.clamp(0, pos.maxScrollExtent));
    _lastMaxScrollExtent = pos.maxScrollExtent;
    _restoring = false;
    _onScroll();
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => _updateActiveMapIndex(),
    );
  }

  void _cancelInitialBottom() {
    if (!_pendingInitialBottom) return;
    _pendingInitialBottom = false;
    _initialBottomPassScheduled = false;
    _initialBottomGeneration++;
    _initialBottomStableFrames = 0;
  }

  void _scheduleInitialBottomPass(int gen, int remainingPasses) {
    if (!mounted ||
        !_pendingInitialBottom ||
        gen != _initialBottomGeneration ||
        _initialBottomPassScheduled) {
      return;
    }
    _initialBottomPassScheduled = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _initialBottomPassScheduled = false;
      _convergeToBottom(gen, remainingPasses: remainingPasses);
    });
  }

  void _convergeToBottom(int gen, {required int remainingPasses}) {
    if (!mounted || !_pendingInitialBottom || gen != _initialBottomGeneration) {
      return;
    }
    final pos = _singlePosition;
    if (pos == null || !pos.hasContentDimensions) {
      if (remainingPasses > 0) {
        _scheduleInitialBottomPass(gen, remainingPasses - 1);
      }
      return;
    }
    _restoring = true;
    final delta = (pos.maxScrollExtent - pos.pixels).abs();
    if (delta > 0.5) {
      pos.jumpTo(pos.maxScrollExtent);
      _lastMaxScrollExtent = pos.maxScrollExtent;
      _initialBottomStableFrames = 0;
    } else {
      _lastMaxScrollExtent = pos.maxScrollExtent;
      _initialBottomStableFrames++;
    }
    _restoring = false;
    if (remainingPasses > 0 && _initialBottomStableFrames < 2) {
      _scheduleInitialBottomPass(gen, remainingPasses - 1);
      return;
    }
    _pendingInitialBottom = false;
    _onScroll();
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => _updateActiveMapIndex(),
    );
  }

  int _computeActiveMapIndex() {
    if (widget.mapEntries.isEmpty) return -1;
    final pos = _singlePosition;
    if (pos == null) return -1;
    if (pos.maxScrollExtent > 0 && pos.maxScrollExtent - pos.pixels <= 8) {
      return widget.mapEntries.length - 1;
    }

    final viewportRender = _viewportKey.currentContext?.findRenderObject();
    if (viewportRender is RenderBox &&
        viewportRender.attached &&
        viewportRender.hasSize) {
      final viewportTop = viewportRender.localToGlobal(Offset.zero).dy;
      final anchorY = viewportTop + viewportRender.size.height * 0.22;
      var lastAbove = -1;
      var closestIdx = -1;
      var closestDist = double.infinity;

      for (var i = 0; i < widget.mapEntries.length; i++) {
        final itemRender = _itemKeys[widget.mapEntries[i].itemIndex]
            ?.currentContext
            ?.findRenderObject();
        if (itemRender is! RenderBox ||
            !itemRender.attached ||
            !itemRender.hasSize) {
          continue;
        }
        final top = itemRender.localToGlobal(Offset.zero).dy;
        final bottom = top + itemRender.size.height;
        if (top <= anchorY && bottom >= anchorY) {
          return i;
        }
        if (top <= anchorY) {
          lastAbove = i;
        }
        final dist = (top - anchorY).abs();
        if (dist < closestDist) {
          closestDist = dist;
          closestIdx = i;
        }
      }

      if (lastAbove != -1) return lastAbove;
      if (closestIdx != -1) return closestIdx;
    }

    final fraction = pos.maxScrollExtent > 0
        ? (pos.pixels / pos.maxScrollExtent).clamp(0.0, 1.0)
        : 0.0;
    final targetItem = fraction * (widget.itemCount - 1).clamp(1, 1 << 30);
    var bestIdx = 0;
    var bestDist = double.infinity;
    for (var i = 0; i < widget.mapEntries.length; i++) {
      final dist = (widget.mapEntries[i].itemIndex - targetItem).abs();
      if (dist < bestDist) {
        bestDist = dist;
        bestIdx = i;
      }
    }
    return bestIdx;
  }

  void _updateActiveMapIndex() {
    if (!mounted) return;
    final nextActive = _computeActiveMapIndex();
    if (nextActive != _activeMapIndex) {
      _activeMapIndex = nextActive;
    }
  }

  void _onScroll() {
    if (_restoring || _pendingInitialBottom || !mounted) return;
    final pos = _singlePosition;
    if (pos == null) return;
    final nearBottom = pos.maxScrollExtent - pos.pixels <= _nearBottomThreshold;
    final nextActive = _computeActiveMapIndex();
    final nearBottomChanged = nearBottom != _nearBottom;
    if (nearBottomChanged) {
      _nearBottom = nearBottom;
    }
    if (nextActive != _activeMapIndex) {
      _activeMapIndex = nextActive;
    }
    if (nearBottomChanged) {
      widget.onNearBottomChanged?.call(nearBottom);
    }
  }

  bool _onScrollMetrics(ScrollMetricsNotification notification) {
    if (_restoring ||
        notification.depth != 0 ||
        notification.metrics.axis != Axis.vertical) {
      return false;
    }
    if (_pendingInitialBottom) {
      _lastMaxScrollExtent = notification.metrics.maxScrollExtent;
      if ((notification.metrics.maxScrollExtent - notification.metrics.pixels)
              .abs() >
          0.5) {
        _initialBottomStableFrames = 0;
        _scheduleInitialBottomPass(
          _initialBottomGeneration,
          _maxInitialBottomPasses,
        );
      }
      return false;
    }
    final nextMax = notification.metrics.maxScrollExtent;
    final grew = nextMax > _lastMaxScrollExtent + 0.5;
    final wasNearBottom = _nearBottom;
    _lastMaxScrollExtent = nextMax;
    if (grew && wasNearBottom) {
      _scheduleFollowBottom(animate: false);
    } else {
      _onScroll();
    }
    return false;
  }

  void _scheduleFollowBottom({required bool animate}) {
    if (_autoScrollQueued) return;
    _autoScrollQueued = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _autoScrollQueued = false;
      if (!mounted || !_nearBottom) return;
      final pos = _singlePosition;
      if (pos == null) return;
      _lastMaxScrollExtent = pos.maxScrollExtent;
      final disableAnimations = MediaQuery.disableAnimationsOf(context);
      if (animate && !disableAnimations) {
        unawaited(
          widget.scrollController.animateTo(
            pos.maxScrollExtent,
            duration: const Duration(milliseconds: 180),
            curve: Curves.easeOut,
          ),
        );
      } else {
        pos.jumpTo(pos.maxScrollExtent);
      }
    });
  }

  void _scrollToBottom() {
    final pos = _singlePosition;
    if (pos == null) return;
    if (MediaQuery.disableAnimationsOf(context)) {
      pos.jumpTo(pos.maxScrollExtent);
      return;
    }
    unawaited(
      widget.scrollController.animateTo(
        pos.maxScrollExtent,
        duration: const Duration(milliseconds: 220),
        curve: Curves.easeOut,
      ),
    );
  }

  void _jumpToMapIndex(int mapIndex) {
    _cancelInitialBottom();
    if (mapIndex < 0 || mapIndex >= widget.mapEntries.length) return;
    final pos = _singlePosition;
    if (pos == null) return;

    final gen = ++_jumpGeneration;
    if (_activeMapIndex != mapIndex) {
      setState(() => _activeMapIndex = mapIndex);
    }

    final targetIndex = widget.mapEntries[mapIndex].itemIndex;
    final disableAnimations = MediaQuery.disableAnimationsOf(context);
    final ctx = _itemKeys[targetIndex]?.currentContext;
    final renderObj = ctx?.findRenderObject();
    if (ctx != null &&
        ctx.mounted &&
        renderObj is RenderBox &&
        renderObj.attached &&
        renderObj.hasSize) {
      unawaited(
        Scrollable.ensureVisible(
          ctx,
          alignment: 0.08,
          duration: disableAnimations
              ? Duration.zero
              : const Duration(milliseconds: 220),
          curve: Curves.easeOutCubic,
        ),
      );
      return;
    }

    final denom = (widget.itemCount - 1).clamp(1, 1 << 30);
    final estimated =
        ((targetIndex / denom).clamp(0.0, 1.0) * pos.maxScrollExtent).clamp(
          0.0,
          pos.maxScrollExtent,
        );
    pos.jumpTo(estimated);
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => _refineJumpToItem(targetIndex, gen, remainingSteps: 6),
    );
  }

  void _refineJumpToItem(
    int targetIndex,
    int gen, {
    required int remainingSteps,
  }) {
    if (!mounted || gen != _jumpGeneration) return;
    final ctx = _itemKeys[targetIndex]?.currentContext;
    if (ctx != null && ctx.mounted) {
      unawaited(
        Scrollable.ensureVisible(ctx, alignment: 0.08, duration: Duration.zero),
      );
      return;
    }
    if (remainingSteps <= 0) return;
    final pos = _singlePosition;
    if (pos == null) return;

    int? minMounted;
    int? maxMounted;
    for (final entry in _itemKeys.entries) {
      if (entry.value.currentContext == null) continue;
      if (minMounted == null || entry.key < minMounted) {
        minMounted = entry.key;
      }
      if (maxMounted == null || entry.key > maxMounted) {
        maxMounted = entry.key;
      }
    }
    if (minMounted == null || maxMounted == null) return;

    double nextOffset = pos.pixels;
    if (targetIndex < minMounted) {
      nextOffset = (pos.pixels - pos.viewportDimension * 0.85).clamp(
        0.0,
        pos.maxScrollExtent,
      );
    } else if (targetIndex > maxMounted) {
      nextOffset = (pos.pixels + pos.viewportDimension * 0.85).clamp(
        0.0,
        pos.maxScrollExtent,
      );
    }
    if ((nextOffset - pos.pixels).abs() < 0.5) return;

    pos.jumpTo(nextOffset);
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => _refineJumpToItem(
        targetIndex,
        gen,
        remainingSteps: remainingSteps - 1,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final scrollChild = ListView.builder(
      controller: widget.scrollController,
      padding: widget.padding,
      scrollCacheExtent: const ScrollCacheExtent.pixels(1500),
      addAutomaticKeepAlives: true,
      addRepaintBoundaries: true,
      itemCount: widget.itemCount,
      itemBuilder: (context, index) => _KeepAliveChatItem(
        key: ValueKey<String>('${widget.restoreKey}:$index'),
        child: Align(
          alignment: Alignment.topCenter,
          child: ConstrainedBox(
            constraints: BoxConstraints(maxWidth: widget.maxWidth),
            child: SizedBox(
              width: double.infinity,
              child: KeyedSubtree(
                key: _keyForItem(index),
                child: widget.itemBuilder(context, index),
              ),
            ),
          ),
        ),
      ),
    );

    return LayoutBuilder(
      builder: (context, constraints) {
        final showMap =
            widget.mapEntries.length >= 2 &&
            constraints.maxWidth >= _minMapViewportWidth;

        return Stack(
          key: _viewportKey,
          children: [
            NotificationListener<UserScrollNotification>(
              onNotification: (notification) {
                if (notification.depth == 0 &&
                    notification.direction != ScrollDirection.idle) {
                  _cancelInitialBottom();
                }
                return false;
              },
              child: NotificationListener<ScrollMetricsNotification>(
                onNotification: _onScrollMetrics,
                child: scrollChild,
              ),
            ),
            if (showMap)
              Positioned(
                left: 6,
                top: 16,
                bottom: 16,
                child: Center(
                  child: ValueListenableBuilder<int>(
                    valueListenable: _activeMapIndexNotifier,
                    builder: (context, activeIndex, _) => _ChatMessageMap(
                      entries: widget.mapEntries,
                      activeIndex: activeIndex,
                      onSelect: _jumpToMapIndex,
                    ),
                  ),
                ),
              ),
            Positioned(
              left: 0,
              right: 0,
              bottom: 12,
              child: ValueListenableBuilder<bool>(
                valueListenable: _nearBottomNotifier,
                builder: (context, nearBottom, _) => nearBottom
                    ? const SizedBox.shrink()
                    : Center(
                        child: Tooltip(
                          message: 'Scroll to latest',
                          child: Material(
                            elevation: 6,
                            shadowColor: colors.ambientShadow,
                            color: Colors.transparent,
                            shape: const CircleBorder(),
                            child: TapSurface(
                              key: const Key('chat-scroll-to-latest-button'),
                              borderRadius: AppRadii.radiusFull,
                              color: colors.popover,
                              onTap: _scrollToBottom,
                              child: SizedBox(
                                width: 34,
                                height: 34,
                                child: Icon(
                                  Icons.arrow_downward,
                                  size: 16,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
              ),
            ),
          ],
        );
      },
    );
  }
}

class _ChatMessageMap extends StatelessWidget {
  const _ChatMessageMap({
    required this.entries,
    required this.activeIndex,
    required this.onSelect,
  });

  final List<ChatMapEntry> entries;
  final int activeIndex;
  final ValueChanged<int> onSelect;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      key: const Key('chat-message-map'),
      padding: const EdgeInsets.symmetric(vertical: 6, horizontal: 2),
      decoration: BoxDecoration(
        color: colors.background.withValues(alpha: 0.72),
        borderRadius: AppRadii.radiusFull,
      ),
      child: ScrollConfiguration(
        behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false),
        child: SingleChildScrollView(
          primary: false,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (var i = 0; i < entries.length; i++)
                _ChatMapDot(
                  key: Key('chat-map-dot-${entries[i].itemIndex}'),
                  entry: entries[i],
                  ordinal: i + 1,
                  isActive: i == activeIndex,
                  onTap: () => onSelect(i),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _ChatMapDot extends StatefulWidget {
  const _ChatMapDot({
    super.key,
    required this.entry,
    required this.ordinal,
    required this.isActive,
    required this.onTap,
  });

  final ChatMapEntry entry;
  final int ordinal;
  final bool isActive;
  final VoidCallback onTap;

  @override
  State<_ChatMapDot> createState() => _ChatMapDotState();
}

class _ChatMapDotState extends State<_ChatMapDot> {
  bool _hovered = false;

  String get _tooltipText {
    if (widget.entry.preview.isEmpty) return 'Message ${widget.ordinal}';
    return '${widget.ordinal}. ${widget.entry.preview}';
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final double width;
    final double height;
    final Color color;
    if (widget.isActive) {
      width = 5;
      height = 12;
      color = colors.activeAccent;
    } else if (_hovered) {
      width = 7;
      height = 7;
      color = colors.foreground;
    } else {
      width = 5;
      height = 5;
      color = colors.foreground.withValues(alpha: 0.48);
    }

    return Semantics(
      button: true,
      selected: widget.isActive,
      label: _tooltipText,
      child: Tooltip(
        message: _tooltipText,
        waitDuration: const Duration(milliseconds: 120),
        preferBelow: false,
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => setState(() => _hovered = true),
          onExit: (_) => setState(() => _hovered = false),
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: widget.onTap,
            child: SizedBox(
              width: 20,
              height: 14,
              child: Center(
                child: AnimatedContainer(
                  duration: const Duration(milliseconds: 120),
                  curve: Curves.easeOut,
                  width: width,
                  height: height,
                  decoration: BoxDecoration(
                    color: color,
                    borderRadius: BorderRadius.circular(
                      widget.isActive ? 3 : (_hovered ? 4 : 3),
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

class _KeepAliveChatItem extends StatefulWidget {
  const _KeepAliveChatItem({super.key, required this.child});

  final Widget child;

  @override
  State<_KeepAliveChatItem> createState() => _KeepAliveChatItemState();
}

class _KeepAliveChatItemState extends State<_KeepAliveChatItem>
    with AutomaticKeepAliveClientMixin {
  @override
  bool get wantKeepAlive => true;

  @override
  Widget build(BuildContext context) {
    super.build(context);
    return AppSelectionArea(child: widget.child);
  }
}
