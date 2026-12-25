import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/features/studio/studio_controller.dart';
import 'package:meerai_desktop/features/studio/studio_mcp_vault_panel.dart';
import 'package:meerai_desktop/features/studio/template_gallery_dialog.dart';
import 'package:meerai_desktop/features/studio/viewports/worker_jobs_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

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
}
