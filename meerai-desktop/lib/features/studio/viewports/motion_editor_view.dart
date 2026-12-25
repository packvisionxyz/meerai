import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class MotionEditorView extends StatefulWidget {
  const MotionEditorView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialReframe,
  });

  final StudioApiClient? client;
  final String projectId;
  final MotionReframeInfo? initialReframe;

  @override
  State<MotionEditorView> createState() => _MotionEditorViewState();
}

class _MotionEditorViewState extends State<MotionEditorView> {
  final TextEditingController _motionCtrl = TextEditingController(
    text:
        '{"id":"promo","width":1920,"height":1080,"fps":60,"layers":[{"id":"headline","label":"Title","x":1400,"y":200,"width":600,"height":120}]}',
  );
  String _aspect = '9:16';
  String _smState = 'idle';
  MotionReframeInfo? _reframe;
  String? _error;

  @override
  void initState() {
    super.initState();
    _reframe = widget.initialReframe;
  }

  @override
  void dispose() {
    _motionCtrl.dispose();
    super.dispose();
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
        rawSm:
            '{"id":"sm","initial_state":"idle","transitions":[{"from":"idle","to":"play","event":"tap"},{"from":"play","to":"idle","event":"tap"}]}',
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
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Motion Canvas (MIT) & dotLottie v2'),
            DropdownButton<String>(
              value: _aspect,
              items: const ['16:9', '9:16', '1:1']
                  .map((a) => DropdownMenuItem(value: a, child: Text(a)))
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _aspect = v);
              },
            ),
            FilledButton(
              key: const Key('motion-reframe-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_reframeComp()),
              child: const Text('Reframe'),
            ),
            OutlinedButton(
              key: const Key('motion-dotlottie-step-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_stepSm()),
              child: Text('dotLottie Step ($_smState)'),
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
                  controller: _motionCtrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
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
                  child: r == null
                      ? Text(
                          'Reframe to check safe-area clipping across 16:9, 9:16, and 1:1.',
                          style: TextStyle(
                            fontSize: 12,
                            color: colors.mutedForeground,
                          ),
                        )
                      : Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              'Target: ${r.targetWidth.round()}x${r.targetHeight.round()}',
                              style: TextStyle(
                                fontSize: 12,
                                fontWeight: FontWeight.w600,
                                color: colors.foregroundStrong,
                              ),
                            ),
                            const SizedBox(height: 6),
                            if (r.clippedIds.isNotEmpty)
                              Text(
                                'Clipped safe-area elements: ${r.clippedIds.join(', ')}',
                                style: TextStyle(
                                  fontSize: 11.5,
                                  color: colors.destructive,
                                ),
                              )
                            else
                              const StatusBadge(label: 'All layers inside safe area'),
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
