import 'package:material_ui/material_ui.dart';

class SidebarIcon extends StatelessWidget {
  const SidebarIcon({
    super.key,
    this.size = 16,
    this.color,
    this.active = false,
  });

  final double size;
  final Color? color;
  final bool active;

  @override
  Widget build(BuildContext context) {
    final c = color ?? IconTheme.of(context).color ?? Colors.grey;
    return SizedBox.square(
      dimension: size,
      child: CustomPaint(
        painter: _PaneIconPainter(color: c, right: false, active: active),
      ),
    );
  }
}

class InspectorIcon extends StatelessWidget {
  const InspectorIcon({
    super.key,
    this.size = 16,
    this.color,
    this.active = false,
  });

  final double size;
  final Color? color;
  final bool active;

  @override
  Widget build(BuildContext context) {
    final c = color ?? IconTheme.of(context).color ?? Colors.grey;
    return SizedBox.square(
      dimension: size,
      child: CustomPaint(
        painter: _PaneIconPainter(color: c, right: true, active: active),
      ),
    );
  }
}

class _PaneIconPainter extends CustomPainter {
  const _PaneIconPainter({
    required this.color,
    required this.right,
    required this.active,
  });

  final Color color;
  final bool right;
  final bool active;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final outer = RRect.fromRectAndRadius(
      Rect.fromLTWH(w * 0.08, h * 0.14, w * 0.84, h * 0.72),
      Radius.circular(w * 0.18),
    );
    final splitX = right ? w * 0.64 : w * 0.36;

    if (active) {
      final fillRect = right
          ? Rect.fromLTWH(splitX, h * 0.14, w * 0.28, h * 0.72)
          : Rect.fromLTWH(w * 0.08, h * 0.14, w * 0.28, h * 0.72);
      canvas.save();
      canvas.clipRRect(outer);
      canvas.drawRect(
        fillRect,
        Paint()
          ..color = color.withValues(alpha: 0.22)
          ..style = PaintingStyle.fill,
      );
      canvas.restore();
    }

    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.35
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawRRect(outer, stroke);
    canvas.drawLine(
      Offset(splitX, h * 0.14),
      Offset(splitX, h * 0.86),
      stroke,
    );
  }

  @override
  bool shouldRepaint(covariant _PaneIconPainter oldDelegate) {
    return oldDelegate.color != color ||
        oldDelegate.right != right ||
        oldDelegate.active != active;
  }
}

class FolderIcon extends StatelessWidget {
  const FolderIcon({super.key, this.size = 14.5, this.color});

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final c = color ?? IconTheme.of(context).color ?? Colors.grey;
    return SizedBox.square(
      dimension: size,
      child: CustomPaint(painter: _FolderIconPainter(color: c)),
    );
  }
}

class _FolderIconPainter extends CustomPainter {
  const _FolderIconPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final path = Path()
      ..moveTo(w * 0.10, h * 0.30)
      ..quadraticBezierTo(w * 0.10, h * 0.20, w * 0.20, h * 0.20)
      ..lineTo(w * 0.39, h * 0.20)
      ..lineTo(w * 0.48, h * 0.32)
      ..lineTo(w * 0.80, h * 0.32)
      ..quadraticBezierTo(w * 0.90, h * 0.32, w * 0.90, h * 0.42)
      ..lineTo(w * 0.90, h * 0.72)
      ..quadraticBezierTo(w * 0.90, h * 0.82, w * 0.80, h * 0.82)
      ..lineTo(w * 0.20, h * 0.82)
      ..quadraticBezierTo(w * 0.10, h * 0.82, w * 0.10, h * 0.72)
      ..close();

    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.3
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(path, stroke);
  }

  @override
  bool shouldRepaint(covariant _FolderIconPainter oldDelegate) {
    return oldDelegate.color != color;
  }
}

class BranchIcon extends StatelessWidget {
  const BranchIcon({super.key, this.size = 13.5, this.color});

  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final c = color ?? IconTheme.of(context).color ?? Colors.grey;
    return SizedBox.square(
      dimension: size,
      child: CustomPaint(painter: _BranchIconPainter(color: c)),
    );
  }
}

class _BranchIconPainter extends CustomPainter {
  const _BranchIconPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.3
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final r = w * 0.125;
    canvas.drawCircle(Offset(w * 0.28, h * 0.24), r, stroke);
    canvas.drawCircle(Offset(w * 0.28, h * 0.76), r, stroke);
    canvas.drawCircle(Offset(w * 0.74, h * 0.30), r, stroke);
    canvas.drawLine(
      Offset(w * 0.28, h * 0.24 + r),
      Offset(w * 0.28, h * 0.76 - r),
      stroke,
    );
    final curve = Path()
      ..moveTo(w * 0.74, h * 0.30 + r)
      ..cubicTo(
        w * 0.74,
        h * 0.62,
        w * 0.28,
        h * 0.44,
        w * 0.28,
        h * 0.76 - r,
      );
    canvas.drawPath(curve, stroke);
  }

  @override
  bool shouldRepaint(covariant _BranchIconPainter oldDelegate) {
    return oldDelegate.color != color;
  }
}

enum ChevronDirection { right, down, left, up }

class ChevronIcon extends StatelessWidget {
  const ChevronIcon({
    super.key,
    this.direction = ChevronDirection.right,
    this.size = 13,
    this.color,
    this.strokeWidth = 1.45,
    this.opticalOffsetY = 0.75,
  });

  const ChevronIcon.disclosure({
    super.key,
    required bool expanded,
    this.size = 13,
    this.color,
    this.strokeWidth = 1.45,
    this.opticalOffsetY = 0.75,
  }) : direction = expanded ? ChevronDirection.down : ChevronDirection.right;

  final ChevronDirection direction;
  final double size;
  final Color? color;
  final double strokeWidth;
  final double opticalOffsetY;

  @override
  Widget build(BuildContext context) {
    final c = color ?? IconTheme.of(context).color ?? Colors.grey;
    return SizedBox.square(
      dimension: size,
      child: CustomPaint(
        painter: _ChevronIconPainter(
          direction: direction,
          color: c,
          strokeWidth: strokeWidth,
          opticalOffsetY: opticalOffsetY,
        ),
      ),
    );
  }
}

class _ChevronIconPainter extends CustomPainter {
  const _ChevronIconPainter({
    required this.direction,
    required this.color,
    required this.strokeWidth,
    required this.opticalOffsetY,
  });

  final ChevronDirection direction;
  final Color color;
  final double strokeWidth;
  final double opticalOffsetY;

  @override
  void paint(Canvas canvas, Size size) {
    final cx = size.width / 2;
    final cy = size.height / 2 + opticalOffsetY;
    final short = size.width * 0.12;
    final long = size.height * 0.24;

    final path = Path();
    switch (direction) {
      case ChevronDirection.right:
        path
          ..moveTo(cx - short, cy - long)
          ..lineTo(cx + short, cy)
          ..lineTo(cx - short, cy + long);
      case ChevronDirection.left:
        path
          ..moveTo(cx + short, cy - long)
          ..lineTo(cx - short, cy)
          ..lineTo(cx + short, cy + long);
      case ChevronDirection.down:
        path
          ..moveTo(cx - long, cy - short)
          ..lineTo(cx, cy + short)
          ..lineTo(cx + long, cy - short);
      case ChevronDirection.up:
        path
          ..moveTo(cx - long, cy + short)
          ..lineTo(cx, cy - short)
          ..lineTo(cx + long, cy + short);
    }

    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    canvas.drawPath(path, stroke);
  }

  @override
  bool shouldRepaint(covariant _ChevronIconPainter oldDelegate) {
    return oldDelegate.direction != direction ||
        oldDelegate.color != color ||
        oldDelegate.strokeWidth != strokeWidth ||
        oldDelegate.opticalOffsetY != opticalOffsetY;
  }
}
