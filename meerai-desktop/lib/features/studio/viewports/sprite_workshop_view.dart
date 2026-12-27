import 'dart:async';
import 'dart:io';

import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';

class SpriteWorkshopView extends StatefulWidget {
  const SpriteWorkshopView({
    super.key,
    required this.client,
    required this.projectId,
    this.assets = const [],
    this.projectRootPath,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioAssetInfo> assets;
  final String? projectRootPath;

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
  String? _selectedAssetId;
  int _zoom = 4;
  List<SpriteSliceRectInfo> _slices = const [];
  PackAtlasResult? _packed;
  String? _error;

  List<StudioAssetInfo> get _imageAssets => widget.assets
      .where((a) {
        final lower = a.relPath.toLowerCase();
        return lower.endsWith('.png') ||
            lower.endsWith('.webp') ||
            lower.endsWith('.svg');
      })
      .toList(growable: false);

  StudioAssetInfo? get _activeImage {
    final imgs = _imageAssets;
    if (imgs.isEmpty) return null;
    for (final img in imgs) {
      if (img.id == _selectedAssetId) return img;
    }
    return imgs.first;
  }

  File? _resolveFile(String relPath) {
    final root = widget.projectRootPath;
    if (root == null || root.isEmpty) return null;
    final sep = root.endsWith(Platform.pathSeparator)
        ? ''
        : Platform.pathSeparator;
    return File('$root$sep$relPath');
  }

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
              .map((r) => {'id': r.id, 'width': r.width, 'height': r.height})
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
    final images = _imageAssets;
    final activeImage = _activeImage;
    final imageFile = activeImage == null
        ? null
        : _resolveFile(activeImage.relPath);
    final canvasW = (sheetW * _zoom).toDouble().clamp(64.0, 2048.0);
    final canvasH = (sheetH * _zoom).toDouble().clamp(64.0, 2048.0);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            if (images.isNotEmpty)
              SizedBox(
                width: 220,
                child: Select<String>(
                  dropdownKey: const Key('sprite-asset-select'),
                  value: activeImage!.id,
                  options: [
                    for (final img in images)
                      SelectOption(value: img.id, label: img.relPath),
                  ],
                  onChanged: (v) {
                    if (v != null) setState(() => _selectedAssetId = v);
                  },
                ),
              ),
            _numField('Sheet W', _sheetW),
            _numField('Sheet H', _sheetH),
            _numField('Cell W', _cellW),
            _numField('Cell H', _cellH),
            SizedBox(
              width: 140,
              child: TextField(
                controller: _atlasName,
                decoration: const InputDecoration(hintText: 'Atlas name'),
              ),
            ),
            SizedBox(
              width: 84,
              child: Select<int>(
                dropdownKey: const Key('sprite-zoom-dropdown'),
                value: _zoom,
                options: const [
                  SelectOption(value: 1, label: '1x'),
                  SelectOption(value: 2, label: '2x'),
                  SelectOption(value: 4, label: '4x'),
                  SelectOption(value: 8, label: '8x'),
                  SelectOption(value: 16, label: '16x'),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _zoom = v);
                },
              ),
            ),
            OutlinedButton(
              key: const Key('sprite-slice-btn'),
              style: AppButtonStyles.fieldOutlined(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_slice()),
              child: const Text('Slice Grid'),
            ),
            FilledButton(
              key: const Key('sprite-pack-btn'),
              style: AppButtonStyles.fieldFilled(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_pack()),
              child: const Text('Pack Atlas'),
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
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
                    child: SizedBox(
                      width: canvasW,
                      height: canvasH,
                      child: Stack(
                        fit: StackFit.expand,
                        children: [
                          if (imageFile != null && activeImage != null)
                            activeImage.relPath.toLowerCase().endsWith('.svg')
                                ? SvgPicture.file(imageFile, fit: BoxFit.fill)
                                : Image.file(
                                    imageFile,
                                    fit: BoxFit.fill,
                                    filterQuality: FilterQuality.none,
                                    errorBuilder: (_, _, _) =>
                                        const SizedBox.shrink(),
                                  ),
                          CustomPaint(
                            size: Size(canvasW, canvasH),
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
                        ],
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
                          fontSize: 13.0,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                      const SizedBox(height: 6),
                      if (_packed != null) ...[
                        Text(
                          'Atlas: ${_packed!.pages.length} page(s), util ${_packed!.pages.first.utilizationPct.toStringAsFixed(1)}%',
                          style: TextStyle(
                            fontSize: 12.5,
                            color: colors.primary,
                          ),
                        ),
                        const SizedBox(height: 6),
                        SelectableText(
                          _packed!.libgdxAtlas,
                          style: const TextStyle(
                            fontFamily: 'monospace',
                            fontSize: 12.5,
                          ),
                        ),
                      ] else
                        Text(
                          'Click Slice Grid to inspect rects or Pack Atlas to generate deterministic LibGDX & TexturePacker descriptors.',
                          style: TextStyle(
                            fontSize: 12.5,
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
      canvas.drawLine(
        Offset(x * sx, 0),
        Offset(x * sx, size.height),
        gridPaint,
      );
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
