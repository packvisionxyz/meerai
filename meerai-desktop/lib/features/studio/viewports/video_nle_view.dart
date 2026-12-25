import 'dart:async';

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
  });

  final StudioApiClient? client;
  final String projectId;
  final TimelineRenderPlanInfo? initialPlan;

  @override
  State<VideoNleView> createState() => _VideoNleViewState();
}

class _VideoNleViewState extends State<VideoNleView> {
  final TextEditingController _tlCtrl = TextEditingController(
    text:
        '{"id":"launch_trailer","fps":30,"duration_ms":5000,"tracks":[{"id":"v1","kind":"video","name":"Main","clips":[]}]}',
  );
  final TextEditingController _srtCtrl = TextEditingController(
    text: '1\n00:00:00,500 --> 00:00:02,500\nHost: Welcome to Studio!\n',
  );
  String _output = '';
  TimelineRenderPlanInfo? _plan;
  String? _error;

  @override
  void initState() {
    super.initState();
    _plan = widget.initialPlan;
  }

  @override
  void dispose() {
    _tlCtrl.dispose();
    _srtCtrl.dispose();
    super.dispose();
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

  Future<void> _checkRender() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final plan = await client.planTimelineRender(
        widget.projectId,
        rawTimeline: _tlCtrl.text,
      );
      if (!mounted) return;
      setState(() {
        _plan = plan;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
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
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Zero GPL Linking (.otio / opt-in ffmpeg)'),
            FilledButton.tonal(
              key: const Key('video-export-otio-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_exportOtio()),
              child: const Text('Export .otio'),
            ),
            FilledButton(
              key: const Key('video-render-plan-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_checkRender()),
              child: const Text('Render Plan'),
            ),
            OutlinedButton(
              onPressed: widget.client == null ? null : () => unawaited(_convertSubs('vtt')),
              child: const Text('SRT → VTT'),
            ),
            OutlinedButton(
              onPressed: widget.client == null ? null : () => unawaited(_convertSubs('ass')),
              child: const Text('SRT → ASS'),
            ),
          ],
        ),
        if (plan != null)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(
              plan.notice,
              style: TextStyle(fontSize: 11.5, color: colors.mutedForeground),
            ),
          ),
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 11.5, color: colors.destructive),
          ),
        const SizedBox(height: 10),
        Expanded(
          child: Row(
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
                        style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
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
                        style: const TextStyle(fontFamily: 'monospace', fontSize: 11),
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
              Expanded(
                child: Container(
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: SingleChildScrollView(
                    child: SelectableText(
                      _output.isEmpty ? 'Export .otio or convert captions to inspect output.' : _output,
                      style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
                    ),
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
