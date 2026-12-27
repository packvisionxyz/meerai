import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/features/studio/studio_controller.dart';
import 'package:meerai_desktop/features/studio/viewports/atlas_preview_view.dart';
import 'package:meerai_desktop/features/studio/viewports/sprite_sheet_preview_view.dart';
import 'package:meerai_desktop/features/studio/viewports/studio_file_workspace_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/workspace_bundles.dart';
import 'package:meerai_desktop/ui/shared/workspace_files_panel.dart';

int _crc32(List<int> bytes) {
  var crc = 0xFFFFFFFF;
  for (final b in bytes) {
    crc ^= b;
    for (var i = 0; i < 8; i++) {
      final mask = -(crc & 1);
      crc = (crc >> 1) ^ (0xEDB88320 & mask);
    }
  }
  return crc ^ 0xFFFFFFFF;
}

List<int> _pngChunk(String type, List<int> data) {
  final typeBytes = type.codeUnits;
  final out = BytesBuilder();
  final len = ByteData(4)..setUint32(0, data.length);
  out.add(len.buffer.asUint8List());
  out.add(typeBytes);
  out.add(data);
  final crc = ByteData(4)..setUint32(0, _crc32([...typeBytes, ...data]));
  out.add(crc.buffer.asUint8List());
  return out.toBytes();
}

Uint8List _makeSolidPng(int width, int height) {
  final ihdr = BytesBuilder();
  final dims = ByteData(8)
    ..setUint32(0, width)
    ..setUint32(4, height);
  ihdr.add(dims.buffer.asUint8List());
  ihdr.add([8, 6, 0, 0, 0]);

  final raw = BytesBuilder();
  for (var y = 0; y < height; y++) {
    raw.addByte(0);
    for (var x = 0; x < width; x++) {
      raw.add([x.isEven ? 220 : 40, y.isEven ? 90 : 180, 240, 255]);
    }
  }
  final compressed = zlib.encode(raw.toBytes());

  final png = BytesBuilder();
  png.add([137, 80, 78, 71, 13, 10, 26, 10]);
  png.add(_pngChunk('IHDR', ihdr.toBytes()));
  png.add(_pngChunk('IDAT', compressed));
  png.add(_pngChunk('IEND', const []));
  return png.toBytes();
}

StudioProjectInfo _testProject(String rootPath) {
  return StudioProjectInfo(
    id: 'proj-bundles',
    name: 'Bundle Studio',
    rootPath: rootPath,
    studioKind: 'game',
    modules: const ['game', 'design'],
    createdAtMs: 0,
    updatedAtMs: 0,
  );
}

Widget _wrap(Widget child) {
  return MaterialApp(
    theme: buildAppTheme(Brightness.dark),
    home: Scaffold(body: child),
  );
}

Future<void> _flushFileIo(WidgetTester tester) async {
  for (var i = 0; i < 30; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 20)),
    );
    await tester.pump();
    if (i > 3 && find.byType(CircularProgressIndicator).evaluate().isEmpty) {
      break;
    }
  }
}

void main() {
  test('detectSiblingBundles groups multi-file asset types with strict priority', () {
    final files = {
      'hero.atlas': 'hero.png\nsize: 64, 64\nidle\n  bounds: 0, 0, 32, 32\n',
      'ui.atlas': 'ui_page1.png\nsize: 64, 64\nbtn\n  bounds: 0, 0, 16, 16\n',
      'run.aseprite.json':
          '{"meta":{"image":"run_sheet.png","size":{"w":64,"h":32}},"frames":[]}',
      'bot.gltf':
          '{"buffers":[{"uri":"bot.bin"}],"images":[{"uri":"bot_albedo.png"}]}',
      'level.tmj': '{"tilesets":[{"image":"tiles.png"}]}',
    };

    final result = detectSiblingBundles(
      [
        'hero.spine.json',
        'hero.atlas',
        'hero.png',
        'ui.atlas',
        'ui_page1.png',
        'run.aseprite.json',
        'run_sheet.png',
        'bot.gltf',
        'bot.bin',
        'bot_albedo.png',
        'chair.obj',
        'chair.mtl',
        'level.tmj',
        'tiles.png',
        'board.kicad_pro',
        'board.kicad_sch',
        'board.kicad_pcb',
        'solo.png',
        'notes.md',
      ],
      readSmallTextSync: (rel) => files[rel],
    );

    final byId = {for (final b in result.bundles) b.id: b};
    expect(byId['hero.spine.json']?.kind, WorkspaceBundleKind.spine);
    expect(byId['hero.spine.json']?.memberRelPaths, [
      'hero.spine.json',
      'hero.atlas',
      'hero.png',
    ]);
    expect(byId['ui.atlas']?.kind, WorkspaceBundleKind.atlas);
    expect(byId['ui.atlas']?.memberRelPaths, ['ui.atlas', 'ui_page1.png']);
    expect(byId['run.aseprite.json']?.kind, WorkspaceBundleKind.spriteSheet);
    expect(byId['run.aseprite.json']?.memberRelPaths, [
      'run.aseprite.json',
      'run_sheet.png',
    ]);
    expect(byId['bot.gltf']?.kind, WorkspaceBundleKind.model3d);
    expect(byId['bot.gltf']?.memberRelPaths, [
      'bot.gltf',
      'bot.bin',
      'bot_albedo.png',
    ]);
    expect(byId['chair.obj']?.kind, WorkspaceBundleKind.model3d);
    expect(byId['chair.obj']?.memberRelPaths, ['chair.obj', 'chair.mtl']);
    expect(byId['level.tmj']?.kind, WorkspaceBundleKind.tilemap);
    expect(byId['level.tmj']?.memberRelPaths, ['level.tmj', 'tiles.png']);
    expect(byId['board.kicad_pro']?.kind, WorkspaceBundleKind.edaProject);
    expect(byId['board.kicad_pro']?.memberRelPaths, [
      'board.kicad_pro',
      'board.kicad_pcb',
      'board.kicad_sch',
    ]);
    expect(result.bundledPaths.contains('solo.png'), isFalse);
    expect(result.bundledPaths.contains('notes.md'), isFalse);
    expect(result.bundles.where((b) => b.id == 'hero.atlas'), isEmpty);

    expect(
      pickBundlePackageEntry(['pkg/a.png', 'pkg/readme.md', 'pkg/hero.atlas']),
      'pkg/hero.atlas',
    );
    expect(
      pickBundlePackageEntry([
        'pkg/hero.atlas',
        'pkg/hero.spine.json',
        'pkg/hero.png',
      ]),
      'pkg/hero.spine.json',
    );
    expect(
      pickBundlePackageEntry(['pkg/bundle.json', 'pkg/notes.txt']),
      'pkg/bundle.json',
    );
  });

  test('parseTextureAtlas supports Spine 4.x, legacy 3.x, rotation, and multi-page', () {
    const raw = '''
page1.png
size: 512, 256
format: RGBA8888
filter: Linear, Linear
repeat: none
head
  bounds: 10, 20, 40, 50
  offsets: 2, 4, 48, 56
  rotate: 90
  index: 1

page2.png
size: 128,128
arm
  xy: 4, 8
  size: 16, 32
  orig: 20, 36
  offset: 1, 2
  rotate: true
''';

    final parsed = parseTextureAtlas(raw);
    expect(parsed.pages, hasLength(2));
    expect(parsed.totalRegionCount, 2);

    final p1 = parsed.pages[0];
    expect(p1.imageFile, 'page1.png');
    expect(p1.width, 512);
    expect(p1.height, 256);
    expect(p1.format, 'RGBA8888');
    final head = p1.regions.single;
    expect(head.name, 'head');
    expect(head.x, 10);
    expect(head.y, 20);
    expect(head.width, 40);
    expect(head.height, 50);
    expect(head.offsetX, 2);
    expect(head.offsetY, 4);
    expect(head.origWidth, 48);
    expect(head.origHeight, 56);
    expect(head.rotateDegrees, 90);
    expect(head.index, 1);

    final p2 = parsed.pages[1];
    expect(p2.imageFile, 'page2.png');
    final arm = p2.regions.single;
    expect(arm.name, 'arm');
    expect(arm.x, 4);
    expect(arm.y, 8);
    expect(arm.width, 16);
    expect(arm.height, 32);
    expect(arm.origWidth, 20);
    expect(arm.origHeight, 36);
    expect(arm.offsetX, 1);
    expect(arm.offsetY, 2);
    expect(arm.rotateDegrees, 90);
  });

  test('parseSpriteSheetJson handles map and list frames plus tags', () {
    const mapRaw = '''
{
  "frames": {
    "idle_0.png": {
      "frame": {"x": 0, "y": 0, "w": 16, "h": 16},
      "sourceSize": {"w": 16, "h": 16},
      "duration": 120
    },
    "idle_1.png": {
      "frame": {"x": 16, "y": 0, "w": 16, "h": 16},
      "duration": 140
    }
  },
  "meta": {
    "image": "hero.png",
    "size": {"w": 32, "h": 16},
    "frameTags": [{"name": "idle", "from": 0, "to": 1, "direction": "forward"}]
  }
}
''';
    final fromMap = parseSpriteSheetJson(mapRaw);
    expect(fromMap.rawError, isNull);
    expect(fromMap.imageFile, 'hero.png');
    expect(fromMap.width, 32);
    expect(fromMap.frames, hasLength(2));
    expect(fromMap.frames[0].durationMs, 120);
    expect(fromMap.tags.single.name, 'idle');

    const listRaw = '''
{
  "frames": [
    {"filename": "f0", "frame": {"x": 0, "y": 0, "w": 8, "h": 8}, "duration": 90}
  ],
  "meta": {"image": "list.png"}
}
''';
    final fromList = parseSpriteSheetJson(listRaw);
    expect(fromList.imageFile, 'list.png');
    expect(fromList.frames.single.name, 'f0');
    expect(fromList.frames.single.durationMs, 90);
  });

  testWidgets(
    'WorkspaceFilesPanel bundle toggle groups sibling and .bundle/ entries',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_panel_bundles_');
      addTearDown(() => dir.deleteSync(recursive: true));
      File('${dir.path}/hero.atlas').writeAsStringSync(
        'hero.png\nsize: 2, 2\nidle\n  bounds: 0, 0, 2, 2\n',
      );
      File('${dir.path}/hero.png').writeAsBytesSync(_makeSolidPng(2, 2));
      Directory('${dir.path}/prop.bundle').createSync();
      File('${dir.path}/prop.bundle/prop.gltf').writeAsStringSync('{}');
      File('${dir.path}/prop.bundle/prop.bin').writeAsBytesSync([1, 2, 3]);
      File('${dir.path}/notes.md').writeAsStringSync('# Solo\n');

      String? selectedPath;
      await tester.pumpWidget(
        _wrap(
          SizedBox(
            width: 320,
            height: 500,
            child: WorkspaceFilesPanel(
              workspaceRoot: dir.path,
              displayMode: WorkspaceFilesDisplayMode.treeOnly,
              enableAssetBundles: true,
              onFileSelected: (path) => selectedPath = path,
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('files-bundle-toggle')), findsOneWidget);
      expect(find.byKey(const Key('files-bundle-hero.atlas')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-hero.png')), findsNothing);
      expect(find.byKey(const Key('files-bundle-prop.bundle')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-notes.md')), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-bundle-hero.atlas')));
      await tester.pump();
      expect(selectedPath, 'hero.atlas');

      await tester.tap(find.byKey(const Key('files-bundle-prop.bundle')));
      await tester.pump();
      expect(selectedPath, 'prop.bundle/prop.gltf');

      await tester.tap(find.byKey(const Key('files-bundle-chevron-hero.atlas')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('files-entry-hero.png')), findsOneWidget);
      await tester.tap(find.byKey(const Key('files-entry-hero.png')));
      await tester.pump();
      expect(selectedPath, 'hero.png');

      await tester.tap(find.byKey(const Key('files-bundle-toggle')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('files-bundle-hero.atlas')), findsNothing);
      expect(find.byKey(const Key('files-entry-hero.atlas')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-hero.png')), findsOneWidget);
    },
  );

  testWidgets(
    'StudioFileWorkspaceView opens .atlas with preview and Bundle Files strip',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_ws_atlas_');
      addTearDown(() => dir.deleteSync(recursive: true));
      File('${dir.path}/hero.atlas').writeAsStringSync(
        'hero.png\nsize: 2, 2\nformat: RGBA8888\nidle\n  bounds: 0, 0, 1, 2\nrun\n  bounds: 1, 0, 1, 2\n',
      );
      File('${dir.path}/hero.png').writeAsBytesSync(_makeSolidPng(2, 2));

      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      await controller.openFilePreview('hero.atlas');

      await tester.pumpWidget(
        _wrap(
          ListenableBuilder(
            listenable: controller,
            builder: (_, _) => StudioFileWorkspaceView(
              controller: controller,
              project: project,
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      expect(find.byType(AtlasPreviewView), findsOneWidget);
      expect(find.byKey(const Key('atlas-region-idle')), findsOneWidget);
      expect(find.byKey(const Key('atlas-region-run')), findsOneWidget);
      expect(find.byKey(const Key('studio-file-bundle-strip')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-bundle-member-hero.png')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('studio-file-unlock-btn')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-file-mode-edit')), findsOneWidget);
      expect(find.byKey(const Key('studio-file-mode-split')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-bundle-member-hero.png')));
      await _flushFileIo(tester);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-file-image-preview-hero.png')),
        findsOneWidget,
      );

      controller.dispose();
    },
  );

  testWidgets(
    'StudioFileWorkspaceView opens .aseprite.json with frames, tags, and play toggle',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_ws_sprite_');
      addTearDown(() => dir.deleteSync(recursive: true));
      File('${dir.path}/run.aseprite.json').writeAsStringSync('''
{
  "frames": [
    {"filename": "run_0", "frame": {"x": 0, "y": 0, "w": 2, "h": 2}, "duration": 100},
    {"filename": "run_1", "frame": {"x": 2, "y": 0, "w": 2, "h": 2}, "duration": 120}
  ],
  "meta": {
    "image": "run.png",
    "size": {"w": 4, "h": 2},
    "frameTags": [{"name": "run", "from": 0, "to": 1, "direction": "forward"}]
  }
}
''');
      File('${dir.path}/run.png').writeAsBytesSync(_makeSolidPng(4, 2));

      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      await controller.openFilePreview('run.aseprite.json');

      await tester.pumpWidget(
        _wrap(
          ListenableBuilder(
            listenable: controller,
            builder: (_, _) => StudioFileWorkspaceView(
              controller: controller,
              project: project,
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      expect(find.byType(SpriteSheetPreviewView), findsOneWidget);
      expect(find.byKey(const Key('sprite-frame-0')), findsOneWidget);
      expect(find.byKey(const Key('sprite-frame-1')), findsOneWidget);
      expect(find.byKey(const Key('sprite-play-toggle')), findsOneWidget);
      expect(find.text('All frames'), findsOneWidget);
      expect(find.text('Frame 1/2'), findsOneWidget);

      await tester.tap(find.byKey(const Key('sprite-frame-1')));
      await tester.pump();
      expect(find.text('Frame 2/2'), findsOneWidget);

      await tester.tap(find.byKey(const Key('sprite-play-toggle')));
      await tester.pump();
      expect(find.text('Pause'), findsOneWidget);
      await tester.tap(find.byKey(const Key('sprite-play-toggle')));
      await tester.pump();
      expect(find.text('Play'), findsOneWidget);

      controller.dispose();
    },
  );

  test(
    'detectSiblingBundles groups atlas sidecars when PNG is missing and rasterizes .source.json',
    () {
      final result = detectSiblingBundles([
        'assets/sprites/slice-sprites.atlas',
        'assets/sprites/slice-sprites.atlas.json',
        'assets/sprites/slice-sprites.manifest.json',
        'assets/sprites/slice-sprites.pack.json',
        'assets/sprites/slice-sprites.source.json',
      ]);
      expect(result.bundles, hasLength(1));
      final bundle = result.bundles.single;
      expect(bundle.kind, WorkspaceBundleKind.atlas);
      expect(bundle.primaryRelPath, 'assets/sprites/slice-sprites.atlas');
      expect(bundle.memberRelPaths, [
        'assets/sprites/slice-sprites.atlas',
        'assets/sprites/slice-sprites.atlas.json',
        'assets/sprites/slice-sprites.manifest.json',
        'assets/sprites/slice-sprites.pack.json',
        'assets/sprites/slice-sprites.source.json',
      ]);

      const sourceRaw = '''
{
  "scale": 2,
  "grid": {"w": 16, "h": 16},
  "palette": {
    "chars": {"#": "earth0"},
    "colors": {"earth0": {"hex": "#1f1c15", "rgba": [31, 28, 21, 255]}}
  },
  "sprites": [
    {
      "name": "hero",
      "grid": "#.............../................/................/................/................/................/................/................/................/................/................/................/................/................/................/................"
    }
  ]
}
''';
      final parsed = parsePixelSourceJson(sourceRaw);
      expect(parsed, isNotNull);
      final rgba = rasterizePixelSourceSheet(
        source: parsed!,
        width: 128,
        height: 96,
        regions: const [
          (name: 'hero', x: 32, y: 0, width: 32, height: 32, rotateDegrees: 0),
        ],
      );
      expect(rgba, isNotNull);
      expect(rgba!.length, 128 * 96 * 4);
      final offset = (0 * 128 + 32) * 4;
      expect(rgba.sublist(offset, offset + 4), [31, 28, 21, 255]);
      final scaledOffset = (1 * 128 + 33) * 4;
      expect(rgba.sublist(scaledOffset, scaledOffset + 4), [31, 28, 21, 255]);
      final emptyOffset = (0 * 128 + 34) * 4;
      expect(rgba.sublist(emptyOffset, emptyOffset + 4), [0, 0, 0, 0]);
    },
  );

  testWidgets(
    'StudioFileWorkspaceView synthesizes atlas and .atlas.json previews from .source.json without PNG',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_ws_source_');
      addTearDown(() => dir.deleteSync(recursive: true));
      File('${dir.path}/slice-sprites.atlas').writeAsStringSync(
        'slice-sprites.png\nsize: 64, 32\nhero\n  xy: 0, 0\n  size: 32, 32\n  orig: 32, 32\n  offset: 0, 0\n  index: -1\n',
      );
      File('${dir.path}/slice-sprites.atlas.json').writeAsStringSync('''
{
  "frames": {
    "hero": {
      "frame": {"x": 0, "y": 0, "w": 32, "h": 32},
      "sourceSize": {"w": 32, "h": 32}
    }
  },
  "meta": {"image": "slice-sprites.png", "size": {"w": 64, "h": 32}}
}
''');
      File('${dir.path}/slice-sprites.source.json').writeAsStringSync('''
{
  "scale": 2,
  "grid": {"w": 16, "h": 16},
  "palette": {
    "chars": {"#": "ink"},
    "colors": {"ink": {"rgba": [40, 120, 220, 255]}}
  },
  "sprites": [
    {
      "name": "hero",
      "grid": "################/################/................/................/................/................/................/................/................/................/................/................/................/................/................/................"
    }
  ]
}
''');

      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      await controller.openFilePreview('slice-sprites.atlas');

      await tester.pumpWidget(
        _wrap(
          ListenableBuilder(
            listenable: controller,
            builder: (_, _) => StudioFileWorkspaceView(
              controller: controller,
              project: project,
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      expect(find.byType(AtlasPreviewView), findsOneWidget);
      expect(find.byKey(const Key('studio-file-bundle-strip')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-bundle-member-slice-sprites.atlas.json')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-bundle-member-slice-sprites.source.json')),
        findsOneWidget,
      );
      expect(
        find.textContaining('Preview synthesized from slice-sprites.source.json'),
        findsOneWidget,
      );
      expect(find.textContaining('Missing page image'), findsNothing);

      await tester.tap(
        find.byKey(const Key('studio-bundle-member-slice-sprites.atlas.json')),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();
      expect(find.byType(SpriteSheetPreviewView), findsOneWidget);
      expect(
        find.textContaining('Preview synthesized from slice-sprites.source.json'),
        findsOneWidget,
      );
      expect(find.textContaining('Missing sheet image'), findsNothing);
      expect(tester.takeException(), isNull);

      controller.dispose();
    },
  );

  testWidgets(
    'AtlasPreviewView shows warning banner and labeled placeholder when PNG and source are missing',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_ws_missing_');
      addTearDown(() => dir.deleteSync(recursive: true));
      File('${dir.path}/orphan.atlas').writeAsStringSync(
        'orphan.png\nsize: 64, 64\nidle\n  bounds: 0, 0, 32, 32\n',
      );

      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      await controller.openFilePreview('orphan.atlas');

      await tester.pumpWidget(
        _wrap(
          ListenableBuilder(
            listenable: controller,
            builder: (_, _) => StudioFileWorkspaceView(
              controller: controller,
              project: project,
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      expect(find.byType(AtlasPreviewView), findsOneWidget);
      expect(find.textContaining('Missing page image: orphan.png'), findsOneWidget);
      expect(tester.takeException(), isNull);

      controller.dispose();
    },
  );

  testWidgets(
    'AtlasPreviewView and SpriteSheetPreviewView use light stage background in light mode',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_atlas_light_');
      addTearDown(() => dir.deleteSync(recursive: true));

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.light),
          home: Scaffold(
            body: AtlasPreviewView(
              projectRootPath: dir.path,
              filePath: 'hero.atlas',
              rawAtlas: 'hero.png\nsize: 32, 32\nidle\n  bounds: 0, 0, 16, 16\n',
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      final atlasStage = tester.widget<ColoredBox>(
        find.byKey(const Key('atlas-preview-stage')),
      );
      expect(atlasStage.color, AppColors.light.background);
      expect(atlasStage.color, isNot(AppColors.light.codeStage));

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.light),
          home: Scaffold(
            body: SpriteSheetPreviewView(
              projectRootPath: dir.path,
              filePath: 'hero.atlas.json',
              rawJson:
                  '{"frames":{"idle":{"frame":{"x":0,"y":0,"w":16,"h":16}}},"meta":{"image":"hero.png","size":{"w":32,"h":32}}}',
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      final spriteStage = tester.widget<ColoredBox>(
        find.byKey(const Key('sprite-sheet-stage')),
      );
      expect(spriteStage.color, AppColors.light.background);
      expect(spriteStage.color, isNot(AppColors.light.codeStage));
      expect(tester.takeException(), isNull);
    },
  );
}
