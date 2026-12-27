import 'package:material_ui/material_ui.dart';

import '../../shell/file_drop_service.dart';
import '../../theme/app_theme.dart';

enum FileDropVisual { background, overlay }

class FileDropScope extends InheritedWidget {
  const FileDropScope({
    super.key,
    required this.isHighlighted,
    required super.child,
  });

  final bool isHighlighted;

  static bool isHighlightedOf(BuildContext context) {
    return context
            .dependOnInheritedWidgetOfExactType<FileDropScope>()
            ?.isHighlighted ??
        false;
  }

  @override
  bool updateShouldNotify(covariant FileDropScope oldWidget) {
    return oldWidget.isHighlighted != isHighlighted;
  }
}

class FileDropTarget extends StatefulWidget {
  const FileDropTarget({
    super.key,
    this.overlayKey,
    this.backgroundKey,
    required this.child,
    required this.onFilesDropped,
    this.enabled = true,
    this.priority = 5,
    this.isFallback = true,
    this.highlightOnAnyDrag = false,
    this.visual = FileDropVisual.background,
    this.canAcceptHover,
    this.canAcceptDrop,
    this.titleBuilder,
    this.subtitle,
    this.iconBuilder,
    this.borderRadius,
    this.overlayPadding = const EdgeInsets.all(12),
  });

  final Key? overlayKey;
  final Key? backgroundKey;
  final Widget child;
  final ValueChanged<List<String>> onFilesDropped;
  final bool enabled;
  final int priority;
  final bool isFallback;
  final bool highlightOnAnyDrag;
  final FileDropVisual visual;
  final bool Function(int? itemCount, bool hasDirectories)? canAcceptHover;
  final bool Function(DesktopFileDropPayload payload)? canAcceptDrop;
  final String Function(DesktopFileDropState state)? titleBuilder;
  final String? subtitle;
  final IconData Function(DesktopFileDropState state)? iconBuilder;
  final BorderRadius? borderRadius;
  final EdgeInsets overlayPadding;

  @override
  State<FileDropTarget> createState() => _FileDropTargetState();
}

class _FileDropTargetState extends State<FileDropTarget> {
  final Object _targetId = Object();
  bool _routeIsCurrent = true;
  bool _tickerEnabled = true;

  bool _isTargetActive() {
    if (!mounted || !widget.enabled) return false;
    return _routeIsCurrent && _tickerEnabled;
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final route = ModalRoute.of(context);
    _routeIsCurrent = route?.isCurrent ?? true;
    _tickerEnabled = TickerMode.valuesOf(context).enabled;
  }

  bool _hitTest(Offset globalPosition) {
    if (!mounted) return false;
    final renderObject = context.findRenderObject();
    if (renderObject is! RenderBox ||
        !renderObject.attached ||
        !renderObject.hasSize) {
      return false;
    }
    final topLeft = renderObject.localToGlobal(Offset.zero);
    return (topLeft & renderObject.size).contains(globalPosition);
  }

  DesktopFileDropTargetEntry _buildEntry() {
    return DesktopFileDropTargetEntry(
      id: _targetId,
      isActive: _isTargetActive,
      hitTest: _hitTest,
      priority: widget.priority,
      isFallback: widget.isFallback,
      canAcceptHover: widget.canAcceptHover,
      canAcceptDrop: widget.canAcceptDrop,
      onDrop: (payload) => widget.onFilesDropped(payload.paths),
    );
  }

  @override
  void initState() {
    super.initState();
    DesktopFileDropService.instance.register(_buildEntry());
  }

  @override
  void didUpdateWidget(covariant FileDropTarget oldWidget) {
    super.didUpdateWidget(oldWidget);
    DesktopFileDropService.instance.updateTarget(_buildEntry());
  }

  @override
  void dispose() {
    DesktopFileDropService.instance.unregister(_targetId);
    super.dispose();
  }

  String _defaultTitle(DesktopFileDropState state) {
    final count = state.itemCount;
    if (count == 1 && state.hasDirectories) {
      return 'Drop folder to attach';
    }
    if (count != null && count > 1) {
      return 'Drop $count items to attach';
    }
    return 'Drop files or folders to attach';
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isDark = colors.brightness == Brightness.dark;
    final radius = widget.borderRadius ?? AppRadii.radiusXl;

    return ValueListenableBuilder<DesktopFileDropState>(
      valueListenable: DesktopFileDropService.instance.state,
      builder: (context, dropState, _) {
        final hovered =
            dropState.isDragging && dropState.activeTargetId == _targetId;
        final highlighted =
            hovered ||
            (widget.highlightOnAnyDrag &&
                dropState.isDragging &&
                _isTargetActive());
        final icon =
            widget.iconBuilder?.call(dropState) ??
            (dropState.hasDirectories
                ? Icons.folder_open_outlined
                : Icons.file_upload_outlined);
        final title =
            widget.titleBuilder?.call(dropState) ?? _defaultTitle(dropState);
        final subtitle = widget.subtitle ?? 'Release to attach to your message';

        final scopedChild = FileDropScope(
          isHighlighted: highlighted,
          child: widget.child,
        );

        if (widget.visual == FileDropVisual.background) {
          final bgColor = hovered
              ? colors.activeAccent.withValues(alpha: isDark ? 0.14 : 0.10)
              : highlighted
              ? colors.activeAccent.withValues(alpha: isDark ? 0.08 : 0.06)
              : Colors.transparent;
          return AnimatedContainer(
            key: highlighted ? widget.backgroundKey : null,
            duration: const Duration(milliseconds: 120),
            curve: Curves.easeOutCubic,
            decoration: BoxDecoration(
              color: bgColor,
              borderRadius: widget.borderRadius,
            ),
            child: Stack(
              fit: StackFit.passthrough,
              children: [
                scopedChild,
                if (hovered)
                  Positioned(
                    top: 10,
                    left: 10,
                    right: 10,
                    child: IgnorePointer(
                      child: Center(
                        child: Container(
                          key: widget.overlayKey,
                          padding: const EdgeInsets.symmetric(
                            horizontal: 12,
                            vertical: 6,
                          ),
                          decoration: BoxDecoration(
                            color: colors.popover,
                            borderRadius: AppRadii.radiusFull,
                            border: Border.all(
                              color: colors.activeAccent.withValues(
                                alpha: 0.55,
                              ),
                            ),
                            boxShadow: [
                              BoxShadow(
                                color: colors.ambientShadow,
                                blurRadius: 12,
                                offset: const Offset(0, 3),
                              ),
                            ],
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(icon, size: 14, color: colors.activeAccent),
                              const SizedBox(width: 6),
                              Flexible(
                                child: Text(
                                  title,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    fontWeight: FontWeight.w500,
                                    color: colors.foreground,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          );
        }

        return Stack(
          fit: StackFit.passthrough,
          children: [
            scopedChild,
            Positioned.fill(
              child: IgnorePointer(
                ignoring: true,
                child: AnimatedOpacity(
                  opacity: hovered ? 1.0 : 0.0,
                  duration: const Duration(milliseconds: 120),
                  curve: Curves.easeOutCubic,
                  child: hovered
                      ? Container(
                          key: widget.overlayKey,
                          color: colors.background.withValues(alpha: 0.76),
                          padding: widget.overlayPadding,
                          child: Container(
                            decoration: BoxDecoration(
                              color: colors.tintFill(colors.activeAccent),
                              borderRadius: radius,
                              border: Border.all(
                                color: colors.activeAccent,
                                width: 2,
                              ),
                            ),
                            child: Center(
                              child: ConstrainedBox(
                                constraints: const BoxConstraints(
                                  maxWidth: 280,
                                ),
                                child: Container(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 20,
                                    vertical: 16,
                                  ),
                                  decoration: BoxDecoration(
                                    color: colors.popover,
                                    borderRadius: AppRadii.radiusLg,
                                    border: Border.all(
                                      color: colors.activeAccent.withValues(
                                        alpha: 0.65,
                                      ),
                                    ),
                                    boxShadow: [
                                      BoxShadow(
                                        color: colors.ambientShadow,
                                        blurRadius: 16,
                                        offset: const Offset(0, 6),
                                      ),
                                    ],
                                  ),
                                  child: Column(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      Container(
                                        width: 40,
                                        height: 40,
                                        decoration: BoxDecoration(
                                          color: colors.tintFill(
                                            colors.activeAccent,
                                          ),
                                          shape: BoxShape.circle,
                                          border: Border.all(
                                            color: colors.activeAccent
                                                .withValues(alpha: 0.45),
                                          ),
                                        ),
                                        child: Icon(
                                          icon,
                                          size: 20,
                                          color: colors.activeAccent,
                                        ),
                                      ),
                                      const SizedBox(height: 10),
                                      Text(
                                        title,
                                        textAlign: TextAlign.center,
                                        style: TextStyle(
                                          fontSize: 13.5,
                                          fontWeight: FontWeight.w600,
                                          color: colors.foreground,
                                        ),
                                      ),
                                      const SizedBox(height: 4),
                                      Text(
                                        subtitle,
                                        textAlign: TextAlign.center,
                                        style: TextStyle(
                                          fontSize: 13.0,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          ),
                        )
                      : const SizedBox.shrink(),
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}
