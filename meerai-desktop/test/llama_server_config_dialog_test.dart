import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/llama_server_controls.dart';

LlamaServerConfig _parseFixtureConfig(String path, String content) {
  final models = <LlamaServerPresetModel>[];
  String? current;
  String? model;
  String? hfRepo;
  String? hfFile;
  String? mmproj;
  String? draft;
  String? shard;
  bool? loadOnStartup;
  int? ctxSize;
  int? imageMaxTokens;
  double? temp;
  double? topP;
  int? topK;

  void flush() {
    final sectionId = current;
    if (sectionId != null && sectionId != '*') {
      models.add(
        LlamaServerPresetModel(
          id: sectionId,
          model: model,
          hfRepo: hfRepo,
          hfFile: hfFile,
          mmproj: mmproj,
          modelDraft: draft,
          shard: shard,
          loadOnStartup: loadOnStartup,
          ctxSize: ctxSize,
          imageMaxTokens: imageMaxTokens,
          temp: temp,
          topP: topP,
          topK: topK,
        ),
      );
    }
    current = null;
    model = null;
    hfRepo = null;
    hfFile = null;
    mmproj = null;
    draft = null;
    shard = null;
    loadOnStartup = null;
    ctxSize = null;
    imageMaxTokens = null;
    temp = null;
    topP = null;
    topK = null;
  }

  for (final raw in content.split('\n')) {
    final line = raw.trim();
    if (line.isEmpty || line.startsWith('#') || line.startsWith(';')) continue;
    if (line.startsWith('[') && line.endsWith(']')) {
      flush();
      current = line.substring(1, line.length - 1).trim();
      continue;
    }
    final idx = line.indexOf('=');
    if (idx < 0 || current == null || current == '*') continue;
    final key = line.substring(0, idx).trim().toLowerCase();
    final value = line.substring(idx + 1).trim();
    switch (key) {
      case 'model':
        model = value;
      case 'hf-repo':
        hfRepo = value;
      case 'hf-file':
        hfFile = value;
      case 'mmproj':
        mmproj = value;
      case 'model-draft':
        draft = value;
      case 'shard':
        shard = value;
      case 'load-on-startup':
        loadOnStartup = value == 'true' || value == '1' || value == 'yes';
      case 'ctx-size':
        ctxSize = int.tryParse(value);
      case 'image-max-tokens':
        imageMaxTokens = int.tryParse(value);
      case 'temp':
        temp = double.tryParse(value);
      case 'top-p':
        topP = double.tryParse(value);
      case 'top-k':
        topK = int.tryParse(value);
    }
  }
  flush();

  return LlamaServerConfig(
    path: path,
    exists: true,
    content: content,
    models: models,
  );
}

void main() {
  test(
    'INI helpers round-trip presets, startup flags, comments, and defaults',
    () {
      const initial = '''
# shared defaults
[*]
ngl = 99
np = 1
fa = on
load-on-startup = true
batch-size = 512

[org/model-a]
# keep this comment
model = /models/a.gguf
ctx-size = 262144
load-on-startup = true
cache-reuse = 256

[org/model-b]
hf-repo = org/repo-b:Q4_K_M
ctx-size = 65536
''';

      final renamed = upsertLlamaIniModelSection(
        initial,
        originalId: 'org/model-a',
        draft: const LlamaPresetDraft(
          id: 'org/model-a-renamed',
          source: LlamaPresetSource.local,
          modelPath: '/models/a.gguf',
          loadOnStartup: false,
          ctxSize: null,
          extraEntries: [LlamaIniKeyValue(key: 'cache-reuse', value: '512')],
        ),
      );
      expect(renamed, contains('# keep this comment'));
      expect(renamed, contains('[org/model-a-renamed]'));
      expect(renamed, isNot(contains('[org/model-a]\n')));
      expect(renamed, isNot(contains('ctx-size = 262144')));
      expect(renamed, contains('cache-reuse = 512'));
      expect(
        renamed,
        contains('[*]\nngl = 99\nnp = 1\nfa = on\nload-on-startup = true'),
      );
      expect(
        RegExp(
          r'^load-on-startup = true$',
          multiLine: true,
        ).allMatches(renamed).length,
        1,
      );

      final withStartupOnB = upsertLlamaIniModelSection(
        '[ * ]\nload-on-startup = true\n\n[a]\nmodel = /a.gguf\nload-on-startup = true\n\n[b]\nmodel = /b.gguf\n',
        originalId: 'b',
        draft: const LlamaPresetDraft(
          id: 'b',
          source: LlamaPresetSource.local,
          modelPath: '/b.gguf',
          loadOnStartup: true,
        ),
      );
      expect(withStartupOnB, contains('[ * ]\nload-on-startup = true'));
      expect(
        withStartupOnB,
        isNot(contains('[a]\nmodel = /a.gguf\nload-on-startup = true')),
      );
      expect(
        withStartupOnB,
        contains('[b]\nmodel = /b.gguf\nload-on-startup = true'),
      );

      final updatedDefaults = updateLlamaIniDefaults(
        renamed,
        structuredDefaults: const {
          'ngl': '80',
          'np': '2',
          'fa': 'auto',
          'ctk': 'f16',
          'ctv': '',
          'fit-target': '2048',
        },
        extraEntries: const [
          LlamaIniKeyValue(key: 'load-on-startup', value: 'true'),
          LlamaIniKeyValue(key: 'batch-size', value: '1024'),
        ],
      );
      expect(updatedDefaults, contains('ngl = 80'));
      expect(updatedDefaults, contains('np = 2'));
      expect(updatedDefaults, contains('fa = auto'));
      expect(updatedDefaults, contains('ctk = f16'));
      expect(updatedDefaults, contains('fit-target = 2048'));
      expect(updatedDefaults, contains('batch-size = 1024'));
      expect(updatedDefaults, contains('[org/model-a-renamed]'));
      expect(updatedDefaults, contains('[org/model-b]'));
    },
  );

  testWidgets(
    'LlamaServerConfigDialog edits presets, defaults, and raw INI without Use button',
    (
      tester,
    ) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      var currentIni = '''
[*]
ngl = 99
np = 1
fa = on
ctk = q8_0
ctv = q8_0

[org/model-one]
model = /models/one.gguf
ctx-size = 131072
load-on-startup = true

[org/model-two]
model = /models/two.gguf
ctx-size = 262144
mmproj = /models/mmproj.gguf
''';
      const path = '/tmp/llama-cpp/models.ini';
      final savedContents = <String>[];

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: LlamaServerConfigDialog(
              loadConfig: () async => _parseFixtureConfig(path, currentIni),
              onSaveConfig: (content) async {
                savedContents.add(content);
                currentIni = content;
                return _parseFixtureConfig(path, content);
              },
              onUpsertModel: (_) async => _parseFixtureConfig(path, currentIni),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.byKey(const Key('llama-preset-item-org/model-one')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('llama-preset-item-org/model-two')),
        findsOneWidget,
      );
      expect(find.text('Use'), findsNothing);
      expect(find.byIcon(Icons.check), findsNothing);
      expect(find.text('128K'), findsWidgets);
      expect(find.text('256K'), findsWidgets);

      await tester.tap(
        find.byKey(const Key('llama-preset-item-org/model-two')),
      );
      await tester.pumpAndSettle();

      final ctxField = find.widgetWithText(TextField, '262144');
      expect(ctxField, findsOneWidget);
      await tester.enterText(ctxField, '');
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('llama-preset-save-button')));
      await tester.pumpAndSettle();

      expect(savedContents, isNotEmpty);
      expect(savedContents.last, isNot(contains('ctx-size = 262144')));
      expect(savedContents.last, contains('[org/model-two]'));

      await tester.tap(find.byKey(const Key('llama-config-tab-defaults')));
      await tester.pumpAndSettle();

      final nglField = find.byKey(const Key('llama-defaults-ngl-input'));
      expect(nglField, findsOneWidget);
      await tester.enterText(nglField, '64');
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('llama-defaults-save-button')));
      await tester.pumpAndSettle();

      expect(savedContents.last, contains('ngl = 64'));
      expect(savedContents.last, contains('[org/model-one]'));

      await tester.tap(find.byKey(const Key('llama-config-tab-raw')));
      await tester.pumpAndSettle();

      expect(
        find.byKey(const Key('llama-server-raw-ini-input')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('llama-server-save-ini-button')),
        findsOneWidget,
      );
    },
  );
}
