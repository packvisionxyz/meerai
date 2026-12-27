import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:path/path.dart' as p;

const int maxBundleMetaReadBytes = 128 * 1024;
const int maxPixelSourceReadBytes = 512 * 1024;

const Set<String> _atlasSidecarExts = {
  '.atlas.json',
  '.manifest.json',
  '.source.json',
  '.pack.json',
};

const Set<String> _spriteSidecarExts = {
  '.manifest.json',
  '.source.json',
  '.pack.json',
};

const Set<String> _bundleImageExts = {
  '.png',
  '.jpg',
  '.jpeg',
  '.webp',
  '.gif',
  '.bmp',
};

const Set<String> _bundleMetaReadableExts = {
  '.atlas',
  '.json',
  '.gltf',
  '.mtl',
  '.tmj',
  '.ldtk',
};

enum WorkspaceBundleKind {
  package,
  spine,
  atlas,
  spriteSheet,
  model3d,
  tilemap,
  edaProject,
}

String workspaceBundleKindLabel(WorkspaceBundleKind kind) => switch (kind) {
  WorkspaceBundleKind.package => 'Bundle',
  WorkspaceBundleKind.spine => 'Spine',
  WorkspaceBundleKind.atlas => 'Atlas',
  WorkspaceBundleKind.spriteSheet => 'Sprite',
  WorkspaceBundleKind.model3d => '3D',
  WorkspaceBundleKind.tilemap => 'Tilemap',
  WorkspaceBundleKind.edaProject => 'EDA',
};

class WorkspaceAssetBundle {
  const WorkspaceAssetBundle({
    required this.id,
    required this.displayName,
    required this.kind,
    required this.primaryRelPath,
    required this.memberRelPaths,
    this.packageDirRelPath,
  });

  final String id;
  final String displayName;
  final WorkspaceBundleKind kind;
  final String primaryRelPath;
  final List<String> memberRelPaths;
  final String? packageDirRelPath;

  int get fileCount => memberRelPaths.length;
  bool get isPackage => packageDirRelPath != null;
}

class ParsedAtlasRegion {
  const ParsedAtlasRegion({
    required this.name,
    required this.pageIndex,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.origWidth,
    required this.origHeight,
    this.offsetX = 0,
    this.offsetY = 0,
    this.rotateDegrees = 0,
    this.index = -1,
  });

  final String name;
  final int pageIndex;
  final int x;
  final int y;
  final int width;
  final int height;
  final int origWidth;
  final int origHeight;
  final int offsetX;
  final int offsetY;
  final int rotateDegrees;
  final int index;

  bool get isRotated => rotateDegrees % 360 != 0;

  String get displayLabel => index >= 0 ? '$name #$index' : name;
}

class ParsedAtlasPage {
  const ParsedAtlasPage({
    required this.imageFile,
    required this.width,
    required this.height,
    required this.regions,
    this.format,
    this.filter,
    this.repeat,
  });

  final String imageFile;
  final int width;
  final int height;
  final List<ParsedAtlasRegion> regions;
  final String? format;
  final String? filter;
  final String? repeat;
}

class ParsedTextureAtlas {
  const ParsedTextureAtlas({
    required this.pages,
    this.rawError,
  });

  final List<ParsedAtlasPage> pages;
  final String? rawError;

  int get totalRegionCount {
    var count = 0;
    for (final page in pages) {
      count += page.regions.length;
    }
    return count;
  }
}

class ParsedSpriteFrame {
  const ParsedSpriteFrame({
    required this.name,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.sourceWidth,
    required this.sourceHeight,
    this.spriteSourceX = 0,
    this.spriteSourceY = 0,
    this.rotated = false,
    this.trimmed = false,
    this.durationMs = 100,
  });

  final String name;
  final int x;
  final int y;
  final int width;
  final int height;
  final int sourceWidth;
  final int sourceHeight;
  final int spriteSourceX;
  final int spriteSourceY;
  final bool rotated;
  final bool trimmed;
  final int durationMs;
}

class ParsedSpriteTag {
  const ParsedSpriteTag({
    required this.name,
    required this.from,
    required this.to,
    this.direction = 'forward',
  });

  final String name;
  final int from;
  final int to;
  final String direction;
}

class ParsedSpriteSheet {
  const ParsedSpriteSheet({
    required this.imageFile,
    required this.width,
    required this.height,
    required this.frames,
    required this.tags,
    this.rawError,
  });

  final String? imageFile;
  final int width;
  final int height;
  final List<ParsedSpriteFrame> frames;
  final List<ParsedSpriteTag> tags;
  final String? rawError;
}

List<int> _parseIntList(String raw) {
  final parts = raw.split(',');
  final out = <int>[];
  for (final part in parts) {
    final parsed = int.tryParse(part.trim());
    if (parsed == null) continue;
    out.add(parsed);
  }
  return out;
}

int _parseRotateDegrees(String raw) {
  final lower = raw.trim().toLowerCase();
  if (lower == 'true') return 90;
  if (lower == 'false' || lower.isEmpty) return 0;
  return int.tryParse(lower) ?? 0;
}

ParsedTextureAtlas parseTextureAtlas(String raw) {
  final lines = raw.replaceAll('\r\n', '\n').replaceAll('\r', '\n').split('\n');
  final pages = <ParsedAtlasPage>[];

  String? pageImage;
  var pageWidth = 0;
  var pageHeight = 0;
  String? pageFormat;
  String? pageFilter;
  String? pageRepeat;
  var pageRegions = <ParsedAtlasRegion>[];

  String? regionName;
  var rx = 0;
  var ry = 0;
  var rw = 0;
  var rh = 0;
  var origW = 0;
  var origH = 0;
  var offX = 0;
  var offY = 0;
  var rotate = 0;
  var regionIndex = -1;

  void flushRegion() {
    if (regionName == null || pageImage == null) return;
    pageRegions.add(
      ParsedAtlasRegion(
        name: regionName!,
        pageIndex: pages.length,
        x: rx,
        y: ry,
        width: rw,
        height: rh,
        origWidth: origW > 0 ? origW : rw,
        origHeight: origH > 0 ? origH : rh,
        offsetX: offX,
        offsetY: offY,
        rotateDegrees: rotate,
        index: regionIndex,
      ),
    );
    regionName = null;
    rx = 0;
    ry = 0;
    rw = 0;
    rh = 0;
    origW = 0;
    origH = 0;
    offX = 0;
    offY = 0;
    rotate = 0;
    regionIndex = -1;
  }

  void flushPage() {
    flushRegion();
    if (pageImage == null) return;
    pages.add(
      ParsedAtlasPage(
        imageFile: pageImage!,
        width: pageWidth,
        height: pageHeight,
        format: pageFormat,
        filter: pageFilter,
        repeat: pageRepeat,
        regions: List.unmodifiable(pageRegions),
      ),
    );
    pageImage = null;
    pageWidth = 0;
    pageHeight = 0;
    pageFormat = null;
    pageFilter = null;
    pageRepeat = null;
    pageRegions = <ParsedAtlasRegion>[];
  }

  for (final rawLine in lines) {
    final trimmed = rawLine.trim();
    if (trimmed.isEmpty) {
      if (pageImage != null) {
        flushPage();
      }
      continue;
    }

    if (pageImage == null) {
      pageImage = trimmed;
      continue;
    }

    final colon = trimmed.indexOf(':');
    if (colon < 0) {
      flushRegion();
      regionName = trimmed;
      continue;
    }

    final key = trimmed.substring(0, colon).trim().toLowerCase();
    final value = trimmed.substring(colon + 1).trim();

    if (regionName == null) {
      switch (key) {
        case 'size':
          final nums = _parseIntList(value);
          if (nums.length >= 2) {
            pageWidth = nums[0];
            pageHeight = nums[1];
          }
        case 'format':
          pageFormat = value;
        case 'filter':
          pageFilter = value;
        case 'repeat':
          pageRepeat = value;
      }
      continue;
    }

    switch (key) {
      case 'bounds':
        final nums = _parseIntList(value);
        if (nums.length >= 4) {
          rx = nums[0];
          ry = nums[1];
          rw = nums[2];
          rh = nums[3];
        }
      case 'offsets':
        final nums = _parseIntList(value);
        if (nums.length >= 4) {
          offX = nums[0];
          offY = nums[1];
          origW = nums[2];
          origH = nums[3];
        }
      case 'xy':
        final nums = _parseIntList(value);
        if (nums.length >= 2) {
          rx = nums[0];
          ry = nums[1];
        }
      case 'size':
        final nums = _parseIntList(value);
        if (nums.length >= 2) {
          rw = nums[0];
          rh = nums[1];
        }
      case 'orig':
        final nums = _parseIntList(value);
        if (nums.length >= 2) {
          origW = nums[0];
          origH = nums[1];
        }
      case 'offset':
        final nums = _parseIntList(value);
        if (nums.length >= 2) {
          offX = nums[0];
          offY = nums[1];
        }
      case 'rotate':
        rotate = _parseRotateDegrees(value);
      case 'index':
        regionIndex = int.tryParse(value) ?? -1;
    }
  }

  flushPage();
  return ParsedTextureAtlas(pages: List.unmodifiable(pages));
}

int _readInt(Object? value, [int fallback = 0]) {
  if (value is num) return value.round();
  if (value is String) return int.tryParse(value.trim()) ?? fallback;
  return fallback;
}

ParsedSpriteFrame? _parseSpriteFrameEntry(
  String fallbackName,
  Map<String, dynamic> raw,
) {
  final name = (raw['filename']?.toString() ?? fallbackName).trim();
  final frameMap = raw['frame'];
  final x = frameMap is Map ? _readInt(frameMap['x']) : _readInt(raw['x']);
  final y = frameMap is Map ? _readInt(frameMap['y']) : _readInt(raw['y']);
  final w = frameMap is Map
      ? _readInt(frameMap['w'] ?? frameMap['width'])
      : _readInt(raw['w'] ?? raw['width']);
  final h = frameMap is Map
      ? _readInt(frameMap['h'] ?? frameMap['height'])
      : _readInt(raw['h'] ?? raw['height']);
  if (w <= 0 || h <= 0) return null;
  final sss = raw['spriteSourceSize'];
  final srcSize = raw['sourceSize'];
  final sourceW = srcSize is Map
      ? _readInt(srcSize['w'] ?? srcSize['width'], w)
      : w;
  final sourceH = srcSize is Map
      ? _readInt(srcSize['h'] ?? srcSize['height'], h)
      : h;
  final sx = sss is Map ? _readInt(sss['x']) : 0;
  final sy = sss is Map ? _readInt(sss['y']) : 0;
  final rotated = raw['rotated'] == true;
  final trimmed = raw['trimmed'] == true;
  final duration = _readInt(raw['duration'], 100).clamp(16, 10000);
  return ParsedSpriteFrame(
    name: name.isEmpty ? fallbackName : name,
    x: x,
    y: y,
    width: w,
    height: h,
    sourceWidth: sourceW > 0 ? sourceW : w,
    sourceHeight: sourceH > 0 ? sourceH : h,
    spriteSourceX: sx,
    spriteSourceY: sy,
    rotated: rotated,
    trimmed: trimmed,
    durationMs: duration,
  );
}

ParsedSpriteSheet parseSpriteSheetJson(String raw) {
  final Object? decoded;
  try {
    decoded = jsonDecode(raw);
  } catch (err) {
    return ParsedSpriteSheet(
      imageFile: null,
      width: 0,
      height: 0,
      frames: const [],
      tags: const [],
      rawError: 'Invalid JSON: $err',
    );
  }
  if (decoded is! Map<String, dynamic>) {
    return const ParsedSpriteSheet(
      imageFile: null,
      width: 0,
      height: 0,
      frames: [],
      tags: [],
      rawError: 'Sprite sheet JSON must be an object.',
    );
  }

  final meta = decoded['meta'] is Map<String, dynamic>
      ? decoded['meta'] as Map<String, dynamic>
      : const <String, dynamic>{};
  final imageRaw =
      meta['image'] ?? decoded['image'] ?? decoded['sheet'] ?? decoded['texture'];
  final imageFile = imageRaw?.toString().trim();
  final sizeMap = meta['size'] is Map ? meta['size'] as Map : null;
  final width = sizeMap != null
      ? _readInt(sizeMap['w'] ?? sizeMap['width'])
      : _readInt(decoded['width']);
  final height = sizeMap != null
      ? _readInt(sizeMap['h'] ?? sizeMap['height'])
      : _readInt(decoded['height']);

  final frames = <ParsedSpriteFrame>[];
  final rawFrames = decoded['frames'];
  if (rawFrames is Map) {
    for (final entry in rawFrames.entries) {
      if (entry.value is Map) {
        final parsed = _parseSpriteFrameEntry(
          entry.key.toString(),
          Map<String, dynamic>.from(entry.value as Map),
        );
        if (parsed != null) frames.add(parsed);
      }
    }
  } else if (rawFrames is List) {
    for (var i = 0; i < rawFrames.length; i++) {
      final item = rawFrames[i];
      if (item is Map) {
        final parsed = _parseSpriteFrameEntry(
          'frame_$i',
          Map<String, dynamic>.from(item),
        );
        if (parsed != null) frames.add(parsed);
      }
    }
  }

  final tags = <ParsedSpriteTag>[];
  final rawTags = meta['frameTags'] ?? decoded['tags'];
  if (rawTags is List) {
    for (final item in rawTags) {
      if (item is! Map) continue;
      final name = item['name']?.toString().trim() ?? '';
      if (name.isEmpty) continue;
      final from = _readInt(item['from']);
      final to = _readInt(item['to'], from);
      final direction = item['direction']?.toString().trim() ?? 'forward';
      tags.add(
        ParsedSpriteTag(name: name, from: from, to: to, direction: direction),
      );
    }
  }

  return ParsedSpriteSheet(
    imageFile: imageFile != null && imageFile.isNotEmpty ? imageFile : null,
    width: width,
    height: height,
    frames: List.unmodifiable(frames),
    tags: List.unmodifiable(tags),
  );
}

String _normalizeBundlePath(String raw) {
  var value = raw.trim().replaceAll('\\', '/');
  while (value.startsWith('./')) {
    value = value.substring(2);
  }
  while (value.startsWith('/')) {
    value = value.substring(1);
  }
  return value;
}

String _basenameLower(String relPath) =>
    p.posix.basename(relPath).toLowerCase();

String _stemLower(String relPath) {
  final name = _basenameLower(relPath);
  const compoundExts = [
    '.spine.json',
    '.aseprite.json',
    '.sprite.json',
    '.atlas.json',
    '.manifest.json',
    '.source.json',
    '.pack.json',
    '.map2d.json',
    '.design.json',
    '.tokens.json',
    '.daw.json',
    '.timeline.json',
    '.bom.json',
    '.agent-card.json',
    '.otel.json',
    '.eval.json',
  ];
  for (final ext in compoundExts) {
    if (name.endsWith(ext)) {
      return name.substring(0, name.length - ext.length);
    }
  }
  final dot = name.lastIndexOf('.');
  return dot > 0 ? name.substring(0, dot) : name;
}

String _extLower(String relPath) => p.posix.extension(relPath).toLowerCase();

bool _isBundleImage(String relPath) =>
    _bundleImageExts.contains(_extLower(relPath));

bool _stemMatchesImage(String stem, String imageRelPath) {
  final imgStem = _stemLower(imageRelPath);
  if (imgStem == stem) return true;
  if (!imgStem.startsWith(stem)) return false;
  final suffix = imgStem.substring(stem.length);
  return RegExp(r'^[-_]?\d+$').hasMatch(suffix);
}

String? _refToSiblingPath(
  String rawRef,
  Map<String, String> byBaseLower,
) {
  final trimmed = rawRef.trim().replaceAll('\\', '/');
  if (trimmed.isEmpty ||
      trimmed.startsWith('data:') ||
      trimmed.startsWith('http://') ||
      trimmed.startsWith('https://')) {
    return null;
  }
  if (trimmed.contains('/')) return null;
  return byBaseLower[trimmed.toLowerCase()];
}

String? pickBundlePackageEntry(List<String> memberRelPaths) {
  if (memberRelPaths.isEmpty) return null;
  final sorted = memberRelPaths.map(_normalizeBundlePath).toList()
    ..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
  const priorities = <String>[
    '.spine.json',
    '.atlas',
    '.atlas.json',
    '.aseprite.json',
    '.sprite.json',
    '.gltf',
    '.glb',
    '.obj',
    '.tmj',
    '.ldtk',
    '.map2d.json',
    '.design.json',
    '.tokens.json',
    '.daw.json',
    '.timeline.json',
  ];
  for (final ext in priorities) {
    for (final path in sorted) {
      if (path.toLowerCase().endsWith(ext)) return path;
    }
  }
  for (final path in sorted) {
    if (_basenameLower(path) == 'bundle.json') return path;
  }
  return sorted.first;
}

List<String> _extractGltfRefs(
  String raw,
  Map<String, String> byBaseLower,
) {
  final out = <String>[];
  try {
    final decoded = jsonDecode(raw);
    if (decoded is! Map) return out;
    for (final section in const ['buffers', 'images']) {
      final list = decoded[section];
      if (list is! List) continue;
      for (final item in list) {
        if (item is! Map) continue;
        final uri = item['uri']?.toString();
        if (uri == null) continue;
        final resolved = _refToSiblingPath(Uri.decodeComponent(uri), byBaseLower);
        if (resolved != null) out.add(resolved);
      }
    }
  } catch (_) {}
  return out;
}

List<String> _extractMtlRefs(
  String raw,
  Map<String, String> byBaseLower,
) {
  final out = <String>[];
  for (final line in raw.split(RegExp(r'\r?\n'))) {
    final trimmed = line.trim();
    if (trimmed.isEmpty || trimmed.startsWith('#')) continue;
    final lower = trimmed.toLowerCase();
    if (!lower.startsWith('map_') && !lower.startsWith('bump ')) continue;
    final parts = trimmed.split(RegExp(r'\s+'));
    if (parts.length < 2) continue;
    final resolved = _refToSiblingPath(parts.last, byBaseLower);
    if (resolved != null) out.add(resolved);
  }
  return out;
}

List<String> _extractTilemapRefs(
  String raw,
  Map<String, String> byBaseLower,
) {
  final out = <String>[];
  try {
    final decoded = jsonDecode(raw);
    if (decoded is! Map) return out;
    final tilesets = decoded['tilesets'];
    if (tilesets is List) {
      for (final ts in tilesets) {
        if (ts is! Map) continue;
        for (final key in const ['image', 'source']) {
          final val = ts[key]?.toString();
          if (val == null) continue;
          final resolved = _refToSiblingPath(val, byBaseLower);
          if (resolved != null) out.add(resolved);
        }
      }
    }
    final defs = decoded['defs'];
    if (defs is Map && defs['tilesets'] is List) {
      for (final ts in defs['tilesets'] as List) {
        if (ts is! Map) continue;
        final val = ts['relPath']?.toString();
        if (val == null) continue;
        final resolved = _refToSiblingPath(val, byBaseLower);
        if (resolved != null) out.add(resolved);
      }
    }
    final topImage = decoded['image']?.toString();
    if (topImage != null) {
      final resolved = _refToSiblingPath(topImage, byBaseLower);
      if (resolved != null) out.add(resolved);
    }
  } catch (_) {}
  return out;
}

({List<WorkspaceAssetBundle> bundles, Set<String> bundledPaths})
detectSiblingBundles(
  List<String> siblingRelPaths, {
  String? Function(String relPath)? readSmallTextSync,
}) {
  final normalized = siblingRelPaths
      .map(_normalizeBundlePath)
      .where((s) => s.isNotEmpty)
      .toList()
    ..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));

  final byBaseLower = <String, String>{
    for (final path in normalized) _basenameLower(path): path,
  };
  final claimed = <String>{};
  final bundles = <WorkspaceAssetBundle>[];

  String? readText(String relPath) {
    if (readSmallTextSync == null) return null;
    try {
      return readSmallTextSync(relPath);
    } catch (_) {
      return null;
    }
  }

  void addBundle(
    WorkspaceBundleKind kind,
    String primary,
    List<String> extras,
  ) {
    final unique = <String>{primary};
    for (final item in extras) {
      if (item != primary && !claimed.contains(item)) {
        unique.add(item);
      }
    }
    if (unique.length < 2) return;
    final orderedRest = unique.where((m) => m != primary).toList()
      ..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
    final members = <String>[primary, ...orderedRest];
    claimed.addAll(members);
    bundles.add(
      WorkspaceAssetBundle(
        id: primary,
        displayName: p.posix.basename(primary),
        kind: kind,
        primaryRelPath: primary,
        memberRelPaths: List.unmodifiable(members),
      ),
    );
  }

  List<String> atlasMembers(String atlasPath) {
    final stem = _stemLower(atlasPath);
    final members = <String>[];
    final text = readText(atlasPath);
    if (text != null && text.isNotEmpty) {
      final parsed = parseTextureAtlas(text);
      for (final page in parsed.pages) {
        final resolved = _refToSiblingPath(page.imageFile, byBaseLower);
        if (resolved != null && !claimed.contains(resolved)) {
          members.add(resolved);
        }
      }
    }
    if (members.isEmpty) {
      for (final candidate in normalized) {
        if (claimed.contains(candidate) || candidate == atlasPath) continue;
        if (_isBundleImage(candidate) && _stemMatchesImage(stem, candidate)) {
          members.add(candidate);
        }
      }
    }
    return members;
  }

  for (final path in normalized) {
    if (claimed.contains(path)) continue;
    if (!_basenameLower(path).endsWith('.spine.json')) continue;
    final stem = _stemLower(path);
    final extras = <String>[];
    for (final candidate in normalized) {
      if (candidate == path || claimed.contains(candidate)) continue;
      final base = _basenameLower(candidate);
      if (base.endsWith('.atlas') && _stemLower(candidate) == stem) {
        extras.add(candidate);
        extras.addAll(atlasMembers(candidate));
      } else if ((base.endsWith('.png') ||
              base.endsWith('.webp') ||
              base.endsWith('.jpg') ||
              base.endsWith('.jpeg')) &&
          _stemMatchesImage(stem, candidate)) {
        extras.add(candidate);
      }
    }
    addBundle(WorkspaceBundleKind.spine, path, extras);
  }

  for (final path in normalized) {
    if (claimed.contains(path)) continue;
    if (!_basenameLower(path).endsWith('.atlas')) continue;
    final stem = _stemLower(path);
    final extras = <String>[...atlasMembers(path)];
    for (final candidate in normalized) {
      if (candidate == path || claimed.contains(candidate)) continue;
      final base = _basenameLower(candidate);
      if (_atlasSidecarExts.any(base.endsWith) &&
          _stemLower(candidate) == stem) {
        extras.add(candidate);
      }
    }
    addBundle(WorkspaceBundleKind.atlas, path, extras);
  }

  for (final path in normalized) {
    if (claimed.contains(path)) continue;
    final base = _basenameLower(path);
    if (!base.endsWith('.aseprite.json') &&
        !base.endsWith('.sprite.json') &&
        !base.endsWith('.atlas.json')) {
      continue;
    }
    final stem = _stemLower(path);
    final extras = <String>[];
    final text = readText(path);
    if (text != null && text.isNotEmpty) {
      final parsed = parseSpriteSheetJson(text);
      if (parsed.imageFile != null) {
        final resolved = _refToSiblingPath(parsed.imageFile!, byBaseLower);
        if (resolved != null && !claimed.contains(resolved)) {
          extras.add(resolved);
        }
      }
    }
    if (extras.isEmpty) {
      for (final candidate in normalized) {
        if (candidate == path || claimed.contains(candidate)) continue;
        if (_isBundleImage(candidate) && _stemMatchesImage(stem, candidate)) {
          extras.add(candidate);
        }
      }
    }
    for (final candidate in normalized) {
      if (candidate == path || claimed.contains(candidate)) continue;
      final cBase = _basenameLower(candidate);
      if (_spriteSidecarExts.any(cBase.endsWith) &&
          _stemLower(candidate) == stem) {
        extras.add(candidate);
      }
    }
    addBundle(WorkspaceBundleKind.spriteSheet, path, extras);
  }

  for (final path in normalized) {
    if (claimed.contains(path)) continue;
    final ext = _extLower(path);
    if (ext != '.gltf' && ext != '.obj' && ext != '.glb') continue;
    final stem = _stemLower(path);
    final extras = <String>[];
    if (ext == '.gltf') {
      final text = readText(path);
      if (text != null) {
        extras.addAll(_extractGltfRefs(text, byBaseLower));
      }
    }
    for (final candidate in normalized) {
      if (candidate == path || claimed.contains(candidate)) continue;
      final cExt = _extLower(candidate);
      final cStem = _stemLower(candidate);
      if (ext == '.obj' && cExt == '.mtl' && cStem == stem) {
        extras.add(candidate);
        final mtlText = readText(candidate);
        if (mtlText != null) {
          extras.addAll(_extractMtlRefs(mtlText, byBaseLower));
        }
      } else if (ext == '.gltf' && cExt == '.bin' && cStem == stem) {
        extras.add(candidate);
      } else if (ext != '.glb' &&
          _isBundleImage(candidate) &&
          _stemMatchesImage(stem, candidate)) {
        extras.add(candidate);
      }
    }
    addBundle(WorkspaceBundleKind.model3d, path, extras);
  }

  for (final path in normalized) {
    if (claimed.contains(path)) continue;
    final base = _basenameLower(path);
    if (!base.endsWith('.tmj') &&
        !base.endsWith('.tmx') &&
        !base.endsWith('.ldtk') &&
        !base.endsWith('.map2d.json')) {
      continue;
    }
    final stem = _stemLower(path);
    final extras = <String>[];
    final text = readText(path);
    if (text != null) {
      extras.addAll(_extractTilemapRefs(text, byBaseLower));
    }
    for (final candidate in normalized) {
      if (candidate == path || claimed.contains(candidate)) continue;
      final cExt = _extLower(candidate);
      if ((cExt == '.tsj' || cExt == '.tsx') && _stemLower(candidate) == stem) {
        extras.add(candidate);
      } else if (_isBundleImage(candidate) &&
          _stemMatchesImage(stem, candidate)) {
        extras.add(candidate);
      }
    }
    addBundle(WorkspaceBundleKind.tilemap, path, extras);
  }

  const edaExts = {
    '.kicad_sch',
    '.kicad_pcb',
    '.bom.json',
    '.net',
    '.kicad_sym',
    '.kicad_mod',
  };
  for (final path in normalized) {
    if (claimed.contains(path)) continue;
    if (!_basenameLower(path).endsWith('.kicad_pro')) continue;
    final stem = _stemLower(path);
    final extras = <String>[];
    for (final candidate in normalized) {
      if (candidate == path || claimed.contains(candidate)) continue;
      final base = _basenameLower(candidate);
      final matchesExt = edaExts.any(base.endsWith);
      if (matchesExt && _stemLower(candidate) == stem) {
        extras.add(candidate);
      }
    }
    addBundle(WorkspaceBundleKind.edaProject, path, extras);
  }

  return (bundles: bundles, bundledPaths: claimed);
}

bool _isInsideBundleRoot(String canonicalRoot, String target) {
  final normRoot = p.normalize(canonicalRoot);
  final normTarget = p.normalize(target);
  return normTarget == normRoot || p.isWithin(normRoot, normTarget);
}

String? _readSmallBundleMetaSync(String canonicalRoot, String relPath) {
  final ext = _extLower(relPath);
  if (!_bundleMetaReadableExts.contains(ext)) return null;
  final full = p.normalize(p.join(canonicalRoot, relPath));
  if (!_isInsideBundleRoot(canonicalRoot, full)) return null;
  try {
    final type = FileSystemEntity.typeSync(full, followLinks: false);
    if (type != FileSystemEntityType.file) return null;
    final file = File(full);
    final stat = file.statSync();
    if (stat.size <= 0 || stat.size > maxBundleMetaReadBytes) return null;
    return file.readAsStringSync();
  } catch (_) {
    return null;
  }
}

WorkspaceAssetBundle? findBundleForFile({
  required String rootPath,
  required String relPath,
}) {
  final trimmedRoot = rootPath.trim();
  if (trimmedRoot.isEmpty) return null;
  final normRel = _normalizeBundlePath(relPath);
  if (normRel.isEmpty) return null;
  if (normRel.split('/').any((s) => s == '..')) return null;

  final String canonicalRoot;
  try {
    final rootDir = Directory(trimmedRoot);
    if (!rootDir.existsSync()) return null;
    canonicalRoot = p.normalize(rootDir.resolveSymbolicLinksSync());
  } catch (_) {
    return null;
  }

  final parts = normRel.split('/');
  for (var i = parts.length - 2; i >= 0; i--) {
    if (!parts[i].toLowerCase().endsWith('.bundle')) continue;
    final packageDirRel = parts.sublist(0, i + 1).join('/');
    final packageDirAbs = p.normalize(p.join(canonicalRoot, packageDirRel));
    if (!_isInsideBundleRoot(canonicalRoot, packageDirAbs)) return null;
    try {
      final entities = Directory(packageDirAbs).listSync(
        recursive: false,
        followLinks: false,
      );
      final files = <String>[];
      for (final entity in entities) {
        if (entity is File) {
          final name = p.basename(entity.path);
          if (name.startsWith('.')) continue;
          files.add('$packageDirRel/$name');
        }
      }
      if (files.isEmpty) return null;
      final primary = pickBundlePackageEntry(files)!;
      final rest = files.where((f) => f != primary).toList()
        ..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
      return WorkspaceAssetBundle(
        id: packageDirRel,
        displayName: p.posix.basename(packageDirRel),
        kind: WorkspaceBundleKind.package,
        primaryRelPath: primary,
        packageDirRelPath: packageDirRel,
        memberRelPaths: List.unmodifiable([primary, ...rest]),
      );
    } catch (_) {
      return null;
    }
  }

  final parentRel = p.posix.dirname(normRel);
  final parentAbs = parentRel == '.' || parentRel.isEmpty
      ? canonicalRoot
      : p.normalize(p.join(canonicalRoot, parentRel));
  if (!_isInsideBundleRoot(canonicalRoot, parentAbs)) return null;
  try {
    final dirType = FileSystemEntity.typeSync(parentAbs, followLinks: false);
    if (dirType != FileSystemEntityType.directory) return null;
    final siblings = <String>[];
    for (final entity in Directory(parentAbs).listSync(
      recursive: false,
      followLinks: false,
    )) {
      if (entity is File) {
        final name = p.basename(entity.path);
        final rel = parentRel == '.' || parentRel.isEmpty
            ? name
            : '$parentRel/$name';
        siblings.add(rel);
      }
    }
    final detected = detectSiblingBundles(
      siblings,
      readSmallTextSync: (memberRel) =>
          _readSmallBundleMetaSync(canonicalRoot, memberRel),
    );
    for (final bundle in detected.bundles) {
      if (bundle.memberRelPaths.contains(normRel)) {
        return bundle;
      }
    }
  } catch (_) {}
  return null;
}

typedef PixelRgba = ({int r, int g, int b, int a});

class ParsedPixelSource {
  const ParsedPixelSource({
    required this.scale,
    required this.gridWidth,
    required this.gridHeight,
    required this.paletteByChar,
    required this.spritesByName,
  });

  final int scale;
  final int gridWidth;
  final int gridHeight;
  final Map<String, PixelRgba> paletteByChar;
  final Map<String, List<String>> spritesByName;
}

PixelRgba? _parseColorValue(Object? raw) {
  if (raw is List && raw.length >= 3) {
    final r = _readInt(raw[0]).clamp(0, 255);
    final g = _readInt(raw[1]).clamp(0, 255);
    final b = _readInt(raw[2]).clamp(0, 255);
    final a = raw.length >= 4 ? _readInt(raw[3], 255).clamp(0, 255) : 255;
    return (r: r, g: g, b: b, a: a);
  }
  if (raw is String) {
    var hex = raw.trim();
    if (hex.startsWith('#')) hex = hex.substring(1);
    if (hex.length == 3) {
      hex = '${hex[0]}${hex[0]}${hex[1]}${hex[1]}${hex[2]}${hex[2]}';
    }
    if (hex.length == 6) {
      final v = int.tryParse(hex, radix: 16);
      if (v == null) return null;
      return (r: (v >> 16) & 0xFF, g: (v >> 8) & 0xFF, b: v & 0xFF, a: 255);
    }
    if (hex.length == 8) {
      final v = int.tryParse(hex, radix: 16);
      if (v == null) return null;
      return (
        r: (v >> 24) & 0xFF,
        g: (v >> 16) & 0xFF,
        b: (v >> 8) & 0xFF,
        a: v & 0xFF,
      );
    }
  }
  if (raw is Map) {
    return _parseColorValue(raw['rgba']) ?? _parseColorValue(raw['hex']);
  }
  return null;
}

ParsedPixelSource? parsePixelSourceJson(String raw) {
  final Object? decoded;
  try {
    decoded = jsonDecode(raw);
  } catch (_) {
    return null;
  }
  if (decoded is! Map) return null;

  final paletteByChar = <String, PixelRgba>{};
  final rawPalette = decoded['palette'];
  if (rawPalette is Map) {
    final chars = rawPalette['chars'];
    final colors = rawPalette['colors'];
    if (chars is Map && colors is Map) {
      for (final entry in chars.entries) {
        final ch = entry.key.toString();
        final colorKey = entry.value.toString();
        final color = _parseColorValue(colors[colorKey]);
        if (ch.length == 1 && color != null) {
          paletteByChar[ch] = color;
        }
      }
    } else {
      for (final entry in rawPalette.entries) {
        final ch = entry.key.toString();
        if (ch.length != 1) continue;
        final color = _parseColorValue(entry.value);
        if (color != null) paletteByChar[ch] = color;
      }
    }
  }

  final rawSprites = decoded['sprites'];
  final spritesByName = <String, List<String>>{};
  if (rawSprites is List) {
    for (final item in rawSprites) {
      if (item is! Map) continue;
      final name = item['name']?.toString().trim() ?? '';
      if (name.isEmpty) continue;
      final rawGrid = item['grid'];
      final rows = <String>[];
      if (rawGrid is String) {
        for (final row in rawGrid.split(RegExp(r'[/\r\n]+'))) {
          if (row.isNotEmpty) rows.add(row);
        }
      } else if (rawGrid is List) {
        for (final row in rawGrid) {
          final s = row?.toString() ?? '';
          if (s.isNotEmpty) rows.add(s);
        }
      }
      if (rows.isNotEmpty) {
        spritesByName[name] = List.unmodifiable(rows);
      }
    }
  }

  if (paletteByChar.isEmpty || spritesByName.isEmpty) return null;

  final gridMap = decoded['grid'];
  var gridW = gridMap is Map ? _readInt(gridMap['w'] ?? gridMap['width']) : 0;
  var gridH = gridMap is Map ? _readInt(gridMap['h'] ?? gridMap['height']) : 0;
  if (gridW <= 0 || gridH <= 0) {
    final sample = spritesByName.values.first;
    gridH = sample.length;
    gridW = sample.first.length;
  }
  final scale = _readInt(decoded['scale'], 1).clamp(1, 32);

  return ParsedPixelSource(
    scale: scale,
    gridWidth: gridW,
    gridHeight: gridH,
    paletteByChar: Map.unmodifiable(paletteByChar),
    spritesByName: Map.unmodifiable(spritesByName),
  );
}

Uint8List? rasterizePixelSourceSheet({
  required ParsedPixelSource source,
  required int width,
  required int height,
  required List<
    ({String name, int x, int y, int width, int height, int rotateDegrees})
  >
  regions,
}) {
  if (width <= 0 || height <= 0 || regions.isEmpty) return null;
  final buffer = Uint8List(width * height * 4);
  var matched = 0;

  for (final region in regions) {
    final rows = source.spritesByName[region.name];
    if (rows == null || rows.isEmpty) continue;
    matched++;
    final srcH = rows.length;
    var srcW = 0;
    for (final row in rows) {
      if (row.length > srcW) srcW = row.length;
    }
    if (srcW <= 0) continue;

    final swap = region.rotateDegrees.abs() % 180 == 90;
    final dstW = swap ? region.height : region.width;
    final dstH = swap ? region.width : region.height;
    if (dstW <= 0 || dstH <= 0) continue;

    final exactScale =
        srcW * source.scale == dstW && srcH * source.scale == dstH;
    for (var dy = 0; dy < dstH; dy++) {
      final sy = exactScale ? dy ~/ source.scale : (dy * srcH) ~/ dstH;
      if (sy < 0 || sy >= srcH) continue;
      final row = rows[sy];
      for (var dx = 0; dx < dstW; dx++) {
        final sx = exactScale ? dx ~/ source.scale : (dx * srcW) ~/ dstW;
        if (sx < 0 || sx >= row.length) continue;
        final ch = row[sx];
        if (ch == '.' || ch == ' ') continue;
        final color = source.paletteByChar[ch];
        if (color == null || color.a == 0) continue;

        final px = swap ? region.x + (dstH - 1 - dy) : region.x + dx;
        final py = swap ? region.y + dx : region.y + dy;
        if (px < 0 || px >= width || py < 0 || py >= height) continue;
        final offset = (py * width + px) * 4;
        buffer[offset] = color.r;
        buffer[offset + 1] = color.g;
        buffer[offset + 2] = color.b;
        buffer[offset + 3] = color.a;
      }
    }
  }

  return matched > 0 ? buffer : null;
}

String? findSiblingPixelSourceRelPath({
  required String rootPath,
  required String assetRelPath,
}) {
  final trimmedRoot = rootPath.trim();
  if (trimmedRoot.isEmpty) return null;
  final normRel = _normalizeBundlePath(assetRelPath);
  if (normRel.isEmpty || normRel.split('/').any((s) => s == '..')) return null;

  final String canonicalRoot;
  try {
    final rootDir = Directory(trimmedRoot);
    if (!rootDir.existsSync()) return null;
    canonicalRoot = p.normalize(rootDir.resolveSymbolicLinksSync());
  } catch (_) {
    return null;
  }

  final targetStem = _stemLower(normRel);
  final parentRel = p.posix.dirname(normRel);
  final parentAbs = parentRel == '.' || parentRel.isEmpty
      ? canonicalRoot
      : p.normalize(p.join(canonicalRoot, parentRel));
  if (!_isInsideBundleRoot(canonicalRoot, parentAbs)) return null;

  try {
    final dirType = FileSystemEntity.typeSync(parentAbs, followLinks: false);
    if (dirType != FileSystemEntityType.directory) return null;
    for (final entity in Directory(parentAbs).listSync(
      recursive: false,
      followLinks: false,
    )) {
      if (entity is! File) continue;
      final name = p.basename(entity.path);
      if (!name.toLowerCase().endsWith('.source.json')) continue;
      if (_stemLower(name) != targetStem) continue;
      final full = p.normalize(entity.path);
      if (!_isInsideBundleRoot(canonicalRoot, full)) continue;
      final type = FileSystemEntity.typeSync(full, followLinks: false);
      if (type != FileSystemEntityType.file) continue;
      final stat = entity.statSync();
      if (stat.size <= 0 || stat.size > maxPixelSourceReadBytes) continue;
      return parentRel == '.' || parentRel.isEmpty
          ? name
          : '$parentRel/$name';
    }
  } catch (_) {}
  return null;
}
