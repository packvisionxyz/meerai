import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_ai_edit_dialog.dart';

class MotionEditorView extends StatefulWidget {
  const MotionEditorView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialReframe,
    this.onRequestAiEdit,
  });

  final StudioApiClient? client;
  final String projectId;
  final MotionReframeInfo? initialReframe;
  final void Function(String prompt, {String? roleId, String? contextLabel})?
  onRequestAiEdit;

  @override
  State<MotionEditorView> createState() => _MotionEditorViewState();
}

class _MotionEditorViewState extends State<MotionEditorView> {
  final TextEditingController _motionCtrl = TextEditingController(
    text: '{"id":"promo","width":1920,"height":1080,"fps":60,"layers":[{"id":"headline","label":"Title","x":1400,"y":200,"width":600,"height":120,"color_hex":"#5b9dff"}]}',
  );
  String _aspect = '9:16';
  String _smState = 'idle';
  double _timeMs = 0;
  MotionReframeInfo? _reframe;
  String? _error;

  @override
  void initState() {
    super.initState();
    _reframe = widget.initialReframe;
    _motionCtrl.addListener(_onChanged);
  }

  @override
  void dispose() {
    _motionCtrl.removeListener(_onChanged);
    _motionCtrl.dispose();
    super.dispose();
  }

  void _onChanged() {
    if (mounted) setState(() {});
  }

  Map<String, dynamic>? _parseComp() {
    try {
      final d = jsonDecode(_motionCtrl.text);
      return d is Map<String, dynamic> ? d : null;
    } catch (_) {
      return null;
    }
  }

  Future<void> _reframeComp() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.reframeMotion(
        widget.projectId,
        rawMotion: _motionCtrl.text,
        aspect: _aspect,
      );
      if (!mounted) return;
      setState(() {
        _reframe = res;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _stepSm() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final next = await client.stepDotLottie(
        widget.projectId,
        rawSm: '{"id":"sm","initial_state":"idle","transitions":[{"from":"idle","to":"play","event":"tap"},{"from":"play","to":"idle","event":"tap"}]}',
        currentState: _smState,
        event: 'tap',
      );
      if (!mounted) return;
      setState(() => _smState = next);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final r = _reframe;
    final comp = _parseComp();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Motion Canvas (MIT) & dotLottie v2'),
            SizedBox(
              width: 96,
              child: Select<String>(
                dense: true,
                value: _aspect,
                options: const [
                  SelectOption(value: '16:9', label: '16:9'),
                  SelectOption(value: '9:16', label: '9:16'),
                  SelectOption(value: '1:1', label: '1:1'),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _aspect = v);
                },
              ),
            ),
            FilledButton(
              key: const Key('motion-reframe-btn'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_reframeComp()),
              child: const Text('Reframe'),
            ),
            OutlinedButton(
              key: const Key('motion-dotlottie-step-btn'),
              style: AppButtonStyles.compactOutlined(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_stepSm()),
              child: Text('dotLottie Step ($_smState)'),
            ),
            if (widget.onRequestAiEdit != null)
              OutlinedButton.icon(
                key: const Key('motion-editor-ai-edit-btn'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () async {
                  final instruction = await showStudioAiEditDialog(
                    context,
                    title: 'Generate / Edit Motion with AI',
                    hintText: 'Describe keyframes, easing curves, or aspect reframing…',
                    roleId: 'motion-designer',
                    targetPath: 'assets/motion/',
                  );
                  if (instruction != null && mounted) {
                    widget.onRequestAiEdit!(
                      instruction,
                      roleId: 'motion-designer',
                      contextLabel: 'Motion Graphics',
                    );
                  }
                },
                icon: const Icon(Icons.auto_awesome_outlined, size: 14),
                label: const Text('Edit with AI'),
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
                  controller: _motionCtrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: const TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 12.5,
                  ),
                  decoration: const InputDecoration(
                    labelText: '.motion.json',
                    border: OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                flex: 2,
                child: Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      if (r != null) ...[
                        Text(
                          'Target: ${r.targetWidth.round()}x${r.targetHeight.round()}',
                          style: TextStyle(
                            fontSize: 13.0,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                        const SizedBox(height: 4),
                        if (r.clippedIds.isNotEmpty)
                          Text(
                            'Clipped safe-area elements: ${r.clippedIds.join(', ')}',
                            style: TextStyle(
                              fontSize: 12.5,
                              color: colors.destructive,
                            ),
                          )
                        else
                          const StatusBadge(
                            label: 'All layers inside safe area',
                          ),
                        const SizedBox(height: 8),
                      ] else ...[
                        Text(
                          'Reframe to check safe-area clipping across 16:9, 9:16, and 1:1.',
                          style: TextStyle(
                            fontSize: 12.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                        const SizedBox(height: 8),
                      ],
                      Expanded(
                        child: CustomPaint(
                          key: const Key('motion-stage-preview'),
                          painter: _MotionStagePainter(
                            comp: comp,
                            aspect: _aspect,
                            timeMs: _timeMs,
                            primary: colors.primary,
                            textColor: colors.foregroundStrong,
                          ),
                        ),
                      ),
                      Row(
                        children: [
                          Text(
                            '${(_timeMs / 1000).toStringAsFixed(2)}s',
                            style: TextStyle(
                              fontFamily: 'monospace',
                              fontSize: 12.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                          Expanded(
                            child: Slider(
                              value: _timeMs,
                              min: 0,
                              max: 3000,
                              onChanged: (v) => setState(() => _timeMs = v),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _MotionStagePainter extends CustomPainter {
  _MotionStagePainter({
    required this.comp,
    required this.aspect,
    required this.timeMs,
    required this.primary,
    required this.textColor,
  });

  final Map<String, dynamic>? comp;
  final String aspect;
  final double timeMs;
  final Color primary;
  final Color textColor;

  @override
  void paint(Canvas canvas, Size size) {
    final (tw, th) = switch (aspect) {
      '9:16' => (1080.0, 1920.0),
      '1:1' => (1080.0, 1080.0),
      _ => (1920.0, 1080.0),
    };
    final scale = (size.width / tw).clamp(0.0, size.height / th);
    final rw = tw * scale;
    final rh = th * scale;
    final ox = (size.width - rw) / 2;
    final oy = (size.height - rh) / 2;
    final stageRect = Rect.fromLTWH(ox, oy, rw, rh);
    canvas.drawRect(stageRect, Paint()..color = const Color(0xFF0C0E13));
    canvas.drawRect(
      stageRect,
      Paint()
        ..color = primary.withValues(alpha: 0.4)
        ..style = PaintingStyle.stroke,
    );
    final safeRect = Rect.fromLTWH(
      ox + rw * 0.05,
      oy + rh * 0.05,
      rw * 0.9,
      rh * 0.9,
    );
    canvas.drawRect(
      safeRect,
      Paint()
        ..color = const Color(0xFFF59E0B).withValues(alpha: 0.65)
        ..style = PaintingStyle.stroke,
    );

    final cw = ((comp?['width'] as num?)?.toDouble() ?? tw).clamp(1.0, 8192.0);
    final ch = ((comp?['height'] as num?)?.toDouble() ?? th).clamp(1.0, 8192.0);
    final sx = tw / cw;
    final sy = th / ch;
    final layers = (comp?['layers'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>();
    for (final layer in layers) {
      final start = (layer['start_ms'] as num?)?.toDouble() ?? 0.0;
      final dur = (layer['duration_ms'] as num?)?.toDouble() ?? 0.0;
      if (timeMs < start || (dur > 0 && timeMs > start + dur)) continue;
      final lx = ((layer['x'] as num?)?.toDouble() ?? 0.0) * sx;
      final ly = ((layer['y'] as num?)?.toDouble() ?? 0.0) * sy;
      final lw = ((layer['width'] as num?)?.toDouble() ?? 200.0);
      final lh = ((layer['height'] as num?)?.toDouble() ?? 80.0);
      final rect = Rect.fromLTWH(
        ox + lx * scale,
        oy + ly * scale,
        lw * scale,
        lh * scale,
      );
      final clipped =
          rect.left < safeRect.left ||
          rect.top < safeRect.top ||
          rect.right > safeRect.right ||
          rect.bottom > safeRect.bottom;
      final stroke = clipped ? const Color(0xFFEF4444) : primary;
      canvas.drawRect(rect, Paint()..color = stroke.withValues(alpha: 0.25));
      canvas.drawRect(
        rect,
        Paint()
          ..color = stroke
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.5,
      );
      final label = layer['label']?.toString() ?? layer['id']?.toString() ?? '';
      if (label.isNotEmpty) {
        final tp = TextPainter(
          text: TextSpan(
            text: label,
            style: TextStyle(fontSize: 12.0, color: textColor),
          ),
          textDirection: TextDirection.ltr,
          maxLines: 1,
          ellipsis: '…',
        )..layout(maxWidth: (rect.width - 4).clamp(1.0, 200.0));
        tp.paint(canvas, Offset(rect.left + 3, rect.top + 2));
      }
    }
  }

  @override
  bool shouldRepaint(covariant _MotionStagePainter oldDelegate) =>
      oldDelegate.comp != comp ||
      oldDelegate.aspect != aspect ||
      oldDelegate.timeMs != timeMs;
}
