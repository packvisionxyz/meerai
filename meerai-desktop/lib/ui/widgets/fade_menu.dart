import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class MenuResult<T> {
  const MenuResult(this.value);

  final T value;
}

Rect? anchorRectForContext(BuildContext context) {
  final renderObject = context.findRenderObject();
  if (renderObject is! RenderBox ||
      !renderObject.attached ||
      !renderObject.hasSize) {
    return null;
  }
  final overlay = Overlay.maybeOf(context, rootOverlay: true);
  final overlayBox = overlay?.context.findRenderObject();
  final ancestor = overlayBox is RenderBox && overlayBox.attached
      ? overlayBox
      : null;
  final topLeft = renderObject.localToGlobal(Offset.zero, ancestor: ancestor);
  return topLeft & renderObject.size;
}

Rect anchorRectForGlobalPosition(BuildContext context, Offset globalPosition) {
  final overlay = Overlay.maybeOf(context, rootOverlay: true);
  final overlayBox = overlay?.context.findRenderObject();
  if (overlayBox is RenderBox && overlayBox.attached) {
    final local = overlayBox.globalToLocal(globalPosition);
    return Rect.fromLTWH(local.dx, local.dy, 0, 0);
  }
  return Rect.fromLTWH(globalPosition.dx, globalPosition.dy, 0, 0);
}

Future<MenuResult<T>?> showFadeMenu<T>({
  required BuildContext context,
  required Rect anchorRect,
  required WidgetBuilder builder,
  Offset offset = const Offset(0, 6),
  double? minWidth,
  double? maxWidth,
  double? fixedWidth,
  double maxHeight = 320,
}) {
  return Navigator.of(context, rootNavigator: true).push<MenuResult<T>>(
    _FadeMenuRoute<T>(
      anchorRect: anchorRect,
      builder: builder,
      offset: offset,
      minWidth: minWidth,
      maxWidth: maxWidth,
      fixedWidth: fixedWidth,
      maxHeight: maxHeight,
      capturedThemes: InheritedTheme.capture(
        from: context,
        to: Navigator.of(context, rootNavigator: true).context,
      ),
    ),
  );
}

class _FadeMenuRoute<T> extends PopupRoute<MenuResult<T>> {
  _FadeMenuRoute({
    required this.anchorRect,
    required this.builder,
    required this.offset,
    required this.minWidth,
    required this.maxWidth,
    required this.fixedWidth,
    required this.maxHeight,
    required this.capturedThemes,
  });

  final Rect anchorRect;
  final WidgetBuilder builder;
  final Offset offset;
  final double? minWidth;
  final double? maxWidth;
  final double? fixedWidth;
  final double maxHeight;
  final CapturedThemes capturedThemes;

  @override
  Duration get transitionDuration => const Duration(milliseconds: 110);

  @override
  Duration get reverseTransitionDuration => const Duration(milliseconds: 85);

  @override
  bool get barrierDismissible => true;

  @override
  Color? get barrierColor => Colors.transparent;

  @override
  String? get barrierLabel => 'Dismiss menu';

  @override
  Widget buildPage(
    BuildContext context,
    Animation<double> animation,
    Animation<double> secondaryAnimation,
  ) {
    final colors = AppColors.of(context);
    final safeMinWidth = fixedWidth ?? minWidth ?? 0.0;
    final safeMaxWidth = fixedWidth ?? maxWidth ?? double.infinity;

    final scrollView = SingleChildScrollView(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Builder(builder: builder),
    );

    final menuCard = Material(
      color: Colors.transparent,
      child: Container(
        constraints: BoxConstraints(
          minWidth: safeMinWidth,
          maxWidth: safeMaxWidth,
          maxHeight: maxHeight,
        ),
        decoration: BoxDecoration(
          color: colors.popover,
          borderRadius: AppRadii.radiusLg,
          border: Border.all(color: colors.modalEdge),
          boxShadow: [
            BoxShadow(
              blurRadius: 18,
              offset: const Offset(0, 6),
              color: colors.ambientShadow,
            ),
          ],
        ),
        clipBehavior: Clip.antiAlias,
        child: fixedWidth != null
            ? scrollView
            : IntrinsicWidth(child: scrollView),
      ),
    );

    return capturedThemes.wrap(
      SafeArea(
        child: CustomSingleChildLayout(
          delegate: _MenuPositionDelegate(
            anchorRect: anchorRect,
            offset: offset,
            maxHeight: maxHeight,
          ),
          child: menuCard,
        ),
      ),
    );
  }

  @override
  Widget buildTransitions(
    BuildContext context,
    Animation<double> animation,
    Animation<double> secondaryAnimation,
    Widget child,
  ) {
    final curved = CurvedAnimation(
      parent: animation,
      curve: Curves.easeOutCubic,
      reverseCurve: Curves.easeInCubic,
    );
    return FadeTransition(opacity: curved, child: child);
  }
}

class _MenuPositionDelegate extends SingleChildLayoutDelegate {
  const _MenuPositionDelegate({
    required this.anchorRect,
    required this.offset,
    required this.maxHeight,
  });

  final Rect anchorRect;
  final Offset offset;
  final double maxHeight;

  static const double _viewportMargin = 8.0;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) {
    final maxW = (constraints.maxWidth - _viewportMargin * 2).clamp(
      0.0,
      constraints.maxWidth,
    );
    final maxH = (constraints.maxHeight - _viewportMargin * 2).clamp(
      0.0,
      maxHeight,
    );
    return BoxConstraints(maxWidth: maxW, maxHeight: maxH);
  }

  @override
  Offset getPositionForChild(Size size, Size childSize) {
    var x = anchorRect.left + offset.dx;
    if (x + childSize.width > size.width - _viewportMargin) {
      x = anchorRect.right - childSize.width - offset.dx;
    }
    x = x.clamp(
      _viewportMargin,
      (size.width - childSize.width - _viewportMargin).clamp(
        _viewportMargin,
        double.infinity,
      ),
    );

    final belowY = anchorRect.bottom + offset.dy;
    final fitsBelow =
        belowY + childSize.height <= size.height - _viewportMargin;
    var y = fitsBelow
        ? belowY
        : (anchorRect.top - childSize.height - offset.dy);
    y = y.clamp(
      _viewportMargin,
      (size.height - childSize.height - _viewportMargin).clamp(
        _viewportMargin,
        double.infinity,
      ),
    );

    return Offset(x, y);
  }

  @override
  bool shouldRelayout(covariant _MenuPositionDelegate oldDelegate) {
    return anchorRect != oldDelegate.anchorRect ||
        offset != oldDelegate.offset ||
        maxHeight != oldDelegate.maxHeight;
  }
}
