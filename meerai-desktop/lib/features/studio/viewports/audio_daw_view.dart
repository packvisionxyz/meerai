import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class AudioDawView extends StatefulWidget {
  const AudioDawView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialBounce,
  });

  final StudioApiClient? client;
  final String projectId;
  final AudioBounceInfo? initialBounce;

  @override
  State<AudioDawView> createState() => _AudioDawViewState();
}

class _AudioDawViewState extends State<AudioDawView> {
  final TextEditingController _dawCtrl = TextEditingController(
    text:
        '{"id":"theme_mix","sample_rate":48000,"duration_ms":500,"tracks":[{"id":"lead","name":"Synth Lead","dsp_nodes":[{"type":"sine_synth","freq_hz":440.0,"amplitude":0.45}],"clips":[{"id":"c1","asset_rel_path":"assets/audio/vo.wav","start_ms":0,"duration_ms":500}]}]}',
  );
  AudioBounceInfo? _bounce;
  String? _error;
  bool _bouncing = false;

  @override
  void initState() {
    super.initState();
    _bounce = widget.initialBounce;
  }

  @override
  void dispose() {
    _dawCtrl.dispose();
    super.dispose();
  }

  Future<void> _bounceWav() async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _bouncing = true;
      _error = null;
    });
    try {
      final out = await client.bounceAudioDaw(
        widget.projectId,
        rawDaw: _dawCtrl.text,
      );
      if (!mounted) return;
      setState(() => _bounce = out);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _bouncing = false);
    }
  }

  Future<void> _applyCut() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final updated = await client.applyTranscriptCut(
        widget.projectId,
        rawDaw: _dawCtrl.text,
        trackId: 'lead',
        clipId: 'c1',
        cutStartMs: 50,
        cutEndMs: 120,
        crossfadeMs: 15,
      );
      if (!mounted) return;
      setState(() {
        _dawCtrl.text = updated;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final b = _bounce;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Offline WAV Bounce (Zero ffmpeg)'),
            OutlinedButton(
              key: const Key('audio-transcript-cut-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_applyCut()),
              child: const Text('Transcript Cut'),
            ),
            FilledButton(
              key: const Key('audio-bounce-btn'),
              onPressed: widget.client == null || _bouncing
                  ? null
                  : () => unawaited(_bounceWav()),
              child: Text(_bouncing ? 'Bouncing...' : 'Bounce WAV'),
            ),
          ],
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
                flex: 3,
                child: TextField(
                  controller: _dawCtrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
                  decoration: const InputDecoration(
                    labelText: '.daw.json',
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
                  child: b == null
                      ? Text(
                          'Bounce WAV to render offline DSP mixdown and inspect LUFS / peak / waveform.',
                          style: TextStyle(
                            fontSize: 12,
                            color: colors.mutedForeground,
                          ),
                        )
                      : Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              'LUFS: ${b.integratedLufs.toStringAsFixed(2)} • Peak: ${b.truePeakDbtp.toStringAsFixed(2)} dBTP',
                              style: TextStyle(
                                fontSize: 12,
                                fontWeight: FontWeight.w600,
                                color: colors.foregroundStrong,
                              ),
                            ),
                            const SizedBox(height: 4),
                            Text(
                              '${b.wavSizeBytes} bytes • ${b.sampleRate} Hz • ${b.channels} ch',
                              style: TextStyle(
                                fontSize: 11,
                                color: colors.mutedForeground,
                              ),
                            ),
                            const SizedBox(height: 12),
                            SizedBox(
                              height: 80,
                              width: double.infinity,
                              child: CustomPaint(
                                painter: _WaveformPainter(
                                  peaks: b.waveformPeaks,
                                  color: colors.primary,
                                ),
                              ),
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

class _WaveformPainter extends CustomPainter {
  _WaveformPainter({required this.peaks, required this.color});

  final List<double> peaks;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (peaks.isEmpty) return;
    final paint = Paint()
      ..color = color
      ..strokeWidth = 2;
    final step = size.width / peaks.length;
    final mid = size.height / 2;
    for (var i = 0; i < peaks.length; i++) {
      final h = (peaks[i].clamp(0.0, 1.0) * mid).clamp(1.0, mid);
      final x = i * step + step / 2;
      canvas.drawLine(Offset(x, mid - h), Offset(x, mid + h), paint);
    }
  }

  @override
  bool shouldRepaint(covariant _WaveformPainter oldDelegate) =>
      oldDelegate.peaks != peaks || oldDelegate.color != color;
}
