import 'dart:async';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../../theme/app_theme.dart';
import '../../../ui/shared/workspace_bundles.dart';
import '../../../ui/shared/workspace_file_operations.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/search_field.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';

const Color _atlasSelectionColor = Color(0xFF2563EB);

class AtlasPreviewView extends StatefulWidget {
  const AtlasPreviewView({
    super.key,
    required this.projectRootPath,
    required this.filePath,
    required this.rawAtlas,
    this.onOpenMemberFile,
  });

  final String projectRootPath;
  final String filePath;
  final String rawAtlas;
  final ValueChanged<String>? onOpenMemberFile;

  @override
  State<AtlasPreviewView> createState() => _AtlasPreviewViewState();
}

class _AtlasPreviewViewState extends State<AtlasPreviewView> {
  final TextEditingController _searchCtrl = TextEditingController();
  late ParsedTextureAtlas _atlas;
  int _selectedPageIndex = 0;
  int _selectedRegionIndex = 0;
  ui.Image? _pageImage;
  String? _resolvedImageRelPath;
  String? _synthesizedSourceRelPath;
  String? _imageError;
  bool _loadingImage = false;
  int _loadSeq = 0;

  @override
  void initState() {
    super.initState();
    _atlas = parseTextureAtlas(widget.rawAtlas);
    unawaited(_loadActivePageImage());
  }

  @override
  void didUpdateWidget(covariant AtlasPreviewView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.rawAtlas != widget.rawAtlas ||
        oldWidget.filePath != widget.filePath ||
        oldWidget.projectRootPath != widget.projectRootPath) {
      final prevPageFile = _activePage?.imageFile;
      _atlas = parseTextureAtlas(widget.rawAtlas);
      if (_selectedPageIndex >= _atlas.pages.length) {
        _selectedPageIndex = 0;
        _selectedRegionIndex = 0;
      } else {
        final regions = _activePage?.regions ?? const [];
        if (_selectedRegionIndex >= regions.length) {
          _selectedRegionIndex = 0;
        }
      }
      if (oldWidget.filePath != widget.filePath ||
          oldWidget.projectRootPath != widget.projectRootPath ||
          prevPageFile != _activePage?.imageFile) {
        unawaited(_loadActivePageImage());
      }
    }
  }

  @override
  void dispose() {
    _loadSeq++;
    _pageImage?.dispose();
    _pageImage = null;
    _searchCtrl.dispose();
    super.dispose();
  }

  ParsedAtlasPage? get _activePage {
    if (_atlas.pages.isEmpty) return null;
    final idx = _selectedPageIndex.clamp(0, _atlas.pages.length - 1);
    return _atlas.pages[idx];
  }

  String? _relativePathForPage(String imageFile) {
    final normalizedImage = imageFile.trim().replaceAll('\\', '/');
    if (normalizedImage.isEmpty ||
        normalizedImage.startsWith('/') ||
        normalizedImage.split('/').any((s) => s == '..')) {
      return null;
    }
    final parent = p.posix.dirname(widget.filePath.replaceAll('\\', '/'));
    if (parent == '.' || parent.isEmpty) return normalizedImage;
    return p.posix.normalize('$parent/$normalizedImage');
  }

  Future<ui.Image> _decodeRgbaPixels(Uint8List rgba, int width, int height) {
    final completer = Completer<ui.Image>();
    ui.decodeImageFromPixels(
      rgba,
      width,
      height,
      ui.PixelFormat.rgba8888,
      completer.complete,
    );
    return completer.future;
  }

  ({int width, int height}) _inferSheetSize(ParsedAtlasPage page) {
    var w = page.width;
    var h = page.height;
    if (w <= 0 || h <= 0) {
      for (final r in page.regions) {
        final rect = _regionBoundsOnSheet(r);
        w = math.max(w, rect.right.ceil());
        h = math.max(h, rect.bottom.ceil());
      }
    }
    return (width: w > 0 ? w : 256, height: h > 0 ? h : 256);
  }

  Future<({ui.Image image, String sourceRel})?> _trySynthesizeFromSource(
    String canonicalRoot,
    ParsedAtlasPage page,
  ) async {
    final sourceRel = findSiblingPixelSourceRelPath(
      rootPath: widget.projectRootPath,
      assetRelPath: widget.filePath,
    );
    if (sourceRel == null) return null;
    final resolvedSource = await resolveSafeMutationPath(
      canonicalRoot,
      sourceRel,
    );
    if (resolvedSource == null) return null;
    final raw = await File(resolvedSource).readAsString();
    final source = parsePixelSourceJson(raw);
    if (source == null) return null;
    final dims = _inferSheetSize(page);
    final rgba = rasterizePixelSourceSheet(
      source: source,
      width: dims.width,
      height: dims.height,
      regions: [
        for (final r in page.regions)
          (
            name: r.name,
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
            rotateDegrees: r.rotateDegrees,
          ),
      ],
    );
    if (rgba == null) return null;
    final image = await _decodeRgbaPixels(rgba, dims.width, dims.height);
    return (image: image, sourceRel: sourceRel);
  }

  Future<void> _loadActivePageImage() async {
    final seq = ++_loadSeq;
    final page = _activePage;
    if (page == null) {
      _replaceImage(null, relPath: null, error: null, loading: false);
      return;
    }
    final relPath = _relativePathForPage(page.imageFile);
    if (relPath == null) {
      _replaceImage(
        null,
        relPath: null,
        error: 'Invalid image path: ${page.imageFile}',
        loading: false,
      );
      return;
    }
    if (mounted) {
      setState(() {
        _loadingImage = true;
        _imageError = null;
        _synthesizedSourceRelPath = null;
        _resolvedImageRelPath = relPath;
      });
    }
    try {
      final root = widget.projectRootPath.trim();
      if (root.isEmpty || !Directory(root).existsSync()) {
        if (seq != _loadSeq || !mounted) return;
        _replaceImage(
          null,
          relPath: relPath,
          error: 'Local project directory is unavailable.',
          loading: false,
        );
        return;
      }
      final canonicalRoot = await Directory(root).resolveSymbolicLinks();
      final resolved = await resolveSafeMutationPath(canonicalRoot, relPath);
      if (resolved == null) {
        if (seq != _loadSeq || !mounted) return;
        _replaceImage(
          null,
          relPath: relPath,
          error: 'Page image is outside project root: ${page.imageFile}',
          loading: false,
        );
        return;
      }
      final file = File(resolved);
      if (!await file.exists()) {
        final synthesized = await _trySynthesizeFromSource(canonicalRoot, page);
        if (synthesized != null) {
          if (seq != _loadSeq || !mounted) {
            synthesized.image.dispose();
            return;
          }
          _replaceImage(
            synthesized.image,
            relPath: relPath,
            synthesizedSourceRelPath: synthesized.sourceRel,
            error: null,
            loading: false,
          );
          return;
        }
        if (seq != _loadSeq || !mounted) return;
        _replaceImage(
          null,
          relPath: relPath,
          error: 'Missing page image: ${page.imageFile}',
          loading: false,
        );
        return;
      }
      final bytes = await file.readAsBytes();
      final codec = await ui.instantiateImageCodec(bytes);
      final frame = await codec.getNextFrame();
      codec.dispose();
      if (seq != _loadSeq || !mounted) {
        frame.image.dispose();
        return;
      }
      _replaceImage(frame.image, relPath: relPath, error: null, loading: false);
    } catch (err) {
      if (seq != _loadSeq || !mounted) return;
      _replaceImage(
        null,
        relPath: relPath,
        error: 'Failed to load ${page.imageFile}: $err',
        loading: false,
      );
    }
  }

  void _replaceImage(
    ui.Image? next, {
    required String? relPath,
    required String? error,
    required bool loading,
    String? synthesizedSourceRelPath,
  }) {
    final prev = _pageImage;
    _pageImage = next;
    if (prev != null && prev != next) {
      prev.dispose();
    }
    if (!mounted) return;
    setState(() {
      _resolvedImageRelPath = relPath;
      _synthesizedSourceRelPath = synthesizedSourceRelPath;
      _imageError = error;
      _loadingImage = loading;
    });
  }

  Rect _regionBoundsOnSheet(ParsedAtlasRegion r) {
    final swap = r.rotateDegrees.abs() % 180 == 90;
    final w = (swap ? r.height : r.width).toDouble();
    final h = (swap ? r.width : r.height).toDouble();
    return Rect.fromLTWH(r.x.toDouble(), r.y.toDouble(), w, h);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final page = _activePage;
    if (page == null) {
      return const SidebarEmptyState(
        icon: Icons.grid_on_outlined,
        title: 'No atlas pages found',
        description: 'Add a page image filename, size header, and region bounds to preview this atlas.',
      );
    }

    final query = _searchCtrl.text.trim().toLowerCase();
    final allRegions = page.regions;
    final filtered = <({int index, ParsedAtlasRegion region})>[
      for (var i = 0; i < allRegions.length; i++)
        if (query.isEmpty ||
            allRegions[i].displayLabel.toLowerCase().contains(query))
          (index: i, region: allRegions[i]),
    ];
    final safeRegionIndex = allRegions.isEmpty
        ? -1
        : _selectedRegionIndex.clamp(0, allRegions.length - 1);
    final selectedRegion = safeRegionIndex >= 0
        ? allRegions[safeRegionIndex]
        : null;

    var sheetW = page.width > 0 ? page.width : (_pageImage?.width ?? 0);
    var sheetH = page.height > 0 ? page.height : (_pageImage?.height ?? 0);
    if (sheetW <= 0 || sheetH <= 0) {
      for (final r in allRegions) {
        final rect = _regionBoundsOnSheet(r);
        sheetW = math.max(sheetW, rect.right.ceil());
        sheetH = math.max(sheetH, rect.bottom.ceil());
      }
    }
    if (sheetW <= 0) sheetW = 256;
    if (sheetH <= 0) sheetH = 256;

    return Column(
      key: const Key('atlas-preview-view'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
          decoration: BoxDecoration(
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Wrap(
            spacing: 8,
            runSpacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              StatusBadge(
                label:
                    '${_atlas.pages.length} ${_atlas.pages.length == 1 ? "page" : "pages"} · ${_atlas.totalRegionCount} regions',
              ),
              Text(
                '$sheetW×$sheetH',
                style: AppTypography.monoStyle(
                  12.0,
                  color: colors.mutedForeground,
                ),
              ),
              if (page.format != null)
                Text(
                  page.format!,
                  style: AppTypography.monoStyle(
                    12.0,
                    color: colors.mutedForeground,
                  ),
                ),
              if (_atlas.pages.length > 1)
                for (var i = 0; i < _atlas.pages.length; i++)
                  ChoiceChip(
                    key: Key('atlas-page-$i'),
                    label: Text(_atlas.pages[i].imageFile),
                    selected: i == _selectedPageIndex,
                    visualDensity: VisualDensity.compact,
                    onSelected: (_) {
                      setState(() {
                        _selectedPageIndex = i;
                        _selectedRegionIndex = 0;
                      });
                      unawaited(_loadActivePageImage());
                    },
                  ),
              if ((_synthesizedSourceRelPath ?? _resolvedImageRelPath) !=
                      null &&
                  widget.onOpenMemberFile != null)
                OutlinedButton.icon(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => widget.onOpenMemberFile!(
                    _synthesizedSourceRelPath ?? _resolvedImageRelPath!,
                  ),
                  icon: Icon(
                    _synthesizedSourceRelPath != null
                        ? Icons.data_object_outlined
                        : Icons.image_outlined,
                    size: 13,
                  ),
                  label: Text(
                    _synthesizedSourceRelPath != null
                        ? p.posix.basename(_synthesizedSourceRelPath!)
                        : page.imageFile,
                  ),
                ),
            ],
          ),
        ),
        if (_synthesizedSourceRelPath != null)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            color: colors.tintFill(colors.info),
            child: Text(
              'Preview synthesized from ${p.posix.basename(_synthesizedSourceRelPath!)} (${page.imageFile} not generated yet).',
              style: TextStyle(fontSize: 12.5, color: colors.infoText),
            ),
          )
        else if (_imageError != null)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            color: colors.tintFill(colors.warning),
            child: Text(
              _imageError!,
              style: TextStyle(fontSize: 12.5, color: colors.warningText),
            ),
          ),
        Expanded(
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(
                child: ColoredBox(
                  key: const Key('atlas-preview-stage'),
                  color: colors.background,
                  child: _loadingImage
                      ? const Center(
                          child: SizedBox(
                            width: 20,
                            height: 20,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          ),
                        )
                      : InteractiveViewer(
                          minScale: 0.25,
                          maxScale: 8.0,
                          child: Center(
                            child: Padding(
                              padding: const EdgeInsets.all(16),
                              child: AspectRatio(
                                aspectRatio: sheetW / sheetH,
                                child: LayoutBuilder(
                                  builder: (context, constraints) {
                                    final drawSize = constraints.biggest;
                                    final sx = drawSize.width / sheetW;
                                    final sy = drawSize.height / sheetH;
                                    return GestureDetector(
                                      behavior: HitTestBehavior.opaque,
                                      onTapUp: (details) {
                                        final ix =
                                            details.localPosition.dx / sx;
                                        final iy =
                                            details.localPosition.dy / sy;
                                        for (
                                          var i = allRegions.length - 1;
                                          i >= 0;
                                          i--
                                        ) {
                                          if (_regionBoundsOnSheet(
                                            allRegions[i],
                                          ).contains(Offset(ix, iy))) {
                                            setState(
                                              () => _selectedRegionIndex = i,
                                            );
                                            break;
                                          }
                                        }
                                      },
                                      child: CustomPaint(
                                        size: drawSize,
                                        painter: _AtlasSheetPainter(
                                          image: _pageImage,
                                          sheetWidth: sheetW.toDouble(),
                                          sheetHeight: sheetH.toDouble(),
                                          regions: allRegions,
                                          selectedIndex: safeRegionIndex,
                                          rectForRegion: _regionBoundsOnSheet,
                                          isDark:
                                              colors.brightness ==
                                              Brightness.dark,
                                        ),
                                      ),
                                    );
                                  },
                                ),
                              ),
                            ),
                          ),
                        ),
                ),
              ),
              Container(
                width: 240,
                decoration: BoxDecoration(
                  color: colors.sidebar,
                  border: Border(left: BorderSide(color: colors.hairline)),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (selectedRegion != null) ...[
                      Padding(
                        padding: const EdgeInsets.all(10),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            Container(
                              height: 112,
                              decoration: BoxDecoration(
                                color: colors.background,
                                borderRadius: BorderRadius.circular(6),
                                border: Border.all(color: colors.hairline),
                              ),
                              clipBehavior: Clip.antiAlias,
                              child: CustomPaint(
                                painter: _AtlasRegionPreviewPainter(
                                  image: _pageImage,
                                  region: selectedRegion,
                                  sheetRect: _regionBoundsOnSheet(
                                    selectedRegion,
                                  ),
                                  isDark: colors.brightness == Brightness.dark,
                                ),
                              ),
                            ),
                            const SizedBox(height: 8),
                            Text(
                              selectedRegion.displayLabel,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 13.5,
                                fontWeight: FontWeight.w600,
                                color: colors.foregroundStrong,
                              ),
                            ),
                            const SizedBox(height: 2),
                            Text(
                              'bounds: ${selectedRegion.x},${selectedRegion.y} · ${selectedRegion.width}×${selectedRegion.height}',
                              style: AppTypography.monoStyle(
                                11.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                            Text(
                              'orig: ${selectedRegion.origWidth}×${selectedRegion.origHeight}'
                              '${selectedRegion.isRotated ? " · rot ${selectedRegion.rotateDegrees}°" : ""}',
                              style: AppTypography.monoStyle(
                                11.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ],
                        ),
                      ),
                      Divider(height: 1, color: colors.hairline),
                    ],
                    Padding(
                      padding: const EdgeInsets.fromLTRB(8, 8, 8, 6),
                      child: SearchField(
                        compact: true,
                        controller: _searchCtrl,
                        hintText: 'Filter regions…',
                        onChanged: (_) => setState(() {}),
                        onClear: () {
                          _searchCtrl.clear();
                          setState(() {});
                        },
                      ),
                    ),
                    Expanded(
                      child: ListView.builder(
                        padding: const EdgeInsets.symmetric(horizontal: 6),
                        itemCount: filtered.length,
                        itemBuilder: (context, idx) {
                          final item = filtered[idx];
                          final region = item.region;
                          final selected = item.index == safeRegionIndex;
                          final keyId = region.index >= 0
                              ? '${region.name}-${region.index}'
                              : region.name;
                          return Padding(
                            padding: const EdgeInsets.only(bottom: 1),
                            child: TapSurface(
                              key: Key('atlas-region-$keyId'),
                              borderRadius: AppRadii.radiusSm,
                              selected: selected,
                              selectedColor: colors.sidebarAccent,
                              onTap: () => setState(
                                () => _selectedRegionIndex = item.index,
                              ),
                              child: SizedBox(
                                height: 26,
                                child: Padding(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 8,
                                  ),
                                  child: Row(
                                    children: [
                                      Expanded(
                                        child: Text(
                                          region.displayLabel,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 12.5,
                                            fontWeight: selected
                                                ? FontWeight.w600
                                                : FontWeight.w400,
                                            color: selected
                                                ? colors.foregroundStrong
                                                : colors.foreground,
                                          ),
                                        ),
                                      ),
                                      Text(
                                        '${region.width}×${region.height}',
                                        style: AppTypography.monoStyle(
                                          11.5,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          );
                        },
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

void _drawCheckerboard(
  Canvas canvas,
  Size size, {
  required bool isDark,
  double tile = 10,
}) {
  final a = Paint()
    ..color = isDark ? const Color(0xFF1A1E26) : const Color(0xFFF3F4F6);
  final b = Paint()
    ..color = isDark ? const Color(0xFF232833) : const Color(0xFFE5E7EB);
  canvas.drawRect(Offset.zero & size, a);
  for (var y = 0.0; y < size.height; y += tile) {
    final row = (y / tile).floor();
    for (var x = (row.isEven ? 0.0 : tile); x < size.width; x += tile * 2) {
      canvas.drawRect(Rect.fromLTWH(x, y, tile, tile), b);
    }
  }
}

class _AtlasSheetPainter extends CustomPainter {
  _AtlasSheetPainter({
    required this.image,
    required this.sheetWidth,
    required this.sheetHeight,
    required this.regions,
    required this.selectedIndex,
    required this.rectForRegion,
    required this.isDark,
  });

  final ui.Image? image;
  final double sheetWidth;
  final double sheetHeight;
  final List<ParsedAtlasRegion> regions;
  final int selectedIndex;
  final Rect Function(ParsedAtlasRegion) rectForRegion;
  final bool isDark;

  @override
  void paint(Canvas canvas, Size size) {
    _drawCheckerboard(canvas, size, isDark: isDark, tile: 12);
    final dst = Offset.zero & size;
    if (image != null) {
      final src = Rect.fromLTWH(
        0,
        0,
        image!.width.toDouble(),
        image!.height.toDouble(),
      );
      canvas.drawImageRect(
        image!,
        src,
        dst,
        Paint()..filterQuality = FilterQuality.none,
      );
    }
    final sx = size.width / sheetWidth;
    final sy = size.height / sheetHeight;
    final ink = isDark ? Colors.white : const Color(0xFF141417);
    final normalStroke = Paint()
      ..color = ink.withValues(alpha: 0.45)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    final selectedStroke = Paint()
      ..color = _atlasSelectionColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    final selectedFill = Paint()
      ..color = _atlasSelectionColor.withValues(alpha: 0.2);

    final placeholderFill = Paint()..color = ink.withValues(alpha: 0.08);
    for (var i = 0; i < regions.length; i++) {
      final raw = rectForRegion(regions[i]);
      final rect = Rect.fromLTWH(
        raw.left * sx,
        raw.top * sy,
        raw.width * sx,
        raw.height * sy,
      );
      if (i == selectedIndex) {
        canvas.drawRect(rect, selectedFill);
        canvas.drawRect(rect, selectedStroke);
      } else {
        if (image == null) canvas.drawRect(rect, placeholderFill);
        canvas.drawRect(rect, normalStroke);
      }
      if (image == null && rect.width >= 24 && rect.height >= 14) {
        canvas.save();
        canvas.clipRect(rect.deflate(2));
        final tp = TextPainter(
          text: TextSpan(
            text: regions[i].name,
            style: TextStyle(
              fontSize: 11.5,
              color: ink.withValues(alpha: 0.85),
            ),
          ),
          maxLines: 2,
          ellipsis: '…',
          textDirection: TextDirection.ltr,
        )..layout(maxWidth: math.max(1.0, rect.width - 6));
        tp.paint(canvas, Offset(rect.left + 3, rect.top + 3));
        canvas.restore();
      }
    }
  }

  @override
  bool shouldRepaint(covariant _AtlasSheetPainter oldDelegate) =>
      oldDelegate.image != image ||
      oldDelegate.selectedIndex != selectedIndex ||
      oldDelegate.regions != regions ||
      oldDelegate.isDark != isDark;
}

class _AtlasRegionPreviewPainter extends CustomPainter {
  _AtlasRegionPreviewPainter({
    required this.image,
    required this.region,
    required this.sheetRect,
    required this.isDark,
  });

  final ui.Image? image;
  final ParsedAtlasRegion region;
  final Rect sheetRect;
  final bool isDark;

  @override
  void paint(Canvas canvas, Size size) {
    _drawCheckerboard(canvas, size, isDark: isDark, tile: 8);
    if (image == null || sheetRect.width <= 0 || sheetRect.height <= 0) {
      final ink = isDark ? Colors.white : const Color(0xFF141417);
      final frame = (Offset.zero & size).deflate(10);
      canvas.drawRect(frame, Paint()..color = ink.withValues(alpha: 0.06));
      canvas.drawRect(
        frame,
        Paint()
          ..color = _atlasSelectionColor.withValues(alpha: 0.7)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.5,
      );
      final tp = TextPainter(
        text: TextSpan(
          text:
              '${region.displayLabel}\n${region.width}×${region.height}\nMissing image',
          style: TextStyle(
            fontSize: 11.5,
            height: 1.35,
            color: ink.withValues(alpha: 0.78),
          ),
        ),
        textAlign: TextAlign.center,
        maxLines: 3,
        ellipsis: '…',
        textDirection: TextDirection.ltr,
      )..layout(maxWidth: math.max(1.0, frame.width - 12));
      tp.paint(
        canvas,
        Offset((size.width - tp.width) / 2, (size.height - tp.height) / 2),
      );
      return;
    }
    final pad = 10.0;
    final availW = math.max(1.0, size.width - pad * 2);
    final availH = math.max(1.0, size.height - pad * 2);
    final targetW = math.max(1.0, region.width.toDouble());
    final targetH = math.max(1.0, region.height.toDouble());
    final scale = math.min(availW / targetW, availH / targetH);
    final dw = targetW * scale;
    final dh = targetH * scale;
    final cx = size.width / 2;
    final cy = size.height / 2;

    canvas.save();
    canvas.translate(cx, cy);
    if (region.rotateDegrees % 360 != 0) {
      canvas.rotate(-region.rotateDegrees * math.pi / 180.0);
    }
    final drawW = region.rotateDegrees.abs() % 180 == 90 ? dh : dw;
    final drawH = region.rotateDegrees.abs() % 180 == 90 ? dw : dh;
    canvas.drawImageRect(
      image!,
      sheetRect,
      Rect.fromCenter(center: Offset.zero, width: drawW, height: drawH),
      Paint()..filterQuality = FilterQuality.none,
    );
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _AtlasRegionPreviewPainter oldDelegate) =>
      oldDelegate.image != image ||
      oldDelegate.region != region ||
      oldDelegate.sheetRect != sheetRect ||
      oldDelegate.isDark != isDark;
}
