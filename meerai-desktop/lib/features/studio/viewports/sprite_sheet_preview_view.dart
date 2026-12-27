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
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';

const Color _spriteSelectionColor = Color(0xFF2563EB);

class SpriteSheetPreviewView extends StatefulWidget {
  const SpriteSheetPreviewView({
    super.key,
    required this.projectRootPath,
    required this.filePath,
    required this.rawJson,
    this.onOpenMemberFile,
  });

  final String projectRootPath;
  final String filePath;
  final String rawJson;
  final ValueChanged<String>? onOpenMemberFile;

  @override
  State<SpriteSheetPreviewView> createState() => _SpriteSheetPreviewViewState();
}

class _SpriteSheetPreviewViewState extends State<SpriteSheetPreviewView> {
  late ParsedSpriteSheet _sheet;
  String _selectedTag = '';
  int _activePosition = 0;
  bool _playing = false;
  Timer? _playTimer;
  ui.Image? _sheetImage;
  String? _resolvedImageRelPath;
  String? _synthesizedSourceRelPath;
  String? _imageError;
  bool _loadingImage = false;
  int _loadSeq = 0;

  @override
  void initState() {
    super.initState();
    _sheet = parseSpriteSheetJson(widget.rawJson);
    unawaited(_loadSheetImage());
  }

  @override
  void didUpdateWidget(covariant SpriteSheetPreviewView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.rawJson != widget.rawJson ||
        oldWidget.filePath != widget.filePath ||
        oldWidget.projectRootPath != widget.projectRootPath) {
      final prevImg = _sheet.imageFile;
      _sheet = parseSpriteSheetJson(widget.rawJson);
      final validTags = _sheet.tags.map((t) => t.name).toSet();
      if (_selectedTag.isNotEmpty && !validTags.contains(_selectedTag)) {
        _selectedTag = '';
      }
      final indices = _activeFrameIndices;
      if (_activePosition >= indices.length) _activePosition = 0;
      if (oldWidget.filePath != widget.filePath ||
          oldWidget.projectRootPath != widget.projectRootPath ||
          prevImg != _sheet.imageFile) {
        unawaited(_loadSheetImage());
      }
    }
  }

  @override
  void dispose() {
    _stopPlayback();
    _loadSeq++;
    _sheetImage?.dispose();
    _sheetImage = null;
    super.dispose();
  }

  List<int> get _activeFrameIndices {
    if (_sheet.frames.isEmpty) return const [];
    if (_selectedTag.isEmpty) {
      return List<int>.generate(_sheet.frames.length, (i) => i);
    }
    final tag = _sheet.tags.where((t) => t.name == _selectedTag).firstOrNull;
    if (tag == null) {
      return List<int>.generate(_sheet.frames.length, (i) => i);
    }
    final start = tag.from.clamp(0, _sheet.frames.length - 1);
    final end = tag.to.clamp(start, _sheet.frames.length - 1);
    return [for (var i = start; i <= end; i++) i];
  }

  void _stopPlayback() {
    _playTimer?.cancel();
    _playTimer = null;
  }

  void _scheduleNextFrame() {
    _stopPlayback();
    if (!_playing || !mounted) return;
    final indices = _activeFrameIndices;
    if (indices.length <= 1) return;
    final currentIdx = indices[_activePosition.clamp(0, indices.length - 1)];
    final delayMs = _sheet.frames[currentIdx].durationMs.clamp(16, 2000);
    _playTimer = Timer(Duration(milliseconds: delayMs), () {
      if (!mounted || !_playing) return;
      final nextIndices = _activeFrameIndices;
      if (nextIndices.isEmpty) return;
      setState(() {
        _activePosition = (_activePosition + 1) % nextIndices.length;
      });
      _scheduleNextFrame();
    });
  }

  void _togglePlaying() {
    final indices = _activeFrameIndices;
    if (indices.length <= 1) return;
    setState(() => _playing = !_playing);
    if (_playing) {
      _scheduleNextFrame();
    } else {
      _stopPlayback();
    }
  }

  String? _relativePathForImage(String imageFile) {
    final norm = imageFile.trim().replaceAll('\\', '/');
    if (norm.isEmpty ||
        norm.startsWith('/') ||
        norm.split('/').any((s) => s == '..')) {
      return null;
    }
    final parent = p.posix.dirname(widget.filePath.replaceAll('\\', '/'));
    if (parent == '.' || parent.isEmpty) return norm;
    return p.posix.normalize('$parent/$norm');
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

  ({int width, int height}) _inferSheetSize() {
    var w = _sheet.width;
    var h = _sheet.height;
    if (w <= 0 || h <= 0) {
      for (final f in _sheet.frames) {
        w = math.max(w, f.x + f.width);
        h = math.max(h, f.y + f.height);
      }
    }
    return (width: w > 0 ? w : 128, height: h > 0 ? h : 128);
  }

  Future<({ui.Image image, String sourceRel})?> _trySynthesizeFromSource(
    String canonicalRoot,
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
    final dims = _inferSheetSize();
    final rgba = rasterizePixelSourceSheet(
      source: source,
      width: dims.width,
      height: dims.height,
      regions: [
        for (final f in _sheet.frames)
          (
            name: f.name,
            x: f.x,
            y: f.y,
            width: f.width,
            height: f.height,
            rotateDegrees: f.rotated ? 90 : 0,
          ),
      ],
    );
    if (rgba == null) return null;
    final image = await _decodeRgbaPixels(rgba, dims.width, dims.height);
    return (image: image, sourceRel: sourceRel);
  }

  Future<void> _loadSheetImage() async {
    final seq = ++_loadSeq;
    final imgName = _sheet.imageFile;
    if (imgName == null || imgName.isEmpty) {
      _replaceImage(
        null,
        relPath: null,
        error: 'Sprite sheet JSON does not specify meta.image.',
        loading: false,
      );
      return;
    }
    final relPath = _relativePathForImage(imgName);
    if (relPath == null) {
      _replaceImage(
        null,
        relPath: null,
        error: 'Invalid image path: $imgName',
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
          error: 'Sheet image is outside project root: $imgName',
          loading: false,
        );
        return;
      }
      final file = File(resolved);
      if (!await file.exists()) {
        final synthesized = await _trySynthesizeFromSource(canonicalRoot);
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
          error: 'Missing sheet image: $imgName',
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
      _replaceImage(
        frame.image,
        relPath: relPath,
        error: null,
        loading: false,
      );
    } catch (err) {
      if (seq != _loadSeq || !mounted) return;
      _replaceImage(
        null,
        relPath: relPath,
        error: 'Failed to load $imgName: $err',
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
    final prev = _sheetImage;
    _sheetImage = next;
    if (prev != null && prev != next) prev.dispose();
    if (!mounted) return;
    setState(() {
      _resolvedImageRelPath = relPath;
      _synthesizedSourceRelPath = synthesizedSourceRelPath;
      _imageError = error;
      _loadingImage = loading;
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (_sheet.rawError != null) {
      return SidebarEmptyState(
        icon: Icons.error_outline,
        title: 'Invalid sprite sheet JSON',
        description: _sheet.rawError!,
      );
    }
    if (_sheet.frames.isEmpty) {
      return const SidebarEmptyState(
        icon: Icons.animation_outlined,
        title: 'No sprite frames found',
        description: 'Add a frames map or list to preview this sprite sheet.',
      );
    }

    final activeIndices = _activeFrameIndices;
    final safePos = _activePosition.clamp(0, activeIndices.length - 1);
    final selectedGlobalIndex = activeIndices[safePos];
    final selectedFrame = _sheet.frames[selectedGlobalIndex];

    var sheetW = _sheet.width > 0 ? _sheet.width : (_sheetImage?.width ?? 0);
    var sheetH = _sheet.height > 0 ? _sheet.height : (_sheetImage?.height ?? 0);
    if (sheetW <= 0 || sheetH <= 0) {
      for (final f in _sheet.frames) {
        sheetW = math.max(sheetW, f.x + f.width);
        sheetH = math.max(sheetH, f.y + f.height);
      }
    }
    if (sheetW <= 0) sheetW = 128;
    if (sheetH <= 0) sheetH = 128;

    return Column(
      key: const Key('sprite-sheet-preview-view'),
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
              OutlinedButton.icon(
                key: const Key('sprite-play-toggle'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: activeIndices.length <= 1 ? null : _togglePlaying,
                icon: Icon(
                  _playing ? Icons.pause : Icons.play_arrow,
                  size: 14,
                ),
                label: Text(_playing ? 'Pause' : 'Play'),
              ),
              if (_sheet.tags.isNotEmpty)
                SizedBox(
                  width: 140,
                  child: Select<String>(
                    dense: true,
                    value: _selectedTag,
                    options: [
                      const SelectOption(value: '', label: 'All frames'),
                      for (final tag in _sheet.tags)
                        SelectOption(value: tag.name, label: tag.name),
                    ],
                    onChanged: (next) {
                      setState(() {
                        _selectedTag = next ?? '';
                        _activePosition = 0;
                      });
                      if (_playing) _scheduleNextFrame();
                    },
                  ),
                ),
              StatusBadge(
                label: 'Frame ${safePos + 1}/${activeIndices.length}',
              ),
              Text(
                '$sheetW×$sheetH',
                style: AppTypography.monoStyle(
                  12.0,
                  color: colors.mutedForeground,
                ),
              ),
              if ((_synthesizedSourceRelPath ?? _resolvedImageRelPath) != null &&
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
                        : (_sheet.imageFile ?? 'Image'),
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
              'Preview synthesized from ${p.posix.basename(_synthesizedSourceRelPath!)} (${_sheet.imageFile ?? "image"} not generated yet).',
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
                  key: const Key('sprite-sheet-stage'),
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
                                child: CustomPaint(
                                  painter: _SpriteSheetPainter(
                                    image: _sheetImage,
                                    sheetWidth: sheetW.toDouble(),
                                    sheetHeight: sheetH.toDouble(),
                                    frames: _sheet.frames,
                                    selectedIndex: selectedGlobalIndex,
                                    isDark:
                                        colors.brightness == Brightness.dark,
                                  ),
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
                              painter: _SpriteFramePainter(
                                image: _sheetImage,
                                frame: selectedFrame,
                                isDark: colors.brightness == Brightness.dark,
                              ),
                            ),
                          ),
                          const SizedBox(height: 8),
                          Text(
                            selectedFrame.name,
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
                            '${selectedFrame.x},${selectedFrame.y} · ${selectedFrame.width}×${selectedFrame.height} · ${selectedFrame.durationMs}ms',
                            style: AppTypography.monoStyle(
                              11.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ],
                      ),
                    ),
                    Divider(height: 1, color: colors.hairline),
                    Expanded(
                      child: ListView.builder(
                        padding: const EdgeInsets.all(6),
                        itemCount: activeIndices.length,
                        itemBuilder: (context, pos) {
                          final frameIdx = activeIndices[pos];
                          final frame = _sheet.frames[frameIdx];
                          final selected = pos == safePos;
                          return Padding(
                            padding: const EdgeInsets.only(bottom: 1),
                            child: TapSurface(
                              key: Key('sprite-frame-$frameIdx'),
                              borderRadius: AppRadii.radiusSm,
                              selected: selected,
                              selectedColor: colors.sidebarAccent,
                              onTap: () {
                                setState(() => _activePosition = pos);
                                if (_playing) _scheduleNextFrame();
                              },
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
                                          frame.name,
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
                                        '${frame.durationMs}ms',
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

void _drawSpriteChecker(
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

class _SpriteSheetPainter extends CustomPainter {
  _SpriteSheetPainter({
    required this.image,
    required this.sheetWidth,
    required this.sheetHeight,
    required this.frames,
    required this.selectedIndex,
    required this.isDark,
  });

  final ui.Image? image;
  final double sheetWidth;
  final double sheetHeight;
  final List<ParsedSpriteFrame> frames;
  final int selectedIndex;
  final bool isDark;

  @override
  void paint(Canvas canvas, Size size) {
    _drawSpriteChecker(canvas, size, isDark: isDark, tile: 12);
    if (image != null) {
      canvas.drawImageRect(
        image!,
        Rect.fromLTWH(0, 0, image!.width.toDouble(), image!.height.toDouble()),
        Offset.zero & size,
        Paint()..filterQuality = FilterQuality.none,
      );
    }
    final sx = size.width / sheetWidth;
    final sy = size.height / sheetHeight;
    final ink = isDark ? Colors.white : const Color(0xFF141417);
    final normal = Paint()
      ..color = ink.withValues(alpha: 0.4)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    final active = Paint()
      ..color = _spriteSelectionColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    final activeFill = Paint()
      ..color = _spriteSelectionColor.withValues(alpha: 0.2);

    final placeholderFill = Paint()..color = ink.withValues(alpha: 0.08);
    for (var i = 0; i < frames.length; i++) {
      final f = frames[i];
      final rect = Rect.fromLTWH(
        f.x * sx,
        f.y * sy,
        f.width * sx,
        f.height * sy,
      );
      if (i == selectedIndex) {
        canvas.drawRect(rect, activeFill);
        canvas.drawRect(rect, active);
      } else {
        if (image == null) canvas.drawRect(rect, placeholderFill);
        canvas.drawRect(rect, normal);
      }
      if (image == null && rect.width >= 24 && rect.height >= 14) {
        canvas.save();
        canvas.clipRect(rect.deflate(2));
        final tp = TextPainter(
          text: TextSpan(
            text: f.name,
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
  bool shouldRepaint(covariant _SpriteSheetPainter oldDelegate) =>
      oldDelegate.image != image ||
      oldDelegate.selectedIndex != selectedIndex ||
      oldDelegate.frames != frames ||
      oldDelegate.isDark != isDark;
}

class _SpriteFramePainter extends CustomPainter {
  _SpriteFramePainter({
    required this.image,
    required this.frame,
    required this.isDark,
  });

  final ui.Image? image;
  final ParsedSpriteFrame frame;
  final bool isDark;

  @override
  void paint(Canvas canvas, Size size) {
    _drawSpriteChecker(canvas, size, isDark: isDark, tile: 8);
    if (image == null || frame.width <= 0 || frame.height <= 0) {
      final ink = isDark ? Colors.white : const Color(0xFF141417);
      final box = (Offset.zero & size).deflate(10);
      canvas.drawRect(
        box,
        Paint()..color = ink.withValues(alpha: 0.06),
      );
      canvas.drawRect(
        box,
        Paint()
          ..color = _spriteSelectionColor.withValues(alpha: 0.7)
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.5,
      );
      final tp = TextPainter(
        text: TextSpan(
          text: '${frame.name}\n${frame.width}×${frame.height}\nMissing image',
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
      )..layout(maxWidth: math.max(1.0, box.width - 12));
      tp.paint(
        canvas,
        Offset(
          (size.width - tp.width) / 2,
          (size.height - tp.height) / 2,
        ),
      );
      return;
    }
    final pad = 10.0;
    final availW = math.max(1.0, size.width - pad * 2);
    final availH = math.max(1.0, size.height - pad * 2);
    final scale = math.min(availW / frame.width, availH / frame.height);
    final dw = frame.width * scale;
    final dh = frame.height * scale;
    canvas.drawImageRect(
      image!,
      Rect.fromLTWH(
        frame.x.toDouble(),
        frame.y.toDouble(),
        frame.width.toDouble(),
        frame.height.toDouble(),
      ),
      Rect.fromCenter(
        center: Offset(size.width / 2, size.height / 2),
        width: dw,
        height: dh,
      ),
      Paint()..filterQuality = FilterQuality.none,
    );
  }

  @override
  bool shouldRepaint(covariant _SpriteFramePainter oldDelegate) =>
      oldDelegate.image != image ||
      oldDelegate.frame != frame ||
      oldDelegate.isDark != isDark;
}
