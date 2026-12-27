import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class BrandMark extends StatelessWidget {
  const BrandMark({super.key, this.size = 26, this.subtle = false});

  final double size;
  final bool subtle;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (subtle) {
      return SizedBox(
        width: size,
        height: size,
        child: CustomPaint(
          size: Size.square(size),
          painter: _BrandMarkPainter(
            color: colors.foreground.withValues(alpha: 0.24),
          ),
        ),
      );
    }
    final markSize = size * 0.62;

    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: colors.primary,
        borderRadius: AppRadii.radiusMd,
      ),
      alignment: Alignment.center,
      child: CustomPaint(
        size: Size.square(markSize),
        painter: _BrandMarkPainter(color: colors.primaryForeground),
      ),
    );
  }
}

class _BrandMarkPainter extends CustomPainter {
  const _BrandMarkPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final sx = size.width / 24.0;
    final sy = size.height / 24.0;
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.fill;

    canvas.drawRect(
      Rect.fromLTWH(5.0 * sx, 6.5 * sy, 2.6 * sx, 11.0 * sy),
      paint,
    );
    canvas.drawRect(
      Rect.fromLTWH(16.4 * sx, 6.5 * sy, 2.6 * sx, 11.0 * sy),
      paint,
    );
    canvas.drawRect(
      Rect.fromLTWH(7.6 * sx, 9.2 * sy, 2.6 * sx, 2.6 * sy),
      paint,
    );
    canvas.drawRect(
      Rect.fromLTWH(13.8 * sx, 9.2 * sy, 2.6 * sx, 2.6 * sy),
      paint,
    );
    canvas.drawRect(
      Rect.fromLTWH(10.2 * sx, 11.8 * sy, 3.6 * sx, 2.6 * sy),
      paint,
    );
  }

  @override
  bool shouldRepaint(covariant _BrandMarkPainter oldDelegate) {
    return oldDelegate.color != color;
  }
}
