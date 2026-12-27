import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_preview_launcher.dart';

class PhysicsSandboxView extends StatefulWidget {
  const PhysicsSandboxView({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient? client;
  final String projectId;

  @override
  State<PhysicsSandboxView> createState() => _PhysicsSandboxViewState();
}

class _PhysicsSandboxViewState extends State<PhysicsSandboxView> {
  final TextEditingController _physCtrl = TextEditingController(
    text: '{"id":"arena","ground_y":0.0,"bodies":[{"id":"crate","position":[0.0,4.0,0.0],"collider":{"type":"box","half_extents":[0.5,0.5,0.5]}}]}',
  );
  String? _result;
  String? _error;

  @override
  void initState() {
    super.initState();
    _physCtrl.addListener(_onChanged);
  }

  @override
  void dispose() {
    _physCtrl.removeListener(_onChanged);
    _physCtrl.dispose();
    super.dispose();
  }

  void _onChanged() {
    if (mounted) setState(() {});
  }

  Map<String, dynamic>? _parseJson(String raw) {
    try {
      final d = jsonDecode(raw);
      return d is Map<String, dynamic> ? d : null;
    } catch (_) {
      return null;
    }
  }

  Future<void> _simulate() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.simulatePhysics(
        widget.projectId,
        rawPhysics: _physCtrl.text,
        ticks: 120,
      );
      if (!mounted) return;
      setState(() {
        _result = res;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final spec = _parseJson(_physCtrl.text);
    final simResult = _result == null ? null : _parseJson(_result!);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Deterministic Physics (120 ticks)'),
            FilledButton(
              key: const Key('physics-simulate-btn'),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_simulate()),
              child: const Text('Simulate 120 Ticks'),
            ),
            if (widget.client != null)
              OutlinedButton.icon(
                key: const Key('physics-open-preview-btn'),
                onPressed: () => unawaited(
                  launchStudioPreview(
                    widget.client!,
                    widget.projectId,
                    kind: 'physics',
                  ),
                ),
                icon: const Icon(Icons.open_in_new, size: 14),
                label: const Text('Open 3D Preview'),
              ),
          ],
        ),
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        const SizedBox(height: 10),
        Expanded(
          child: Row(
            children: [
              Expanded(
                flex: 3,
                child: TextField(
                  controller: _physCtrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: const TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 12.5,
                  ),
                  decoration: const InputDecoration(
                    labelText: '.physics.json',
                    border: OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                flex: 2,
                child: Container(
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: CustomPaint(
                    key: const Key('physics-viewport-canvas'),
                    painter: _PhysicsCanvasPainter(
                      spec: spec,
                      simResult: simResult,
                      primary: colors.primary,
                      textColor: colors.foregroundStrong,
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
        if (_result != null) ...[
          const SizedBox(height: 8),
          SelectableText(
            _result!,
            style: const TextStyle(fontFamily: 'monospace', fontSize: 12.0),
          ),
        ],
      ],
    );
  }
}

class _PhysicsCanvasPainter extends CustomPainter {
  _PhysicsCanvasPainter({
    required this.spec,
    required this.simResult,
    required this.primary,
    required this.textColor,
  });

  final Map<String, dynamic>? spec;
  final Map<String, dynamic>? simResult;
  final Color primary;
  final Color textColor;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(
      Offset.zero & size,
      Paint()..color = const Color(0xFF0A0C11),
    );
    final groundY = (spec?['ground_y'] as num?)?.toDouble() ?? 0.0;
    const scale = 30.0;
    final ox = size.width * 0.5;
    final oy = size.height * 0.8;
    final gy = oy - groundY * scale;
    canvas.drawLine(
      Offset(0, gy),
      Offset(size.width, gy),
      Paint()
        ..color = const Color(0xFF3B475E)
        ..strokeWidth = 2,
    );

    final specBodies = (spec?['bodies'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .toList(growable: false);
    final stateById = <String, Map<String, dynamic>>{};
    for (final st
        in (simResult?['bodies'] as List<dynamic>? ?? const [])
            .whereType<Map<String, dynamic>>()) {
      final id = st['id']?.toString();
      if (id != null) stateById[id] = st;
    }

    for (final b in specBodies) {
      final id = b['id']?.toString() ?? 'body';
      final st = stateById[id];
      final pos =
          (st?['position'] ?? b['position']) as List<dynamic>? ??
          const [0, 0, 0];
      final px = (pos.isNotEmpty ? (pos[0] as num).toDouble() : 0.0);
      final py = (pos.length > 1 ? (pos[1] as num).toDouble() : 0.0);
      final resting =
          (st?['resting'] as bool?) ?? (b['is_static'] as bool? ?? false);
      final sx = ox + px * scale;
      final sy = oy - py * scale;
      final col = (b['collider'] as Map<String, dynamic>?) ?? const {};
      final type = col['type']?.toString() ?? 'box';
      final color = resting ? const Color(0xFF38C172) : primary;
      final fill = Paint()..color = color.withValues(alpha: 0.25);
      final stroke = Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.5;

      if (type == 'sphere') {
        final r = ((col['radius'] as num?)?.toDouble() ?? 0.5) * scale;
        canvas.drawCircle(Offset(sx, sy), r, fill);
        canvas.drawCircle(Offset(sx, sy), r, stroke);
      } else if (type == 'capsule') {
        final r = ((col['radius'] as num?)?.toDouble() ?? 0.3) * scale;
        final hh = ((col['half_height'] as num?)?.toDouble() ?? 0.5) * scale;
        final rr = RRect.fromRectAndRadius(
          Rect.fromCenter(
            center: Offset(sx, sy),
            width: r * 2,
            height: (hh + r) * 2,
          ),
          Radius.circular(r),
        );
        canvas.drawRRect(rr, fill);
        canvas.drawRRect(rr, stroke);
      } else {
        final he =
            col['half_extents'] as List<dynamic>? ?? const [0.5, 0.5, 0.5];
        final hw = (he.isNotEmpty ? (he[0] as num).toDouble() : 0.5) * scale;
        final hh = (he.length > 1 ? (he[1] as num).toDouble() : 0.5) * scale;
        final rect = Rect.fromCenter(
          center: Offset(sx, sy),
          width: hw * 2,
          height: hh * 2,
        );
        canvas.drawRect(rect, fill);
        canvas.drawRect(rect, stroke);
      }
      final tp = TextPainter(
        text: TextSpan(
          text: id,
          style: TextStyle(fontSize: 12.0, color: textColor),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset(sx + 6, sy - 6));
    }
  }

  @override
  bool shouldRepaint(covariant _PhysicsCanvasPainter oldDelegate) =>
      oldDelegate.spec != spec || oldDelegate.simResult != simResult;
}
