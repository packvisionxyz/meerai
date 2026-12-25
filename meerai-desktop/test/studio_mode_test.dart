import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/daemon_lock.dart';
import 'package:meerai_desktop/features/studio/studio_controller.dart';
import 'package:meerai_desktop/features/studio/studio_mcp_vault_panel.dart';
import 'package:meerai_desktop/features/studio/studio_mode_view.dart';
import 'package:meerai_desktop/features/studio/template_gallery_dialog.dart';
import 'package:meerai_desktop/shell/shell_chrome_state.dart';
import 'package:meerai_desktop/features/studio/viewports/agent_flow_view.dart';
import 'package:meerai_desktop/features/studio/viewports/agent_trace_view.dart';
import 'package:meerai_desktop/features/studio/viewports/asset_preview_tabs.dart';
import 'package:meerai_desktop/features/studio/viewports/audio_daw_view.dart';
import 'package:meerai_desktop/features/studio/viewports/audio_preview_view.dart';
import 'package:meerai_desktop/features/studio/viewports/design_canvas_view.dart';
import 'package:meerai_desktop/features/studio/viewports/design_tokens_view.dart';
import 'package:meerai_desktop/features/studio/viewports/eval_matrix_view.dart';
import 'package:meerai_desktop/features/studio/viewports/game_workbench_views.dart';
import 'package:meerai_desktop/features/studio/viewports/mcp_lab_view.dart';
import 'package:meerai_desktop/features/studio/viewports/model_3d_viewport.dart';
import 'package:meerai_desktop/features/studio/viewports/motion_editor_view.dart';
import 'package:meerai_desktop/features/studio/viewports/phase9_views.dart';
import 'package:meerai_desktop/features/studio/viewports/physics_sandbox_view.dart';
import 'package:meerai_desktop/features/studio/viewports/prompt_arena_view.dart';
import 'package:meerai_desktop/features/studio/viewports/screen_designer_view.dart';
import 'package:meerai_desktop/features/studio/viewports/spine_editor_view.dart';
import 'package:meerai_desktop/features/studio/viewports/sprite_workshop_view.dart';
import 'package:meerai_desktop/features/studio/viewports/video_nle_view.dart';
import 'package:meerai_desktop/features/studio/viewports/worker_jobs_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

import 'daemon_controller_test.dart';

class _CountingStudioApiClient extends StudioApiClient {
  _CountingStudioApiClient({required super.target});

  int templateFetches = 0;
  int projectLists = 0;

  @override
  Future<List<StudioTemplateInfo>> fetchTemplates() async {
    templateFetches++;
    return const [];
  }

  @override
  Future<List<StudioProjectInfo>> listProjects() async {
    projectLists++;
    return const [];
  }
}

void main() {
  test('studioCategoriesForModules adapts rail dynamically per studio', () {
    final gameCats = studioCategoriesForModules(const ['game'])
        .map((c) => c.id)
        .toSet();
    expect(gameCats, containsAll(['overview', 'constitution', 'game_3d', 'game_spine', 'game_physics']));
    expect(gameCats, isNot(contains('ai_prompt_arena')));

    final aiCats = studioCategoriesForModules(const ['ai_dev'])
        .map((c) => c.id)
        .toSet();
    expect(aiCats, containsAll(['overview', 'ai_prompt_arena', 'ai_eval_matrix', 'ai_agent_flows', 'ai_mcp_lab']));
    expect(aiCats, isNot(contains('game_3d')));

    final hybridCats = studioCategoriesForModules(const ['game', 'video', 'audio'])
        .map((c) => c.id)
        .toSet();
    expect(hybridCats, containsAll(['game_3d', 'video_timeline', 'audio_daw']));
  });

  testWidgets('TemplateGalleryDialog returns selected template and custom modules', (
    tester,
  ) async {
    TemplateGalleryResult? result;
    const templates = [
      StudioTemplateInfo(
        id: 'game',
        name: 'Game Studio',
        tagline: 'Three.js WebGPU & Rapier',
        description: 'Game template',
        studioKind: 'game',
        modules: ['game'],
        targetRuntime: 'threejs_webgpu',
        category: 'flagship',
        assetRoots: ['assets/models'],
      ),
      StudioTemplateInfo(
        id: 'ai_dev',
        name: 'AI Developer Studio',
        tagline: 'Prompt Arena & Evals',
        description: 'AI template',
        studioKind: 'ai_dev',
        modules: ['ai_dev'],
        targetRuntime: 'ai_ts_sdk',
        category: 'flagship',
        assetRoots: ['assets/ai'],
      ),
    ];

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Builder(
            builder: (context) => ElevatedButton(
              onPressed: () async {
                result = await showDialog<TemplateGalleryResult>(
                  context: context,
                  builder: (_) =>
                      const TemplateGalleryDialog(templates: templates),
                );
              },
              child: const Text('Open'),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.text('Open'));
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('studio-template-card-ai_dev')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('studio-template-module-audio')));
    await tester.pumpAndSettle();

    await tester.enterText(
      find.byKey(const Key('studio-template-name')),
      'Voice Eval Lab',
    );
    await tester.enterText(
      find.byKey(const Key('studio-template-path')),
      '/tmp/voice-eval-lab',
    );
    await tester.tap(find.byKey(const Key('studio-template-create')));
    await tester.pumpAndSettle();

    expect(result, isNotNull);
    expect(result!.templateId, 'ai_dev');
    expect(result!.name, 'Voice Eval Lab');
    expect(result!.rootPath, '/tmp/voice-eval-lab');
    expect(result!.modules, containsAll(['ai_dev', 'audio']));
  });

  testWidgets('WorkerJobsView displays worker spend caps and jobs', (
    tester,
  ) async {
    const project = StudioProjectInfo(
      id: 'stu_1',
      rootPath: '/tmp/nebula',
      name: 'Nebula',
      studioKind: 'game',
      modules: ['game'],
      createdAtMs: 1,
      updatedAtMs: 1,
    );
    const workers = [
      StudioWorkerInfo(
        projectId: 'stu_1',
        roleId: 'artist-2d',
        label: '2D Artist',
        disciplineGroup: 'game',
        mcpServers: ['image-gen'],
        toolProfile: 'creative',
        approvalMode: 'ask',
        maxCostUsd: 3.0,
        spentUsd: 0.45,
      ),
    ];
    const jobs = [
      StudioJobInfo(
        id: 'sjob_1',
        projectId: 'stu_1',
        jobKind: 'generate',
        workerRole: 'artist-2d',
        status: 'queued',
        promptText: 'hero turnaround',
        paramsJson: '{}',
        seed: '42',
        costUsd: 0.04,
        createdAtMs: 1,
      ),
    ];

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: WorkerJobsView(
            client: null,
            project: project,
            initialWorkers: workers,
            initialJobs: jobs,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('studio-worker-artist-2d')), findsOneWidget);
    expect(find.text('Spend: \$0.45 / \$3.00'), findsOneWidget);
    expect(find.byKey(const Key('studio-job-sjob_1')), findsOneWidget);
    expect(find.text('hero turnaround'), findsOneWidget);
  });

  testWidgets('StudioMcpVaultPanel renders header and refresh when offline', (
    tester,
  ) async {
    final client = StudioApiClient(target: ServerTarget.local(port: 19999));
    addTearDown(client.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: StudioMcpVaultPanel(
            client: client,
            daemonRunning: false,
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Studio MCP Vault'), findsOneWidget);
    expect(find.text('Refresh'), findsOneWidget);
  });

  test('StudioController manages transient italic tabs and pins on double-click', () {
    final ctrl = StudioController();
    const a1 = StudioAssetInfo(
      id: 'a1',
      projectId: 'p1',
      relPath: 'assets/concepts/hero.png',
      kind: 'concept',
      contentSha256: 'abc123def456',
      sizeBytes: 120,
      metadataJson: '{"width":64}',
      diagnosticsJson: '[]',
      parseState: 'ok',
      updatedAtMs: 1,
    );
    const a2 = StudioAssetInfo(
      id: 'a2',
      projectId: 'p1',
      relPath: 'assets/concepts/boss.png',
      kind: 'concept',
      contentSha256: 'def456abc123',
      sizeBytes: 240,
      metadataJson: '{"width":128}',
      diagnosticsJson: '[]',
      parseState: 'ok',
      updatedAtMs: 2,
    );

    ctrl.openAsset(a1, pin: false);
    expect(ctrl.openTabs.length, 1);
    expect(ctrl.openTabs.first.pinned, isFalse);
    expect(ctrl.openTabs.first.asset.id, 'a1');

    ctrl.openAsset(a2, pin: false);
    expect(ctrl.openTabs.length, 1);
    expect(ctrl.openTabs.first.asset.id, 'a2');
    expect(ctrl.openTabs.first.pinned, isFalse);

    ctrl.pinTab('a2');
    expect(ctrl.openTabs.first.pinned, isTrue);

    ctrl.openAsset(a1, pin: false);
    expect(ctrl.openTabs.length, 2);
    expect(ctrl.openTabs.first.asset.id, 'a2');
    expect(ctrl.openTabs.last.asset.id, 'a1');
    expect(ctrl.openTabs.last.pinned, isFalse);
    ctrl.dispose();
  });

  testWidgets('AssetPreviewTabs renders transient italic tab, pins on double-tap, and toggles split preview', (
    tester,
  ) async {
    const asset = StudioAssetInfo(
      id: 'a1',
      projectId: 'p1',
      relPath: 'assets/video/main.timeline.json',
      kind: 'timeline',
      contentSha256: 'abc123def4567890',
      sizeBytes: 120,
      metadataJson: '{"fps":30}',
      diagnosticsJson: '[]',
      parseState: 'ok',
      updatedAtMs: 1,
    );
    final tabs = [StudioAssetTab(asset: asset, pinned: false)];
    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: AssetPreviewTabs(
              client: null,
              projectId: 'p1',
              tabs: tabs,
              activeAssetId: 'a1',
              onSelect: (_) {},
              onPin: (id) {
                setState(() {
                  tabs.firstWhere((t) => t.asset.id == id).pinned = true;
                });
              },
              onClose: (_) {},
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final labelBefore = tester.widget<Text>(find.text('main.timeline.json'));
    expect(labelBefore.style?.fontStyle, FontStyle.italic);

    await tester.tap(find.byKey(const Key('studio-asset-tab-a1')));
    await tester.pump(const Duration(milliseconds: 40));
    await tester.tap(find.byKey(const Key('studio-asset-tab-a1')));
    await tester.pumpAndSettle();

    final labelAfter = tester.widget<Text>(find.text('main.timeline.json'));
    expect(labelAfter.style?.fontStyle, FontStyle.normal);

    expect(find.byKey(const Key('studio-split-source-pane')), findsNothing);
    await tester.tap(find.byKey(const Key('studio-split-preview-toggle')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('studio-split-source-pane')), findsOneWidget);
    expect(find.byKey(const Key('studio-split-preview-pane')), findsOneWidget);
  });

  testWidgets('SpriteWorkshopView renders integer zoom and controls', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: SpriteWorkshopView(client: null, projectId: 'p1'),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('sprite-zoom-dropdown')), findsOneWidget);
    expect(find.byKey(const Key('sprite-slice-btn')), findsOneWidget);
    expect(find.byKey(const Key('sprite-pack-btn')), findsOneWidget);
  });

  testWidgets('AI Dev viewports render arena, eval matrix, a2a, trace flamegraph, and mcp lab', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: PromptArenaView(
            client: null,
            projectId: 'p1',
            initialResult: ArenaRunResult(
              promptId: 'triage',
              renderedSystem: 'sys',
              renderedUser: 'user',
              totalCostUsd: 0.06,
              budgetStopped: true,
              outputs: [
                ArenaModelOutputInfo(
                  provider: 'openai',
                  model: 'gpt-5',
                  outputText: 'ok',
                  ttftMs: 80,
                  latencyMs: 220,
                  inputTokens: 12,
                  outputTokens: 4,
                  cacheReadTokens: 0,
                  costUsd: 0.03,
                ),
              ],
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Budget cap reached — partial results'), findsOneWidget);
    expect(find.text('openai/gpt-5'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: EvalMatrixView(
            client: null,
            projectId: 'p1',
            initialRuns: [
              StudioEvalRunInfo(
                id: 'seval_1',
                projectId: 'p1',
                gitRef: 'HEAD',
                models: ['openai/gpt-5'],
                status: 'completed',
                summaryJson: '{}',
                totalCostUsd: 0.01,
                startedAtMs: 1,
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('ai-eval-run-seval_1')), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: AgentFlowView(
            client: null,
            projectId: 'p1',
            initialValidation: A2aValidationInfo(
              valid: true,
              errors: [],
              warnings: [],
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Valid A2A Card'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: AgentTraceView(
            client: null,
            projectId: 'p1',
            assets: [],
            initialTrace: OtelTraceInfo(
              traceId: 't1',
              spanCount: 1,
              totalDurationMs: 200,
              inputTokens: 100,
              outputTokens: 20,
              cacheReadTokens: 25,
              cacheHitPct: 20.0,
              modelsUsed: ['gpt-5'],
              spans: [
                OtelSpanInfo(
                  traceId: 't1',
                  spanId: 's1',
                  name: 'gen_ai.chat',
                  startTimeMs: 0,
                  endTimeMs: 200,
                  attributes: {},
                ),
              ],
              exportedJson: '{}',
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('ai-trace-span-s1')), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: McpLabView(
            client: null,
            projectId: 'p1',
            initialProbe: McpLabProbeInfo(
              server: 'lab',
              totalEstimatedTokens: 120,
              tokenBudget: 1000,
              withinBudget: true,
              flaggedTools: [],
              sanitizedAppPayload: '<div>safe</div>',
              strippedItems: 1,
              truncated: false,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Within Budget'), findsOneWidget);
    expect(find.text('<div>safe</div>'), findsOneWidget);
  });

  testWidgets('Design and Screen viewports render WCAG audit, DTCG tokens, and zero-HTML Canvas UI', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: DesignCanvasView(
            client: null,
            projectId: 'p1',
            initialAudit: DesignAuditInfo(
              designId: 'd1',
              wcagTarget: 'aa',
              passed: false,
              issues: [
                DesignAuditIssueInfo(
                  artboardId: 'a1',
                  nodeId: 'btn',
                  rule: 'touch_target',
                  severity: 'error',
                  message: 'too small',
                ),
              ],
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Audit Issues (1)'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: DesignTokensView(
            client: null,
            projectId: 'p1',
            initialExport: 'abstract final class StudioTokens {}',
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('abstract final class StudioTokens {}'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: ScreenDesignerView(
            client: null,
            projectId: 'p1',
            initialLayout: ScreenLayoutInfo(
              screenId: 'hud',
              viewportWidth: 1280,
              viewportHeight: 800,
              safeX: 24,
              safeY: 24,
              safeWidth: 1232,
              safeHeight: 752,
              widgets: [
                ComputedRectInfo(
                  id: 'hp',
                  kind: 'label',
                  label: 'HP: 85',
                  x: 40,
                  y: 40,
                  width: 220,
                  height: 44,
                  overflows: false,
                ),
              ],
              warnings: [],
              threejsCanvasUiCode: 'export const hud_MSDF_FONT_ATLAS = "x";',
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Zero HTML/CSS (MSDF Canvas UI)'), findsOneWidget);
    expect(find.text('export const hud_MSDF_FONT_ATLAS = "x";'), findsOneWidget);
  });

  testWidgets('Audio DAW and SFX viewports render LUFS meter and ffmpeg opt-in notice', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: AudioDawView(
            client: null,
            projectId: 'p1',
            initialBounce: AudioBounceInfo(
              wavSizeBytes: 64044,
              sha256: 'abc',
              sampleRate: 48000,
              channels: 2,
              durationMs: 500,
              integratedLufs: -14.2,
              truePeakDbtp: -1.1,
              waveformPeaks: [0.2, 0.5, 0.8, 0.3],
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Offline WAV Bounce (Zero ffmpeg)'), findsOneWidget);
    expect(find.textContaining('LUFS: -14.20'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: AudioPreviewView(client: null, projectId: 'p1', assets: []),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('OGG/MP3 transcoding: opt-in ffmpeg'), findsOneWidget);
  });

  testWidgets('Video NLE and Motion viewports render opt-in ffmpeg notice and clipping warning', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: VideoNleView(
            client: null,
            projectId: 'p1',
            initialPlan: TimelineRenderPlanInfo(
              ffmpegAvailable: false,
              outputFormat: 'mp4',
              notice: 'ffmpeg not installed',
              commandArgs: [],
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Zero GPL Linking (.otio / opt-in ffmpeg)'), findsOneWidget);
    expect(find.text('ffmpeg not installed'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: MotionEditorView(
            client: null,
            projectId: 'p1',
            initialReframe: MotionReframeInfo(
              compId: 'promo',
              targetWidth: 1080,
              targetHeight: 1920,
              clippedIds: ['headline'],
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Clipped safe-area elements: headline'), findsOneWidget);
  });

  testWidgets('Phase 8 Game/3D viewports render Spine license notice, 3DGS, Physics, and Playtest disclosure', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: Model3DViewport(client: null, projectId: 'p1'),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Capture 6-Angle Turntable'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: SpineEditorView(client: null, projectId: 'p1'),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Clean-room Apache-2.0 Spine 4.2 (8a/8b)'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: PhysicsSandboxView(client: null, projectId: 'p1'),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Simulate 120 Ticks'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: CodeWiringView(client: null, projectId: 'p1'),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Three.js Tier-1 (9 Modules)'), findsOneWidget);
    expect(find.text('Run Playtest (non-sandboxed)'), findsOneWidget);
  });

  testWidgets('Phase 9 viewports render review pins, read-only links, comic, and course studios', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: SingleChildScrollView(
            child: ReviewDiffView(client: null, projectId: 'p1'),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Multimodal Review Pins (11 Anchors)'), findsOneWidget);
    expect(find.text('Run Pixel-Diff Heatmap'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: SingleChildScrollView(
            child: ProjectLinksView(client: null, projectId: 'p1'),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Read-Only'), findsOneWidget);
    expect(find.text('Cross-Project Asset Links'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: ComicLayoutView(projectId: 'p1'),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Page Grid & Character Consistency Registry'), findsOneWidget);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: CourseStudioView(projectId: 'p1'),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Lessons & Quiz Builder'), findsOneWidget);
  });

  testWidgets(
    'StudioModeView avoids HTTP calls while daemon stopped and connects when running',
    (tester) async {
      final tmp = await tester.runAsync(
        () => Directory.systemTemp.createTemp('meerai-studio-test-'),
      );
      addTearDown(() async {
        await tester.runAsync(() => tmp!.delete(recursive: true));
      });
      final paths = MeeraiPaths(
        configDir: '${tmp!.path}/config/meerai',
        dataDir: '${tmp.path}/data/meerai',
      );
      final api = FakeDaemonApiClient();
      final lockReader = FakeDaemonLockReader();
      final daemon = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: FakeSecretStore(),
        lockReader: lockReader,
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      final chrome = ShellChromeState();
      var factoryCalls = 0;
      _CountingStudioApiClient? createdClient;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioModeView(
              daemonController: daemon,
              chrome: chrome,
              clientFactory: (target) {
                factoryCalls++;
                createdClient = _CountingStudioApiClient(target: target);
                return createdClient!;
              },
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(factoryCalls, 0);
      expect(find.text('Local daemon is not running.'), findsOneWidget);
      expect(find.byKey(const Key('studio-start-daemon-btn')), findsOneWidget);
      expect(find.textContaining('SocketException'), findsNothing);
      expect(find.byKey(const Key('studio-empty-new-project')), findsOneWidget);

      api.health = const HealthInfo(
        status: 'ok',
        port: 28860,
        exposure: 'local_only',
        hubEnabled: true,
        studioEnabled: true,
      );
      api.statusResult = const DaemonStatusFetchResult.ok(
        DaemonStatusInfo(
          version: '0.4.1',
          pid: 4242,
          port: 28860,
          exposure: 'local_only',
          bindAddr: '127.0.0.1:28860',
          publicOrigins: [],
          authMode: 'none',
          cloudflareAccessEnabled: false,
          hubEnabled: true,
          studioEnabled: true,
          startedAtMs: 1000,
        ),
      );
      lockReader.nextLock = const DaemonLockInfo(
        pid: 4242,
        port: 28860,
        startedAtMs: 1000,
      );
      await tester.runAsync(() => daemon.initialize());
      await tester.pumpAndSettle();

      expect(factoryCalls, 1);
      expect(createdClient!.templateFetches, 1);
      expect(createdClient!.projectLists, 1);
      expect(find.text('Local daemon is not running.'), findsNothing);

      daemon.dispose();
      chrome.dispose();
    },
  );
}
