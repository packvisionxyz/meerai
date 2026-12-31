import 'package:material_ui/material_ui.dart';

class AppSpinner extends StatelessWidget {
  const AppSpinner({
    super.key,
    this.size = 16,
    this.strokeWidth = 2.0,
    this.color,
  }) : _centered = false;

  const AppSpinner.button({
    super.key,
    this.size = 12,
    this.strokeWidth = 1.5,
    this.color,
  }) : _centered = false;

  const AppSpinner.centered({
    super.key,
    this.size = 24,
    this.strokeWidth = 2.0,
    this.color,
  }) : _centered = true;

  final double size;
  final double strokeWidth;
  final Color? color;
  final bool _centered;

  @override
  Widget build(BuildContext context) {
    final indicator = SizedBox(
      width: size,
      height: size,
      child: CircularProgressIndicator(
        strokeWidth: strokeWidth,
        valueColor: color != null
            ? AlwaysStoppedAnimation<Color>(color!)
            : null,
      ),
    );
    return _centered ? Center(child: indicator) : indicator;
  }
}
