import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/features/studio/studio_controller.dart';
import 'package:meerai_desktop/features/studio/template_gallery_dialog.dart';
import 'package:meerai_desktop/features/studio/viewports/worker_jobs_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

void main() {
  test('studioCategoriesForModules adapts rail dynamically per studio', () {
    final gameCats = studioCategoriesForModules(const ['game'])
        .map((c) => c.id)
        .toSet();
    expect(
      gameCats,
      containsAll([
        'overview',
        'constitution',
        'game_3d',
        'game_spine',
        'game_physics',
      ]),
    );
    expect(gameCats, isNot(contains('ai_prompt_arena')));

    final devCats = studioCategoriesForModules(const ['dev'])
        .map((c) => c.id)
        .toSet();
    expect(
      devCats,
      containsAll([
        'overview',
        'ai_prompt_arena',
        'ai_eval_matrix',
        'ai_agent_flows',
        'ai_mcp_lab',
      ]),
    );
    expect(devCats, isNot(contains('game_3d')));

    expect(studioModuleLabel('dev'), 'Dev');

    final hybridCats = studioCategoriesForModules(const [
      'game',
      'video',
      'audio',
    ]).map((c) => c.id).toSet();
    expect(hybridCats, containsAll(['game_3d', 'video_timeline', 'audio_daw']));
  });

  testWidgets(
    'TemplateGalleryDialog returns selected template and custom modules',
    (tester) async {
      TemplateGalleryResult? result;
      const templates = [
        StudioTemplateInfo(
          id: 'game',
          name: 'Game Studio',
          tagline: '2D/3D gameplay, code, audio, HUD & trailers',
          description: 'Game template',
          studioKind: 'game',
          modules: ['game', 'dev', 'audio', 'design', 'video'],
          targetRuntime: 'ts_threejs',
          category: 'flagship',
          assetRoots: ['assets/models'],
        ),
        StudioTemplateInfo(
          id: 'dev',
          name: 'Dev Studio',
          tagline: 'Fullstack dev, UI tokens, Prompt Arena & Evals',
          description: 'Dev template',
          studioKind: 'dev',
          modules: ['dev', 'design'],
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
                    builder: (_) => const TemplateGalleryDialog(
                      templates: templates,
                      initialGitUserName: 'Default Author',
                      initialGitUserEmail: 'default@example.com',
                    ),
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

      final gameBadges = find.byKey(
        const Key('studio-template-card-modules-game'),
      );
      expect(gameBadges, findsOneWidget);
      expect(
        find.descendant(of: gameBadges, matching: find.text('Game')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: gameBadges, matching: find.text('Dev')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: gameBadges, matching: find.text('Audio')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: gameBadges, matching: find.text('Design')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: gameBadges, matching: find.text('Video')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('studio-template-card-dev')));
      await tester.pumpAndSettle();
      await tester.ensureVisible(
        find.byKey(const Key('studio-template-module-audio')),
      );
      await tester.tap(find.byKey(const Key('studio-template-module-audio')));
      await tester.pumpAndSettle();

      await tester.ensureVisible(find.byKey(const Key('studio-template-name')));
      await tester.enterText(
        find.byKey(const Key('studio-template-name')),
        'Voice Eval Lab',
      );
      await tester.ensureVisible(find.byKey(const Key('studio-template-path')));
      await tester.enterText(
        find.byKey(const Key('studio-template-path')),
        '/tmp/voice-eval-lab',
      );
      expect(
        tester
            .widget<TextField>(
              find.byKey(const Key('studio-template-git-name')),
            )
            .controller
            ?.text,
        'Default Author',
      );
      expect(
        tester
            .widget<TextField>(
              find.byKey(const Key('studio-template-git-email')),
            )
            .controller
            ?.text,
        'default@example.com',
      );
      await tester.enterText(
        find.byKey(const Key('studio-template-git-name')),
        'Alice Dev',
      );
      await tester.enterText(
        find.byKey(const Key('studio-template-git-email')),
        'alice@example.com',
      );
      await tester.tap(find.byKey(const Key('studio-template-create')));
      await tester.pumpAndSettle();

      expect(result, isNotNull);
      expect(result!.templateId, 'dev');
      expect(result!.name, 'Voice Eval Lab');
      expect(result!.rootPath, '/tmp/voice-eval-lab');
      expect(result!.gitUserName, 'Alice Dev');
      expect(result!.gitUserEmail, 'alice@example.com');
      expect(result!.modules, containsAll(['dev', 'design', 'audio']));
    },
  );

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
        roleId: 'dev',
        label: 'Dev',
        disciplineGroup: 'dev',
        mcpServers: ['context7', 'playwright'],
        toolProfile: 'full',
        approvalMode: 'ask',
        maxCostUsd: 4.0,
        spentUsd: 0.0,
      ),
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

    expect(find.text('Specialist Workers'), findsOneWidget);
    expect(find.text('Dev'), findsWidgets);
    expect(find.text('Game'), findsOneWidget);
    expect(find.byKey(const Key('studio-worker-dev')), findsOneWidget);
    expect(find.byKey(const Key('studio-worker-artist-2d')), findsOneWidget);
    expect(find.text('Spend: \$0.45 / \$3.00'), findsOneWidget);
    await tester.scrollUntilVisible(
      find.byKey(const Key('studio-job-sjob_1')),
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.pumpAndSettle();
    expect(find.text('Worker Runs'), findsOneWidget);
    expect(find.byKey(const Key('studio-job-sjob_1')), findsOneWidget);
    expect(find.text('hero turnaround'), findsOneWidget);
  });
}
