import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class VideoNleView extends StatefulWidget {
  const VideoNleView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialPlan,
    this.initialContent,
    this.filePath,
    this.onContentChanged,
    this.showRawEditor = true,
  });

  final StudioApiClient? client;
  final String projectId;
  final TimelineRenderPlanInfo? initialPlan;
  final String? initialContent;
  final String? filePath;
  final ValueChanged<String>? onContentChanged;
  final bool showRawEditor;

  @override
  State<VideoNleView> createState() => _VideoNleViewState();
}

class _VideoNleViewState extends State<VideoNleView> {
  static const _defaultTimeline =
      '{"id":"launch_trailer","fps":30,"duration_ms":5000,"tracks":[{"id":"v1","kind":"video","name":"Main","clips":[{"id":"intro","asset_rel_path":"assets/video/intro.mp4","start_ms":0,"duration_ms":2500},{"id":"outro","asset_rel_path":"assets/video/outro.mp4","start_ms":2500,"duration_ms":2500,"transition_in":"cross_dissolve"}]}]}';
  late final TextEditingController _tlCtrl;
  final TextEditingController _srtCtrl = TextEditingController(
    text: '1\n00:00:00,500 --> 00:00:02,500\nHost: Welcome to Studio!\n',
  );
  String _output = '';
  double _playheadMs = 0;
  bool _rendering = false;
  bool _syncing = false;
  TimelineRenderPlanInfo? _plan;
  String? _error;

  @override
  void initState() {
    super.initState();
    _tlCtrl = TextEditingController(
      text: widget.initialContent ?? _defaultTimeline,
    );
    _plan = widget.initialPlan;
    _tlCtrl.addListener(_onChanged);
  }

  @override
  void didUpdateWidget(covariant VideoNleView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final next = widget.initialContent;
    if (next != null && next != _tlCtrl.text) {
      _syncing = true;
      _tlCtrl.text = next;
      _syncing = false;
    }
  }

  @override
  void dispose() {
    _tlCtrl.removeListener(_onChanged);
    _tlCtrl.dispose();
    _srtCtrl.dispose();
    super.dispose();
  }

  void _onChanged() {
    if (!_syncing) widget.onContentChanged?.call(_tlCtrl.text);
    if (mounted) setState(() {});
  }

  Map<String, dynamic>? _parseTimeline() {
    try {
      final d = jsonDecode(_tlCtrl.text);
      return d is Map<String, dynamic> ? d : null;
    } catch (_) {
      return null;
    }
  }

  Future<void> _exportOtio() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final otio = await client.exportTimelineOtio(
        widget.projectId,
        rawTimeline: _tlCtrl.text,
      );
      if (!mounted) return;
      setState(() {
        _output = otio;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _checkRender({bool execute = false}) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _rendering = execute;
      _error = null;
    });
    try {
      final plan = await client.planTimelineRender(
        widget.projectId,
        rawTimeline: _tlCtrl.text,
        execute: execute,
      );
      if (!mounted) return;
      setState(() {
        _plan = plan;
        _output = plan.commandArgs.join(' ');
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _rendering = false);
    }
  }

  Future<void> _convertSubs(String fmt) async {
    final client = widget.client;
    if (client == null) return;
    try {
      final out = await client.convertSubtitles(
        widget.projectId,
        rawSrt: _srtCtrl.text,
        format: fmt,
      );
      if (!mounted) return;
      setState(() {
        _output = out;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final plan = _plan;
    final doc = _parseTimeline();
    final durMs = ((doc?['duration_ms'] as num?)?.toDouble() ?? 5000.0).clamp(
      100.0,
      3600000.0,
    );
    final fps = ((doc?['fps'] as num?)?.toDouble() ?? 30.0).clamp(1.0, 240.0);
    final clampedHead = _playheadMs.clamp(0.0, durMs);
    final frame = ((clampedHead / 1000.0) * fps).floor();
    final tracks = (doc?['tracks'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .toList(growable: false);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(
              label: 'Zero GPL Linking (.otio / opt-in ffmpeg)',
            ),
            FilledButton.tonal(
              key: const Key('video-export-otio-btn'),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_exportOtio()),
              child: const Text('Export .otio'),
            ),
            FilledButton(
              key: const Key('video-render-plan-btn'),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_checkRender()),
              child: const Text('Render Plan'),
            ),
            if (plan?.ffmpegAvailable == true)
              FilledButton.icon(
                key: const Key('video-execute-render-btn'),
                onPressed: widget.client == null || _rendering
                    ? null
                    : () => unawaited(_checkRender(execute: true)),
                icon: const Icon(Icons.movie_creation_outlined, size: 14),
                label: Text(_rendering ? 'Rendering...' : 'Render Video'),
              ),
            OutlinedButton(
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_convertSubs('vtt')),
              child: const Text('SRT → VTT'),
            ),
            OutlinedButton(
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_convertSubs('ass')),
              child: const Text('SRT → ASS'),
            ),
          ],
        ),
        if (plan != null)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(
              plan.notice,
              style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
            ),
          ),
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        if (tracks.isNotEmpty) ...[
          const SizedBox(height: 8),
          Container(
            key: const Key('video-timeline-strip'),
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(
              color: colors.card,
              border: Border.all(color: colors.hairline),
              borderRadius: BorderRadius.circular(6),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Text(
                      '${(clampedHead / 1000.0).toStringAsFixed(2)}s / ${(durMs / 1000.0).toStringAsFixed(2)}s · frame $frame @ ${fps.round()} fps',
                      style: TextStyle(
                        fontFamily: 'monospace',
                        fontSize: 12.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Slider(
                        value: clampedHead,
                        min: 0,
                        max: durMs,
                        onChanged: (v) => setState(() => _playheadMs = v),
                      ),
                    ),
                  ],
                ),
                SizedBox(
                  height: (tracks.length * 26.0).clamp(28.0, 120.0),
                  child: CustomPaint(
                    painter: _TimelineStripPainter(
                      tracks: tracks,
                      durationMs: durMs,
                      playheadMs: clampedHead,
                      primary: colors.primary,
                      borderColor: colors.hairline,
                      textColor: colors.foregroundStrong,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ],
        const SizedBox(height: 10),
        Expanded(
          child: () {
            final outputCard = Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.card,
                border: Border.all(color: colors.hairline),
                borderRadius: BorderRadius.circular(6),
              ),
              child: SingleChildScrollView(
                child: SelectableText(
                  _output.isEmpty
                      ? 'Export .otio, build an ffmpeg render plan, or convert captions to inspect output.'
                      : _output,
                  style: const TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 12.5,
                  ),
                ),
              ),
            );
            if (!widget.showRawEditor) return outputCard;
            return Row(
              children: [
                Expanded(
                  child: Column(
                    children: [
                      Expanded(
                        child: TextField(
                          controller: _tlCtrl,
                          maxLines: null,
                          expands: true,
                          textAlignVertical: TextAlignVertical.top,
                          style: const TextStyle(
                            fontFamily: 'monospace',
                            fontSize: 12.5,
                          ),
                          decoration: const InputDecoration(
                            labelText: '.timeline.json',
                            border: OutlineInputBorder(),
                          ),
                        ),
                      ),
                      const SizedBox(height: 8),
                      SizedBox(
                        height: 90,
                        child: TextField(
                          controller: _srtCtrl,
                          maxLines: null,
                          expands: true,
                          style: const TextStyle(
                            fontFamily: 'monospace',
                            fontSize: 12.0,
                          ),
                          decoration: const InputDecoration(
                            labelText: '.srt captions',
                            border: OutlineInputBorder(),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(child: outputCard),
              ],
            );
          }(),
        ),
      ],
    );
  }
}

class _TimelineStripPainter extends CustomPainter {
  _TimelineStripPainter({
    required this.tracks,
    required this.durationMs,
    required this.playheadMs,
    required this.primary,
    required this.borderColor,
    required this.textColor,
  });

  final List<Map<String, dynamic>> tracks;
  final double durationMs;
  final double playheadMs;
  final Color primary;
  final Color borderColor;
  final Color textColor;

  @override
  void paint(Canvas canvas, Size size) {
    final rowH = size.height / tracks.length;
    const labelW = 68.0;
    final barW = (size.width - labelW).clamp(10.0, size.width);

    for (var i = 0; i < tracks.length; i++) {
      final track = tracks[i];
      final y = i * rowH;
      final kind = track['kind']?.toString() ?? 'video';
      final name = track['name']?.toString() ?? track['id']?.toString() ?? kind;
      final clipColor = switch (kind) {
        'audio' => const Color(0xFF38C172),
        'caption' => const Color(0xFFF59E0B),
        'motion' => const Color(0xFFA855F7),
        _ => primary,
      };
      final tp = TextPainter(
        text: TextSpan(
          text: name,
          style: TextStyle(fontSize: 12.5, color: textColor),
        ),
        textDirection: TextDirection.ltr,
        maxLines: 1,
        ellipsis: '…',
      )..layout(maxWidth: labelW - 6);
      tp.paint(canvas, Offset(2, y + (rowH - tp.height) / 2));

      canvas.drawRect(
        Rect.fromLTWH(labelW, y + 3, barW, rowH - 6),
        Paint()..color = borderColor.withValues(alpha: 0.2),
      );
      final clips = (track['clips'] as List<dynamic>? ?? const [])
          .whereType<Map<String, dynamic>>();
      for (final clip in clips) {
        final start = (clip['start_ms'] as num?)?.toDouble() ?? 0.0;
        final dur = (clip['duration_ms'] as num?)?.toDouble() ?? 0.0;
        final x0 = labelW + (start / durationMs).clamp(0.0, 1.0) * barW;
        final w = ((dur / durationMs) * barW).clamp(4.0, barW);
        final rect = RRect.fromRectAndRadius(
          Rect.fromLTWH(x0, y + 4, w, (rowH - 8).clamp(4.0, 40.0)),
          const Radius.circular(3),
        );
        canvas.drawRRect(
          rect,
          Paint()..color = clipColor.withValues(alpha: 0.55),
        );
        canvas.drawRRect(
          rect,
          Paint()
            ..color = clipColor
            ..style = PaintingStyle.stroke
            ..strokeWidth = 1,
        );
      }
    }

    final hx = labelW + (playheadMs / durationMs).clamp(0.0, 1.0) * barW;
    canvas.drawLine(
      Offset(hx, 0),
      Offset(hx, size.height),
      Paint()
        ..color = const Color(0xFFEF4444)
        ..strokeWidth = 1.5,
    );
  }

  @override
  bool shouldRepaint(covariant _TimelineStripPainter oldDelegate) =>
      oldDelegate.tracks != tracks ||
      oldDelegate.durationMs != durationMs ||
      oldDelegate.playheadMs != playheadMs;
}
