import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class Model3DViewport extends StatefulWidget {
  const Model3DViewport({
    super.key,
    required this.client,
    required this.projectId,
    this.spatialMode = false,
  });

  final StudioApiClient? client;
  final String projectId;
  final bool spatialMode;

  @override
  State<Model3DViewport> createState() => _Model3DViewportState();
}

class _Model3DViewportState extends State<Model3DViewport> {
  String _colorway = 'cobalt';
  double _yawDeg = 35;
  int _capturedCount = 0;
  String? _error;

  Future<void> _captureTurntable() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final count = await client.captureTurntable(
        widget.projectId,
        sceneId: widget.spatialMode ? 'spatial_stage' : 'model_preview',
        colorway: _colorway,
      );
      if (!mounted) return;
      setState(() {
        _capturedCount = count;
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
            StatusBadge(
              label: widget.spatialMode
                  ? 'Spatial 3D Staging (PBR + 3DGS)'
                  : '3D Viewport (PBR + 3DGS .spz)',
            ),
            DropdownButton<String>(
              value: _colorway,
              items: const ['cobalt', 'obsidian', 'amber', 'emerald']
                  .map((c) => DropdownMenuItem(value: c, child: Text(c)))
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _colorway = v);
              },
            ),
            SizedBox(
              width: 140,
              child: Slider(
                value: _yawDeg,
                min: 0,
                max: 360,
                label: 'Yaw ${_yawDeg.round()}°',
                onChanged: (v) => setState(() => _yawDeg = v),
              ),
            ),
            FilledButton(
              key: const Key('model3d-turntable-btn'),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_captureTurntable()),
              child: const Text('Capture 6-Angle Turntable'),
            ),
          ],
        ),
        if (_error != null)
          Text(_error!, style: TextStyle(fontSize: 11.5, color: colors.destructive)),
        const SizedBox(height: 12),
        Expanded(
          child: Container(
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: colors.card,
              border: Border.all(color: colors.hairline),
              borderRadius: BorderRadius.circular(6),
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(Icons.view_in_ar_outlined, size: 48, color: colors.primary),
                const SizedBox(height: 8),
                Text(
                  'Colorway: $_colorway • Orbit yaw: ${_yawDeg.round()}°',
                  style: TextStyle(fontSize: 12.5, color: colors.foregroundStrong),
                ),
                if (_capturedCount > 0) ...[
                  const SizedBox(height: 6),
                  Text(
                    'Saved $_capturedCount turntable PNG snapshots (<= 16 MiB).',
                    style: TextStyle(fontSize: 11.5, color: colors.mutedForeground),
                  ),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }
}
