import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_preview_launcher.dart';

class SpineEditorView extends StatefulWidget {
  const SpineEditorView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialContent,
    this.filePath,
    this.onContentChanged,
    this.showRawEditor = true,
  });

  final StudioApiClient? client;
  final String projectId;
  final String? initialContent;
  final String? filePath;
  final ValueChanged<String>? onContentChanged;
  final bool showRawEditor;

  @override
  State<SpineEditorView> createState() => _SpineEditorViewState();
}

class _SpineEditorViewState extends State<SpineEditorView> {
  static const String _defaultSample =
      '{"version":"4.2","bones":[{"name":"root","x":0,"y":0,"length":18},{"name":"arm","parent":"root","x":18,"y":0,"length":22,"rotation":25}],"path":[],"physics":[],"clipping":[],"animations":{"idle":{"bones":{"arm":{"rotate":[{"time":0,"value":0},{"time":1,"value":30},{"time":2,"value":0}]}}}}}';
  late final TextEditingController _skelCtrl;
  bool _suppressNotify = false;
  double _timeS = 0.0;
  String? _selectedAnim;
  List<Map<String, dynamic>> _evaluatedBones = const [];
  String? _summary;
  String? _error;

  @override
  void initState() {
    super.initState();
    _skelCtrl = TextEditingController(
      text: widget.initialContent ?? _defaultSample,
    );
    _skelCtrl.addListener(_onChanged);
  }

  @override
  void didUpdateWidget(covariant SpineEditorView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final incoming = widget.initialContent;
    if (incoming != null &&
        incoming != oldWidget.initialContent &&
        incoming != _skelCtrl.text) {
      _suppressNotify = true;
      _skelCtrl.text = incoming;
      _suppressNotify = false;
      _evaluatedBones = const [];
      _summary = null;
      _error = null;
    }
  }

  @override
  void dispose() {
    _skelCtrl.removeListener(_onChanged);
    _skelCtrl.dispose();
    super.dispose();
  }

  void _onChanged() {
    if (!_suppressNotify) {
      widget.onContentChanged?.call(_skelCtrl.text);
    }
    if (mounted) setState(() {});
  }

  Map<String, dynamic>? _parseSkel() {
    try {
      final d = jsonDecode(_skelCtrl.text);
      return d is Map<String, dynamic> ? d : null;
    } catch (_) {
      return null;
    }
  }

  Future<void> _eval() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.evaluateSpinePose(
        widget.projectId,
        rawSpine: _skelCtrl.text,
        animation: _selectedAnim,
        timeS: _timeS,
      );
      if (!mounted) return;
      final bones = (res['bones'] as List<dynamic>? ?? const [])
          .whereType<Map<String, dynamic>>()
          .toList(growable: false);
      setState(() {
        _evaluatedBones = bones;
        _summary =
            '${res['licenseNotice']} (bones: ${res['boneCount']}, ik: ${res['ikConstraintsEvaluated'] ?? 0}, path: ${res['pathConstraintsEvaluated']}, physics: ${res['physicsConstraintsEvaluated']})';
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final skel = _parseSkel();
    final animMap = skel?['animations'];
    final animNames = animMap is Map
        ? animMap.keys.map((k) => k.toString()).toList()
        : const <String>[];
    final activeAnim = animNames.contains(_selectedAnim)
        ? _selectedAnim
        : (animNames.isNotEmpty ? animNames.first : null);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Clean-room Apache-2.0 Spine 4.2 (8a/8b)'),
            if (animNames.isNotEmpty)
              SizedBox(
                width: 140,
                child: Select<String>(
                  dense: true,
                  value: activeAnim ?? '',
                  options: [
                    for (final a in animNames) SelectOption(value: a, label: a),
                  ],
                  onChanged: (v) => setState(() => _selectedAnim = v),
                ),
              ),
            SizedBox(
              width: 140,
              child: Slider(
                value: _timeS,
                min: 0,
                max: 2,
                onChanged: (v) => setState(() => _timeS = v),
              ),
            ),
            FilledButton(
              key: const Key('spine-eval-btn'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_eval()),
              child: const Text('Evaluate Pose'),
            ),
            if (widget.client != null)
              OutlinedButton.icon(
                key: const Key('spine-open-preview-btn'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () => unawaited(
                  launchStudioPreview(
                    widget.client!,
                    widget.projectId,
                    kind: 'model2d',
                  ),
                ),
                icon: const Icon(Icons.open_in_new, size: 14),
                label: const Text('Open Preview'),
              ),
          ],
        ),
        const SizedBox(height: 6),
        Text(
          'Contains zero Esoteric Software Spine Runtime code. Supports FK, animation timelines, 2-bone IK, and lossless Path/Physics/Clipping blocks.',
          style: TextStyle(fontSize: 12.0, color: colors.mutedForeground),
        ),
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        const SizedBox(height: 10),
        Expanded(
          child: widget.showRawEditor
              ? Row(
                  children: [
                    Expanded(
                      flex: 3,
                      child: TextField(
                        controller: _skelCtrl,
                        maxLines: null,
                        expands: true,
                        textAlignVertical: TextAlignVertical.top,
                        style: const TextStyle(
                          fontFamily: 'monospace',
                          fontSize: 12.5,
                        ),
                        decoration: InputDecoration(
                          labelText: widget.filePath ?? '.spine.json',
                          border: const OutlineInputBorder(),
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
                          key: const Key('spine-bone-canvas'),
                          painter: _SpineBonePainter(
                            skel: skel,
                            evaluatedBones: _evaluatedBones,
                            primary: colors.primary,
                            textColor: colors.foregroundStrong,
                            backgroundColor: colors.background,
                            gridColor: colors.border,
                          ),
                        ),
                      ),
                    ),
                  ],
                )
              : Container(
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: CustomPaint(
                    key: const Key('spine-bone-canvas'),
                    painter: _SpineBonePainter(
                      skel: skel,
                      evaluatedBones: _evaluatedBones,
                      primary: colors.primary,
                      textColor: colors.foregroundStrong,
                      backgroundColor: colors.background,
                      gridColor: colors.border,
                    ),
                  ),
                ),
        ),
        if (_summary != null) ...[
          const SizedBox(height: 8),
          Text(
            _summary!,
            style: TextStyle(fontSize: 13.0, color: colors.foregroundStrong),
          ),
        ],
      ],
    );
  }
}

class _SpineBonePainter extends CustomPainter {
  _SpineBonePainter({
    required this.skel,
    required this.evaluatedBones,
    required this.primary,
    required this.textColor,
    required this.backgroundColor,
    required this.gridColor,
  });

  final Map<String, dynamic>? skel;
  final List<Map<String, dynamic>> evaluatedBones;
  final Color primary;
  final Color textColor;
  final Color backgroundColor;
  final Color gridColor;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = backgroundColor);
    final ox = size.width * 0.5;
    final oy = size.height * 0.65;
    const scale = 3.0;
    final gridPaint = Paint()..color = gridColor;
    canvas.drawLine(Offset(0, oy), Offset(size.width, oy), gridPaint);
    canvas.drawLine(Offset(ox, 0), Offset(ox, size.height), gridPaint);

    final boneDefs = (skel?['bones'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .toList(growable: false);
    final world = <String, (double, double, double, double)>{};
    if (evaluatedBones.isNotEmpty) {
      for (final b in boneDefs) {
        final name = b['name']?.toString() ?? '';
        final match = evaluatedBones
            .where((e) => e['name'] == name)
            .firstOrNull;
        if (match == null) continue;
        world[name] = (
          (match['worldX'] as num?)?.toDouble() ?? 0.0,
          (match['worldY'] as num?)?.toDouble() ?? 0.0,
          ((match['worldRotation'] as num?)?.toDouble() ?? 0.0) *
              math.pi /
              180.0,
          (b['length'] as num?)?.toDouble() ?? 18.0,
        );
      }
    } else {
      for (final b in boneDefs) {
        final name = b['name']?.toString() ?? '';
        final parent = b['parent']?.toString();
        final bx = (b['x'] as num?)?.toDouble() ?? 0.0;
        final by = (b['y'] as num?)?.toDouble() ?? 0.0;
        final rot =
            ((b['rotation'] as num?)?.toDouble() ?? 0.0) * math.pi / 180.0;
        final len = (b['length'] as num?)?.toDouble() ?? 18.0;
        final p = parent == null ? null : world[parent];
        if (p == null) {
          world[name] = (bx, by, rot, len);
        } else {
          final c = math.cos(p.$3);
          final s = math.sin(p.$3);
          world[name] = (
            p.$1 + bx * c - by * s,
            p.$2 + bx * s + by * c,
            p.$3 + rot,
            len,
          );
        }
      }
    }

    for (final entry in world.entries) {
      final p = entry.value;
      final sx = ox + p.$1 * scale;
      final sy = oy - p.$2 * scale;
      final ex = sx + math.cos(p.$3) * p.$4 * scale;
      final ey = sy - math.sin(p.$3) * p.$4 * scale;
      canvas.drawLine(
        Offset(sx, sy),
        Offset(ex, ey),
        Paint()
          ..color = primary
          ..strokeWidth = 3
          ..strokeCap = StrokeCap.round,
      );
      canvas.drawCircle(
        Offset(sx, sy),
        3.5,
        Paint()..color = const Color(0xFFFBBF24),
      );
      final tp = TextPainter(
        text: TextSpan(
          text: entry.key,
          style: TextStyle(fontSize: 12.0, color: textColor),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset(sx + 5, sy - 12));
    }
  }

  @override
  bool shouldRepaint(covariant _SpineBonePainter oldDelegate) =>
      oldDelegate.skel != skel ||
      oldDelegate.evaluatedBones != evaluatedBones ||
      oldDelegate.backgroundColor != backgroundColor ||
      oldDelegate.gridColor != gridColor ||
      oldDelegate.textColor != textColor;
}
