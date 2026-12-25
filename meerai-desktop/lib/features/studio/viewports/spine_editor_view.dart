import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_preview_launcher.dart';

class SpineEditorView extends StatefulWidget {
  const SpineEditorView({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient? client;
  final String projectId;

  @override
  State<SpineEditorView> createState() => _SpineEditorViewState();
}

class _SpineEditorViewState extends State<SpineEditorView> {
  final TextEditingController _skelCtrl = TextEditingController(
    text:
        '{"version":"4.2","bones":[{"name":"root","x":0,"y":0},{"name":"arm","parent":"root","x":10,"y":0}],"path":[],"physics":[],"clipping":[]}',
  );
  double _timeS = 0.0;
  String? _summary;
  String? _error;

  @override
  void dispose() {
    _skelCtrl.dispose();
    super.dispose();
  }

  Future<void> _eval() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.evaluateSpine(
        widget.projectId,
        rawSpine: _skelCtrl.text,
        timeS: _timeS,
      );
      if (!mounted) return;
      setState(() {
        _summary = res;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Clean-room Apache-2.0 Spine 4.2 (8a/8b)'),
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
              onPressed: widget.client == null ? null : () => unawaited(_eval()),
              child: const Text('Evaluate Pose'),
            ),
            if (widget.client != null)
              OutlinedButton.icon(
                key: const Key('spine-open-preview-btn'),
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
          'Contains zero Esoteric Software Spine Runtime code. Preserves Path, Physics, and Clipping blocks losslessly.',
          style: TextStyle(fontSize: 11, color: colors.mutedForeground),
        ),
        if (_error != null)
          Text(_error!, style: TextStyle(fontSize: 11.5, color: colors.destructive)),
        const SizedBox(height: 10),
        Expanded(
          child: TextField(
            controller: _skelCtrl,
            maxLines: null,
            expands: true,
            textAlignVertical: TextAlignVertical.top,
            style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
            decoration: const InputDecoration(
              labelText: '.spine.json',
              border: OutlineInputBorder(),
            ),
          ),
        ),
        if (_summary != null) ...[
          const SizedBox(height: 8),
          Text(_summary!, style: TextStyle(fontSize: 12, color: colors.foregroundStrong)),
        ],
      ],
    );
  }
}
