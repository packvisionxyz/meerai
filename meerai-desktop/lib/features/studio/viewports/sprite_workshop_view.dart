import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';

class SpriteWorkshopView extends StatefulWidget {
  const SpriteWorkshopView({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient? client;
  final String projectId;

  @override
  State<SpriteWorkshopView> createState() => _SpriteWorkshopViewState();
}

class _SpriteWorkshopViewState extends State<SpriteWorkshopView> {
  final TextEditingController _sheetW = TextEditingController(text: '256');
  final TextEditingController _sheetH = TextEditingController(text: '128');
  final TextEditingController _cellW = TextEditingController(text: '32');
  final TextEditingController _cellH = TextEditingController(text: '32');
  final TextEditingController _atlasName = TextEditingController(
    text: 'characters',
  );
  int _zoom = 4;
  List<SpriteSliceRectInfo> _slices = const [];
  PackAtlasResult? _packed;
  String? _error;

  @override
  void dispose() {
    _sheetW.dispose();
    _sheetH.dispose();
    _cellW.dispose();
    _cellH.dispose();
    _atlasName.dispose();
    super.dispose();
  }

  Future<void> _slice() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final rects = await client.sliceSpritesheet(
        widget.projectId,
        sheetWidth: int.tryParse(_sheetW.text) ?? 256,
        sheetHeight: int.tryParse(_sheetH.text) ?? 128,
        cellWidth: int.tryParse(_cellW.text) ?? 32,
        cellHeight: int.tryParse(_cellH.text) ?? 32,
      );
      if (!mounted) return;
      setState(() {
        _slices = rects;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _pack() async {
    final client = widget.client;
    if (client == null) return;
    final sprites = _slices.isNotEmpty
        ? _slices
              .map(
                (r) => {'id': r.id, 'width': r.width, 'height': r.height},
              )
              .toList(growable: false)
        : [
            {'id': 'idle_0', 'width': 32, 'height': 32},
            {'id': 'idle_1', 'width': 32, 'height': 32},
            {'id': 'run_0', 'width': 32, 'height': 32},
          ];
    try {
      final out = await client.packAtlas(
        widget.projectId,
        atlasName: _atlasName.text.trim().isEmpty
            ? 'atlas'
            : _atlasName.text.trim(),
        sprites: sprites,
      );
      if (!mounted) return;
      setState(() {
        _packed = out;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final sheetW = (int.tryParse(_sheetW.text) ?? 256).clamp(16, 4096);
    final sheetH = (int.tryParse(_sheetH.text) ?? 128).clamp(16, 4096);
    final cellW = (int.tryParse(_cellW.text) ?? 32).clamp(4, 1024);
    final cellH = (int.tryParse(_cellH.text) ?? 32).clamp(4, 1024);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            _numField('Sheet W', _sheetW),
            _numField('Sheet H', _sheetH),
            _numField('Cell W', _cellW),
            _numField('Cell H', _cellH),
            SizedBox(
              width: 140,
              child: TextField(
                controller: _atlasName,
                decoration: const InputDecoration(
                  labelText: 'Atlas name',
                  isDense: true,
                ),
              ),
            ),
            DropdownButton<int>(
              key: const Key('sprite-zoom-dropdown'),
              value: _zoom,
              items: const [1, 2, 4, 8, 16]
                  .map((z) => DropdownMenuItem(value: z, child: Text('${z}x')))
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _zoom = v);
              },
            ),
            FilledButton.tonal(
              key: const Key('sprite-slice-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_slice()),
              child: const Text('Slice Grid'),
            ),
            FilledButton(
              key: const Key('sprite-pack-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_pack()),
              child: const Text('Pack Atlas'),
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(
            _error!,
            style: TextStyle(fontSize: 11.5, color: colors.destructive),
          ),
        ],
        const SizedBox(height: 12),
        Expanded(
          child: Row(
            children: [
              Expanded(
                flex: 3,
                child: Container(
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: InteractiveViewer(
                    constrained: false,
                    boundaryMargin: const EdgeInsets.all(24),
                    child: CustomPaint(
                      size: Size(
                        (sheetW * _zoom).toDouble().clamp(64, 2048),
                        (sheetH * _zoom).toDouble().clamp(64, 2048),
                      ),
                      painter: _PixelGridPainter(
                        sheetW: sheetW,
                        sheetH: sheetH,
                        cellW: cellW,
                        cellH: cellH,
                        slices: _slices,
                        lineColor: colors.hairline,
                        sliceColor: colors.primary,
                      ),
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                flex: 2,
                child: Container(
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: ListView(
                    children: [
                      Text(
                        'Slices (${_slices.length})',
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                      const SizedBox(height: 6),
                      if (_packed != null) ...[
                        Text(
                          'Atlas: ${_packed!.pages.length} page(s), util ${_packed!.pages.first.utilizationPct.toStringAsFixed(1)}%',
                          style: TextStyle(fontSize: 11.5, color: colors.primary),
                        ),
                        const SizedBox(height: 6),
                        SelectableText(
                          _packed!.libgdxAtlas,
                          style: const TextStyle(
                            fontFamily: 'monospace',
                            fontSize: 10.5,
                          ),
                        ),
                      ] else
                        Text(
                          'Click Slice Grid to inspect rects or Pack Atlas to generate deterministic LibGDX & TexturePacker descriptors.',
                          style: TextStyle(
                            fontSize: 11.5,
                            color: colors.mutedForeground,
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

  Widget _numField(String label, TextEditingController controller) {
    return SizedBox(
      width: 78,
      child: TextField(
        controller: controller,
        keyboardType: TextInputType.number,
        onChanged: (_) => setState(() {}),
        decoration: InputDecoration(labelText: label, isDense: true),
      ),
    );
  }
}

class _PixelGridPainter extends CustomPainter {
  _PixelGridPainter({
    required this.sheetW,
    required this.sheetH,
    required this.cellW,
    required this.cellH,
    required this.slices,
    required this.lineColor,
    required this.sliceColor,
  });

  final int sheetW;
  final int sheetH;
  final int cellW;
  final int cellH;
  final List<SpriteSliceRectInfo> slices;
  final Color lineColor;
  final Color sliceColor;

  @override
  void paint(Canvas canvas, Size size) {
    final sx = size.width / sheetW;
    final sy = size.height / sheetH;
    final gridPaint = Paint()
      ..color = lineColor
      ..strokeWidth = 1;
    for (var x = 0; x <= sheetW; x += cellW) {
      canvas.drawLine(Offset(x * sx, 0), Offset(x * sx, size.height), gridPaint);
    }
    for (var y = 0; y <= sheetH; y += cellH) {
      canvas.drawLine(Offset(0, y * sy), Offset(size.width, y * sy), gridPaint);
    }
    final slicePaint = Paint()
      ..color = sliceColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5;
    for (final rect in slices) {
      canvas.drawRect(
        Rect.fromLTWH(
          rect.x * sx,
          rect.y * sy,
          rect.width * sx,
          rect.height * sy,
        ),
        slicePaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _PixelGridPainter oldDelegate) =>
      oldDelegate.sheetW != sheetW ||
      oldDelegate.sheetH != sheetH ||
      oldDelegate.cellW != cellW ||
      oldDelegate.cellH != cellH ||
      oldDelegate.slices != slices;
}
