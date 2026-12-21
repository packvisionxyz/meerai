import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/hf_models_panel.dart';
import 'package:meerai_desktop/ui/shared/llama_server_controls.dart';
import 'package:meerai_desktop/ui/shared/model_picker_dialog.dart';
import 'package:meerai_desktop/ui/shared/provider_vault_panel.dart';
import 'package:meerai_desktop/ui/widgets/code_box.dart';

void main() {
  test('parses probed model and llama server status payloads', () {
    final model = ModelItem.fromJson({
      'id': 'muse-30b:IQ3_S',
      'provider': 'llama-cpp',
      'contextWindowTokens': 131072,
      'supportsReasoning': true,
      'supportsVision': true,
      'supportsTools': true,
      'effortLevels': ['low', 'high'],
      'loadState': 'loaded',
    });
    expect(model.contextWindowTokens, 131072);
    expect(model.supportsVision, isTrue);
    expect(model.supportsTools, isTrue);
    expect(model.effortLevels, ['low', 'high']);
    expect(model.loadState, 'loaded');

    final probe = ProviderProbeResult.fromJson({
      'providerId': 'llama-cpp',
      'reachable': true,
      'models': [
        {
          'id': 'muse-30b:IQ3_S',
          'loadState': 'loaded',
          'contextWindow': 131072,
          'supportsVision': true,
          'supportsTools': true,
          'effortLevels': ['low', 'medium', 'high'],
        },
      ],
    });
    expect(probe.reachable, isTrue);
    expect(probe.models.single.contextWindow, 131072);
    expect(probe.models.single.supportsVision, isTrue);

    final status = LlamaServerStatus.fromJson({
      'state': 'running_managed',
      'baseUrl': 'http://127.0.0.1:9931/v1/',
      'configPath': '/tmp/llama-cpp/models.ini',
      'configExists': true,
      'binaryFound': true,
      'pid': 777,
      'recentLogs': ['[meerai] starting: llama-server'],
      'cacheDir': '/tmp/llama-cache',
      'cacheSource': 'override',
      'cacheDirOverride': '/tmp/llama-cache',
    });
    expect(status.isRunning, isTrue);
    expect(status.isManaged, isTrue);
    expect(status.pid, 777);
    expect(status.recentLogs, ['[meerai] starting: llama-server']);
    expect(status.cacheDir, '/tmp/llama-cache');
    expect(status.cacheSource, 'override');
    expect(status.cacheDirOverride, '/tmp/llama-cache');

    final cleanup = LlamaCacheCleanupResult.fromJson({
      'path': '/tmp/llama-cache',
      'removedEntries': 3,
      'freedBytes': 2048,
    });
    expect(cleanup.path, '/tmp/llama-cache');
    expect(cleanup.removedEntries, 3);
    expect(cleanup.freedBytes, 2048);
  });

  testWidgets('model picker probes llama-cpp and confirms stop', (
    tester,
  ) async {
    var probeCalls = 0;
    var stopCalls = 0;
    final catalog = ProvidersCatalog(
      defaultProvider: 'llama-cpp',
      providers: const [
        ProviderSummary(
          id: 'llama-cpp',
          displayName: 'llama.cpp (Local)',
          adapter: 'openai',
          authKind: 'none',
          configured: true,
          baseUrl: 'http://127.0.0.1:9931/v1/',
        ),
      ],
      models: const [
        ModelItem(
          id: 'muse-30b:IQ3_S',
          provider: 'llama-cpp',
          contextWindowTokens: 131072,
          supportsReasoning: true,
          supportsVision: true,
          supportsTools: true,
          loadState: 'loaded',
        ),
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ModelPickerDialog(
            activeProvider: 'llama-cpp',
            activeModel: 'muse-30b:IQ3_S',
            activeEffort: 'medium',
            activeTemperature: null,
            loadCatalog: () async => catalog,
            onSelectModel: (_, _) async {},
            onChangeEffort: (_) async {},
            onChangeTemperature: (_) async {},
            onOpenProviders: (_) {},
            onProbeProvider: (_) async {
              probeCalls += 1;
              return ProviderProbeResult(
                providerId: 'llama-cpp',
                reachable: true,
                models: const [
                  ProbedModel(
                    id: 'muse-30b:IQ3_S',
                    loadState: 'loaded',
                    contextWindow: 131072,
                    supportsVision: true,
                    supportsTools: true,
                  ),
                ],
                providers: catalog,
              );
            },
            loadLlamaServerStatus: () async => const LlamaServerStatus(
              state: 'running_managed',
              baseUrl: 'http://127.0.0.1:9931/v1/',
              configPath: '/tmp/llama-cpp/models.ini',
              configExists: true,
              binaryFound: true,
              pid: 4242,
            ),
            onStopLlamaServer: () async {
              stopCalls += 1;
              return const LlamaServerActionResult(
                status: LlamaServerStatus(
                  state: 'stopped',
                  baseUrl: 'http://127.0.0.1:9931/v1/',
                  binaryFound: true,
                ),
              );
            },
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(probeCalls, 1);
    expect(find.text('loaded'), findsOneWidget);
    expect(find.text('Running (managed · pid 4242)'), findsOneWidget);
    expect(find.byKey(const Key('llama-server-stop-button')), findsOneWidget);

    await tester.tap(find.byKey(const Key('llama-server-stop-button')));
    await tester.pumpAndSettle();
    expect(find.text('Stop managed llama-server?'), findsOneWidget);
    expect(stopCalls, 0);

    await tester.tap(find.widgetWithText(FilledButton, 'Stop'));
    await tester.pumpAndSettle();
    expect(stopCalls, 1);
  });

  testWidgets('llama server controls card shows cache and toggles logs', (
    tester,
  ) async {
    var refreshCalls = 0;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: LlamaServerControlsCard(
            status: const LlamaServerStatus(
              state: 'running_managed',
              baseUrl: 'http://127.0.0.1:9931/v1/',
              configPath: '/tmp/llama-cpp/models.ini',
              configExists: true,
              binaryFound: true,
              pid: 99,
              recentLogs: [
                '[meerai] starting: llama-server',
                '[meerai] model cache: /tmp/llama-cache (LLAMA_CACHE)',
              ],
              cacheDir: '/tmp/llama-cache',
              cacheSource: 'llama_cache',
            ),
            busy: false,
            onRefresh: () => refreshCalls += 1,
          ),
        ),
      ),
    );
    await tester.pump();

    expect(
      find.text('Cache: /tmp/llama-cache (LLAMA_CACHE)'),
      findsOneWidget,
    );
    expect(find.text('Server logs'), findsNothing);

    await tester.tap(find.byKey(const Key('llama-server-logs-button')));
    await tester.pump();

    expect(refreshCalls, 1);
    expect(find.text('Server logs'), findsOneWidget);
    expect(find.byType(LogBox), findsOneWidget);
    expect(find.text('[meerai] starting: llama-server'), findsOneWidget);
    expect(
      find.text(
        '[meerai] model cache: /tmp/llama-cache (LLAMA_CACHE)',
      ),
      findsOneWidget,
    );

    await tester.tap(find.byKey(const Key('llama-server-logs-button')));
    await tester.pump();
    expect(find.text('Server logs'), findsNothing);
  });

  testWidgets('llama server controls card shows external empty log state', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: LlamaServerControlsCard(
            status: LlamaServerStatus(
              state: 'running_external',
              baseUrl: 'http://127.0.0.1:9931/v1/',
              binaryFound: true,
            ),
            busy: false,
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.tap(find.byKey(const Key('llama-server-logs-button')));
    await tester.pump();

    expect(
      find.text(
        'Server is running externally; logs are in its own terminal.',
      ),
      findsOneWidget,
    );
  });

  testWidgets('llama server controls card opens and confirms cache cleanup', (
    tester,
  ) async {
    String? openedPath;
    var cleanCalls = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: LlamaServerControlsCard(
            status: const LlamaServerStatus(
              state: 'stopped',
              baseUrl: 'http://127.0.0.1:9931/v1/',
              binaryFound: true,
              cacheDir: '/tmp/test-llama-cache',
              cacheSource: 'llama_cache',
            ),
            busy: false,
            onOpenCacheDir: (path) async => openedPath = path,
            onCleanCache: () async {
              cleanCalls += 1;
              return const LlamaCacheCleanupResult(
                path: '/tmp/test-llama-cache',
                removedEntries: 2,
                freedBytes: 4096,
              );
            },
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('llama-server-open-cache-button')));
    await tester.pumpAndSettle();
    expect(openedPath, '/tmp/test-llama-cache');

    await tester.tap(find.byKey(const Key('llama-server-clean-cache-button')));
    await tester.pumpAndSettle();
    expect(find.text('Clean cached llama.cpp models?'), findsOneWidget);
    expect(cleanCalls, 0);

    await tester.tap(find.widgetWithText(FilledButton, 'Clean cache'));
    await tester.pumpAndSettle();
    expect(cleanCalls, 1);
    expect(find.text('Removed 2 items (4.0 KB).'), findsOneWidget);
  });

  testWidgets('llama server config dialog saves override and cleans cache', (
    tester,
  ) async {
    String? savedOverride;
    String? openedPath;
    var cleanCalls = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: LlamaServerConfigDialog(
            initialStatus: const LlamaServerStatus(
              state: 'stopped',
              baseUrl: 'http://127.0.0.1:9931/v1/',
              binaryFound: true,
              cacheDir: '/default/cache',
              cacheSource: 'default',
            ),
            loadConfig: () async => const LlamaServerConfig(
              path: '/tmp/llama-cpp/models.ini',
              exists: true,
              content: '[*]\nngl = 99\n',
            ),
            onSaveConfig: (content) async => LlamaServerConfig(
              path: '/tmp/llama-cpp/models.ini',
              exists: true,
              content: content,
            ),
            onUpsertModel: (_) async => const LlamaServerConfig(
              path: '/tmp/llama-cpp/models.ini',
              exists: true,
              content: '[*]\nngl = 99\n',
            ),
            onSaveCacheDir: (dir) async {
              savedOverride = dir;
              return LlamaServerStatus(
                state: 'stopped',
                baseUrl: 'http://127.0.0.1:9931/v1/',
                binaryFound: true,
                cacheDir: dir,
                cacheSource: dir == null ? 'default' : 'override',
                cacheDirOverride: dir,
              );
            },
            onOpenCacheDir: (path) async => openedPath = path,
            onCleanCache: () async {
              cleanCalls += 1;
              return const LlamaCacheCleanupResult(
                path: '/tmp/llama-cache',
                removedEntries: 1,
                freedBytes: 1024,
              );
            },
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('Model cache (LLAMA_CACHE)'), findsOneWidget);
    expect(find.text('/default/cache (default)'), findsOneWidget);

    await tester.enterText(
      find.byKey(const Key('llama-server-cache-override-input')),
      '/tmp/llama-cache',
    );
    await tester.tap(find.byKey(const Key('llama-server-cache-save-button')));
    await tester.pumpAndSettle();
    expect(savedOverride, '/tmp/llama-cache');
    expect(find.text('/tmp/llama-cache (override)'), findsOneWidget);

    await tester.tap(
      find.byKey(const Key('llama-server-dialog-open-cache-button')),
    );
    await tester.pumpAndSettle();
    expect(openedPath, '/tmp/llama-cache');

    await tester.tap(
      find.byKey(const Key('llama-server-dialog-clean-cache-button')),
    );
    await tester.pumpAndSettle();
    expect(find.text('Clean cached llama.cpp models?'), findsOneWidget);
    await tester.tap(find.widgetWithText(FilledButton, 'Clean cache'));
    await tester.pumpAndSettle();
    expect(cleanCalls, 1);
    expect(find.text('Removed 1 item (1.0 KB).'), findsOneWidget);
  });

  test('HfDownloadStatus.fromJson parses detected files and root source', () {
    final status = HfDownloadStatus.fromJson({
      'state': 'completed',
      'binaryFound': true,
      'binaryName': 'hf',
      'repoId': 'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF',
      'include': ['*IQ3_XXS*.gguf', 'ngram/*BF16*', 'mmproj-*'],
      'downloadRoot': '/tmp/hf-cache',
      'downloadRootSource': 'hf_home',
      'registeredPreset': true,
      'detected': {
        'presetId': 'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF:IQ3_XXS',
        'model': '/tmp/hf-cache/local-models/qwen4.gguf',
        'shards': ['/tmp/hf-cache/local-models/ngram.gguf'],
        'mmproj': '/tmp/hf-cache/local-models/mmproj.gguf',
      },
      'recentLogs': ['[meerai] hf download completed'],
    });
    expect(status.isCompleted, isTrue);
    expect(status.downloadRoot, '/tmp/hf-cache');
    expect(status.downloadRootSource, 'hf_home');
    expect(status.registeredPreset, isTrue);
    expect(status.detected?.shards.length, 1);
    expect(status.detected?.mmproj, endsWith('mmproj.gguf'));
  });

  testWidgets(
    'HfModelsPanel starts, polls, and updates local library on HF download',
    (tester) async {
      tester.view.physicalSize = const Size(1200, 1000);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      Map<String, dynamic>? startedBody;
      Map<String, dynamic>? addedPresetBody;
      String? deletedRepo;
      var statusCalls = 0;
      var libraryCalls = 0;

      final model = const HfLocalModel(
        id: 'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF:IQ3_XXS',
        repoId: 'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF',
        quant: 'IQ3_XXS',
        ollamaRef: 'hf.co/ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF:IQ3_XXS',
        source: 'local_dir',
        localDir: '/tmp/hf-cache/local-models/ISTA-DASLab--Qwen4-35B-A3B-GSQ-RCO-GGUF',
        modelPath: '/tmp/hf-cache/local-models/ISTA-DASLab--Qwen4-35B-A3B-GSQ-RCO-GGUF/qwen4.gguf',
        shards: [
          '/tmp/hf-cache/local-models/ISTA-DASLab--Qwen4-35B-A3B-GSQ-RCO-GGUF/ngram.gguf',
        ],
        mmprojPath: '/tmp/hf-cache/local-models/ISTA-DASLab--Qwen4-35B-A3B-GSQ-RCO-GGUF/mmproj.gguf',
        sizeBytes: 1024 * 1024,
      );

      final adapter = HfModelsAdapter(
        profileLabel: 'Agent',
        loadStatus: () async {
          statusCalls += 1;
          if (statusCalls == 1) {
            return const HfDownloadStatus(
              state: 'idle',
              binaryFound: true,
              binaryName: 'hf',
              downloadRoot: '/tmp/hf-cache',
              downloadRootSource: 'hf_home',
            );
          }
          return HfDownloadStatus(
            state: 'completed',
            binaryFound: true,
            binaryName: 'hf',
            repoId: 'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF',
            downloadRoot: '/tmp/hf-cache',
            downloadRootSource: 'hf_home',
            discoveredModels: [model],
            recentLogs: const ['[meerai] hf download completed'],
          );
        },
        startDownload: (body) async {
          startedBody = body;
          return const HfDownloadStatus(
            state: 'running',
            binaryFound: true,
            binaryName: 'hf',
            repoId: 'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF',
            downloadRoot: '/tmp/hf-cache',
            downloadRootSource: 'hf_home',
            recentLogs: ['[meerai] running: hf download ...'],
          );
        },
        cancelDownload: () async => const HfDownloadStatus(
          state: 'cancelled',
          binaryFound: true,
          binaryName: 'hf',
        ),
        loadLibrary: () async {
          libraryCalls += 1;
          return HfLibrarySnapshot(
            downloadRoot: '/tmp/hf-cache',
            downloadRootSource: 'hf_home',
            models: libraryCalls >= 2 ? [model] : const [],
          );
        },
        setDownloadDir: (dir) async => HfDownloadStatus(
          state: 'idle',
          binaryFound: true,
          binaryName: 'hf',
          downloadRoot: dir ?? '/tmp/hf-cache',
          downloadRootSource: dir == null ? 'hf_home' : 'config_override',
        ),
        deleteModel: (repoId) async {
          deletedRepo = repoId;
          return const HfLibrarySnapshot(
            downloadRoot: '/tmp/hf-cache',
            downloadRootSource: 'hf_home',
          );
        },
        loadLlamaConfig: () async => const LlamaServerConfig(
          path: '/tmp/llama-cpp/models.ini',
          exists: true,
          content: '[*]\nngl = 99\n',
        ),
        addToLlamaCpp: (body) async {
          addedPresetBody = body;
          return LlamaServerConfig(
            path: '/tmp/llama-cpp/models.ini',
            exists: true,
            content: '[*]\nngl = 99\n',
            models: [LlamaServerPresetModel(id: model.id, model: model.modelPath)],
          );
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(body: HfModelsPanel(adapter: adapter)),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('/tmp/hf-cache (HF_HOME)'), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('hf-download-repo-input')),
        'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF',
      );
      await tester.enterText(
        find.byKey(const Key('hf-download-include-input')),
        '*IQ3_XXS*.gguf, ngram/*BF16*, mmproj-*',
      );
      await tester.tap(find.byKey(const Key('hf-download-start-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));

      expect(startedBody?['repoId'], 'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF');
      expect(startedBody?['include'], [
        '*IQ3_XXS*.gguf',
        'ngram/*BF16*',
        'mmproj-*',
      ]);
      expect(find.byKey(const Key('hf-download-cancel-button')), findsOneWidget);

      await tester.pump(const Duration(seconds: 2));
      await tester.pumpAndSettle();

      expect(
        find.textContaining('Downloaded ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF (1 ready).'),
        findsOneWidget,
      );
      expect(find.byKey(Key('hf-add-llama-${model.id}')), findsOneWidget);

      await tester.tap(find.byKey(Key('hf-add-llama-${model.id}')));
      await tester.pumpAndSettle();
      expect(addedPresetBody?['id'], model.id);
      expect(addedPresetBody?['model'], model.modelPath);
      expect(addedPresetBody?['mmproj'], model.mmprojPath);
      expect(find.text('In llama.cpp'), findsOneWidget);

      await tester.tap(find.byKey(Key('hf-delete-${model.id}')));
      await tester.pumpAndSettle();
      expect(find.text('Delete local Hugging Face repo?'), findsOneWidget);
      expect(deletedRepo, isNull);
      await tester.tap(find.widgetWithText(FilledButton, 'Delete'));
      await tester.pumpAndSettle();
      expect(deletedRepo, model.repoId);
    },
  );

  test('HfDownloadProgress.fromJson formats percentage, bytes, speed, and ETA', () {
    final status = HfDownloadStatus.fromJson({
      'state': 'running',
      'binaryFound': true,
      'repoId': 'ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-GGUF',
      'progress': {
        'percent': 42,
        'transferred': '5.12G',
        'total': '12.2G',
        'speed': '164MB/s',
        'eta': '00:43',
        'currentFile': 'Qwen4-35B-IQ3_XXS-00001-of-00002.gguf',
      },
    });
    expect(status.progress?.percent, 42);
    expect(
      status.progress?.formattedDetail,
      '42% · 5.12G / 12.2G · 164MB/s · ETA 00:43',
    );
  });

  testWidgets('LlamaServerControlsCard shows Hugging Face shortcut button', (
    tester,
  ) async {
    var openedHf = 0;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: LlamaServerControlsCard(
            status: const LlamaServerStatus(
              state: 'stopped',
              baseUrl: 'http://127.0.0.1:9931/v1/',
              binaryFound: true,
            ),
            busy: false,
            onOpenHfModels: () => openedHf += 1,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('llama-server-open-hf-button')));
    await tester.pumpAndSettle();
    expect(openedHf, 1);
  });

  testWidgets('HfDownloadBackgroundBanner shows progress, cancels, and dismisses', (
    tester,
  ) async {
    var cancelled = 0;
    var dismissed = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: HfDownloadBackgroundBanner(
            activity: const HfDownloadActivity(
              profile: 'agent',
              status: HfDownloadStatus(
                state: 'running',
                repoId: 'org/model',
                progress: HfDownloadProgress(
                  percent: 55,
                  transferred: '5.5G',
                  total: '10G',
                  speed: '200MB/s',
                ),
              ),
            ),
            onCancel: () => cancelled += 1,
            onDismiss: () => dismissed += 1,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.textContaining('Downloading org/model'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsOneWidget);
    await tester.tap(find.byKey(const Key('hf-banner-cancel-button')));
    await tester.pump();
    expect(cancelled, 1);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: HfDownloadBackgroundBanner(
            activity: const HfDownloadActivity(
              profile: 'hub',
              status: HfDownloadStatus(
                state: 'completed',
                repoId: 'org/model',
                registeredPreset: true,
                detected: HfDownloadDetectedFiles(presetId: 'org/model:IQ3_S'),
              ),
            ),
            onDismiss: () => dismissed += 1,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(
      find.textContaining('Hub · Downloaded & registered [org/model:IQ3_S]'),
      findsOneWidget,
    );
    await tester.tap(find.byKey(const Key('hf-banner-dismiss-button')));
    await tester.pump();
    expect(dismissed, 1);
  });

  testWidgets(
    'LlamaServerConfigDialog discovers local HF models and adds preset',
    (tester) async {
      tester.view.physicalSize = const Size(1200, 1000);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      Map<String, dynamic>? upserted;
      const hfModel = HfLocalModel(
        id: 'org/repo-GGUF:Q4_K_M',
        repoId: 'org/repo-GGUF',
        quant: 'Q4_K_M',
        ollamaRef: 'hf.co/org/repo-GGUF:Q4_K_M',
        source: 'local_dir',
        localDir: '/tmp/hf/local-models/org--repo-GGUF',
        modelPath: '/tmp/hf/local-models/org--repo-GGUF/repo-Q4_K_M.gguf',
        sizeBytes: 4096,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: LlamaServerConfigDialog(
              loadConfig: () async => const LlamaServerConfig(
                path: '/tmp/models.ini',
                exists: true,
                content: '[*]\nngl = 99\n',
              ),
              onSaveConfig: (c) async =>
                  LlamaServerConfig(path: '/tmp/models.ini', content: c),
              onUpsertModel: (body) async {
                upserted = body;
                return const LlamaServerConfig(
                  path: '/tmp/models.ini',
                  exists: true,
                  content: '[*]\nngl = 99\n',
                  models: [
                    LlamaServerPresetModel(
                      id: 'org/repo-GGUF:Q4_K_M',
                      model:
                          '/tmp/hf/local-models/org--repo-GGUF/repo-Q4_K_M.gguf',
                    ),
                  ],
                );
              },
              loadHfModels: () async => const HfLibrarySnapshot(
                downloadRoot: '/tmp/hf',
                downloadRootSource: 'hf_home',
                models: [hfModel],
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(
        find.byKey(const Key('llama-hf-discover-toggle-button')),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('llama-discover-add-org/repo-GGUF:Q4_K_M')),
        findsOneWidget,
      );

      await tester.tap(
        find.byKey(const Key('llama-discover-add-org/repo-GGUF:Q4_K_M')),
      );
      await tester.pumpAndSettle();
      expect(upserted?['id'], 'org/repo-GGUF:Q4_K_M');
      expect(upserted?['model'], hfModel.modelPath);
      expect(find.text('In models.ini'), findsOneWidget);
    },
  );

  test('removeLlamaIniSection removes target section and preserves others', () {
    const ini = '''
[*]
ngl = 99

[model-a:Q4_K_M]
ctx-size = 32768

[model-b:IQ3_S]
ctx-size = 65536
''';
    final withoutA = removeLlamaIniSection(ini, 'model-a:Q4_K_M');
    expect(withoutA, isNot(contains('[model-a:Q4_K_M]')));
    expect(withoutA, contains('[*]'));
    expect(withoutA, contains('[model-b:IQ3_S]'));
    expect(withoutA, contains('ctx-size = 65536'));

    expect(removeLlamaIniSection('[only]\nctx-size = 4096\n', 'only'), '[*]\n');
  });

  testWidgets(
    'model picker avoids overflow with llama-cpp logs and small viewport',
    (tester) async {
      tester.view.physicalSize = const Size(760, 620);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final catalog = const ProvidersCatalog(
        defaultProvider: 'llama-cpp',
        providers: [
          ProviderSummary(
            id: 'llama-cpp',
            displayName: 'llama.cpp (Local)',
            adapter: 'openai',
            authKind: 'none',
            configured: true,
            baseUrl: 'http://127.0.0.1:9931/v1/',
          ),
        ],
        models: [
          ModelItem(
            id: 'model-a:Q4_K_M',
            provider: 'llama-cpp',
            contextWindowTokens: 32768,
            loadState: 'loaded',
          ),
          ModelItem(
            id: 'model-b:IQ3_S',
            provider: 'llama-cpp',
            contextWindowTokens: 65536,
            loadState: 'unloaded',
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ModelPickerDialog(
              activeProvider: 'llama-cpp',
              activeModel: 'model-a:Q4_K_M',
              activeEffort: 'medium',
              activeTemperature: null,
              loadCatalog: () async => catalog,
              onSelectModel: (_, _) async {},
              onChangeEffort: (_) async {},
              onChangeTemperature: (_) async {},
              onChangeContextWindow: (_, _, _) async {},
              onOpenProviders: (_) {},
              loadLlamaServerStatus: () async => const LlamaServerStatus(
                state: 'running_managed',
                baseUrl: 'http://127.0.0.1:9931/v1/',
                configPath: '/tmp/llama-cpp/models.ini',
                configExists: true,
                binaryFound: true,
                pid: 4242,
                cacheDir: '/tmp/llama-cache',
                cacheSource: 'llama_cache',
                recentLogs: ['[meerai] starting', 'server listening'],
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));

      expect(tester.takeException(), isNull);
      await tester.tap(find.byKey(const Key('llama-server-logs-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));

      expect(tester.takeException(), isNull);
      final listHeight = tester.getSize(find.byType(ListView).last).height;
      expect(listHeight, greaterThanOrEqualTo(150));
    },
  );

  testWidgets(
    'model picker omits recent history for llama-cpp and custom providers and hides free-text llama-cpp choice',
    (tester) async {
      final catalog = const ProvidersCatalog(
        defaultProvider: 'llama-cpp',
        providers: [
          ProviderSummary(
            id: 'llama-cpp',
            displayName: 'llama.cpp (Local)',
            adapter: 'openai',
            authKind: 'none',
            configured: true,
          ),
          ProviderSummary(
            id: 'acme',
            displayName: 'Acme Custom',
            adapter: 'openai',
            authKind: 'apiKey',
            configured: true,
            isCustom: true,
          ),
          ProviderSummary(
            id: 'openai',
            displayName: 'OpenAI',
            adapter: 'openai',
            authKind: 'apiKey',
            configured: true,
          ),
        ],
        models: [
          ModelItem(id: 'model-a:Q4_K_M', provider: 'llama-cpp'),
          ModelItem(id: 'acme-1', provider: 'acme'),
          ModelItem(id: 'gpt-5', provider: 'openai'),
        ],
        recentModels: {
          'llama-cpp': ['stale-llama'],
          'acme': ['stale-acme'],
          'openai': ['gpt-5'],
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ModelPickerDialog(
              activeProvider: 'llama-cpp',
              activeModel: 'model-a:Q4_K_M',
              activeEffort: 'medium',
              activeTemperature: null,
              loadCatalog: () async => catalog,
              onSelectModel: (_, _) async {},
              onChangeEffort: (_) async {},
              onChangeTemperature: (_) async {},
              onOpenProviders: (_) {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('RECENT'), findsNothing);
      expect(find.text('llama-cpp/stale-llama'), findsNothing);
      expect(find.text('acme/stale-acme'), findsNothing);
      expect(find.byKey(const Key('model-row-llama-cpp/model-a:Q4_K_M')), findsOneWidget);
      expect(find.byKey(const Key('model-row-acme/acme-1')), findsNothing);

      await tester.enterText(
        find.byKey(const Key('model-picker-search')),
        'unlisted-model',
      );
      await tester.pumpAndSettle();
      expect(find.text('Use llama-cpp/unlisted-model'), findsNothing);
      expect(find.text('Use model'), findsNothing);

      await tester.enterText(find.byKey(const Key('model-picker-search')), '');
      await tester.tap(find.byKey(const Key('model-picker-provider-filter')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Acme Custom').last);
      await tester.pumpAndSettle();
      expect(find.text('RECENT'), findsNothing);
      expect(find.text('acme/stale-acme'), findsNothing);

      await tester.tap(find.byKey(const Key('model-picker-provider-filter')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('OpenAI').last);
      await tester.pumpAndSettle();
      expect(find.text('RECENT'), findsOneWidget);
      expect(find.text('openai/gpt-5'), findsOneWidget);
    },
  );

  testWidgets(
    'LlamaServerConfigDialog lists multiple presets, edits, selects, and removes a section',
    (tester) async {
      tester.view.physicalSize = const Size(1200, 1000);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      String? selectedModel;
      String? removedId;
      const initialIni = '''[*]
ngl = 99

[model-a:Q4_K_M]
ctx-size = 32768

[model-b:IQ3_S]
ctx-size = 65536
mmproj = /tmp/mmproj.gguf
''';

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: LlamaServerConfigDialog(
              activeModel: 'model-a:Q4_K_M',
              onSelectModel: (id) async => selectedModel = id,
              loadConfig: () async => const LlamaServerConfig(
                path: '/tmp/models.ini',
                exists: true,
                content: initialIni,
                models: [
                  LlamaServerPresetModel(id: 'model-a:Q4_K_M', ctxSize: 32768),
                  LlamaServerPresetModel(
                    id: 'model-b:IQ3_S',
                    ctxSize: 65536,
                    mmproj: '/tmp/mmproj.gguf',
                  ),
                ],
              ),
              onSaveConfig: (content) async => LlamaServerConfig(
                path: '/tmp/models.ini',
                exists: true,
                content: content,
              ),
              onRemoveModel: (modelId) async {
                removedId = modelId;
                return const LlamaServerConfig(
                  path: '/tmp/models.ini',
                  exists: true,
                  content: '[*]\nngl = 99\n\n[model-b:IQ3_S]\nctx-size = 65536\n',
                  models: [
                    LlamaServerPresetModel(
                      id: 'model-b:IQ3_S',
                      ctxSize: 65536,
                      mmproj: '/tmp/mmproj.gguf',
                    ),
                  ],
                );
              },
              onUpsertModel: (_) async =>
                  const LlamaServerConfig(path: '/tmp/models.ini'),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Configured models (2)'), findsOneWidget);
      expect(find.text('model-a:Q4_K_M'), findsOneWidget);
      expect(find.text('model-b:IQ3_S'), findsOneWidget);
      expect(find.text('vision'), findsOneWidget);

      await tester.tap(find.byKey(const Key('llama-preset-edit-model-b:IQ3_S')));
      await tester.pumpAndSettle();
      expect(find.text('Loaded [model-b:IQ3_S] into the preset form.'), findsOneWidget);

      await tester.tap(find.byKey(const Key('llama-preset-use-model-b:IQ3_S')));
      await tester.pumpAndSettle();
      expect(selectedModel, 'model-b:IQ3_S');

      await tester.tap(find.byKey(const Key('llama-preset-remove-model-a:Q4_K_M')));
      await tester.pumpAndSettle();
      expect(find.text('Remove models.ini preset?'), findsOneWidget);
      expect(removedId, isNull);
      await tester.tap(find.widgetWithText(FilledButton, 'Remove'));
      await tester.pumpAndSettle();
      expect(removedId, 'model-a:Q4_K_M');
      expect(find.text('Configured models (1)'), findsOneWidget);
    },
  );

  testWidgets(
    'model picker probes Ollama and exposes HF discovery chips',
    (tester) async {
      var probeCalls = 0;
      String? selectedProvider;
      String? selectedModel;
      final catalog = const ProvidersCatalog(
        defaultProvider: 'ollama',
        providers: [
          ProviderSummary(
            id: 'ollama',
            displayName: 'Ollama (Local)',
            adapter: 'ollama',
            authKind: 'none',
            configured: true,
          ),
        ],
        models: [
          ModelItem(id: 'llama3.2:latest', provider: 'ollama'),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ModelPickerDialog(
              activeProvider: 'ollama',
              activeModel: 'llama3.2:latest',
              activeEffort: 'medium',
              activeTemperature: null,
              loadCatalog: () async => catalog,
              onSelectModel: (p, m) async {
                selectedProvider = p;
                selectedModel = m;
              },
              onChangeEffort: (_) async {},
              onChangeTemperature: (_) async {},
              onOpenProviders: (_) {},
              onProbeProvider: (providerId) async {
                probeCalls += 1;
                return ProviderProbeResult(
                  providerId: providerId,
                  reachable: true,
                  models: const [ProbedModel(id: 'llama3.2:latest')],
                  providers: catalog,
                );
              },
              loadHfModels: () async => const HfLibrarySnapshot(
                downloadRoot: '/tmp/hf',
                downloadRootSource: 'hf_home',
                models: [
                  HfLocalModel(
                    id: 'org/repo-GGUF:Q4_K_M',
                    repoId: 'org/repo-GGUF',
                    quant: 'Q4_K_M',
                    ollamaRef: 'hf.co/org/repo-GGUF:Q4_K_M',
                    source: 'local_dir',
                    localDir: '/tmp/hf/local-models/org--repo-GGUF',
                    modelPath:
                        '/tmp/hf/local-models/org--repo-GGUF/repo-Q4_K_M.gguf',
                    sizeBytes: 4096,
                  ),
                ],
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(probeCalls, 1);
      expect(find.byKey(const Key('model-picker-hf-discovery')), findsOneWidget);
      expect(
        find.byKey(const Key('model-picker-hf-chip-org/repo-GGUF:Q4_K_M')),
        findsOneWidget,
      );
      expect(find.text('hf.co/org/repo-GGUF:Q4_K_M'), findsOneWidget);

      await tester.tap(
        find.byKey(const Key('model-picker-hf-chip-org/repo-GGUF:Q4_K_M')),
      );
      await tester.pumpAndSettle();
      expect(selectedProvider, 'ollama');
      expect(selectedModel, 'hf.co/org/repo-GGUF:Q4_K_M');
    },
  );

  testWidgets(
    'ProviderVaultDialog stacks HfModelsDialog and preserves selection on close',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 900));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      var hfLoads = 0;
      const hfModel = HfLocalModel(
        id: 'org/repo-GGUF:Q4_K_M',
        repoId: 'org/repo-GGUF',
        quant: 'Q4_K_M',
        ollamaRef: 'hf.co/org/repo-GGUF:Q4_K_M',
        source: 'local_dir',
        localDir: '/tmp/hf/local-models/org--repo-GGUF',
        modelPath: '/tmp/hf/local-models/org--repo-GGUF/repo-Q4_K_M.gguf',
        sizeBytes: 4096,
      );

      final hfAdapter = HfModelsAdapter(
        profileLabel: 'Agent',
        loadStatus: () async =>
            const HfDownloadStatus(state: 'idle', binaryFound: true),
        startDownload: (_) async => const HfDownloadStatus(state: 'running'),
        cancelDownload: () async => const HfDownloadStatus(state: 'cancelled'),
        loadLibrary: () async => const HfLibrarySnapshot(models: [hfModel]),
        setDownloadDir: (_) async => const HfDownloadStatus(state: 'idle'),
        deleteModel: (_) async => const HfLibrarySnapshot(),
      );

      final vaultAdapter = ProviderVaultAdapter(
        profileLabel: 'Agent',
        subtitle: 'Agent providers test',
        showSampling: false,
        loadCatalog: () async => const ProvidersCatalog(
          defaultProvider: 'ollama',
          providers: [
            ProviderSummary(
              id: 'openai',
              displayName: 'OpenAI',
              adapter: 'openai',
              authKind: 'apiKey',
              configured: true,
            ),
            ProviderSummary(
              id: 'ollama',
              displayName: 'Ollama (Local)',
              adapter: 'ollama',
              authKind: 'none',
              configured: true,
            ),
          ],
        ),
        setApiKey: (_, _) async => const ProvidersCatalog(),
        setBaseUrl: (_, _) async => const ProvidersCatalog(),
        removeCredential: (_) async => const ProvidersCatalog(),
        saveCustomProvider: (_) async => const ProvidersCatalog(),
        deleteCustomProvider: (_) async => const ProvidersCatalog(),
        startChatGptLogin: (_) async => const ChatGptLoginAttempt(
          providerId: 'openai',
          attemptId: 'a1',
          url: 'https://x',
        ),
        pasteChatGptLogin: (_, _, _) async => const ProvidersCatalog(),
        cancelChatGptLogin: (_, _) async {},
        loadHfModels: () async {
          hfLoads += 1;
          return HfLibrarySnapshot(models: hfLoads >= 2 ? [hfModel] : const []);
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                onPressed: () {
                  showDialog<void>(
                    context: context,
                    builder: (dialogCtx) => ProviderVaultDialog(
                      adapter: vaultAdapter,
                      initialProviderId: 'ollama',
                      onOpenHfModels: () => showDialog<void>(
                        context: dialogCtx,
                        builder: (_) => HfModelsDialog(adapter: hfAdapter),
                      ),
                    ),
                  );
                },
                child: const Text('Open Providers'),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Providers'));
      await tester.pumpAndSettle();
      expect(find.text('Agent Providers'), findsOneWidget);
      expect(find.byKey(const Key('ollama-open-hf-button')), findsOneWidget);

      await tester.tap(find.byKey(const Key('ollama-open-hf-button')));
      await tester.pumpAndSettle();
      expect(find.text('Agent Hugging Face Models'), findsOneWidget);
      expect(find.text('Agent Providers'), findsOneWidget);

      await tester.tap(find.byKey(const Key('hf-models-dialog-close-button')));
      await tester.pumpAndSettle();
      expect(find.text('Agent Hugging Face Models'), findsNothing);
      expect(find.text('Agent Providers'), findsOneWidget);
      expect(find.byKey(const Key('ollama-open-hf-button')), findsOneWidget);
      expect(hfLoads, greaterThanOrEqualTo(2));
    },
  );

  testWidgets(
    'LlamaServerConfigDialog stacks HfModelsDialog and preserves unsaved INI edits',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 1000));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      var hfLoads = 0;
      const hfModel = HfLocalModel(
        id: 'org/repo-GGUF:Q4_K_M',
        repoId: 'org/repo-GGUF',
        quant: 'Q4_K_M',
        ollamaRef: 'hf.co/org/repo-GGUF:Q4_K_M',
        source: 'local_dir',
        localDir: '/tmp/hf/local-models/org--repo-GGUF',
        modelPath: '/tmp/hf/local-models/org--repo-GGUF/repo-Q4_K_M.gguf',
        sizeBytes: 4096,
      );

      final hfAdapter = HfModelsAdapter(
        profileLabel: 'Agent',
        loadStatus: () async =>
            const HfDownloadStatus(state: 'idle', binaryFound: true),
        startDownload: (_) async => const HfDownloadStatus(state: 'running'),
        cancelDownload: () async => const HfDownloadStatus(state: 'cancelled'),
        loadLibrary: () async => const HfLibrarySnapshot(models: [hfModel]),
        setDownloadDir: (_) async => const HfDownloadStatus(state: 'idle'),
        deleteModel: (_) async => const HfLibrarySnapshot(),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                onPressed: () {
                  showDialog<void>(
                    context: context,
                    builder: (dialogCtx) => LlamaServerConfigDialog(
                      loadConfig: () async => const LlamaServerConfig(
                        path: '/tmp/models.ini',
                        exists: true,
                        content: '[*]\nngl = 99\n',
                      ),
                      onSaveConfig: (c) async =>
                          LlamaServerConfig(path: '/tmp/models.ini', content: c),
                      onUpsertModel: (_) async =>
                          const LlamaServerConfig(path: '/tmp/models.ini'),
                      loadHfModels: () async {
                        hfLoads += 1;
                        return HfLibrarySnapshot(
                          models: hfLoads >= 2 ? [hfModel] : const [],
                        );
                      },
                      onOpenHfModels: () => showDialog<void>(
                        context: dialogCtx,
                        builder: (_) => HfModelsDialog(adapter: hfAdapter),
                      ),
                    ),
                  );
                },
                child: const Text('Open Config'),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Config'));
      await tester.pumpAndSettle();

      final iniField = find.byWidgetPredicate(
        (w) => w is TextField && w.controller?.text.contains('ngl = 99') == true,
      );
      await tester.enterText(iniField, '[*]\nngl = 42\n');
      await tester.pump();

      await tester.tap(find.byKey(const Key('llama-dialog-open-hf-button')));
      await tester.pumpAndSettle();
      expect(find.text('Agent Hugging Face Models'), findsOneWidget);

      await tester.tap(find.byKey(const Key('hf-models-dialog-close-button')));
      await tester.pumpAndSettle();
      expect(find.text('Agent Hugging Face Models'), findsNothing);
      expect(find.text('llama-server models.ini'), findsOneWidget);
      expect(find.text('[*]\nngl = 42\n'), findsOneWidget);
      expect(hfLoads, greaterThanOrEqualTo(2));
    },
  );

  testWidgets(
    'ModelPickerDialog stacks child dialogs, keeps search query, and refreshes catalog',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 900));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      var catalogLoads = 0;
      const catalog = ProvidersCatalog(
        defaultProvider: 'openai',
        providers: [
          ProviderSummary(
            id: 'openai',
            displayName: 'OpenAI',
            adapter: 'openai',
            authKind: 'apiKey',
            configured: true,
          ),
        ],
        models: [ModelItem(id: 'gpt-5', provider: 'openai')],
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Builder(
              builder: (context) => TextButton(
                onPressed: () {
                  showDialog<void>(
                    context: context,
                    builder: (dialogCtx) => ModelPickerDialog(
                      activeProvider: 'openai',
                      activeModel: 'gpt-5',
                      activeEffort: 'medium',
                      activeTemperature: null,
                      loadCatalog: () async {
                        catalogLoads += 1;
                        return catalog;
                      },
                      onSelectModel: (_, _) async {},
                      onChangeEffort: (_) async {},
                      onChangeTemperature: (_) async {},
                      onOpenProviders: (_) => showDialog<void>(
                        context: dialogCtx,
                        builder: (childCtx) => AlertDialog(
                          title: const Text('Child Providers'),
                          actions: [
                            TextButton(
                              onPressed: () => Navigator.of(childCtx).pop(),
                              child: const Text('Close Child'),
                            ),
                          ],
                        ),
                      ),
                    ),
                  );
                },
                child: const Text('Open Picker'),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Picker'));
      await tester.pumpAndSettle();

      await tester.enterText(
        find.byKey(const Key('model-picker-search')),
        'gpt',
      );
      await tester.pump();
      final loadsBefore = catalogLoads;

      await tester.tap(find.byKey(const Key('model-picker-configure-providers')));
      await tester.pumpAndSettle();
      expect(find.text('Child Providers'), findsOneWidget);

      await tester.tap(find.text('Close Child'));
      await tester.pumpAndSettle();
      expect(find.text('Child Providers'), findsNothing);
      expect(find.text('Model & Sampling'), findsOneWidget);
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('model-picker-search')))
            .controller
            ?.text,
        'gpt',
      );
      expect(catalogLoads, greaterThan(loadsBefore));
    },
  );

  testWidgets(
    'ProviderVaultPanel sorts configured providers before unset providers alphabetically',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1000, 720));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final adapter = ProviderVaultAdapter(
        profileLabel: 'Agent',
        subtitle: 'Test providers',
        showSampling: true,
        loadCatalog: () async => const ProvidersCatalog(
          providers: [
            ProviderSummary(
              id: 'zai',
              displayName: 'Z.AI Coding Plan',
              configured: false,
            ),
            ProviderSummary(
              id: 'openrouter',
              displayName: 'OpenRouter',
              configured: true,
              statusBadge: 'saved',
            ),
            ProviderSummary(
              id: 'xai',
              displayName: 'xAI',
              configured: false,
            ),
            ProviderSummary(
              id: 'gemini',
              displayName: 'Google Gemini',
              configured: true,
              statusBadge: 'saved',
            ),
            ProviderSummary(
              id: 'anthropic',
              displayName: 'Anthropic',
              configured: false,
            ),
            ProviderSummary(
              id: 'openai',
              displayName: 'OpenAI',
              configured: true,
              statusBadge: 'plan',
            ),
          ],
        ),
        setApiKey: (_, _) async => const ProvidersCatalog(),
        setBaseUrl: (_, _) async => const ProvidersCatalog(),
        removeCredential: (_) async => const ProvidersCatalog(),
        saveCustomProvider: (_) async => const ProvidersCatalog(),
        deleteCustomProvider: (_) async => const ProvidersCatalog(),
        startChatGptLogin: (_) async =>
            const ChatGptLoginAttempt(providerId: 'openai', attemptId: '1', url: ''),
        pasteChatGptLogin: (_, _, _) async => const ProvidersCatalog(),
        cancelChatGptLogin: (_, _) async {},
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ProviderVaultPanel(adapter: adapter),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('CONFIGURED (3)'), findsOneWidget);
      expect(find.text('UNSET (3)'), findsOneWidget);

      double yFor(String id) =>
          tester.getTopLeft(find.byKey(Key('provider-row-$id'))).dy;

      expect(yFor('gemini'), lessThan(yFor('openai')));
      expect(yFor('openai'), lessThan(yFor('openrouter')));
      expect(yFor('openrouter'), lessThan(yFor('anthropic')));
      expect(yFor('anthropic'), lessThan(yFor('xai')));
      expect(yFor('xai'), lessThan(yFor('zai')));

      await tester.enterText(
        find.byKey(const Key('provider-vault-search-input')),
        'open',
      );
      await tester.pump();
      expect(find.byKey(const Key('provider-row-openai')), findsOneWidget);
      expect(find.byKey(const Key('provider-row-openrouter')), findsOneWidget);
      expect(find.byKey(const Key('provider-row-anthropic')), findsNothing);
    },
  );
}
