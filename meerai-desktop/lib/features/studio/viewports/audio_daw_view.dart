import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_preview_launcher.dart';

class AudioDawView extends StatefulWidget {
  const AudioDawView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialBounce,
    this.initialContent,
    this.filePath,
    this.onContentChanged,
    this.showRawEditor = true,
  });

  final StudioApiClient? client;
  final String projectId;
  final AudioBounceInfo? initialBounce;
  final String? initialContent;
  final String? filePath;
  final ValueChanged<String>? onContentChanged;
  final bool showRawEditor;

  @override
  State<AudioDawView> createState() => _AudioDawViewState();
}

class _AudioDawViewState extends State<AudioDawView> {
  static const _defaultDaw =
      '{"id":"theme_mix","sample_rate":48000,"duration_ms":500,"tracks":[{"id":"lead","name":"Synth Lead","gain_db":0.0,"pan":0.0,"dsp_nodes":[{"type":"sine_synth","freq_hz":440.0,"amplitude":0.45},{"type":"limiter","ceiling_db":-1.0}],"clips":[{"id":"c1","asset_rel_path":"assets/audio/vo.wav","start_ms":0,"duration_ms":500,"fade_in_ms":10,"fade_out_ms":15}]}]}';
  late final TextEditingController _dawCtrl;
  AudioBounceInfo? _bounce;
  String? _error;
  bool _bouncing = false;
  bool _exportStems = false;
  bool _syncing = false;

  @override
  void initState() {
    super.initState();
    _dawCtrl = TextEditingController(
      text: widget.initialContent ?? _defaultDaw,
    );
    _bounce = widget.initialBounce;
    _dawCtrl.addListener(_onDawChanged);
  }

  @override
  void didUpdateWidget(covariant AudioDawView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final next = widget.initialContent;
    if (next != null && next != _dawCtrl.text) {
      _syncing = true;
      _dawCtrl.text = next;
      _syncing = false;
    }
  }

  @override
  void dispose() {
    _dawCtrl.removeListener(_onDawChanged);
    _dawCtrl.dispose();
    super.dispose();
  }

  void _onDawChanged() {
    if (!_syncing) widget.onContentChanged?.call(_dawCtrl.text);
    if (mounted) setState(() {});
  }

  Map<String, dynamic>? _parseDaw() {
    try {
      final decoded = jsonDecode(_dawCtrl.text);
      return decoded is Map<String, dynamic> ? decoded : null;
    } catch (_) {
      return null;
    }
  }

  void _updateTrack(
    int index,
    void Function(Map<String, dynamic> track) mutate,
  ) {
    final doc = _parseDaw();
    if (doc == null) return;
    final tracks = doc['tracks'];
    if (tracks is! List || index < 0 || index >= tracks.length) return;
    final track = tracks[index];
    if (track is! Map<String, dynamic>) return;
    mutate(track);
    _dawCtrl.text = const JsonEncoder.withIndent('  ').convert(doc);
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
        outputRelPath: _exportStems ? 'assets/audio/master.wav' : null,
        exportStems: _exportStems,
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
    final daw = _parseDaw();
    final tracks = (daw?['tracks'] as List<dynamic>? ?? const [])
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
            const StatusBadge(label: 'Offline WAV Bounce (Zero ffmpeg)'),
            FilterChip(
              label: const Text('Export Stems'),
              selected: _exportStems,
              onSelected: (v) => setState(() => _exportStems = v),
            ),
            OutlinedButton(
              key: const Key('audio-transcript-cut-btn'),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_applyCut()),
              child: const Text('Transcript Cut'),
            ),
            FilledButton(
              key: const Key('audio-bounce-btn'),
              onPressed: widget.client == null || _bouncing
                  ? null
                  : () => unawaited(_bounceWav()),
              child: Text(_bouncing ? 'Bouncing...' : 'Bounce WAV'),
            ),
            if (widget.client != null)
              OutlinedButton.icon(
                key: const Key('audio-open-preview-btn'),
                onPressed: () => unawaited(
                  launchStudioPreview(
                    widget.client!,
                    widget.projectId,
                    kind: 'sound',
                  ),
                ),
                icon: const Icon(Icons.open_in_new, size: 14),
                label: const Text('Open Preview'),
              ),
          ],
        ),
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        if (tracks.isNotEmpty) ...[
          const SizedBox(height: 8),
          Container(
            key: const Key('audio-mixer-strips'),
            padding: const EdgeInsets.all(8),
            decoration: BoxDecoration(
              color: colors.card,
              border: Border.all(color: colors.hairline),
              borderRadius: BorderRadius.circular(6),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (var i = 0; i < tracks.length; i++)
                  _TrackStripRow(
                    track: tracks[i],
                    onToggleMute: () => _updateTrack(
                      i,
                      (t) => t['muted'] = !(t['muted'] as bool? ?? false),
                    ),
                    onToggleSolo: () => _updateTrack(
                      i,
                      (t) => t['solo'] = !(t['solo'] as bool? ?? false),
                    ),
                    onGainChanged: (v) => _updateTrack(
                      i,
                      (t) => t['gain_db'] = (v * 10).round() / 10,
                    ),
                    onPanChanged: (v) => _updateTrack(
                      i,
                      (t) => t['pan'] = (v * 100).round() / 100,
                    ),
                  ),
              ],
            ),
          ),
        ],
        const SizedBox(height: 10),
        Expanded(
          child: () {
            final bounceCard = Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: colors.card,
                border: Border.all(color: colors.hairline),
                borderRadius: BorderRadius.circular(6),
              ),
              child: b == null
                  ? Text(
                      'Bounce WAV to render offline DSP mixdown and inspect K-weighted LUFS / true peak / waveform.',
                      style: TextStyle(
                        fontSize: 13.0,
                        color: colors.mutedForeground,
                      ),
                    )
                  : Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          'LUFS: ${b.integratedLufs.toStringAsFixed(2)} • Peak: ${b.truePeakDbtp.toStringAsFixed(2)} dBTP',
                          style: TextStyle(
                            fontSize: 13.0,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                        const SizedBox(height: 4),
                        Text(
                          '${b.wavSizeBytes} bytes • ${b.sampleRate} Hz • ${b.channels} ch',
                          style: TextStyle(
                            fontSize: 12.0,
                            color: colors.mutedForeground,
                          ),
                        ),
                        if (b.stemPaths.isNotEmpty) ...[
                          const SizedBox(height: 4),
                          Text(
                            'Stems: ${b.stemPaths.join(', ')}',
                            style: TextStyle(
                              fontSize: 12.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ],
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
            );
            if (!widget.showRawEditor) return bounceCard;
            return Row(
              children: [
                Expanded(
                  flex: 3,
                  child: TextField(
                    controller: _dawCtrl,
                    maxLines: null,
                    expands: true,
                    textAlignVertical: TextAlignVertical.top,
                    style: const TextStyle(
                      fontFamily: 'monospace',
                      fontSize: 12.5,
                    ),
                    decoration: const InputDecoration(
                      labelText: '.daw.json',
                      border: OutlineInputBorder(),
                    ),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(flex: 2, child: bounceCard),
              ],
            );
          }(),
        ),
      ],
    );
  }
}

class _TrackStripRow extends StatelessWidget {
  const _TrackStripRow({
    required this.track,
    required this.onToggleMute,
    required this.onToggleSolo,
    required this.onGainChanged,
    required this.onPanChanged,
  });

  final Map<String, dynamic> track;
  final VoidCallback onToggleMute;
  final VoidCallback onToggleSolo;
  final ValueChanged<double> onGainChanged;
  final ValueChanged<double> onPanChanged;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final name =
        track['name']?.toString() ?? track['id']?.toString() ?? 'Track';
    final muted = track['muted'] as bool? ?? false;
    final solo = track['solo'] as bool? ?? false;
    final gain = ((track['gain_db'] as num?)?.toDouble() ?? 0.0).clamp(
      -24.0,
      12.0,
    );
    final pan = ((track['pan'] as num?)?.toDouble() ?? 0.0).clamp(-1.0, 1.0);
    final dspNodes = (track['dsp_nodes'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .map((n) => n['type']?.toString() ?? '')
        .where((s) => s.isNotEmpty)
        .toList(growable: false);

    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        children: [
          SizedBox(
            width: 96,
            child: Text(
              name,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: FontWeight.w600,
                color: colors.foregroundStrong,
              ),
            ),
          ),
          IconButton(
            tooltip: 'Mute',
            iconSize: 16,
            visualDensity: VisualDensity.compact,
            onPressed: onToggleMute,
            icon: Icon(
              muted ? Icons.volume_off : Icons.volume_up_outlined,
              color: muted ? colors.destructive : colors.mutedForeground,
            ),
          ),
          TextButton(
            style: TextButton.styleFrom(
              minimumSize: const Size(26, 26),
              padding: EdgeInsets.zero,
              backgroundColor: solo
                  ? colors.primary.withValues(alpha: 0.2)
                  : null,
            ),
            onPressed: onToggleSolo,
            child: Text(
              'S',
              style: TextStyle(
                fontSize: 12.0,
                fontWeight: FontWeight.w700,
                color: solo ? colors.primary : colors.mutedForeground,
              ),
            ),
          ),
          const SizedBox(width: 6),
          Text(
            'Gain ${gain.toStringAsFixed(1)}dB',
            style: const TextStyle(fontSize: 12.5),
          ),
          SizedBox(
            width: 96,
            child: Slider(
              value: gain,
              min: -24,
              max: 12,
              onChanged: onGainChanged,
            ),
          ),
          Text(
            'Pan ${pan.toStringAsFixed(1)}',
            style: const TextStyle(fontSize: 12.5),
          ),
          SizedBox(
            width: 72,
            child: Slider(value: pan, min: -1, max: 1, onChanged: onPanChanged),
          ),
          if (dspNodes.isNotEmpty)
            Expanded(
              child: Text(
                dspNodes.join(' → '),
                overflow: TextOverflow.ellipsis,
                style: TextStyle(fontSize: 12.0, color: colors.mutedForeground),
              ),
            ),
        ],
      ),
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
