import 'dart:async';
import 'dart:io';
import 'dart:ui' show PointerDeviceKind;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/sse_client.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/daemon_lock.dart';
import 'package:meerai_desktop/features/studio/drawer/studio_review_tab.dart';
import 'package:meerai_desktop/features/studio/drawer/studio_runs_tab.dart';
import 'package:meerai_desktop/features/studio/idea_onboarding_view.dart';
import 'package:meerai_desktop/features/studio/studio_controller.dart';
import 'package:meerai_desktop/features/studio/studio_drawer_panel.dart';
import 'package:meerai_desktop/features/studio/studio_left_rail.dart';
import 'package:meerai_desktop/features/studio/studio_mcp_vault_panel.dart';
import 'package:meerai_desktop/features/studio/studio_mode_view.dart';
import 'package:meerai_desktop/features/studio/studio_project_settings_modal.dart';
import 'package:meerai_desktop/features/studio/studio_thread_scope.dart';
import 'package:meerai_desktop/features/studio/template_gallery_dialog.dart';
import 'package:meerai_desktop/shell/shell_chrome_state.dart';
import 'package:meerai_desktop/ui/shared/network_policy_editor.dart';
import 'package:meerai_desktop/ui/widgets/chat_scroll.dart';
import 'package:meerai_desktop/ui/widgets/list_row.dart';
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
import 'package:meerai_desktop/features/studio/viewports/studio_board_widgets.dart';
import 'package:meerai_desktop/features/studio/viewports/sprite_workshop_view.dart';
import 'package:meerai_desktop/features/studio/viewports/constitution_view.dart';
import 'package:meerai_desktop/features/studio/viewports/studio_board_view.dart';
import 'package:meerai_desktop/features/studio/viewports/studio_changes_view.dart';
import 'package:meerai_desktop/features/studio/viewports/studio_chat_view.dart';
import 'package:meerai_desktop/features/studio/viewports/video_nle_view.dart';
import 'package:meerai_desktop/ui/shared/model_picker_dialog.dart';
import 'package:meerai_desktop/features/studio/viewports/worker_jobs_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/profile_default_model_panel.dart';
import 'package:meerai_desktop/ui/widgets/activity_row.dart';
import 'package:meerai_desktop/ui/widgets/composer.dart';
import 'package:meerai_desktop/ui/widgets/composer_draft_store.dart';
import 'package:meerai_desktop/ui/widgets/form_dialog.dart';
import 'package:meerai_desktop/ui/widgets/settings_group.dart';
import 'package:meerai_desktop/ui/widgets/tap_surface.dart';
import 'package:meerai_desktop/ui/widgets/transcript.dart';

import 'daemon_controller_test.dart';

class _CountingStudioApiClient extends StudioApiClient {
  _CountingStudioApiClient({required super.target});

  int templateFetches = 0;
  int projectLists = 0;

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => const Stream.empty();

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

    final devCats = studioCategoriesForModules(const ['dev'])
        .map((c) => c.id)
        .toSet();
    expect(devCats, containsAll(['overview', 'ai_prompt_arena', 'ai_eval_matrix', 'ai_agent_flows', 'ai_mcp_lab']));
    expect(devCats, isNot(contains('game_3d')));

    expect(studioModuleLabel('dev'), 'Dev');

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

    final gameBadges = find.byKey(const Key('studio-template-card-modules-game'));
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
          .widget<TextField>(find.byKey(const Key('studio-template-git-name')))
          .controller
          ?.text,
      'Default Author',
    );
    expect(
      tester
          .widget<TextField>(find.byKey(const Key('studio-template-git-email')))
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

  testWidgets(
    'WorkerJobsView hides jobs list when showJobs is false',
    (tester) async {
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
          mcpServers: [],
          toolProfile: 'full',
          approvalMode: 'ask',
          spentUsd: 0.0,
        ),
      ];
      const jobs = [
        StudioJobInfo(
          id: 'sjob_hidden',
          projectId: 'stu_1',
          jobKind: 'generate',
          workerRole: 'dev',
          status: 'completed',
          promptText: 'should stay hidden',
          paramsJson: '{}',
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
              showLaunchpad: false,
              showJobs: false,
              initialWorkers: workers,
              initialJobs: jobs,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Specialist Workers'), findsOneWidget);
      expect(find.text('Generation & Render Jobs'), findsNothing);
      expect(find.text('Worker Runs'), findsNothing);
      expect(find.byKey(const Key('studio-job-sjob_hidden')), findsNothing);
    },
  );

  testWidgets(
    'StudioRunsDrawerTab resolves CR titles, expands cards, and opens detail dialog',
    (tester) async {
      const project = StudioProjectInfo(
        id: 'stu_runs',
        rootPath: '/tmp/nebula',
        name: 'Nebula',
        studioKind: 'dev',
        modules: ['dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );
      const crs = [
        StudioChangeRequestInfo(
          id: 'scr_db1dd8a4fec331d9',
          projectId: 'stu_runs',
          issueKey: 'STU-14',
          title: 'Wire MCP config loader',
          subtasks: [
            StudioCrSubtaskInfo(
              id: 'sst_2aecc9911',
              changeRequestId: 'scr_db1dd8a4fec331d9',
              projectId: 'stu_runs',
              roleId: 'mcp-engineer',
              title: 'Implement schema validation',
              kind: 'implementation',
            ),
          ],
        ),
      ];
      const jobs = [
        StudioJobInfo(
          id: 'sjob_cr_1',
          projectId: 'stu_runs',
          jobKind: 'generate',
          workerRole: 'mcp-engineer',
          status: 'completed',
          promptText:
              '[Change Request: scr_db1dd8a4fec331d9 | Subtask: sst_2aecc9911]\n\nValidate incoming MCP config files.\n\nKeep deliverables in visible project directories (`src/`, `assets/`, `studio/`, `docs/`), verify your output, and summarize created or modified files.',
          paramsJson:
              '{"changeRequestId":"scr_db1dd8a4fec331d9","subtaskId":"sst_2aecc9911","assistantOutput":"Validation checks added for all MCP servers."}',
          costUsd: 0.08,
          createdAtMs: 1000,
          completedAtMs: 13000,
        ),
      ];

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: const Scaffold(
            body: SizedBox(
              width: 360,
              height: 680,
              child: StudioRunsDrawerTab(
                client: null,
                project: project,
                initialJobs: jobs,
                initialChangeRequests: crs,
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Implement schema validation'), findsOneWidget);
      expect(find.textContaining('scr_db1dd8a4fec331d9'), findsNothing);
      expect(find.textContaining('sst_2aecc9911'), findsNothing);
      expect(find.textContaining('STU-14'), findsOneWidget);
      expect(find.textContaining('MCP Engineer'), findsOneWidget);
      expect(find.text('OUTPUT'), findsNothing);

      await tester.tap(find.byKey(const Key('studio-run-toggle-sjob_cr_1')));
      await tester.pumpAndSettle();
      expect(find.text('OUTPUT'), findsOneWidget);
      expect(
        find.textContaining('Validation checks added for all MCP servers.'),
        findsWidgets,
      );

      await tester.tap(find.byKey(const Key('studio-run-dialog-sjob_cr_1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-run-detail-dialog')), findsOneWidget);
      expect(find.text('Close'), findsOneWidget);

      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-run-detail-dialog')), findsNothing);
    },
  );

  testWidgets('WorkerJobsView rows fill narrow and wide widths without overflow', (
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
        roleId: 'director',
        label: 'Director',
        disciplineGroup: 'shared',
        summary: 'Plans work, updates Constitution, and coordinates workers.',
        mcpServers: ['context7'],
        toolProfile: 'full',
        approvalMode: 'ask',
        maxCostUsd: 2.0,
        spentUsd: 0.0,
      ),
    ];

    for (final width in [320.0, 620.0]) {
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Center(
              child: SizedBox(
                width: width,
                height: 700,
                child: const WorkerJobsView(
                  client: null,
                  project: project,
                  initialWorkers: workers,
                  initialJobs: [],
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.scrollUntilVisible(
        find.byKey(const Key('studio-worker-director')),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      final rowBox = tester.renderObject<RenderBox>(
        find.byKey(const Key('studio-worker-director')),
      );
      expect(rowBox.size.width, closeTo(width - 2, 1.0));
    }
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

  testWidgets('Dev viewports render arena, eval matrix, a2a, trace flamegraph, and mcp lab', (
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
    expect(find.byKey(const Key('audio-mixer-strips')), findsOneWidget);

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
    expect(find.byKey(const Key('video-timeline-strip')), findsOneWidget);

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
    expect(find.byKey(const Key('motion-stage-preview')), findsOneWidget);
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
    expect(find.byKey(const Key('spine-bone-canvas')), findsOneWidget);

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
    expect(find.byKey(const Key('physics-viewport-canvas')), findsOneWidget);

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

  testWidgets(
    'TemplateGalleryDialog always shows browse button, auto-fills name, and supports setup mode',
    (tester) async {
      const templates = [
        StudioTemplateInfo(
          id: 'dev',
          name: 'Dev Studio',
          tagline: 'Fullstack dev & evals',
          description: 'Fullstack dev workspace.',
          studioKind: 'dev',
          modules: ['dev'],
          targetRuntime: 'ai_ts_sdk',
          category: 'flagship',
          assetRoots: ['assets/ai'],
        ),
      ];
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: TemplateGalleryDialog(
              templates: templates,
              bannerMessage: 'No studio.jsonc found.',
              pickDirectory: ({initialDirectory}) async => '/tmp/my-app',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Setup Studio Project'), findsOneWidget);
      expect(find.byKey(const Key('studio-template-banner')), findsOneWidget);
      expect(find.byKey(const Key('studio-template-browse')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-template-browse')));
      await tester.pumpAndSettle();

      final nameField = tester.widget<TextField>(
        find.byKey(const Key('studio-template-name')),
      );
      final pathField = tester.widget<TextField>(
        find.byKey(const Key('studio-template-path')),
      );
      expect(pathField.controller?.text, '/tmp/my-app');
      expect(nameField.controller?.text, 'my-app');
    },
  );

  testWidgets(
    'StudioModeView opens existing project, triggers setup on plain folder, and navigates files',
    (tester) async {
      final tmp = await tester.runAsync(
        () => Directory.systemTemp.createTemp('meerai-studio-open-test-'),
      );
      addTearDown(() async {
        await tester.runAsync(() => tmp!.delete(recursive: true));
      });
      final paths = MeeraiPaths(
        configDir: '${tmp!.path}/config/meerai',
        dataDir: '${tmp.path}/data/meerai',
      );
      final api = FakeDaemonApiClient()
        ..health = const HealthInfo(
          status: 'ok',
          port: 28860,
          exposure: 'local_only',
          hubEnabled: true,
          studioEnabled: true,
        )
        ..statusResult = const DaemonStatusFetchResult.ok(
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
      final lockReader = FakeDaemonLockReader()
        ..nextLock = const DaemonLockInfo(
          pid: 4242,
          port: 28860,
          startedAtMs: 1000,
        );
      final daemon = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: FakeSecretStore(),
        lockReader: lockReader,
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await tester.runAsync(() => daemon.initialize());
      final chrome = ShellChromeState();
      var nextPick = '/tmp/plain-folder';
      final fakeClient = _OpenAndFilesStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioModeView(
              daemonController: daemon,
              chrome: chrome,
              pickDirectory: ({initialDirectory}) async => nextPick,
              clientFactory: (_) => fakeClient,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.byKey(const Key('studio-onboarding-open-folder-btn')),
        findsOneWidget,
      );
      await tester.ensureVisible(
        find.byKey(const Key('studio-onboarding-open-folder-btn')),
      );
      await tester.tap(
        find.byKey(const Key('studio-onboarding-open-folder-btn')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Setup Studio Project'), findsOneWidget);
      expect(find.byKey(const Key('studio-template-banner')), findsOneWidget);

      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();

      nextPick = '/tmp/saved-proj';
      await tester.ensureVisible(
        find.byKey(const Key('studio-onboarding-open-folder-btn')),
      );
      await tester.tap(
        find.byKey(const Key('studio-onboarding-open-folder-btn')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Saved Proj'), findsWidgets);
      expect(find.byKey(const Key('studio-open-folder-btn')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-explorer-tab-files')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-file-entry-src')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-file-entry-src/app.ts')), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-file-entry-src/app.ts')));
      await tester.pumpAndSettle();
      expect(find.text('export const ok = true;'), findsOneWidget);

      daemon.dispose();
      chrome.dispose();
    },
  );

  registerStudioUpgradeTests();
}

class _OpenAndFilesStudioApiClient extends StudioApiClient {
  _OpenAndFilesStudioApiClient({required super.target});

  final List<StudioProjectInfo> _projects = [];

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => const Stream.empty();

  @override
  Future<List<StudioTemplateInfo>> fetchTemplates() async => const [
    StudioTemplateInfo(
      id: 'dev',
      name: 'Dev Studio',
      tagline: 'Fullstack dev & evals',
      description: 'Dev workspace.',
      studioKind: 'dev',
      modules: ['dev'],
      targetRuntime: 'ai_ts_sdk',
      category: 'flagship',
      assetRoots: ['assets/ai'],
    ),
  ];

  @override
  Future<List<StudioProjectInfo>> listProjects() async =>
      List.unmodifiable(_projects);

  @override
  Future<StudioOpenProjectResult> openProject(String rootPath) async {
    if (rootPath == '/tmp/plain-folder') {
      return const StudioOpenProjectResult(
        status: 'needs_setup',
        rootPath: '/tmp/plain-folder',
        suggestedName: 'plain-folder',
        hasManifest: false,
      );
    }
    const proj = StudioProjectInfo(
      id: 'stu_saved',
      rootPath: '/tmp/saved-proj',
      name: 'Saved Proj',
      studioKind: 'dev',
      modules: ['dev'],
      createdAtMs: 1,
      updatedAtMs: 1,
    );
    if (!_projects.any((p) => p.id == proj.id)) {
      _projects.add(proj);
    }
    return const StudioOpenProjectResult(
      status: 'opened',
      rootPath: '/tmp/saved-proj',
      suggestedName: 'Saved Proj',
      hasManifest: true,
      project: proj,
    );
  }

  @override
  Future<StudioManifestDoc> getManifest(String id) async =>
      const StudioManifestDoc(
        projectId: 'stu_saved',
        relPath: 'studio.jsonc',
        content: '{}',
        sha256: 'abc123def456',
        studioKind: 'dev',
        modules: ['dev'],
      );

  @override
  Future<List<StudioAssetInfo>> listAssets(String id, {String? kind}) async =>
      const [];

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String id) async => const [];

  @override
  Future<List<StudioJobInfo>> listJobs(String id, {int limit = 50}) async =>
      const [];

  @override
  Future<StudioDirListing> listProjectFiles(
    String projectId, {
    String path = '',
    bool showHidden = false,
  }) async {
    if (path == 'src') {
      return const StudioDirListing(
        projectId: 'stu_saved',
        rootPath: '/tmp/saved-proj',
        relPath: 'src',
        parentRelPath: '',
        entries: [
          StudioFileEntry(
            name: 'app.ts',
            relPath: 'src/app.ts',
            isDir: false,
            sizeBytes: 24,
          ),
        ],
      );
    }
    return const StudioDirListing(
      projectId: 'stu_saved',
      rootPath: '/tmp/saved-proj',
      relPath: '',
      entries: [
        StudioFileEntry(
          name: 'src',
          relPath: 'src',
          isDir: true,
          sizeBytes: 0,
        ),
      ],
    );
  }

  @override
  Future<StudioTextFile> readProjectFile(String projectId, String path) async =>
      StudioTextFile(
        projectId: projectId,
        relPath: path,
        content: 'export const ok = true;',
        truncated: false,
        sizeBytes: 24,
      );
}

class _RoleGuideMockStudioApiClient extends _ChatMockStudioApiClient {
  _RoleGuideMockStudioApiClient({required super.target});

  static const roleWorkers = [
    StudioWorkerInfo(
      projectId: 'stu_game',
      roleId: 'director',
      label: 'Director',
      disciplineGroup: 'shared',
      summary:
          'Executes builds, updates Constitution, delegates to specialists, and verifies QA.',
      mcpServers: [],
      toolProfile: 'full',
      approvalMode: 'auto',
      spentUsd: 0.0,
    ),
    StudioWorkerInfo(
      projectId: 'stu_game',
      roleId: 'product-manager',
      label: 'Product Manager',
      disciplineGroup: 'shared',
      summary:
          'Scopes MVPs, milestones, Change Requests, and acceptance criteria on the Board.',
      mcpServers: [],
      toolProfile: 'full',
      approvalMode: 'auto',
      spentUsd: 0.0,
    ),
    StudioWorkerInfo(
      projectId: 'stu_game',
      roleId: 'critic-qa',
      label: 'Critic QA',
      disciplineGroup: 'shared',
      summary:
          'Read-only QA gate: inspects renders, shaders, and playtests with review pins.',
      mcpServers: [],
      toolProfile: 'readonly',
      approvalMode: 'auto',
      spentUsd: 0.0,
    ),
  ];

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async =>
      roleWorkers;
}

class _ChatMockStudioApiClient extends StudioApiClient {
  _ChatMockStudioApiClient({required super.target});

  String? lastPrompt;
  String? lastRole;
  List<Map<String, dynamic>> lastAttachments = const [];
  String? lastResetRole;
  String? lastUpdatedThreadRole;
  String? lastUpdatedWorkerApprovalMode;
  String? lastApprovalDecision;
  String? lastApprovalScope;
  String? lastApprovalReason;
  String? lastSelectedModelProvider;
  String? lastSelectedModel;
  String? lastSamplingEffort;
  double? lastSamplingTemperature;
  bool? lastClearTemperature;
  bool cancelCalled = false;
  final List<StudioThreadInfo> _threads = [];
  StudioChatStateInfo _state = const StudioChatStateInfo(
    projectId: 'stu_game',
    roleId: 'director',
    roleLabel: 'Director',
    provider: 'openai',
    model: 'gpt-5',
    approvalMode: 'auto',
    status: 'idle',
  );

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      const ProvidersCatalog(
        providers: [
          ProviderSummary(
            id: 'openai',
            displayName: 'OpenAI',
            configured: true,
          ),
          ProviderSummary(
            id: 'anthropic',
            displayName: 'Anthropic',
            configured: true,
          ),
        ],
        models: [
          ModelItem(
            id: 'gpt-5',
            provider: 'openai',
            displayName: 'GPT-5',
          ),
          ModelItem(
            id: 'claude-sonnet-4',
            provider: 'anthropic',
            displayName: 'Claude Sonnet 4',
          ),
        ],
      );

  @override
  Future<ProvidersCatalog> setModelContextWindow(
    String providerId,
    String model,
    int? contextWindowTokens,
  ) => fetchProvidersCatalog();

  @override
  Future<ProviderProbeResult> probeProviderModels(String providerId) async =>
      ProviderProbeResult(providerId: providerId, reachable: true);

  @override
  Future<LlamaServerStatus> fetchLlamaServerStatus() async =>
      const LlamaServerStatus();

  @override
  Future<HfLibrarySnapshot> fetchHfModels() async => const HfLibrarySnapshot();

  @override
  Future<StudioChatStateInfo> setChatModel(
    String projectId, {
    String? roleId,
    required String provider,
    required String model,
  }) async {
    lastSelectedModelProvider = provider;
    lastSelectedModel = model;
    _state = StudioChatStateInfo(
      projectId: projectId,
      threadId: _state.threadId,
      sessionId: _state.sessionId ?? 'ses_1',
      roleId: roleId ?? _state.roleId,
      roleLabel: _state.roleLabel,
      provider: provider,
      model: model,
      effort: _state.effort,
      temperature: _state.temperature,
      approvalMode: _state.approvalMode,
      status: _state.status,
    );
    return _state;
  }

  @override
  Future<StudioChatStateInfo> setThreadModel(
    String projectId,
    String threadId, {
    required String provider,
    required String model,
  }) async {
    _state = StudioChatStateInfo(
      projectId: projectId,
      threadId: threadId,
      sessionId: _state.sessionId ?? 'ses_1',
      roleId: _state.roleId,
      roleLabel: _state.roleLabel,
      provider: _state.provider,
      model: _state.model,
      effort: _state.effort,
      temperature: _state.temperature,
      approvalMode: _state.approvalMode,
      status: _state.status,
    );
    return setChatModel(projectId, provider: provider, model: model);
  }

  @override
  Future<StudioChatStateInfo> setChatSampling(
    String projectId, {
    String? roleId,
    String? effort,
    double? temperature,
    bool clearTemperature = false,
  }) async {
    lastSamplingEffort = effort;
    lastSamplingTemperature = temperature;
    lastClearTemperature = clearTemperature;
    _state = StudioChatStateInfo(
      projectId: projectId,
      threadId: _state.threadId,
      sessionId: _state.sessionId ?? 'ses_1',
      roleId: roleId ?? _state.roleId,
      roleLabel: _state.roleLabel,
      provider: _state.provider,
      model: _state.model,
      effort: effort ?? _state.effort,
      temperature: clearTemperature
          ? null
          : (temperature ?? _state.temperature),
      approvalMode: _state.approvalMode,
      status: _state.status,
    );
    return _state;
  }

  @override
  Future<StudioChatStateInfo> setThreadSampling(
    String projectId,
    String threadId, {
    String? effort,
    double? temperature,
    bool clearTemperature = false,
  }) async {
    _state = StudioChatStateInfo(
      projectId: projectId,
      threadId: threadId,
      sessionId: _state.sessionId ?? 'ses_1',
      roleId: _state.roleId,
      roleLabel: _state.roleLabel,
      provider: _state.provider,
      model: _state.model,
      effort: _state.effort,
      temperature: _state.temperature,
      approvalMode: _state.approvalMode,
      status: _state.status,
    );
    return setChatSampling(
      projectId,
      effort: effort,
      temperature: temperature,
      clearTemperature: clearTemperature,
    );
  }

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async => const [
    StudioWorkerInfo(
      projectId: 'stu_game',
      roleId: 'director',
      label: 'Director',
      disciplineGroup: 'shared',
      summary: 'Plans work and coordinates specialists.',
      mcpServers: [],
      toolProfile: 'full',
      approvalMode: 'ask',
      spentUsd: 0.0,
    ),
    StudioWorkerInfo(
      projectId: 'stu_game',
      roleId: 'dev',
      label: 'Dev',
      disciplineGroup: 'dev',
      summary: 'Implements gameplay and tools.',
      mcpServers: [],
      toolProfile: 'full',
      approvalMode: 'ask',
      spentUsd: 0.0,
    ),
  ];

  @override
  Future<StudioChatStateInfo> getChatState(String projectId) async => _state;

  @override
  Future<List<StudioThreadInfo>> listThreads(String projectId) async =>
      List.unmodifiable(_threads);

  @override
  Future<StudioChatStateInfo> getThreadState(
    String projectId,
    String threadId,
  ) async => _state;

  @override
  Future<StudioThreadInfo> updateThreadRole(
    String projectId,
    String threadId, {
    required String roleId,
  }) async {
    lastUpdatedThreadRole = roleId;
    final updated = StudioThreadInfo(
      id: threadId,
      projectId: projectId,
      kind: roleId == 'director' ? 'director' : 'direct_worker',
      roleId: roleId,
      title: 'New session',
      status: 'idle',
      createdAtMs: 1,
      updatedAtMs: 2,
    );
    _state = StudioChatStateInfo(
      projectId: projectId,
      threadId: threadId,
      roleId: roleId,
      roleLabel: roleId == 'dev' ? 'Dev' : 'Director',
      provider: 'openai',
      model: 'gpt-5',
      approvalMode: _state.approvalMode,
      status: 'idle',
    );
    return updated;
  }

  @override
  Future<StudioWorkerInfo> updateWorker(
    String projectId,
    String roleId, {
    String? provider,
    String? model,
    String? effort,
    String? acpPreset,
    required List<String> mcpServers,
    required String toolProfile,
    required String approvalMode,
    double? maxCostUsd,
  }) async {
    lastUpdatedWorkerApprovalMode = approvalMode;
    return StudioWorkerInfo(
      projectId: projectId,
      roleId: roleId,
      label: roleId == 'dev' ? 'Dev' : 'Director',
      disciplineGroup: 'shared',
      summary: 'Updated worker',
      provider: provider,
      model: model,
      effort: effort,
      acpPreset: acpPreset,
      mcpServers: mcpServers,
      toolProfile: toolProfile,
      approvalMode: approvalMode,
      maxCostUsd: maxCostUsd,
      spentUsd: 0.0,
    );
  }

  @override
  Future<StudioChatStateInfo> sendChatPrompt(
    String projectId, {
    required String prompt,
    String? display,
    String? roleId,
    String? provider,
    String? model,
    String? effort,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    lastPrompt = prompt;
    lastRole = roleId;
    lastAttachments = attachments;
    _state = StudioChatStateInfo(
      projectId: projectId,
      sessionId: 'ses_1',
      roleId: roleId ?? 'director',
      roleLabel: roleId == 'dev' ? 'Dev' : 'Director',
      provider: 'openai',
      model: 'gpt-5',
      status: 'idle',
      entries: [
        StudioChatEntryInfo(
          id: 'e1',
          kind: 'user',
          role: 'operator',
          text: prompt,
          atMs: 1,
        ),
        const StudioChatEntryInfo(
          id: 'e2',
          kind: 'assistant',
          role: 'director',
          text: 'Combat loop plan ready.',
          atMs: 2,
        ),
      ],
    );
    return _state;
  }

  @override
  Future<void> cancelChat(String projectId) async {
    cancelCalled = true;
    _state = StudioChatStateInfo(
      projectId: projectId,
      sessionId: _state.sessionId,
      roleId: _state.roleId,
      roleLabel: _state.roleLabel,
      provider: _state.provider,
      model: _state.model,
      effort: _state.effort,
      status: 'idle',
      entries: _state.entries,
    );
  }

  @override
  Future<void> approveChat(
    String projectId, {
    required String requestId,
    required String decision,
    String? scope,
    String? reason,
  }) async {
    lastApprovalDecision = decision;
    lastApprovalScope = scope;
    lastApprovalReason = reason;
    _state = StudioChatStateInfo(
      projectId: projectId,
      sessionId: _state.sessionId,
      roleId: _state.roleId,
      roleLabel: _state.roleLabel,
      provider: _state.provider,
      model: _state.model,
      effort: _state.effort,
      status: 'running',
      entries: _state.entries,
    );
  }

  @override
  Future<StudioChatStateInfo> resetChat(
    String projectId, {
    String? roleId,
  }) async {
    lastResetRole = roleId;
    final nextRole = roleId ?? 'director';
    _state = StudioChatStateInfo(
      projectId: projectId,
      roleId: nextRole,
      roleLabel: nextRole == 'dev' ? 'Dev' : 'Director',
      provider: 'openai',
      model: 'gpt-5',
      status: 'idle',
    );
    return _state;
  }
}

class _WorkerConfigStudioApiClient extends StudioApiClient {
  _WorkerConfigStudioApiClient({required super.target});

  StudioWorkerInfo worker = const StudioWorkerInfo(
    projectId: 'stu_game',
    roleId: 'dev',
    label: 'Dev',
    disciplineGroup: 'dev',
    mcpServers: ['context7'],
    toolProfile: 'full',
    approvalMode: 'ask',
    maxCostUsd: 4.0,
    spentUsd: 0.0,
  );
  String? lastProvider;
  String? lastModel;
  String? lastEffort;
  double? lastMaxCost;

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async => [
    worker,
  ];

  @override
  Future<List<StudioJobInfo>> listJobs(
    String projectId, {
    int limit = 50,
  }) async => const [];

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      const ProvidersCatalog(
        providers: [
          ProviderSummary(
            id: 'openai',
            displayName: 'OpenAI',
            configured: true,
          ),
        ],
        models: [
          ModelItem(
            id: 'gpt-5.4',
            provider: 'openai',
            displayName: 'GPT-5.4',
          ),
        ],
      );

  @override
  Future<StudioWorkerInfo> updateWorker(
    String projectId,
    String roleId, {
    String? provider,
    String? model,
    String? effort,
    String? acpPreset,
    required List<String> mcpServers,
    required String toolProfile,
    required String approvalMode,
    double? maxCostUsd,
  }) async {
    lastProvider = provider;
    lastModel = model;
    lastEffort = effort;
    lastMaxCost = maxCostUsd;
    worker = StudioWorkerInfo(
      projectId: projectId,
      roleId: roleId,
      label: worker.label,
      disciplineGroup: worker.disciplineGroup,
      provider: provider,
      model: model,
      effort: effort,
      acpPreset: acpPreset,
      mcpServers: mcpServers,
      toolProfile: toolProfile,
      approvalMode: approvalMode,
      maxCostUsd: maxCostUsd,
      spentUsd: worker.spentUsd,
    );
    return worker;
  }
}

class _GroupBackendStudioApiClient extends StudioApiClient {
  _GroupBackendStudioApiClient({required super.target});

  final List<String> updatedRoleIds = [];
  final Map<String, String?> updatedAcpByRole = {};
  List<StudioWorkerInfo> workers = const [
    StudioWorkerInfo(
      projectId: 'stu_grp',
      roleId: 'director',
      label: 'Director',
      disciplineGroup: 'shared',
      mcpServers: [],
      toolProfile: 'full',
      approvalMode: 'auto',
      spentUsd: 0.0,
    ),
    StudioWorkerInfo(
      projectId: 'stu_grp',
      roleId: 'critic-qa',
      label: 'Critic QA',
      disciplineGroup: 'shared',
      mcpServers: [],
      toolProfile: 'readonly',
      approvalMode: 'auto',
      spentUsd: 0.0,
    ),
    StudioWorkerInfo(
      projectId: 'stu_grp',
      roleId: 'product-manager',
      label: 'Product Manager',
      disciplineGroup: 'shared',
      mcpServers: [],
      toolProfile: 'full',
      approvalMode: 'auto',
      spentUsd: 0.0,
    ),
    StudioWorkerInfo(
      projectId: 'stu_grp',
      roleId: 'dev',
      label: 'Dev',
      disciplineGroup: 'dev',
      mcpServers: [],
      toolProfile: 'full',
      approvalMode: 'auto',
      spentUsd: 0.0,
    ),
    StudioWorkerInfo(
      projectId: 'stu_grp',
      roleId: 'frontend-engineer',
      label: 'Frontend Engineer',
      disciplineGroup: 'dev',
      mcpServers: [],
      toolProfile: 'creative',
      approvalMode: 'plan',
      spentUsd: 0.0,
    ),
  ];

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async => workers;

  @override
  Future<List<StudioJobInfo>> listJobs(
    String projectId, {
    int limit = 50,
  }) async => const [];

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      const ProvidersCatalog(providers: [], models: []);

  @override
  Future<StudioWorkerInfo> updateWorker(
    String projectId,
    String roleId, {
    String? provider,
    String? model,
    String? effort,
    String? acpPreset,
    required List<String> mcpServers,
    required String toolProfile,
    required String approvalMode,
    double? maxCostUsd,
  }) async {
    updatedRoleIds.add(roleId);
    updatedAcpByRole[roleId] = acpPreset;
    StudioWorkerInfo? updated;
    workers = [
      for (final w in workers)
        if (w.roleId == roleId)
          updated = StudioWorkerInfo(
            projectId: projectId,
            roleId: roleId,
            label: w.label,
            disciplineGroup: w.disciplineGroup,
            summary: w.summary,
            provider: provider,
            model: model,
            effort: effort,
            acpPreset: acpPreset,
            mcpServers: mcpServers,
            toolProfile: toolProfile,
            approvalMode: approvalMode,
            maxCostUsd: maxCostUsd,
            spentUsd: w.spentUsd,
          )
        else
          w,
    ];
    return updated!;
  }
}

void registerStudioUpgradeTests() {
  testWidgets(
    'WorkerJobsView highlights MeerAI Native vs ACP badges and group summaries without overflow',
    (tester) async {
      const project = StudioProjectInfo(
        id: 'stu_badges',
        rootPath: '/tmp/badges',
        name: 'Badges',
        studioKind: 'dev',
        modules: ['dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );
      const workers = [
        StudioWorkerInfo(
          projectId: 'stu_badges',
          roleId: 'director',
          label: 'Director',
          disciplineGroup: 'shared',
          mcpServers: [],
          toolProfile: 'full',
          approvalMode: 'auto',
          spentUsd: 0.0,
        ),
        StudioWorkerInfo(
          projectId: 'stu_badges',
          roleId: 'critic-qa',
          label: 'Critic QA',
          disciplineGroup: 'shared',
          mcpServers: [],
          toolProfile: 'readonly',
          approvalMode: 'auto',
          spentUsd: 0.0,
        ),
        StudioWorkerInfo(
          projectId: 'stu_badges',
          roleId: 'dev',
          label: 'Dev',
          disciplineGroup: 'dev',
          acpPreset: 'agy',
          mcpServers: [],
          toolProfile: 'full',
          approvalMode: 'auto',
          spentUsd: 0.0,
        ),
        StudioWorkerInfo(
          projectId: 'stu_badges',
          roleId: 'backend-engineer',
          label: 'Backend Engineer',
          disciplineGroup: 'dev',
          mcpServers: [],
          toolProfile: 'full',
          approvalMode: 'auto',
          spentUsd: 0.0,
        ),
      ];

      for (final width in [320.0, 620.0]) {
        await tester.pumpWidget(
          MaterialApp(
            theme: buildAppTheme(Brightness.dark),
            home: Scaffold(
              body: Center(
                child: SizedBox(
                  width: width,
                  height: 800,
                  child: WorkerJobsView(
                    key: ValueKey('badges-$width'),
                    client: null,
                    project: project,
                    initialWorkers: workers,
                    initialJobs: const [],
                    showLaunchpad: false,
                    showJobs: false,
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.text('2 MeerAI Native'), findsOneWidget);
        expect(
          find.byKey(const Key('studio-worker-group-backend-shared')),
          findsNothing,
        );
        await tester.scrollUntilVisible(
          find.byKey(const Key('studio-worker-group-backend-dev')),
          200,
          scrollable: find.byType(Scrollable).first,
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.text('1 ACP · 1 MeerAI Native'), findsOneWidget);
        expect(
          find.descendant(
            of: find.byKey(const Key('studio-worker-backend-dev')),
            matching: find.text('ACP · agy'),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byKey(const Key('studio-worker-backend-backend-engineer')),
            matching: find.text('MeerAI Native'),
          ),
          findsOneWidget,
        );
        expect(
          find.byKey(const Key('studio-worker-group-backend-dev')),
          findsOneWidget,
        );
      }
    },
  );

  testWidgets(
    'WorkerJobsView applies group ACP backend to eligible workers and skips excluded roles',
    (tester) async {
      final client = _GroupBackendStudioApiClient(
        target: ServerTarget.local(port: 28861),
      );
      addTearDown(client.dispose);
      const project = StudioProjectInfo(
        id: 'stu_grp',
        rootPath: '/tmp/grp',
        name: 'GroupBackend',
        studioKind: 'dev',
        modules: ['dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkerJobsView(
              client: client,
              project: project,
              showLaunchpad: false,
              showJobs: false,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.ensureVisible(
        find.byKey(const Key('studio-worker-group-backend-dev')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const Key('studio-worker-group-backend-dev')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-group-backend-select')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('ACP: agy').last);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-group-backend-save')));
      await tester.pumpAndSettle();

      expect(client.updatedRoleIds, ['dev', 'frontend-engineer']);
      expect(client.updatedAcpByRole['dev'], 'agy');
      expect(client.updatedAcpByRole['frontend-engineer'], 'agy');
      expect(find.text('2 ACP'), findsOneWidget);

      client.updatedRoleIds.clear();
      await tester.ensureVisible(
        find.byKey(const Key('studio-worker-group-backend-shared')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const Key('studio-worker-group-backend-shared')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-group-backend-select')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('ACP: agy').last);
      await tester.pumpAndSettle();
      expect(find.textContaining('Stays on MeerAI Native'), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-group-backend-save')));
      await tester.pumpAndSettle();

      expect(client.updatedRoleIds, ['product-manager']);
      expect(client.updatedAcpByRole['product-manager'], 'agy');
      expect(client.updatedAcpByRole.containsKey('director'), isFalse);
      expect(client.updatedAcpByRole.containsKey('critic-qa'), isFalse);
      expect(find.text('1 ACP · 2 MeerAI Native'), findsOneWidget);
    },
  );
  testWidgets(
    'WorkerJobsView renders Game Studio Launchpad and configures worker provider/model',
    (tester) async {
      final client = _WorkerConfigStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkerJobsView(
              client: client,
              project: project,
              onNavigateTab: (_) {},
              onOpenProviders: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Game Studio Launchpad'), findsOneWidget);
      expect(
        find.byKey(const Key('studio-launchpad-codegen-btn')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-launchpad-playtest-btn')),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-worker-dev')),
          matching: find.text('Model: Studio default'),
        ),
        findsOneWidget,
      );

      await tester.ensureVisible(
        find.byKey(const Key('studio-worker-config-dev')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-worker-config-dev')));
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-worker-config-provider')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('OpenAI').last);
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-worker-config-model')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('GPT-5.4').last);
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-worker-config-effort')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('High').last);
      await tester.pumpAndSettle();

      await tester.enterText(
        find.byKey(const Key('studio-worker-config-max-cost')),
        '7.50',
      );
      await tester.tap(find.byKey(const Key('studio-worker-config-save')));
      await tester.pumpAndSettle();

      expect(client.lastProvider, 'openai');
      expect(client.lastModel, 'gpt-5.4');
      expect(client.lastEffort, 'high');
      expect(client.lastMaxCost, 7.5);
      expect(find.text('openai / gpt-5.4 · high'), findsOneWidget);
      expect(find.text('full'), findsOneWidget);
      expect(find.text('ask'), findsOneWidget);
    },
  );

  testWidgets(
    'ProfileDefaultModelPanel saves provider and model outside Provider Vault',
    (tester) async {
      String? savedProvider;
      String? savedModel;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ProfileDefaultModelPanel(
              title: 'Studio Default Model',
              description: 'Global default model for Studio.',
              daemonRunning: true,
              fetchCatalog: () async => const ProvidersCatalog(
                defaultProvider: 'openai',
                defaultModel: 'gpt-5',
                providers: [
                  ProviderSummary(
                    id: 'openai',
                    displayName: 'OpenAI',
                    configured: true,
                  ),
                ],
                models: [
                  ModelItem(
                    id: 'gpt-5',
                    provider: 'openai',
                    displayName: 'GPT-5',
                  ),
                  ModelItem(
                    id: 'gpt-5.4',
                    provider: 'openai',
                    displayName: 'GPT-5.4',
                  ),
                ],
              ),
              saveDefaultModel: ({required provider, required model}) async {
                savedProvider = provider;
                savedModel = model;
                return ProvidersCatalog(
                  defaultProvider: provider,
                  defaultModel: model,
                  providers: const [
                    ProviderSummary(
                      id: 'openai',
                      displayName: 'OpenAI',
                      configured: true,
                    ),
                  ],
                  models: const [
                    ModelItem(
                      id: 'gpt-5.4',
                      provider: 'openai',
                      displayName: 'GPT-5.4',
                    ),
                  ],
                );
              },
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('openai / gpt-5'), findsOneWidget);
      await tester.tap(find.byKey(const Key('profile-default-model')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('GPT-5.4').last);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('profile-default-save')));
      await tester.pumpAndSettle();

      expect(savedProvider, 'openai');
      expect(savedModel, 'gpt-5.4');
      expect(find.text('Saved default model: openai / gpt-5.4'), findsOneWidget);
    },
  );

  testWidgets(
    'StudioChatView shows game starters and sends prompt to selected worker',
    (tester) async {
      final client = _ChatMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              onOpenWorkers: () {},
              onOpenStudioDefaults: () {},
              onOpenProviders: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(Composer), findsOneWidget);
      expect(
        find.byKey(const Key('studio-composer-model-button')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('studio-chat-empty')), findsOneWidget);
      expect(find.text('Start with Director'), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('studio-chat-input')),
        'Design the combat loop',
      );
      await tester.tap(find.byKey(const Key('studio-chat-send-btn')));
      await tester.pumpAndSettle();

      expect(client.lastPrompt, 'Design the combat loop');
      expect(client.lastRole, 'director');
      expect(find.text('Design the combat loop'), findsOneWidget);
      expect(find.text('Combat loop plan ready.'), findsOneWidget);
    },
  );

  testWidgets(
    'StudioChatView shows role guide cards and switches empty thread to Product Manager',
    (tester) async {
      final client = _RoleGuideMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              initialWorkers: _RoleGuideMockStudioApiClient.roleWorkers,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-chat-role-guide')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-role-guide-product-manager')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('studio-role-guide-director')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-role-guide-critic-qa')),
        findsOneWidget,
      );
      expect(find.text('Start with Director'), findsOneWidget);

      await tester.tap(
        find.byKey(const Key('studio-role-guide-product-manager')),
      );
      await tester.pumpAndSettle();

      expect(find.text('Start with Product Manager'), findsOneWidget);
      expect(find.text('Scope MVP milestone'), findsOneWidget);
    },
  );

  testWidgets(
    'StudioChatView shared Composer opens ModelPickerDialog for model, effort, and temperature',
    (tester) async {
      final client = _ChatMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      var openedDefaults = false;
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              onOpenWorkers: () {},
              onOpenStudioDefaults: () => openedDefaults = true,
              onOpenProviders: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-composer-model-button')));
      await tester.pumpAndSettle();
      expect(openedDefaults, isFalse);
      expect(find.byType(ModelPickerDialog), findsOneWidget);

      await tester.tap(
        find.descendant(
          of: find.byType(ModelPickerDialog),
          matching: find.text('high'),
        ),
      );
      await tester.pumpAndSettle();
      expect(client.lastSamplingEffort, 'high');

      final tempField = find.descendant(
        of: find.byType(ModelPickerDialog),
        matching: find.byWidgetPredicate(
          (w) => w is TextField && w.decoration?.hintText == 'auto',
        ),
      );
      await tester.enterText(tempField, '0.3');
      await tester.tap(
        find
            .descendant(
              of: find.byType(ModelPickerDialog),
              matching: find.widgetWithText(OutlinedButton, 'Apply'),
            )
            .first,
      );
      await tester.pumpAndSettle();
      expect(client.lastSamplingTemperature, 0.3);
      expect(client.lastClearTemperature, isFalse);

      await tester.tap(
        find.byKey(const Key('model-row-anthropic/claude-sonnet-4')),
      );
      await tester.pumpAndSettle();
      expect(client.lastSelectedModelProvider, 'anthropic');
      expect(client.lastSelectedModel, 'claude-sonnet-4');
      expect(find.text('claude-sonnet-4 · high · T0.3'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-chat-role-select')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Dev').last);
      await tester.pumpAndSettle();
      expect(client.lastResetRole, 'dev');

      await tester.enterText(
        find.byKey(const Key('studio-chat-input')),
        'Build movement controller',
      );
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();

      expect(client.lastPrompt, 'Build movement controller');
      expect(client.lastRole, 'dev');

      client._state = const StudioChatStateInfo(
        projectId: 'stu_game',
        sessionId: 'ses_2',
        roleId: 'dev',
        roleLabel: 'Dev',
        provider: 'openai',
        model: 'gpt-5',
        status: 'running',
        streamingText: 'Working on controller…',
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              key: const ValueKey('running-chat'),
              client: client,
              project: project,
              initialState: client._state,
              initialWorkers: await client.listWorkers(project.id),
              onOpenWorkers: () {},
              onOpenStudioDefaults: () => openedDefaults = true,
              onOpenProviders: () {},
            ),
          ),
        ),
      );
      await tester.pump();

      expect(find.byKey(const Key('studio-chat-stop-btn')), findsOneWidget);
      expect(find.byKey(const Key('studio-chat-send-btn')), findsNothing);
      await tester.enterText(
        find.byKey(const Key('studio-chat-input')),
        'Queue me',
      );
      await tester.pump();
      expect(find.byKey(const Key('studio-chat-send-btn')), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-chat-stop-btn')));
      await tester.pumpAndSettle();
      expect(client.cancelCalled, isTrue);
    },
  );

  testWidgets(
    'StudioChatView handles /model, /effort, and clearing temperature via ModelPickerDialog',
    (tester) async {
      final client = _ChatMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      client._state = const StudioChatStateInfo(
        projectId: 'stu_game',
        threadId: 'thr_1',
        sessionId: 'ses_1',
        roleId: 'director',
        roleLabel: 'Director',
        provider: 'openai',
        model: 'gpt-5',
        effort: 'medium',
        temperature: 0.5,
        approvalMode: 'auto',
        status: 'idle',
      );
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              initialState: client._state,
              initialWorkers: await client.listWorkers(project.id),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('gpt-5 · medium · T0.5'), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('studio-chat-input')),
        '/effort max',
      );
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(client.lastSamplingEffort, 'max');
      expect(find.text('gpt-5 · max · T0.5'), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('studio-chat-input')),
        '/model',
      );
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(find.byType(ModelPickerDialog), findsOneWidget);

      final tempField = find.descendant(
        of: find.byType(ModelPickerDialog),
        matching: find.byWidgetPredicate(
          (w) => w is TextField && w.decoration?.hintText == 'auto',
        ),
      );
      await tester.enterText(tempField, '');
      await tester.tap(
        find
            .descendant(
              of: find.byType(ModelPickerDialog),
              matching: find.widgetWithText(OutlinedButton, 'Apply'),
            )
            .first,
      );
      await tester.pumpAndSettle();
      expect(client.lastClearTemperature, isTrue);
      expect(find.text('gpt-5 · max'), findsOneWidget);
    },
  );

  testWidgets(
    'ReviewDiffView uses shared Select widgets with human labels',
    (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: const Scaffold(
            body: ReviewDiffView(client: null, projectId: 'p1'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(DropdownButton<String>), findsNothing);
      expect(find.text('2D Image'), findsOneWidget);
      expect(find.text('Minor'), findsOneWidget);
    },
  );

  testWidgets(
    'StudioChatView folds tool calls into ActivityDigestRow and hides raw JSON by default',
    (tester) async {
      final client = _ChatMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );
      client._state = const StudioChatStateInfo(
        projectId: 'stu_game',
        sessionId: 'ses_1',
        roleId: 'director',
        roleLabel: 'Director',
        provider: 'openai',
        model: 'gpt-5',
        status: 'idle',
        entries: [
          StudioChatEntryInfo(
            id: 'u1',
            kind: 'user',
            role: 'operator',
            text: 'Plan the tower defense map',
            atMs: 1,
          ),
          StudioChatEntryInfo(
            id: 'a_think',
            kind: 'assistant',
            role: 'director',
            text: '',
            reasoning: 'Checking repository files first.',
            atMs: 2,
          ),
          StudioChatEntryInfo(
            id: 't1',
            kind: 'tool',
            role: 'director',
            toolName: 'code-list_dir',
            args: '{"path":"."}',
            output: 'src/\nREADME.md',
            text: 'src/\nREADME.md',
            status: 'completed',
            atMs: 3,
          ),
          StudioChatEntryInfo(
            id: 't2',
            kind: 'tool',
            role: 'director',
            toolName: 'code-shell',
            args: '{"command":"find . -maxdepth 2"}',
            output: './src',
            text: './src',
            status: 'completed',
            atMs: 4,
          ),
          StudioChatEntryInfo(
            id: 'a_final',
            kind: 'assistant',
            role: 'director',
            text: 'Here is the initial map architecture.',
            atMs: 5,
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              initialState: client._state,
              initialWorkers: await client.listWorkers(project.id),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(UserMessageBubble), findsOneWidget);
      expect(find.byType(ActivityDigestRow), findsOneWidget);
      expect(find.byType(AssistantMessage), findsOneWidget);
      expect(find.text('Here is the initial map architecture.'), findsOneWidget);
      expect(find.text('{"path":"."}'), findsNothing);
      expect(find.text('{"command":"find . -maxdepth 2"}'), findsNothing);
    },
  );

  testWidgets(
    'StudioChatView approval card renders details and sends structured decisions',
    (tester) async {
      final client = _ChatMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );
      client._state = const StudioChatStateInfo(
        projectId: 'stu_game',
        sessionId: 'ses_1',
        roleId: 'director',
        roleLabel: 'Director',
        provider: 'openai',
        model: 'gpt-5',
        status: 'waiting_approval',
        entries: [
          StudioChatEntryInfo(
            id: 'u1',
            kind: 'user',
            role: 'operator',
            text: 'Inspect repo history',
            atMs: 1,
          ),
        ],
        pendingApprovals: [
          StudioChatApprovalInfo(
            requestId: 'req_1',
            toolName: 'Shell command',
            summary: 'git log --oneline -10',
            effect: 'execute',
          ),
        ],
      );

      Future<void> pumpApproval() async {
        await tester.pumpWidget(
          MaterialApp(
            theme: buildAppTheme(Brightness.dark),
            home: Scaffold(
              body: StudioChatView(
                key: UniqueKey(),
                client: client,
                project: project,
                initialState: client._state,
                initialWorkers: await client.listWorkers(project.id),
              ),
            ),
          ),
        );
        await tester.pump();
      }

      await pumpApproval();
      expect(find.byKey(const Key('studio-approval-card-req_1')), findsOneWidget);
      expect(find.text('git log --oneline -10'), findsOneWidget);
      expect(find.text('execute'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-approve-once-req_1')));
      await tester.pump();
      await tester.pump();
      expect(client.lastApprovalDecision, 'accept');
      expect(client.lastApprovalScope, isNull);

      client._state = const StudioChatStateInfo(
        projectId: 'stu_game',
        sessionId: 'ses_1',
        roleId: 'director',
        roleLabel: 'Director',
        provider: 'openai',
        model: 'gpt-5',
        status: 'waiting_approval',
        entries: [
          StudioChatEntryInfo(
            id: 'u1',
            kind: 'user',
            role: 'operator',
            text: 'Inspect repo history',
            atMs: 1,
          ),
        ],
        pendingApprovals: [
          StudioChatApprovalInfo(
            requestId: 'req_1',
            toolName: 'Shell command',
            summary: 'git log --oneline -10',
            effect: 'execute',
          ),
        ],
      );
      await pumpApproval();
      await tester.tap(find.byKey(const Key('studio-approve-session-req_1')));
      await tester.pump();
      await tester.pump();
      expect(client.lastApprovalDecision, 'accept_for_session');
      expect(client.lastApprovalScope, 'session');

      client._state = const StudioChatStateInfo(
        projectId: 'stu_game',
        sessionId: 'ses_1',
        roleId: 'director',
        roleLabel: 'Director',
        provider: 'openai',
        model: 'gpt-5',
        status: 'waiting_approval',
        entries: [
          StudioChatEntryInfo(
            id: 'u1',
            kind: 'user',
            role: 'operator',
            text: 'Inspect repo history',
            atMs: 1,
          ),
        ],
        pendingApprovals: [
          StudioChatApprovalInfo(
            requestId: 'req_1',
            toolName: 'Shell command',
            summary: 'git log --oneline -10',
            effect: 'execute',
          ),
        ],
      );
      await pumpApproval();
      await tester.tap(find.byKey(const Key('studio-approve-reason-req_1')));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('studio-deny-reason-input')),
        'Avoid running shell commands here',
      );
      await tester.tap(find.byKey(const Key('studio-deny-reason-submit')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      expect(client.lastApprovalDecision, 'decline_with_reason');
      expect(client.lastApprovalReason, 'Avoid running shell commands here');
    },
  );

  testWidgets(
    'StudioChatView confirms before switching worker role when chat has history',
    (tester) async {
      final client = _ChatMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );
      client._state = const StudioChatStateInfo(
        projectId: 'stu_game',
        sessionId: 'ses_1',
        roleId: 'director',
        roleLabel: 'Director',
        provider: 'openai',
        model: 'gpt-5',
        status: 'idle',
        entries: [
          StudioChatEntryInfo(
            id: 'u1',
            kind: 'user',
            role: 'operator',
            text: 'Existing conversation',
            atMs: 1,
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              initialState: client._state,
              initialWorkers: await client.listWorkers(project.id),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-chat-role-select')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Dev').last);
      await tester.pumpAndSettle();

      expect(find.text('Switch to Dev?'), findsOneWidget);
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      expect(client.lastResetRole, isNull);

      await tester.tap(find.byKey(const Key('studio-chat-role-select')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Dev').last);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-chat-role-switch-confirm')));
      await tester.pumpAndSettle();
      expect(client.lastResetRole, 'dev');
    },
  );

  testWidgets(
    'StudioChatView updates active thread role, hides chevron when disabled, and toggles approval mode',
    (tester) async {
      const project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: '/tmp/starlight',
        name: 'Starlight',
        studioKind: 'game',
        modules: ['game', 'dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: null,
              project: project,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      final offlineRoleChip = tester.widget<ComposerChip>(
        find.descendant(
          of: find.byKey(const Key('studio-chat-role-select')),
          matching: find.byType(ComposerChip),
        ),
      );
      expect(offlineRoleChip.showChevron, isFalse);

      final client = _ChatMockStudioApiClient(
        target: ServerTarget.local(port: 28862),
      );
      addTearDown(client.dispose);
      client._threads.add(
        const StudioThreadInfo(
          id: 'thr_empty',
          projectId: 'stu_game',
          kind: 'director',
          roleId: 'director',
          title: 'New session',
          status: 'idle',
          createdAtMs: 1,
          updatedAtMs: 1,
        ),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              key: const ValueKey('online-chat'),
              client: client,
              project: project,
              activeThreadId: 'thr_empty',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final onlineRoleChip = tester.widget<ComposerChip>(
        find.descendant(
          of: find.byKey(const Key('studio-chat-role-select')),
          matching: find.byType(ComposerChip),
        ),
      );
      expect(onlineRoleChip.showChevron, isTrue);

      await tester.tap(find.byKey(const Key('studio-chat-role-select')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Dev').last);
      await tester.pumpAndSettle();
      expect(client.lastUpdatedThreadRole, 'dev');

      expect(
        find.descendant(
          of: find.byKey(const Key('studio-chat-approval-select')),
          matching: find.text('Auto'),
        ),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const Key('studio-chat-approval-select')));
      await tester.pumpAndSettle();
      expect(client.lastUpdatedWorkerApprovalMode, 'plan');
    },
  );

  testWidgets(
    'StudioChatView attaches files and folders, hides model chevron, and sends attachments',
    (tester) async {
      final client = _ChatMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      addTearDown(client.dispose);
      final tempDir = Directory.systemTemp.createTempSync('studio_attach_');
      addTearDown(() => tempDir.deleteSync(recursive: true));
      final sampleFile = File('${tempDir.path}/notes.txt')
        ..writeAsStringSync('hello');
      final subDir = Directory('${tempDir.path}/assets')..createSync();
      final project = StudioProjectInfo(
        id: 'stu_game',
        rootPath: tempDir.path,
        name: 'Starlight',
        studioKind: 'game',
        modules: const ['game'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              pickFile: () async => sampleFile.path,
              pickDirectory: ({initialDirectory}) async => subDir.path,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final modelChip = tester.widget<ComposerChip>(
        find.descendant(
          of: find.byKey(const Key('studio-composer-model-button')),
          matching: find.byType(ComposerChip),
        ),
      );
      expect(modelChip.showChevron, isFalse);

      await tester.tap(find.byKey(const Key('composer-attach-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('composer-attach-file')));
      await tester.pumpAndSettle();
      expect(find.text('notes.txt'), findsOneWidget);

      await tester.tap(find.byKey(const Key('composer-attach-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('composer-attach-folder')));
      await tester.pumpAndSettle();
      expect(find.text('assets'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-chat-send-btn')));
      await tester.pumpAndSettle();

      expect(client.lastPrompt, '');
      expect(client.lastAttachments, [
        {'path': sampleFile.path, 'kind': 'file'},
        {'path': subDir.path, 'kind': 'dir'},
      ]);
      expect(find.text('notes.txt'), findsNothing);
      expect(find.text('assets'), findsNothing);
    },
  );

  testWidgets(
    'StudioChatView forwards quoted file taps and StudioDrawerPanel hosts Files tab',
    (tester) async {
      final projDir = Directory.systemTemp.createTempSync('meerai_studio_files_');
      addTearDown(() => projDir.deleteSync(recursive: true));
      File('${projDir.path}/README.md').writeAsStringSync('# Studio\n');

      final project = StudioProjectInfo(
        id: 'stu_files',
        rootPath: projDir.path,
        name: 'Files Demo',
        studioKind: 'dev',
        modules: const ['dev'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      (String, int?)? tapped;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: null,
              project: project,
              onOpenFile: (path, line) => tapped = (path, line),
              initialState: const StudioChatStateInfo(
                projectId: 'stu_files',
                roleId: 'director',
                roleLabel: 'Director',
                provider: 'openai',
                model: 'gpt-5',
                status: 'idle',
                entries: [
                  StudioChatEntryInfo(
                    id: 'u1',
                    kind: 'user',
                    role: 'operator',
                    text: 'Open `README.md` please',
                    atMs: 1,
                  ),
                ],
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('README.md'));
      await tester.pump();
      expect(tapped, ('README.md', null));

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioDrawerPanel(
              client: null,
              project: project,
              manifest: null,
              tabs: const [
                StudioRightTabInstance(
                  id: 't1',
                  kind: StudioDrawerTab.files,
                  title: 'Files',
                ),
              ],
              activeTabId: 't1',
              onSelectTab: (_) {},
              onCloseTab: (_) {},
              onNewLauncherTab: () {},
              onOpenKind: (_) {},
              onToggleModule: (_) {},
              onSaveDefaults: ({provider, model, effort}) async {},
              onClose: () {},
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('workspace-files-panel')), findsOneWidget);
      expect(find.byKey(const Key('studio-drawer-tab-files')), findsOneWidget);
    },
  );

  testWidgets(
    'StudioMcpVaultPanel renders scope selector, custom servers, and actions',
    (tester) async {
      final client = _McpVaultMockStudioApiClient(
        target: ServerTarget.local(port: 28861),
      );
      addTearDown(client.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioMcpVaultPanel(
              client: client,
              daemonRunning: true,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-mcp-scope-select')), findsOneWidget);
      expect(find.byKey(const Key('studio-mcp-add-btn')), findsOneWidget);
      expect(find.byKey(const Key('studio-mcp-trust-btn')), findsOneWidget);
      expect(find.byKey(const Key('studio-mcp-row-my-tools')), findsOneWidget);
      expect(find.text('Test / Reconnect'), findsOneWidget);
      expect(find.text('Set Key'), findsOneWidget);
    },
  );

  testWidgets(
    'AssetPreviewTabs loads initial text document in initState',
    (tester) async {
      final loaded = <String>[];
      const asset = StudioAssetInfo(
        id: 'ast_doc',
        projectId: 'p1',
        relPath: 'docs/plan.md',
        kind: 'story',
        contentSha256: 'abc',
        sizeBytes: 12,
        metadataJson: '{}',
        diagnosticsJson: '[]',
        parseState: 'ok',
        updatedAtMs: 1,
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: AssetPreviewTabs(
              client: null,
              projectId: 'p1',
              tabs: [StudioAssetTab(asset: asset)],
              activeAssetId: asset.id,
              onSelect: (_) {},
              onPin: (_) {},
              onClose: (_) {},
              documentLoader: (id) async {
                loaded.add(id);
                return const StudioDocumentData(
                  projectId: 'p1',
                  assetId: 'ast_doc',
                  relPath: 'docs/plan.md',
                  content: '# Initial Plan',
                  sha256: 'sha1',
                );
              },
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(loaded, ['ast_doc']);
      expect(find.text('# Initial Plan'), findsOneWidget);
    },
  );

  testWidgets(
    'StudioModeView onStudioOpenSearch opens search dialog and selects asset',
    (tester) async {
      Directory? tmp;
      await tester.runAsync(() async {
        tmp = await Directory.systemTemp.createTemp('meerai-studio-s-');
      });
      addTearDown(() async {
        await tester.runAsync(() => tmp!.delete(recursive: true));
      });
      final paths = MeeraiPaths(
        configDir: '${tmp!.path}/config/meerai',
        dataDir: '${tmp!.path}/data/meerai',
      );
      final api = FakeDaemonApiClient()
        ..health = const HealthInfo(
          status: 'ok',
          port: 28862,
          exposure: 'local_only',
          hubEnabled: true,
          studioEnabled: true,
        )
        ..statusResult = const DaemonStatusFetchResult.ok(
          DaemonStatusInfo(
            version: '0.4.1',
            pid: 4242,
            port: 28862,
            exposure: 'local_only',
            bindAddr: '127.0.0.1:28862',
            publicOrigins: [],
            authMode: 'none',
            cloudflareAccessEnabled: false,
            hubEnabled: true,
            studioEnabled: true,
            startedAtMs: 1000,
          ),
        );
      final lockReader = FakeDaemonLockReader()
        ..nextLock = const DaemonLockInfo(
          pid: 4242,
          port: 28862,
          startedAtMs: 1000,
        );
      final daemon = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: FakeSecretStore(),
        lockReader: lockReader,
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await tester.runAsync(() => daemon.initialize());
      final chrome = ShellChromeState();
      final fakeClient = _SearchMockStudioApiClient(
        target: ServerTarget.local(port: 28862),
      );
      addTearDown(() {
        fakeClient.dispose();
        daemon.dispose();
        chrome.dispose();
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioModeView(
              daemonController: daemon,
              chrome: chrome,
              clientFactory: (_) => fakeClient,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      chrome.onStudioOpenSearch?.call();
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-search-dialog')), findsOneWidget);
      await tester.enterText(
        find.byKey(const Key('studio-search-input')),
        'hero',
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-search-result-a_hero')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const Key('studio-search-result-a_hero')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-search-dialog')), findsNothing);
    },
  );

  testWidgets(
    'AC-9: inline question card submits selected option via thread endpoint',
    (tester) async {
      final client = _Phase2MockStudioApiClient(
        target: ServerTarget.local(port: 28863),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: _Phase2MockStudioApiClient._project,
              initialThreads: const [
                StudioThreadInfo(
                  id: 'sthr_1',
                  projectId: 'stu_p2',
                  kind: 'director',
                  roleId: 'director',
                  title: 'Director',
                  status: 'waiting_question',
                ),
              ],
              initialState: const StudioChatStateInfo(
                projectId: 'stu_p2',
                sessionId: 'sess_1',
                roleId: 'director',
                roleLabel: 'Director',
                provider: 'openai',
                model: 'gpt-4o',
                status: 'waiting_question',
                pendingQuestions: [
                  StudioChatQuestionInfo(
                    requestId: 'q_1',
                    questions: [
                      StudioChatQuestionPromptInfo(
                        header: 'Style',
                        question: 'Which art direction?',
                        options: [
                          StudioChatQuestionOptionInfo(label: 'Low-poly 3D'),
                          StudioChatQuestionOptionInfo(label: 'Pixel 2D'),
                        ],
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      expect(find.byKey(const Key('studio-chat-thread-bar')), findsOneWidget);
      expect(find.byKey(const Key('studio-question-card-q_1')), findsOneWidget);

      await tester.tap(find.text('Low-poly 3D'));
      await tester.pump();
      await tester.tap(find.byKey(const Key('studio-question-submit-q_1')));
      await tester.pump();

      expect(client.lastAnsweredRequestId, 'q_1');
      expect(client.lastAnsweredValues, ['Low-poly 3D']);
    },
  );

  testWidgets(
    'AC-11: ConstitutionView Update with Prompt previews diff and applies with baseSha256',
    (tester) async {
      final client = _Phase2MockStudioApiClient(
        target: ServerTarget.local(port: 28863),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ConstitutionView(
              client: client,
              projectId: 'stu_p2',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(
        find.byKey(const Key('studio-constitution-propose-btn')),
      );
      await tester.pumpAndSettle();

      await tester.enterText(
        find.byKey(const Key('studio-constitution-prompt-input')),
        'Target 60 FPS on M1',
      );
      await tester.tap(
        find.byKey(const Key('studio-constitution-preview-btn')),
      );
      await tester.pumpAndSettle();

      expect(find.textContaining('Target 60 FPS on M1'), findsWidgets);
      await tester.tap(find.byKey(const Key('studio-constitution-apply-btn')));
      await tester.pumpAndSettle();

      expect(client.lastUpdatedBaseSha, 'sha_v1');
      expect(client.lastUpdatedContent, contains('Target 60 FPS on M1'));
    },
  );

  testWidgets(
    'Phase 3: StudioBoardView lists milestones & CRs, creates CR, and executes/applies',
    (tester) async {
      final client = _Phase3MockStudioApiClient(
        target: ServerTarget.local(port: 28865),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Vertical Slice'), findsOneWidget);
      expect(find.text('Add hero rig'), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-cr-execute-scr_1')), findsOneWidget);
      expect(find.byKey(const Key('studio-cr-apply-scr_1')), findsNothing);
      expect(find.byKey(const Key('studio-cr-diff-scr_1')), findsNothing);
      expect(find.byKey(const Key('studio-cr-changes-scr_1')), findsNothing);

      await tester.tap(find.byKey(const Key('studio-cr-execute-scr_1')));
      await tester.pumpAndSettle();
      expect(client.executedCrId, 'scr_1');

      await tester.ensureVisible(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-cr-apply-scr_1')), findsOneWidget);
      expect(find.byKey(const Key('studio-cr-diff-scr_1')), findsOneWidget);
      expect(find.byKey(const Key('studio-cr-changes-scr_1')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-cr-apply-scr_1')));
      await tester.pumpAndSettle();
      expect(client.appliedCrId, 'scr_1');

      await tester.ensureVisible(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-cr-apply-scr_1')), findsNothing);
      await tester.tapAt(const Offset(10, 10));
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-new-cr-btn')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-cr-auto-mode-caption')),
        findsOneWidget,
      );
      expect(find.text('Checkpoint'), findsNothing);
      expect(find.text('Git Worktree'), findsNothing);
      await tester.enterText(
        find.byKey(const Key('studio-cr-title-input')),
        'Add boss AI',
      );
      await tester.tap(find.byKey(const Key('studio-cr-submit-btn')));
      await tester.pumpAndSettle();
      expect(client.createdCrTitle, 'Add boss AI');
      expect(client.createdExecutionMode, isNull);
    },
  );

  testWidgets(
    'StudioBoardView supports Kanban drag and drop from Backlog to To Do, In Review, and Done',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final client = _Phase3MockStudioApiClient(
        target: ServerTarget.local(port: 28881),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      for (final col in ['backlog', 'todo', 'in_progress', 'in_review', 'done']) {
        expect(find.byKey(Key('studio-board-col-$col')), findsOneWidget);
      }

      Finder cardInCol(String col) => find.descendant(
        of: find.byKey(Key('studio-board-col-$col')),
        matching: find.byKey(const Key('studio-cr-card-scr_1')),
      );

      expect(cardInCol('backlog'), findsOneWidget);

      await tester.timedDragFrom(
        tester.getCenter(find.byKey(const Key('studio-cr-card-scr_1'))),
        tester.getCenter(find.byKey(const Key('studio-board-col-todo'))) -
            tester.getCenter(find.byKey(const Key('studio-cr-card-scr_1'))),
        const Duration(milliseconds: 300),
      );
      await tester.pumpAndSettle();
      expect(client.executedCrId, 'scr_1');
      expect(client.lastExecuteSchedule, 'auto');
      expect(cardInCol('in_progress'), findsOneWidget);

      await tester.timedDragFrom(
        tester.getCenter(find.byKey(const Key('studio-cr-card-scr_1'))),
        tester.getCenter(find.byKey(const Key('studio-board-col-in_review'))) -
            tester.getCenter(find.byKey(const Key('studio-cr-card-scr_1'))),
        const Duration(milliseconds: 300),
      );
      await tester.pumpAndSettle();
      expect(client.updatedStatuses, contains('in_review'));
      expect(cardInCol('in_review'), findsOneWidget);

      await tester.timedDragFrom(
        tester.getCenter(find.byKey(const Key('studio-cr-card-scr_1'))),
        tester.getCenter(find.byKey(const Key('studio-board-col-done'))) -
            tester.getCenter(find.byKey(const Key('studio-cr-card-scr_1'))),
        const Duration(milliseconds: 300),
      );
      await tester.pumpAndSettle();
      expect(client.appliedCrId, 'scr_1');
      expect(cardInCol('done'), findsOneWidget);
    },
  );

  testWidgets(
    'StudioBoardView shows queued ticket in To Do and opens ticket status & logs dialog',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final client = _Phase3MockStudioApiClient(
        target: ServerTarget.local(port: 28882),
      )..initialStatus = 'queued';
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.descendant(
          of: find.byKey(const Key('studio-board-col-todo')),
          matching: find.byKey(const Key('studio-cr-card-scr_1')),
        ),
        findsOneWidget,
      );
      expect(find.text('Queued'), findsOneWidget);
      expect(
        find.byKey(const Key('studio-todo-orchestrate-btn')),
        findsOneWidget,
      );
      await tester.tap(find.byKey(const Key('studio-todo-orchestrate-btn')));
      await tester.pumpAndSettle();
      expect(client.orchestrateTodoCalled, isTrue);

      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-cr-logs-scr_1')));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-cr-open-logs-scr_1')), findsOneWidget);
      expect(find.text('Subtasks (1)'), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-cr-open-logs-scr_1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-cr-detail-logs')), findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-cr-detail-logs')),
          matching: find.textContaining('Queued in To Do'),
        ),
        findsOneWidget,
      );
      await tester.tap(find.byTooltip('Close').last);
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Close'));
      await tester.pumpAndSettle();
    },
  );

  testWidgets(
    'StudioBoardView supports drag-and-drop reordering and Stop/Steer/Continue/Revert',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final client = _Phase3MockStudioApiClient(
        target: ServerTarget.local(port: 28883),
      )..includeSecondCr = true;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.timedDragFrom(
        tester.getCenter(find.byKey(const Key('studio-cr-card-scr_2'))),
        tester.getCenter(find.byKey(const Key('studio-board-slot-backlog-0'))) -
            tester.getCenter(find.byKey(const Key('studio-cr-card-scr_2'))),
        const Duration(milliseconds: 300),
      );
      await tester.pumpAndSettle();
      expect(client.lastReorderedIds, ['scr_2', 'scr_1']);

      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-cr-execute-scr_1')));
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-cr-stop-scr_1')), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-cr-logs-scr_1')));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('studio-cr-steer-input')),
        'Keep the existing API shape',
      );
      await tester.tap(find.byKey(const Key('studio-cr-steer-btn')));
      await tester.pumpAndSettle();
      expect(client.lastSteerPrompt, 'Keep the existing API shape');
      await tester.tap(find.byTooltip('Close'));
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-cr-stop-scr_1')));
      await tester.pumpAndSettle();
      expect(client.stoppedCrId, 'scr_1');
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-board-col-in_progress')),
          matching: find.byKey(const Key('studio-cr-card-scr_1')),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-board-col-todo')),
          matching: find.byKey(const Key('studio-cr-card-scr_1')),
        ),
        findsNothing,
      );
      expect(find.text('Paused'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-cr-continue-scr_1')), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-cr-revert-scr_1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-cr-revert-confirm-btn')));
      await tester.pumpAndSettle();
      expect(client.revertedCrId, 'scr_1');
    },
  );

  testWidgets(
    'StudioBoardView auto-refreshes when milestone_updated and change_request_updated SSE events arrive',
    (tester) async {
      final client = _LiveBoardSseMockClient(
        target: ServerTarget.local(port: 28879),
      );
      final ctrl = StudioController(client: client);
      ctrl.activeProjectId = 'stu_live';
      addTearDown(() {
        ctrl.dispose();
        client.dispose();
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ListenableBuilder(
              listenable: ctrl,
              builder: (_, _) => StudioBoardView(
                client: client,
                projectId: 'stu_live',
                refreshRevision: ctrl.boardRevision,
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('MVP Launch'), findsNothing);
      expect(find.text('Add title screen'), findsNothing);

      client.milestones = const [
        StudioMilestoneInfo(
          id: 'sms_pm_1',
          projectId: 'stu_live',
          title: 'MVP Launch',
          status: 'planned',
        ),
      ];
      client.changeRequests = const [
        StudioChangeRequestInfo(
          id: 'scr_pm_1',
          projectId: 'stu_live',
          milestoneId: 'sms_pm_1',
          title: 'Add title screen',
          brief: 'Create start screen',
          status: 'planned',
          executionMode: 'checkpoint_direct',
        ),
      ];
      client.emitEvent(
        '{"type":"milestone_updated","data":{"project_id":"stu_live","milestone_id":"sms_pm_1","status":"planned"}}',
      );
      client.emitEvent(
        '{"type":"change_request_updated","data":{"project_id":"stu_live","change_request_id":"scr_pm_1","status":"planned"}}',
      );
      await tester.pumpAndSettle();

      expect(ctrl.boardRevision, 2);
      expect(ctrl.crDetailRevision, 2);
      expect(ctrl.needsReviewRevision, 1);
      expect(find.text('MVP Launch'), findsOneWidget);
      expect(find.text('Add title screen'), findsOneWidget);

      client.emitEvent(
        '{"type":"change_request_updated","data":{"project_id":"stu_live","change_request_id":"scr_pm_1","status":"log"}}',
      );
      await tester.pumpAndSettle();

      expect(ctrl.boardRevision, 2);
      expect(ctrl.needsReviewRevision, 1);
      expect(ctrl.crDetailRevision, 3);

      client.emitEvent(
        '{"type":"change_request_updated","data":{"project_id":"stu_live","change_request_id":"scr_pm_1","status":"in_review"}}',
      );
      await tester.pumpAndSettle();

      expect(ctrl.boardRevision, 3);
      expect(ctrl.needsReviewRevision, 2);
      expect(ctrl.crDetailRevision, 4);
    },
  );

  testWidgets(
    'StudioBoardView supports dual scrollbars, Spacebar + drag pan, Hand toggle, and Figma zoom controls',
    (tester) async {
      tester.view.physicalSize = const Size(700, 420);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final client = _LiveBoardSseMockClient(
        target: ServerTarget.local(port: 28881),
      );
      addTearDown(client.dispose);
      client.changeRequests = [
        for (var i = 0; i < 8; i++)
          StudioChangeRequestInfo(
            id: 'scr_pan_$i',
            projectId: 'stu_live',
            issueKey: 'KAN-${i + 1}',
            title: 'Pan test card $i',
            brief: 'Card description for scrolling vertically',
            status: 'planned',
            executionMode: 'checkpoint_direct',
          ),
      ];

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(
              client: client,
              projectId: 'stu_live',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.byKey(const Key('studio-board-v-scrollbar')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-board-h-scrollbar')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-board-pan-overlay')),
        findsNothing,
      );

      final vScroll = tester.state<ScrollableState>(
        find.descendant(
          of: find.byKey(const Key('studio-board-v-scroll')),
          matching: find.byType(Scrollable),
        ).first,
      );
      final hScroll = tester.state<ScrollableState>(
        find.descendant(
          of: find.byKey(const Key('studio-board-h-scroll')),
          matching: find.byType(Scrollable),
        ).first,
      );
      expect(vScroll.position.maxScrollExtent, greaterThan(0));
      expect(hScroll.position.maxScrollExtent, greaterThan(0));

      await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
      await tester.pump();
      expect(
        find.byKey(const Key('studio-board-pan-overlay')),
        findsOneWidget,
      );

      final center = tester.getCenter(
        find.byKey(const Key('studio-board-pan-overlay')),
      );
      final gesture = await tester.startGesture(center);
      await gesture.moveBy(const Offset(-120, -100));
      await gesture.up();
      await tester.pump();

      expect(hScroll.position.pixels, greaterThan(0));
      expect(vScroll.position.pixels, greaterThan(0));

      await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
      await tester.pump();
      expect(
        find.byKey(const Key('studio-board-pan-overlay')),
        findsNothing,
      );

      for (final keyName in const [
        'studio-board-pan-toggle',
        'studio-board-zoom-out',
        'studio-board-zoom-reset',
        'studio-board-zoom-in',
      ]) {
        expect(
          tester.widget(find.byKey(Key(keyName))),
          isA<TapSurface>(),
        );
      }

      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      addTearDown(mouse.removePointer);
      await mouse.addPointer(location: Offset.zero);
      await tester.pump();

      Color? animatedFillFor(String keyName) {
        final animated = tester.widget<AnimatedContainer>(
          find
              .descendant(
                of: find.byKey(Key(keyName)),
                matching: find.byType(AnimatedContainer),
              )
              .first,
        );
        return (animated.decoration as BoxDecoration?)?.color;
      }

      await mouse.moveTo(
        tester.getCenter(find.byKey(const Key('studio-board-pan-toggle'))),
      );
      await tester.pump(const Duration(milliseconds: 150));
      final panHoverColor = animatedFillFor('studio-board-pan-toggle');
      expect(panHoverColor, isNotNull);
      expect(panHoverColor!.a, greaterThan(0));

      await mouse.moveTo(
        tester.getCenter(find.byKey(const Key('studio-board-zoom-in'))),
      );
      await tester.pump(const Duration(milliseconds: 150));
      final zoomInHoverColor = animatedFillFor('studio-board-zoom-in');
      expect(zoomInHoverColor, isNotNull);
      expect(zoomInHoverColor!.a, greaterThan(0));

      await tester.tap(find.byKey(const Key('studio-board-zoom-out')));
      await tester.pump();
      expect(find.text('90%'), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-board-zoom-in')));
      await tester.tap(find.byKey(const Key('studio-board-zoom-in')));
      await tester.pump();
      expect(find.text('110%'), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-board-zoom-reset')));
      await tester.pump();
      expect(find.text('100%'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-board-pan-toggle')));
      await tester.pump();
      expect(
        find.byKey(const Key('studio-board-pan-overlay')),
        findsOneWidget,
      );
      await tester.sendKeyDownEvent(LogicalKeyboardKey.escape);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(
        find.byKey(const Key('studio-board-pan-overlay')),
        findsNothing,
      );

      await tester.tap(find.byKey(const Key('studio-board-search-input')));
      await tester.pump();
      await tester.sendKeyDownEvent(LogicalKeyboardKey.space);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.space);
      await tester.pump();
      expect(
        find.byKey(const Key('studio-board-pan-overlay')),
        findsNothing,
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'CrDetailDialog live-updates subtask transitions, auto-follows running log tab, and enters AI review state',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 950);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      const st1Running = StudioCrSubtaskInfo(
        id: 'st_1',
        changeRequestId: 'cr_live',
        projectId: 'proj_live',
        roleId: 'dev',
        title: 'Build feature',
        promptText: 'Implement',
        status: 'running',
        kind: 'implementation',
        sortOrder: 0,
      );
      const st2Pending = StudioCrSubtaskInfo(
        id: 'st_2',
        changeRequestId: 'cr_live',
        projectId: 'proj_live',
        roleId: 'dev',
        title: 'Wire UI',
        promptText: 'Wire',
        dependsOn: ['st_1'],
        status: 'pending',
        kind: 'implementation',
        sortOrder: 1,
      );
      const crInProgress = StudioChangeRequestInfo(
        id: 'cr_live',
        projectId: 'proj_live',
        issueKey: 'KAN-42',
        title: 'Live transition ticket',
        brief: 'Verify live subtask and review transitions.',
        status: 'in_progress',
        executionMode: 'checkpoint_direct',
        subtasks: [st1Running, st2Pending],
      );

      final client = _MutableCrDetailMockClient(
        StudioChangeRequestDetailInfo(
          changeRequest: crInProgress,
          subtasks: const [st1Running, st2Pending],
          logs: const [
            StudioCrLogEntryInfo(
              timestampMs: 1000,
              level: 'info',
              source: 'dev',
              message: 'Running step 1 work',
              subtaskId: 'st_1',
            ),
          ],
        ),
      );
      final refreshNotifier = ValueNotifier<int>(0);
      addTearDown(refreshNotifier.dispose);
      var changedCalls = 0;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: CrDetailDialog(
              client: client,
              projectId: 'proj_live',
              initialCr: crInProgress,
              columns: StudioBoardColumnInfo.defaultColumns,
              availableAgents: const [(id: 'dev', label: 'Dev')],
              fallbackIssueKey: 'KAN-42',
              refreshListenable: refreshNotifier,
              onShowDiff: (_) async {},
              onApply: (_) async {},
              onStop: (_) async {},
              onContinue: (_, {prompt}) async {},
              onRevert: (_) async => false,
              onRetrySubtask: (_, _, {prompt, freshSession = false}) async =>
                  true,
              onRequestChanges: (_) async {},
              onMoveToColumn: (_, _) async {},
              onChanged: () => changedCalls++,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.ensureVisible(
        find.byKey(const Key('studio-cr-open-logs-cr_live')),
      );
      await tester.tap(find.byKey(const Key('studio-cr-open-logs-cr_live')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-cr-log-tab-subtask-st_1')));
      await tester.pumpAndSettle();
      expect(find.text('Running step 1 work'), findsOneWidget);

      const st1Done = StudioCrSubtaskInfo(
        id: 'st_1',
        changeRequestId: 'cr_live',
        projectId: 'proj_live',
        roleId: 'dev',
        title: 'Build feature',
        promptText: 'Implement',
        status: 'completed',
        kind: 'implementation',
        sortOrder: 0,
      );
      const st2Running = StudioCrSubtaskInfo(
        id: 'st_2',
        changeRequestId: 'cr_live',
        projectId: 'proj_live',
        roleId: 'dev',
        title: 'Wire UI',
        promptText: 'Wire',
        dependsOn: ['st_1'],
        status: 'running',
        kind: 'implementation',
        sortOrder: 1,
      );
      client.detail = const StudioChangeRequestDetailInfo(
        changeRequest: StudioChangeRequestInfo(
          id: 'cr_live',
          projectId: 'proj_live',
          issueKey: 'KAN-42',
          title: 'Live transition ticket',
          brief: 'Verify live subtask and review transitions.',
          status: 'in_progress',
          executionMode: 'checkpoint_direct',
          subtasks: [st1Done, st2Running],
        ),
        subtasks: [st1Done, st2Running],
        logs: [
          StudioCrLogEntryInfo(
            timestampMs: 1000,
            level: 'info',
            source: 'dev',
            message: 'Running step 1 work',
            subtaskId: 'st_1',
          ),
          StudioCrLogEntryInfo(
            timestampMs: 2000,
            level: 'info',
            source: 'scheduler',
            message: "Started next subtask 'Wire UI' (dev)",
          ),
          StudioCrLogEntryInfo(
            timestampMs: 2100,
            level: 'info',
            source: 'dev',
            message: 'Running step 2 work',
            subtaskId: 'st_2',
          ),
        ],
      );
      refreshNotifier.value++;
      await tester.pump(const Duration(milliseconds: 200));
      await tester.pumpAndSettle();

      expect(changedCalls, 1);
      expect(find.text('Running step 2 work'), findsOneWidget);
      expect(find.text('Running step 1 work'), findsNothing);

      const st2Done = StudioCrSubtaskInfo(
        id: 'st_2',
        changeRequestId: 'cr_live',
        projectId: 'proj_live',
        roleId: 'dev',
        title: 'Wire UI',
        promptText: 'Wire',
        dependsOn: ['st_1'],
        status: 'completed',
        kind: 'implementation',
        sortOrder: 1,
      );
      const stReview = StudioCrSubtaskInfo(
        id: 'st_rev',
        changeRequestId: 'cr_live',
        projectId: 'proj_live',
        roleId: 'critic-qa',
        title: 'AI Review (Round 1/2)',
        promptText: 'Review',
        status: 'running',
        kind: 'review',
        sortOrder: 2,
      );
      client.detail = const StudioChangeRequestDetailInfo(
        changeRequest: StudioChangeRequestInfo(
          id: 'cr_live',
          projectId: 'proj_live',
          issueKey: 'KAN-42',
          title: 'Live transition ticket',
          brief: 'Verify live subtask and review transitions.',
          status: 'in_review',
          executionMode: 'checkpoint_direct',
          reviewRound: 1,
          subtasks: [st1Done, st2Done, stReview],
        ),
        subtasks: [st1Done, st2Done, stReview],
        logs: [
          StudioCrLogEntryInfo(
            timestampMs: 3000,
            level: 'info',
            source: 'scheduler',
            message: 'All subtasks completed; moved to In Review',
          ),
          StudioCrLogEntryInfo(
            timestampMs: 3100,
            level: 'info',
            source: 'critic-qa',
            message: 'Inspecting diff',
            subtaskId: 'st_rev',
          ),
        ],
      );
      await tester.tap(find.byTooltip('Close').last);
      await tester.pumpAndSettle();

      refreshNotifier.value++;
      await tester.pump(const Duration(milliseconds: 200));
      await tester.pumpAndSettle();

      expect(changedCalls, 2);
      expect(find.text('In Review'), findsWidgets);
      expect(find.text('AI review running'), findsOneWidget);
      expect(find.textContaining('Inspecting diff'), findsOneWidget);
    },
  );

  testWidgets(
    'AC-16: ReviewDiffView Create CR button calls createChangeRequestFromReview',
    (tester) async {
      final client = _Phase3MockStudioApiClient(
        target: ServerTarget.local(port: 28866),
      );
      String? createdCallbackHit;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SingleChildScrollView(
              child: ReviewDiffView(
                client: client,
                projectId: 'stu_p3',
                onChangeRequestCreated: () => createdCallbackHit = 'yes',
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-review-pin-to-cr-rev_1')));
      await tester.pumpAndSettle();
      expect(client.pinToCrReviewId, 'rev_1');
      expect(createdCallbackHit, 'yes');
      expect(find.textContaining('Created change request'), findsOneWidget);
    },
  );

  testWidgets(
    'Phase 3: StudioChangesView displays Git changes, stages file, and shows diff rows',
    (tester) async {
      final client = _Phase3MockStudioApiClient(
        target: ServerTarget.local(port: 28867),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChangesView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('assets/hero.md'), findsOneWidget);
      await tester.tap(find.text('assets/hero.md'));
      await tester.pumpAndSettle();
      expect(find.text('# Hero updated'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-git-stage-assets/hero.md')));
      await tester.pumpAndSettle();
      expect(client.stagedPath, 'assets/hero.md');
      expect(client.stagedValue, true);
    },
  );

  testWidgets(
    'AC-17: StudioModeView renders Split Desk >= 900px and single pane < 900px',
    (tester) async {
      final tmp = Directory.systemTemp.createTempSync('meerai_ac17_');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final paths = MeeraiPaths(
        configDir: '${tmp.path}/config/meerai',
        dataDir: '${tmp.path}/data/meerai',
      );
      final api = FakeDaemonApiClient()
        ..health = const HealthInfo(
          status: 'ok',
          port: 28868,
          exposure: 'local_only',
          hubEnabled: true,
          studioEnabled: true,
        )
        ..statusResult = const DaemonStatusFetchResult.ok(
          DaemonStatusInfo(
            version: '0.4.1',
            pid: 4243,
            port: 28868,
            exposure: 'local_only',
            bindAddr: '127.0.0.1:28868',
            publicOrigins: [],
            authMode: 'none',
            cloudflareAccessEnabled: false,
            hubEnabled: true,
            studioEnabled: true,
            startedAtMs: 1000,
          ),
        );
      final lockReader = FakeDaemonLockReader()
        ..nextLock = const DaemonLockInfo(
          pid: 4243,
          port: 28868,
          startedAtMs: 1000,
        );
      final daemon = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: FakeSecretStore(),
        lockReader: lockReader,
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await tester.runAsync(() => daemon.initialize());
      final chrome = ShellChromeState();
      final client = _SearchMockStudioApiClient(
        target: ServerTarget.local(port: 28868),
      );
      addTearDown(() {
        client.dispose();
        daemon.dispose();
        chrome.dispose();
      });

      tester.view.physicalSize = const Size(1400, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioModeView(
              daemonController: daemon,
              chrome: chrome,
              clientFactory: (_) => client,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-nav-board')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-split-desk')), findsNothing);
      expect(find.byType(StudioChatView), findsNothing);

      await tester.tap(find.byKey(const Key('studio-split-desk-toggle')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-split-desk')), findsNothing);
      expect(find.byKey(const Key('studio-right-drawer')), findsOneWidget);
      expect(find.byKey(const Key('studio-drawer-tab-chat')), findsOneWidget);
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-right-drawer')),
          matching: find.byType(StudioChatView),
        ),
        findsOneWidget,
      );
      expect(find.byKey(const Key('studio-chat-side-toggle')), findsNothing);
      final boardDx = tester.getTopLeft(find.byType(StudioBoardView)).dx;
      final chatDx = tester.getTopLeft(find.byType(StudioChatView)).dx;
      expect(boardDx, lessThan(chatDx));

      await tester.tap(find.byKey(const Key('studio-drawer-tab-review')));
      await tester.pumpAndSettle();
      expect(find.byType(StudioChatView), findsNothing);
      expect(find.byType(StudioReviewDrawerTab), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-split-desk-toggle')));
      await tester.pumpAndSettle();
      expect(find.byType(StudioChatView), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-split-desk-toggle')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-right-drawer')), findsNothing);

      await tester.tap(find.byKey(const Key('studio-split-desk-toggle')));
      await tester.pumpAndSettle();
      expect(find.byType(StudioChatView), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-nav-threads')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-drawer-tab-chat')), findsNothing);
      expect(find.byType(StudioChatView), findsOneWidget);
    },
  );

  testWidgets(
    'AC-18: IdeaOnboardingView creates project, drafts constitution, and creates starter milestones',
    (tester) async {
      final client = _Phase4OnboardingMockClient(
        target: ServerTarget.local(port: 28869),
      );
      StudioProjectInfo? createdProject;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: IdeaOnboardingView(
              client: client,
              onProjectCreated: (p) async => createdProject = p,
              onOpenExistingFolder: () {},
              onBrowseTemplates: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.enterText(
        find.byKey(const Key('studio-idea-pitch-input')),
        'A cozy 3D tower defense builder',
      );
      await tester.ensureVisible(
        find.byKey(const Key('studio-idea-create-btn')),
      );
      await tester.tap(find.byKey(const Key('studio-idea-create-btn')));
      await tester.pumpAndSettle();
      expect(createdProject, isNull);
      expect(find.text('Project name is required.'), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('studio-idea-name-input')),
        'Cozy Defense',
      );
      await tester.ensureVisible(
        find.byKey(const Key('studio-idea-create-btn')),
      );
      await tester.tap(find.byKey(const Key('studio-idea-create-btn')));
      await tester.pumpAndSettle();

      expect(createdProject, isNotNull);
      expect(client.constitutionDrafted, isTrue);
      expect(client.milestonesCreated, 2);
    },
  );

  testWidgets(
    'AC-20: StudioProjectSettingsModal renders all 8 sections cleanly',
    (tester) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final client = _Phase4OnboardingMockClient(
        target: ServerTarget.local(port: 28870),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioProjectSettingsModal(
              client: client,
              project: _Phase4OnboardingMockClient._project,
              onRenameProject: (_) async => null,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-settings-search')), findsOneWidget);
      expect(find.text('PROJECT'), findsOneWidget);
      expect(find.text('CAPABILITIES'), findsOneWidget);
      expect(find.text('GOVERNANCE'), findsOneWidget);
      expect(find.text('Constitution & Manifest'), findsOneWidget);
      expect(
        find.byKey(const Key('studio-settings-project-name-input')),
        findsOneWidget,
      );
      for (final section in StudioSettingsSection.values) {
        final tab = find.byKey(Key('studio-settings-tab-${section.name}'));
        expect(tab, findsOneWidget);
        await tester.tap(tab);
        await tester.pumpAndSettle();
        if (section == StudioSettingsSection.models) {
          expect(
            find.byKey(const Key('studio-settings-save-routing-btn')),
            findsOneWidget,
          );
          expect(find.byType(SettingsFooterBar), findsOneWidget);
        }
        if (section == StudioSettingsSection.instructions) {
          expect(
            find.byKey(const Key('studio-settings-save-instructions-btn')),
            findsOneWidget,
          );
        }
        if (section == StudioSettingsSection.environment) {
          expect(
            find.byKey(const Key('studio-network-save-btn')),
            findsOneWidget,
          );
          expect(
            find.byKey(const Key('studio-binary-install-bun')),
            findsOneWidget,
          );
        }
        if (section == StudioSettingsSection.governance) {
          expect(
            find.byKey(const Key('studio-settings-save-budget-btn')),
            findsOneWidget,
          );
        }
      }
      await tester.tap(find.byKey(const Key('studio-settings-tab-team')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-settings-project-name-input')),
        findsNothing,
      );
      await tester.tap(find.byKey(const Key('studio-settings-add-role-btn')));
      await tester.pumpAndSettle();
      expect(find.byType(FormDialog), findsOneWidget);
      expect(find.byType(AlertDialog), findsNothing);
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-settings-tab-mcpTools')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-settings-add-tool-btn')));
      await tester.pumpAndSettle();
      expect(find.byType(FormDialog), findsOneWidget);
      expect(find.byType(AlertDialog), findsNothing);
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
    },
  );

  testWidgets(
    'StudioProjectSettingsModal saves network allowlist and installs binary',
    (tester) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      final client = _Phase4OnboardingMockClient(
        target: ServerTarget.local(port: 28872),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioProjectSettingsModal(
              client: client,
              project: _Phase4OnboardingMockClient._project,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-settings-tab-environment')));
      await tester.pumpAndSettle();

      await tester.tap(find.text('+ npm'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-network-save-btn')));
      await tester.pumpAndSettle();

      expect(client.networkPolicy.mode, 'allowlist');
      expect(client.networkPolicy.allowlist, [r'^registry\.npmjs\.org$']);

      final installBtn = find.byKey(const Key('studio-binary-install-bun'));
      await tester.ensureVisible(installBtn);
      await tester.pumpAndSettle();
      await tester.tap(installBtn);
      await tester.pumpAndSettle();

      expect(client.installedBinaryIds, contains('bun'));
      expect(
        find.byKey(const Key('studio-binary-remove-bun')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('studio-binary-remove-bun')));
      await tester.pumpAndSettle();
      expect(find.text('Remove Bun?'), findsOneWidget);
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-binary-remove-bun')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'Quick Orchestrate aligns Select, TextField, and Run button at field height',
    (tester) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkerJobsView(
              client: null,
              project: _Phase4OnboardingMockClient._project,
              showLaunchpad: false,
              showJobs: false,
              initialWorkers: const [
                StudioWorkerInfo(
                  projectId: 'proj_1',
                  roleId: 'director',
                  label: 'Director',
                  disciplineGroup: 'shared',
                  summary: 'Lead director',
                  toolProfile: 'creative',
                  approvalMode: 'ask',
                  mcpServers: [],
                  spentUsd: 0,
                ),
              ],
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final workerH = tester
          .getSize(find.byKey(const Key('studio-quick-dispatch-worker')))
          .height;
      final kindH = tester
          .getSize(find.byKey(const Key('studio-quick-dispatch-kind')))
          .height;
      final promptH = tester
          .getSize(find.byKey(const Key('studio-quick-dispatch-prompt')))
          .height;
      final runH = tester
          .getSize(find.byKey(const Key('studio-quick-dispatch-btn')))
          .height;

      expect(workerH, AppControlSize.field);
      expect(kindH, AppControlSize.field);
      expect(promptH, AppControlSize.field);
      expect(runH, AppControlSize.field);
    },
  );

  testWidgets(
    'CrDetailDialog right-aligns Stop and Apply in running banner',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 950);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      const cr = StudioChangeRequestInfo(
        id: 'cr_run',
        projectId: 'proj_1',
        issueKey: 'KAN-9',
        title: 'Running banner alignment',
        brief: 'Verify Stop and Apply sit flush right.',
        status: 'in_progress',
        executionMode: 'git_worktree',
      );
      final client = _StaticCrDetailMockClient(cr);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: CrDetailDialog(
              client: client,
              projectId: 'proj_1',
              initialCr: cr,
              columns: StudioBoardColumnInfo.defaultColumns,
              availableAgents: const [(id: 'coder', label: 'Coder')],
              fallbackIssueKey: 'KAN-9',
              onShowDiff: (_) async {},
              onApply: (_) async {},
              onStop: (_) async {},
              onContinue: (_, {prompt}) async {},
              onRevert: (_) async => false,
              onRetrySubtask: (_, _, {prompt, freshSession = false}) async =>
                  true,
              onRequestChanges: (_) async {},
              onMoveToColumn: (_, _) async {},
              onChanged: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final bannerRect = tester.getRect(
        find.byKey(const Key('studio-cr-mission-banner-cr_run')),
      );
      final stopRect = tester.getRect(
        find.byKey(const Key('studio-cr-detail-stop-cr_run')),
      );
      final applyRect = tester.getRect(
        find.descendant(
          of: find.byKey(const Key('studio-cr-mission-banner-cr_run')),
          matching: find.text('Apply'),
        ),
      );
      expect(stopRect.right, lessThan(applyRect.left));
      expect(bannerRect.right - applyRect.right, lessThan(40.0));
    },
  );

  testWidgets(
    'NetworkPolicyEditor toggles presets and enables all trusted URLs',
    (tester) async {
      final ctrl = TextEditingController();
      addTearDown(ctrl.dispose);
      var mode = 'deny';

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StatefulBuilder(
              builder: (context, setState) => SingleChildScrollView(
                child: NetworkPolicyEditor(
                  mode: mode,
                  allowlistController: ctrl,
                  onModeChanged: (next) => setState(() => mode = next),
                  onAllowlistChanged: () => setState(() {}),
                  onSave: () {},
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('network-preset-pypi')));
      await tester.pumpAndSettle();
      expect(mode, 'allowlist');
      expect(ctrl.text, contains(r'^pypi\.org$'));
      expect(ctrl.text, contains(r'^files\.pythonhosted\.org$'));
      expect(
        find.descendant(
          of: find.byKey(const Key('network-preset-pypi')),
          matching: find.byIcon(Icons.check),
        ),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('network-preset-pypi')));
      await tester.pumpAndSettle();
      expect(ctrl.text.trim(), isEmpty);

      await tester.tap(find.text('Enable all'));
      await tester.pumpAndSettle();
      final lines = parseNetworkAllowlistText(ctrl.text);
      for (final pattern in defaultTrustedNetworkAllowlist) {
        expect(lines, contains(pattern));
      }
    },
  );

  testWidgets(
    'StudioModeView shows dismissible paused ticket banner without auto-starting and supports Continue or Board',
    (tester) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final tmp = await tester.runAsync(
        () => Directory.systemTemp.createTemp('meerai-studio-paused-'),
      );
      addTearDown(() async {
        if (tmp != null && await tmp.exists()) {
          await tester.runAsync(() => tmp.delete(recursive: true));
        }
      });

      final paths = MeeraiPaths(
        configDir: '${tmp!.path}/config/meerai',
        dataDir: '${tmp.path}/data/meerai',
      );
      final api = FakeDaemonApiClient()
        ..health = const HealthInfo(
          status: 'ok',
          port: 28860,
          exposure: 'local_only',
          hubEnabled: true,
          studioEnabled: true,
        )
        ..statusResult = const DaemonStatusFetchResult.ok(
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
      final lockReader = FakeDaemonLockReader()
        ..nextLock = const DaemonLockInfo(
          pid: 4242,
          port: 28860,
          startedAtMs: 1000,
        );
      final daemon = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: FakeSecretStore(),
        lockReader: lockReader,
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await tester.runAsync(() => daemon.initialize());
      addTearDown(daemon.dispose);
      final chrome = ShellChromeState();
      final client = _PausedBannerStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioModeView(
              daemonController: daemon,
              chrome: chrome,
              clientFactory: (_) => client,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final banner = find.byKey(const Key('studio-paused-tickets-banner'));
      expect(banner, findsOneWidget);
      expect(find.textContaining('KAN-7'), findsOneWidget);
      expect(client.continuedCrIds, isEmpty);

      await tester.tap(find.byKey(const Key('studio-paused-open-board')));
      await tester.pumpAndSettle();
      expect(find.text('Paused'), findsOneWidget);
      expect(banner, findsOneWidget);

      await tester.tap(
        find.descendant(of: banner, matching: find.byTooltip('Dismiss')),
      );
      await tester.pumpAndSettle();
      expect(banner, findsNothing);
      expect(client.continuedCrIds, isEmpty);
      expect(find.text('Paused'), findsOneWidget);

      final client2 = _PausedBannerStudioApiClient(
        target: ServerTarget.local(port: 28861),
      );
      await tester.pumpWidget(
        MaterialApp(
          key: const ValueKey('continue-case'),
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioModeView(
              daemonController: daemon,
              chrome: ShellChromeState(),
              clientFactory: (_) => client2,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(banner, findsOneWidget);
      await tester.tap(
        find.byKey(const Key('studio-paused-continue-cr_paused')),
      );
      await tester.pumpAndSettle();

      expect(client2.continuedCrIds, ['cr_paused']);
      expect(banner, findsNothing);
    },
  );

  testWidgets(
    'StudioReviewDrawerTab displays and approves pending permission requests',
    (tester) async {
      final client = _Phase4OnboardingMockClient(
        target: ServerTarget.local(port: 28873),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioReviewDrawerTab(
              client: client,
              projectId: _Phase4OnboardingMockClient._project.id,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.byKey(const Key('studio-needs-review-perm-sperm_1')),
        findsOneWidget,
      );
      await tester.tap(
        find.byKey(const Key('studio-needs-review-perm-approve-sperm_1')),
      );
      await tester.pumpAndSettle();

      expect(client.decidedPermissionIds, contains('sperm_1:true'));
      expect(
        find.byKey(const Key('studio-needs-review-perm-sperm_1')),
        findsNothing,
      );
      expect(find.text('All caught up'), findsOneWidget);
    },
  );

  testWidgets(
    'StudioChatView uses per-thread restoreKey and scrolls unopened thread to bottom',
    (tester) async {
      final client = _MultiThreadScrollMockClient(
        target: ServerTarget.local(port: 28871),
      );
      addTearDown(client.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 720,
              height: 520,
              child: StudioChatView(
                client: client,
                project: _MultiThreadScrollMockClient._project,
                initialThreads: const [
                  StudioThreadInfo(
                    id: 'thr_a',
                    projectId: 'stu_scroll',
                    kind: 'director',
                    roleId: 'director',
                    title: 'Thread A',
                    sessionId: 'sess_a',
                    status: 'idle',
                    createdAtMs: 1,
                    updatedAtMs: 1,
                  ),
                  StudioThreadInfo(
                    id: 'thr_b',
                    projectId: 'stu_scroll',
                    kind: 'director',
                    roleId: 'director',
                    title: 'Thread B',
                    sessionId: 'sess_b',
                    status: 'idle',
                    createdAtMs: 2,
                    updatedAtMs: 2,
                  ),
                ],
                initialState: _MultiThreadScrollMockClient._stateFor(
                  'sess_a',
                  'A',
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final initialView = tester.widget<ChatScrollView>(
        find.byType(ChatScrollView),
      );
      expect(initialView.restoreKey, 'studio-chat:stu_scroll:thr_a');
      expect(
        initialView.scrollController.offset,
        closeTo(initialView.scrollController.position.maxScrollExtent, 1.0),
      );

      initialView.scrollController.jumpTo(100);
      await tester.pumpAndSettle();
      expect(initialView.scrollController.offset, closeTo(100, 1.0));

      await tester.tap(find.byKey(const Key('studio-thread-chip-thr_b')));
      await tester.pumpAndSettle();

      final nextView = tester.widget<ChatScrollView>(
        find.byType(ChatScrollView),
      );
      expect(nextView.restoreKey, 'studio-chat:stu_scroll:thr_b');
      expect(
        nextView.scrollController.offset,
        closeTo(nextView.scrollController.position.maxScrollExtent, 1.0),
      );

      await tester.tap(find.byKey(const Key('studio-thread-chip-thr_a')));
      await tester.pumpAndSettle();

      final backView = tester.widget<ChatScrollView>(
        find.byType(ChatScrollView),
      );
      expect(backView.restoreKey, 'studio-chat:stu_scroll:thr_a');
      expect(backView.scrollController.offset, closeTo(100, 1.0));
    },
  );

  testWidgets(
    'Studio sidebars match Hub conventions without duplicated CTAs or Studio Lab wrapper',
    (tester) async {
      final tmp = Directory.systemTemp.createTempSync('meerai_sidebar_');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final paths = MeeraiPaths(
        configDir: '${tmp.path}/config/meerai',
        dataDir: '${tmp.path}/data/meerai',
      );
      final api = FakeDaemonApiClient()
        ..health = const HealthInfo(
          status: 'ok',
          port: 28872,
          exposure: 'local_only',
          hubEnabled: true,
          studioEnabled: true,
        )
        ..statusResult = const DaemonStatusFetchResult.ok(
          DaemonStatusInfo(
            version: '0.4.1',
            pid: 4244,
            port: 28872,
            exposure: 'local_only',
            bindAddr: '127.0.0.1:28872',
            publicOrigins: [],
            authMode: 'none',
            cloudflareAccessEnabled: false,
            hubEnabled: true,
            studioEnabled: true,
            startedAtMs: 1000,
          ),
        );
      final lockReader = FakeDaemonLockReader()
        ..nextLock = const DaemonLockInfo(
          pid: 4244,
          port: 28872,
          startedAtMs: 1000,
        );
      final daemon = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: FakeSecretStore(),
        lockReader: lockReader,
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await tester.runAsync(() => daemon.initialize());
      final chrome = ShellChromeState();
      chrome.toggleStudioRightRail(open: true);
      final client = _SidebarTestStudioApiClient(
        target: ServerTarget.local(port: 28872),
      );
      addTearDown(() {
        client.dispose();
        daemon.dispose();
        chrome.dispose();
      });

      tester.view.physicalSize = const Size(1440, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioModeView(
              daemonController: daemon,
              chrome: chrome,
              clientFactory: (_) => client,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-nav-threads')), findsOneWidget);
      expect(find.byKey(const Key('studio-nav-board')), findsOneWidget);
      expect(find.byKey(const Key('studio-nav-changes')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-drawer-launcher-search')),
        findsOneWidget,
      );
      expect(find.text('Git Changes'), findsOneWidget);
      expect(find.byKey(const Key('studio-chat-thread-bar')), findsNothing);
      expect(find.byKey(const Key('studio-chat-reset-btn')), findsNothing);
      expect(find.byKey(const Key('studio-new-session-chat')), findsOneWidget);
      expect(find.byKey(const Key('studio-new-session-board')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-new-session-changes')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-project-settings-btn')),
        findsOneWidget,
      );
      final projectsHeaderDy = tester.getTopLeft(find.text('Projects')).dy;
      expect(
        tester.getTopLeft(find.byKey(const Key('studio-nav-threads'))).dy,
        greaterThan(projectsHeaderDy),
      );
      expect(
        tester.getTopLeft(find.byKey(const Key('studio-nav-board'))).dy,
        greaterThan(projectsHeaderDy),
      );
      expect(find.byKey(const Key('studio-nav-library')), findsNothing);
      expect(find.byKey(const Key('studio-lab-toggle')), findsNothing);
      expect(find.text('STUDIO LAB'), findsNothing);
      expect(find.text('WORKSPACE'), findsNothing);

      expect(find.byKey(const Key('studio-explorer-tab-files')), findsOneWidget);
      expect(find.byKey(const Key('studio-explorer-tab-assets')), findsOneWidget);
      expect(find.byKey(const Key('studio-explorer-tab-tools')), findsNothing);
      await tester.tap(find.byKey(const Key('studio-workbenches-menu')));
      await tester.pumpAndSettle();
      expect(find.text('Review Pins'), findsOneWidget);
      expect(find.text('Checkpoints'), findsOneWidget);
      expect(find.text('Exports'), findsOneWidget);
      expect(find.text('Prompt Arena'), findsOneWidget);
      await tester.tapAt(const Offset(10, 10));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-rail-chat')), findsNothing);
      expect(find.byKey(const Key('studio-rail-board')), findsNothing);
      expect(find.byKey(const Key('studio-rail-files')), findsNothing);

      expect(find.byKey(const Key('studio-right-drawer')), findsOneWidget);
      expect(find.byKey(const Key('studio-drawer-tab-bar')), findsOneWidget);
      expect(find.byKey(const Key('studio-drawer-tab-review')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-drawer-tab-workers')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-drawer-tab-runs')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-drawer-tab-project')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-drawer-tab-terminal')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-drawer-launcher-search')),
        findsOneWidget,
      );
      expect(find.text('All caught up'), findsNothing);

      expect(find.byKey(const Key('studio-open-folder-btn')), findsOneWidget);
      expect(find.byKey(const Key('studio-copy-path-btn')), findsOneWidget);
      expect(find.byKey(const Key('studio-reindex-btn')), findsOneWidget);
      final leftRailFinder = find.byKey(const Key('studio-left-rail'));
      if (leftRailFinder.evaluate().isNotEmpty) {
        expect(
          find.descendant(
            of: leftRailFinder,
            matching: find.byKey(const Key('studio-open-folder-btn')),
          ),
          findsOneWidget,
        );
      }

      await tester.tap(find.byKey(const Key('studio-drawer-tab-review')));
      await tester.pumpAndSettle();
      expect(find.text('All caught up'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-drawer-new-tab')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-drawer-launcher-search')), findsOneWidget);
      expect(find.text('New Tab'), findsNothing);
      expect(find.textContaining('ACTIVE MODULES'), findsNothing);
      expect(
        find.text('Project summary, default model, and module toggles.'),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-launcher-open-settings')),
        findsOneWidget,
      );
      await tester.enterText(
        find.byKey(const Key('studio-drawer-launcher-search')),
        'workers',
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-launcher-open-workers')), findsOneWidget);
      expect(find.byKey(const Key('studio-launcher-open-project')), findsNothing);
      await tester.enterText(
        find.byKey(const Key('studio-drawer-launcher-search')),
        '',
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-drawer-tab-project')));
      await tester.pumpAndSettle();
      expect(find.text('Details'), findsOneWidget);
      expect(find.text('Default model'), findsOneWidget);
      expect(find.textContaining('Modules ('), findsOneWidget);
      expect(
        find.byKey(const Key('studio-project-tab-open-settings')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('studio-right-drawer-close')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-right-drawer')), findsNothing);

      await tester.tap(find.byKey(const Key('studio-chat-workers-toggle')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-right-drawer')), findsOneWidget);
      await tester.tap(find.byKey(const Key('studio-chat-workers-toggle')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-right-drawer')), findsNothing);
    },
  );

  testWidgets(
    'StudioChatView scopes multiple sessions separately across Chat, Board, and Changes',
    (tester) async {
      final client = _ScopedThreadsMockStudioApiClient(
        target: ServerTarget.local(port: 28873),
      );
      addTearDown(client.dispose);
      const project = StudioProjectInfo(
        id: 'stu_scoped',
        rootPath: '/tmp/scoped',
        name: 'Scoped Proj',
        studioKind: 'game',
        modules: ['game'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              surfaceScope: 'board',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-thread-chip-t_board')), findsOneWidget);
      expect(find.byKey(const Key('studio-thread-chip-t_chat')), findsNothing);
      expect(find.byKey(const Key('studio-thread-chip-t_changes')), findsNothing);

      await tester.tap(find.byKey(const Key('studio-thread-new-btn')));
      await tester.pumpAndSettle();
      expect(client.lastCreatedTitle, 'Board · New session');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              surfaceScope: 'changes',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-thread-chip-t_changes')), findsOneWidget);
      expect(find.byKey(const Key('studio-thread-chip-t_board')), findsNothing);
      expect(find.byKey(const Key('studio-thread-chip-t_chat')), findsNothing);
    },
  );

  testWidgets(
    'Studio sidebar aligns + and x icons, defaults to New session, and compacts on delete',
    (tester) async {
      final tmp = Directory.systemTemp.createTempSync('meerai_sb_align_');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final paths = MeeraiPaths(
        configDir: '${tmp.path}/config/meerai',
        dataDir: '${tmp.path}/data/meerai',
      );
      final api = FakeDaemonApiClient()
        ..health = const HealthInfo(
          status: 'ok',
          port: 28879,
          exposure: 'local_only',
          hubEnabled: true,
          studioEnabled: true,
        )
        ..statusResult = const DaemonStatusFetchResult.ok(
          DaemonStatusInfo(
            version: '0.4.1',
            pid: 4255,
            port: 28879,
            exposure: 'local_only',
            bindAddr: '127.0.0.1:28879',
            publicOrigins: [],
            authMode: 'none',
            cloudflareAccessEnabled: false,
            hubEnabled: true,
            studioEnabled: true,
            startedAtMs: 1000,
          ),
        );
      final lockReader = FakeDaemonLockReader()
        ..nextLock = const DaemonLockInfo(
          pid: 4255,
          port: 28879,
          startedAtMs: 1000,
        );
      final daemon = DaemonController(
        paths: paths,
        apiClient: api,
        secretStore: FakeSecretStore(),
        lockReader: lockReader,
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await tester.runAsync(() => daemon.initialize());
      final chrome = ShellChromeState();
      final client = _SidebarCompactMockClient(
        target: ServerTarget.local(port: 28879),
      );
      addTearDown(() {
        client.dispose();
        daemon.dispose();
        chrome.dispose();
      });

      tester.view.physicalSize = const Size(1440, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioModeView(
              daemonController: daemon,
              chrome: chrome,
              clientFactory: (_) => client,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-new-session-board')));
      await tester.pumpAndSettle();
      expect(client.lastCreatedTitle, 'Board · New session');

      final boardPlusCenter = tester.getCenter(
        find.byKey(const Key('studio-new-session-board')),
      );
      final projectsPlusCenter = tester.getCenter(
        find.byKey(const Key('studio-add-project-menu')),
      );
      final createdThreadId = client.lastCreatedId!;
      final threadDeleteCenter = tester.getCenter(
        find.byKey(Key('studio-sidebar-thread-delete-$createdThreadId')),
      );
      expect((boardPlusCenter.dx - projectsPlusCenter.dx).abs(), lessThanOrEqualTo(1.0));
      expect((boardPlusCenter.dx - threadDeleteCenter.dx).abs(), lessThanOrEqualTo(1.0));

      final boardTitleRect = tester.getRect(find.descendant(
        of: find.byKey(const Key('studio-nav-board')),
        matching: find.text('Board'),
      ));
      final threadTitleRect = tester.getRect(find.descendant(
        of: find.byKey(Key('studio-sidebar-thread-$createdThreadId')),
        matching: find.text('New session'),
      ));
      expect((boardTitleRect.left - threadTitleRect.left).abs(), lessThanOrEqualTo(1.0));

      await tester.tap(
        find.byKey(Key('studio-sidebar-thread-delete-$createdThreadId')),
      );
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-confirm-compact-replace-session-btn')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-confirm-delete-session-btn')),
        findsOneWidget,
      );

      await tester.tap(
        find.byKey(const Key('studio-confirm-compact-replace-session-btn')),
      );
      await tester.pumpAndSettle();

      expect(client.lastCompactReplacedThreadId, createdThreadId);
      expect(
        find.byKey(Key('studio-sidebar-thread-$createdThreadId')),
        findsNothing,
      );
      expect(
        find.byKey(const Key('studio-sidebar-thread-t_compacted')),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'StudioProjectSettingsModal Constitution editor fills modal height',
    (tester) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      const project = StudioProjectInfo(
        id: 'stu_modal',
        rootPath: '/tmp/modal-proj',
        name: 'Modal Proj',
        studioKind: 'game',
        modules: ['game'],
        createdAtMs: 1,
        updatedAtMs: 1,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: const Scaffold(
            body: StudioProjectSettingsModal(
              client: null,
              project: project,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final editorBox = tester.renderObject<RenderBox>(
        find.byType(ConstitutionView),
      );
      expect(editorBox.size.height, greaterThan(540));
    },
  );

  testWidgets(
    'StudioChatView queues prompt on Enter while running and preserves drafts across scopes',
    (tester) async {
      final store = ComposerDraftStore();
      const project = StudioProjectInfo(
        id: 'stu_q',
        name: 'Queue Proj',
        studioKind: 'game',
        modules: ['game'],
        rootPath: '/tmp/stu_q',
        createdAtMs: 1,
        updatedAtMs: 1,
      );
      const runningState = StudioChatStateInfo(
        projectId: 'stu_q',
        roleId: 'director',
        roleLabel: 'Director',
        provider: 'openai',
        model: 'gpt-5',
        status: 'running',
        entries: [],
        pendingApprovals: [],
        pendingQuestions: [],
      );
      final client = _SearchMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              surfaceScope: 'chat',
              initialState: runningState,
              draftStore: store,
            ),
          ),
        ),
      );
      await tester.pump();

      await tester.enterText(
        find.byKey(const Key('studio-chat-input')),
        'queued follow up',
      );
      await tester.pump();
      expect(store.valueFor('studio:stu_q:chat:new').text, 'queued follow up');

      await tester.tap(find.byKey(const Key('studio-chat-send-btn')));
      await tester.pump();
      expect(find.byKey(const Key('composer-queued-panel')), findsOneWidget);
      expect(find.text('queued follow up'), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('studio-chat-input')),
        'unsent chat draft',
      );
      await tester.pump();

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              surfaceScope: 'board',
              initialState: runningState,
              draftStore: store,
            ),
          ),
        ),
      );
      await tester.pump();
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('studio-chat-input')))
            .controller
            ?.text,
        '',
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioChatView(
              client: client,
              project: project,
              surfaceScope: 'chat',
              initialState: runningState,
              draftStore: store,
            ),
          ),
        ),
      );
      await tester.pump();
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('studio-chat-input')))
            .controller
            ?.text,
        'unsent chat draft',
      );

      await tester.tap(find.byKey(const Key('composer-queued-edit-0')));
      await tester.pump();
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('studio-chat-input')))
            .controller
            ?.text,
        'queued follow up',
      );
      expect(find.byKey(const Key('composer-queued-panel')), findsNothing);
    },
  );

  testWidgets('StudioBoardView routes planning button to Product Manager', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: StudioBoardView(
            client: _SearchMockStudioApiClient(
              target: ServerTarget.local(port: 28860),
            ),
            projectId: 'stu_s',
            onRequestAiEdit: (prompt, {roleId, contextLabel}) {},
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.text('Plan with Product Manager'), findsOneWidget);
    await tester.tap(find.byKey(const Key('studio-plan-crs-ai-btn')));
    await tester.pumpAndSettle();
    expect(find.text('Plan Board with Product Manager'), findsOneWidget);
  });

  testWidgets('StudioLeftRail exposes Rename project menu item', (tester) async {
    StudioProjectInfo? renamedTarget;
    final ctrl = StudioController(
      client: _SearchMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      ),
    );
    addTearDown(ctrl.dispose);
    const project = StudioProjectInfo(
      id: 'stu_s',
      name: 'Alpha Studio',
      studioKind: 'game',
      modules: ['game'],
      rootPath: '/tmp/alpha',
      createdAtMs: 1,
      updatedAtMs: 1,
    );
    ctrl.projects = [project];
    ctrl.activeProjectId = project.id;
    final searchCtrl = TextEditingController();
    addTearDown(searchCtrl.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: SizedBox(
            width: 260,
            height: 600,
            child: StudioLeftRail(
              controller: ctrl,
              project: project,
              assetSearchController: searchCtrl,
              explorerTab: 0,
              onExplorerTabChanged: (_) {},
              threadsForScope: (_) => const [],
              activeThreadByScope: const {},
              chatSidebarOpen: false,
              onNewProject: () {},
              onOpenExistingProject: () {},
              onRevealFolder: (_) {},
              onRenameProject: (p) => renamedTarget = p,
              onConfirmRemoveProject: (_) {},
              onCreateSession: (_) {},
              onSelectSession: (_, _) {},
              onDeleteSession: (_, _) {},
              onOpenProjectSettings: () {},
              categoryIconFor: (_) => Icons.extension_outlined,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(
      find.descendant(
        of: find.byKey(const Key('studio-project-stu_s')),
        matching: find.byIcon(Icons.more_horiz),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('studio-project-rename-stu_s')));
    await tester.pumpAndSettle();
    expect(renamedTarget?.id, 'stu_s');
  });

  testWidgets(
    'StudioLeftRail matches Agent session display with relative time, menu, trash, working dots, and overflow',
    (tester) async {
      final threeHoursAgo = DateTime.now()
          .subtract(const Duration(hours: 3))
          .millisecondsSinceEpoch;
      final client = _SidebarAgentStyleMockClient(
        target: ServerTarget.local(port: 28860),
        updatedAtMs: threeHoursAgo,
      );
      final searchCtrl = TextEditingController();
      addTearDown(() {
        searchCtrl.dispose();
        client.dispose();
      });

      final ctrl = StudioController(client: client);
      addTearDown(ctrl.dispose);
      ctrl.projects = [_SidebarAgentStyleMockClient._project];
      ctrl.activeProjectId = _SidebarAgentStyleMockClient._project.id;

      StudioThreadInfo? compactedTarget;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 280,
              height: 800,
              child: StudioLeftRail(
                controller: ctrl,
                project: _SidebarAgentStyleMockClient._project,
                assetSearchController: searchCtrl,
                explorerTab: 0,
                onExplorerTabChanged: (_) {},
                threadsForScope: (scope) =>
                    scope == 'chat' ? client.threads : const [],
                activeThreadByScope: const {'chat': 't_1'},
                chatSidebarOpen: false,
                onNewProject: () {},
                onOpenExistingProject: () {},
                onRevealFolder: (_) {},
                onRenameProject: (_) {},
                onConfirmRemoveProject: (_) {},
                onCreateSession: (_) {},
                onSelectSession: (_, _) {},
                onDeleteSession: (_, _) {},
                onCompactSession: (_, thread) => compactedTarget = thread,
                onOpenProjectSettings: () {},
                categoryIconFor: (_) => Icons.extension_outlined,
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(
        find.descendant(
          of: find.byKey(const Key('studio-sidebar-thread-t_1')),
          matching: find.byIcon(Icons.more_horiz),
        ),
        findsOneWidget,
      );

      final chatGroup = find.byKey(const Key('studio-nav-threads'));
      final chatAdd = find.byKey(const Key('studio-new-session-chat'));
      expect(tester.widget<RailRow>(chatGroup).selected, isFalse);
      expect(
        tester
            .widget<RailRow>(find.byKey(const Key('studio-sidebar-thread-t_1')))
            .selected,
        isTrue,
      );
      expect(
        tester
            .widget<AnimatedOpacity>(
              find
                  .ancestor(
                    of: chatAdd,
                    matching: find.byType(AnimatedOpacity),
                  )
                  .first,
            )
            .opacity,
        0.0,
      );
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      addTearDown(mouse.removePointer);
      await mouse.addPointer(location: Offset.zero);
      await mouse.moveTo(tester.getCenter(chatGroup));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(
        tester
            .widget<AnimatedOpacity>(
              find
                  .ancestor(
                    of: chatAdd,
                    matching: find.byType(AnimatedOpacity),
                  )
                  .first,
            )
            .opacity,
        1.0,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-sidebar-thread-t_1')),
          matching: find.byIcon(Icons.delete_outline),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-sidebar-thread-t_1')),
          matching: find.byIcon(Icons.close),
        ),
        findsNothing,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-sidebar-thread-t_2')),
          matching: find.text('3h'),
        ),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-sidebar-thread-loading-t_3')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('studio-sidebar-thread-t_6')), findsNothing);
      expect(find.byKey(const Key('studio-show-more-chat')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-sidebar-thread-menu-t_1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      await tester.tap(find.text('View summary…'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('session-summary-dialog')), findsOneWidget);
      expect(find.text('Studio session'), findsOneWidget);
      await tester.tap(find.byKey(const Key('session-summary-close-btn')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('session-summary-dialog')), findsNothing);

      await tester.tap(find.byKey(const Key('studio-sidebar-thread-menu-t_1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      await tester.tap(find.text('Compact & new session…'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(compactedTarget?.id, 't_1');

      await tester.tap(find.byKey(const Key('studio-show-more-chat')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('studio-sidebar-thread-t_6')), findsOneWidget);
    },
  );

  test(
    'studio thread scope uses Git Changes prefix and keeps legacy compatibility',
    () {
      expect(studioScopePrefix('changes'), 'Git Changes · ');

      const gitChanges = StudioThreadInfo(
        id: 't_git',
        projectId: 'stu_s',
        kind: 'director',
        title: 'Git Changes · Fix diff',
        status: 'idle',
      );
      const legacyCr = StudioThreadInfo(
        id: 't_legacy_cr',
        projectId: 'stu_s',
        kind: 'director',
        title: 'Change Requests · Old CR',
        status: 'idle',
      );
      const legacyChanges = StudioThreadInfo(
        id: 't_legacy_ch',
        projectId: 'stu_s',
        kind: 'director',
        title: 'Changes · Old change',
        status: 'idle',
      );

      expect(studioThreadMatchesScope(gitChanges, 'changes'), isTrue);
      expect(studioThreadMatchesScope(legacyCr, 'changes'), isTrue);
      expect(studioThreadMatchesScope(legacyChanges, 'changes'), isTrue);

      expect(studioThreadMatchesScope(gitChanges, 'chat'), isFalse);
      expect(studioThreadMatchesScope(legacyCr, 'chat'), isFalse);
      expect(studioThreadMatchesScope(legacyChanges, 'chat'), isFalse);

      expect(studioDisplayTitleForThread(gitChanges, 'changes'), 'Fix diff');
      expect(studioDisplayTitleForThread(legacyCr, 'changes'), 'Old CR');
      expect(
        studioDisplayTitleForThread(legacyChanges, 'changes'),
        'Old change',
      );
    },
  );

  testWidgets(
    'StudioBoardView renders Trello subtask checklists on cards and retries failed subtasks',
    (tester) async {
      tester.view.physicalSize = const Size(1440, 960);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final client = _Phase3MockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      )
        ..initialStatus = 'in_progress'
        ..customSubtasks = [
          const StudioCrSubtaskInfo(
            id: 'st_done',
            changeRequestId: 'scr_1',
            projectId: 'stu_p3',
            roleId: 'gameplay-coder',
            title: 'Rules data model',
            status: 'completed',
          ),
          const StudioCrSubtaskInfo(
            id: 'st_failed',
            changeRequestId: 'scr_1',
            projectId: 'stu_p3',
            roleId: 'gameplay-coder',
            title: 'Turn resolver',
            status: 'failed',
            handoffNote:
                'failed to create /tmp/session/ses-123: Permission denied',
          ),
          const StudioCrSubtaskInfo(
            id: 'st_pending',
            changeRequestId: 'scr_1',
            projectId: 'stu_p3',
            roleId: 'gameplay-coder',
            title: 'Slice acceptance test',
            dependsOn: ['st_failed'],
            status: 'pending',
          ),
        ];

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('1/3'), findsOneWidget);
      expect(find.text('Rules data model'), findsOneWidget);
      expect(find.text('Turn resolver'), findsOneWidget);
      expect(find.text('Slice acceptance test'), findsOneWidget);
      expect(find.text('1 failed'), findsOneWidget);

      await tester.tap(
        find.byKey(const Key('studio-cr-card-subtask-retry-scr_1-st_failed')),
      );
      await tester.pumpAndSettle();
      expect(client.retriedSubtaskIds, ['st_failed']);

      client.customSubtasks = [
        const StudioCrSubtaskInfo(
          id: 'st_done',
          changeRequestId: 'scr_1',
          projectId: 'stu_p3',
          roleId: 'gameplay-coder',
          title: 'Rules data model',
          status: 'completed',
        ),
        const StudioCrSubtaskInfo(
          id: 'st_failed',
          changeRequestId: 'scr_1',
          projectId: 'stu_p3',
          roleId: 'gameplay-coder',
          title: 'Turn resolver',
          status: 'failed',
          handoffNote:
              'failed to create /tmp/session/ses-123: Permission denied',
        ),
        const StudioCrSubtaskInfo(
          id: 'st_pending',
          changeRequestId: 'scr_1',
          projectId: 'stu_p3',
          roleId: 'gameplay-coder',
          title: 'Slice acceptance test',
          dependsOn: ['st_failed'],
          status: 'pending',
        ),
      ];
      await tester.tap(find.byKey(const Key('studio-cr-menu-scr_1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-cr-logs-scr_1')));
      await tester.pumpAndSettle();

      expect(find.text('Subtasks (3)'), findsOneWidget);
      expect(find.text('1/3 · 33%'), findsOneWidget);
      expect(find.text('DETAILS'), findsOneWidget);
      expect(find.text('ACTIONS'), findsOneWidget);
      expect(
        find.text('failed to create /tmp/session/ses-123: Permission denied'),
        findsOneWidget,
      );
      expect(find.text('Waiting on: st_failed'), findsOneWidget);

      await tester.tap(
        find.byKey(const Key('studio-cr-subtask-retry-st_failed')),
      );
      await tester.pumpAndSettle();
      expect(client.retriedSubtaskIds, ['st_failed', 'st_failed']);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StudioBoardView supports Jira filtering, column management, inline subtask CRUD, and cross-parent drag-and-drop',
    (tester) async {
      tester.view.physicalSize = const Size(1600, 1000);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final client = _JiraBoardMockClient(
        target: ServerTarget.local(port: 28860),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-cr-key-cr_1')), findsOneWidget);
      expect(find.text('KAN-1'), findsOneWidget);
      expect(find.text('KAN-2'), findsOneWidget);
      expect(find.text('GC'), findsOneWidget);
      expect(find.byKey(const Key('studio-cr-progress-cr_1')), findsOneWidget);
      expect(find.text('1/2'), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('studio-board-search-input')),
        'KAN-2',
      );
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-cr-card-cr_1')), findsNothing);
      expect(find.byKey(const Key('studio-cr-card-cr_2')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-board-clear-filters-btn')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-cr-card-cr_1')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-board-add-card-backlog')));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('studio-board-quick-add-input-backlog')),
        'Quick added task',
      );
      await tester.tap(
        find.byKey(const Key('studio-board-quick-add-submit-backlog')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Quick added task'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-board-add-column-btn')));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('studio-board-new-column-input')),
        'QA Hold',
      );
      await tester.ensureVisible(
        find.byKey(const Key('studio-board-new-column-submit')),
      );
      await tester.tap(find.byKey(const Key('studio-board-new-column-submit')));
      await tester.pumpAndSettle();
      expect(find.text('QA Hold'), findsOneWidget);

      await tester.ensureVisible(
        find.byKey(const Key('studio-subtask-toggle-st_2')),
      );
      await tester.tap(find.byKey(const Key('studio-subtask-toggle-st_2')));
      await tester.pumpAndSettle();
      expect(find.text('2/2'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-card-add-subtask-btn-cr_1')));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('studio-card-add-subtask-input-cr_1')),
        'New inline sub',
      );
      await tester.tap(
        find.byKey(const Key('studio-card-add-subtask-submit-cr_1')),
      );
      await tester.pumpAndSettle();
      expect(find.text('New inline sub'), findsOneWidget);
      expect(find.text('2/3'), findsOneWidget);

      await tester.drag(
        find.byKey(const Key('studio-subtask-row-st_1')),
        tester.getCenter(find.byKey(const Key('studio-cr-card-cr_2'))) -
            tester.getCenter(find.byKey(const Key('studio-subtask-row-st_1'))),
      );
      await tester.pumpAndSettle();
      expect(client.lastMovedSubtaskId, 'st_1');
      expect(client.lastMovedTargetCrId, 'cr_2');
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-cr-card-cr_2')),
          matching: find.byKey(const Key('studio-subtask-row-st_1')),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-board-col-backlog')),
          matching: find.byKey(const Key('studio-cr-card-cr_1')),
        ),
        findsOneWidget,
      );

      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'CrDetailDialog renders agentic mission control strip, inline code formatting, 2-tier subtasks, and Select sidebar',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 950);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final client = _JiraBoardMockClient(
        target: ServerTarget.local(port: 28860),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-cr-menu-cr_1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-cr-logs-cr_1')));
      await tester.pumpAndSettle();

      expect(find.text('Ready for agents'), findsOneWidget);
      expect(find.text('Run Now'), findsOneWidget);
      expect(find.text('Queue in To Do'), findsOneWidget);
      expect(find.text('DETAILS'), findsOneWidget);
      expect(find.text('ACTIONS'), findsOneWidget);
      expect(find.text('Lead Agent'), findsOneWidget);
      expect(find.text('Origin'), findsOneWidget);
      expect(find.text('Product Manager'), findsOneWidget);
      expect(find.text('Agents'), findsOneWidget);
      expect(find.text('Isolation'), findsOneWidget);
      expect(
        find.byKey(const Key('studio-cr-open-history-cr_1')),
        findsOneWidget,
      );
      expect(find.text('Created ticket KAN-1'), findsOneWidget);
      await tester.ensureVisible(
        find.byKey(const Key('studio-cr-open-history-cr_1')),
      );
      await tester.tap(find.byKey(const Key('studio-cr-open-history-cr_1')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-cr-detail-history')),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('studio-cr-detail-history')),
          matching: find.text('Created ticket KAN-1'),
        ),
        findsOneWidget,
      );
      await tester.tap(find.byTooltip('Close').last);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-detail-status-select-cr_1')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-detail-assignee-select-cr_1')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-detail-priority-select-cr_1')),
        findsOneWidget,
      );

      final codeTextFinder = find.textContaining('src/rules/');
      expect(codeTextFinder, findsOneWidget);
      expect(find.textContaining('`src/rules/`'), findsNothing);

      await tester.tap(find.byKey(const Key('studio-detail-subtask-status-st_2')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('In Progress').last);
      await tester.pumpAndSettle();
      expect(find.text('In Progress'), findsWidgets);

      await tester.enterText(
        find.byKey(const Key('studio-detail-add-subtask-input')),
        'Write unit test',
      );
      await tester.tap(find.byKey(const Key('studio-detail-add-subtask-btn')));
      await tester.pumpAndSettle();
      expect(
        find.descendant(
          of: find.byType(Dialog),
          matching: find.text('Write unit test'),
        ),
        findsOneWidget,
      );
      expect(find.text('Subtasks (3)'), findsOneWidget);

      await tester.tap(
        find.byKey(const Key('studio-detail-subtask-delete-st_2')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Subtasks (2)'), findsOneWidget);

      await tester.tap(
        find.byKey(const Key('studio-detail-priority-select-cr_1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('High').last);
      await tester.pumpAndSettle();
      expect(client.lastPatchedPriority, 'high');

      await tester.tap(
        find.byKey(const Key('studio-detail-assignee-select-cr_1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('Director').last);
      await tester.pumpAndSettle();
      expect(client.lastPatchedAssignee, 'director');

      await tester.tap(
        find.byKey(const Key('studio-detail-status-select-cr_1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('To Do').last);
      await tester.pumpAndSettle();
      expect(client.lastExecutedCrId, 'cr_1');
      expect(client.lastExecutedSchedule, 'auto');
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StudioReviewDrawerTab renders rich CR cards, expands diff, and runs Apply & Commit and AI Review',
    (tester) async {
      final client = _AutoReviewMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioReviewDrawerTab(
              client: client,
              projectId: 'stu_ar',
              onOpenBoard: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Needs Review (1)'), findsOneWidget);
      expect(find.text('GAM-1 · Add hero shader'), findsOneWidget);
      expect(find.text('AI Approved'), findsOneWidget);
      expect(find.text('Verified shader and tests pass.'), findsOneWidget);
      expect(
        find.textContaining('2 file(s) · 2/2 subtasks · Round 1/3'),
        findsOneWidget,
      );

      expect(find.text('Apply & Commit'), findsOneWidget);
      expect(find.text('Request Changes'), findsOneWidget);
      expect(find.text('Apply (No Commit)'), findsNothing);
      expect(find.text('Re-run AI Review'), findsNothing);

      await tester.tap(
        find.byKey(const Key('studio-needs-review-cr-diff-cr_ar')),
      );
      await tester.pumpAndSettle();
      expect(client.diffCalls, 1);
      expect(find.textContaining('src/hero.wgsl'), findsOneWidget);

      await tester.tap(
        find.byKey(const Key('studio-needs-review-cr-more-cr_ar')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Apply (No Commit)'), findsOneWidget);
      expect(find.text('Re-run AI Review'), findsOneWidget);
      await tester.tap(
        find.byKey(const Key('studio-needs-review-cr-review-cr_ar')),
      );
      await tester.pumpAndSettle();
      expect(client.reviewedCrIds, ['cr_ar']);

      await tester.tap(
        find.byKey(const Key('studio-needs-review-cr-apply-commit-cr_ar')),
      );
      await tester.pumpAndSettle();
      expect(client.appliedCalls, [(crId: 'cr_ar', commit: true)]);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StudioReviewDrawerTab hides stale review failure summary while AI review is running',
    (tester) async {
      final client = _AutoReviewMockStudioApiClient(
        target: ServerTarget.local(port: 28862),
        reviewerRunning: true,
        lastReviewVerdict: 'escalated',
        lastReviewSummary: 'Automated review failed; loop detected',
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 520,
              height: 820,
              child: StudioReviewDrawerTab(
                client: client,
                projectId: 'stu_ar',
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));

      expect(find.text('AI Reviewing'), findsOneWidget);
      expect(
        find.text('Automated review failed; loop detected'),
        findsNothing,
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StudioReviewDrawerTab handles interactive approvals, questions, filters, and error banner',
    (tester) async {
      final client = _StudioReviewInteractiveMockClient(
        target: ServerTarget.local(port: 28861),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 520,
              height: 820,
              child: StudioReviewDrawerTab(
                client: client,
                projectId: 'stu_int',
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Needs Review (4)'), findsOneWidget);
      expect(
        find.byKey(const Key('studio-needs-review-perm-perm_1')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-needs-review-approval-apr_1')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-needs-review-question-q_1')),
        findsOneWidget,
      );
      await tester.scrollUntilVisible(
        find.byKey(const Key('studio-needs-review-cr-cr_1')),
        200,
        scrollable: find.descendant(
          of: find.byType(ListView),
          matching: find.byType(Scrollable),
        ).first,
      );
      expect(
        find.byKey(const Key('studio-needs-review-cr-cr_1')),
        findsOneWidget,
      );

      await tester.tap(find.text('Changes'));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-needs-review-cr-cr_1')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-needs-review-approval-apr_1')),
        findsNothing,
      );
      expect(
        find.byKey(const Key('studio-needs-review-question-q_1')),
        findsNothing,
      );
      expect(
        find.byKey(const Key('studio-needs-review-perm-perm_1')),
        findsNothing,
      );

      await tester.tap(find.text('Approvals'));
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const Key('studio-needs-review-approval-turn-apr_1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const Key('studio-needs-review-approval-session-apr_1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const Key('studio-needs-review-approval-reason-apr_1')),
      );
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('studio-review-deny-reason-input')),
        'Not safe right now',
      );
      await tester.tap(
        find.byKey(const Key('studio-review-deny-reason-submit')),
      );
      await tester.pumpAndSettle();
      expect(client.approvalCalls, [
        (
          sessionId: 'sess_a',
          requestId: 'apr_1',
          decision: 'accept',
          scope: 'turn',
          reason: null,
        ),
        (
          sessionId: 'sess_a',
          requestId: 'apr_1',
          decision: 'accept_for_session',
          scope: 'session',
          reason: null,
        ),
        (
          sessionId: 'sess_a',
          requestId: 'apr_1',
          decision: 'decline_with_reason',
          scope: null,
          reason: 'Not safe right now',
        ),
      ]);

      client.failNextApprove = true;
      await tester.tap(
        find.byKey(const Key('studio-needs-review-approval-once-apr_1')),
      );
      await tester.pumpAndSettle();
      expect(find.textContaining('Approval failed'), findsOneWidget);

      await tester.tap(find.text('Questions'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Vulkan'));
      await tester.pump();
      await tester.tap(
        find.byKey(const Key('studio-needs-review-question-submit-q_1')),
      );
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const Key('studio-needs-review-question-cancel-q_1')),
      );
      await tester.pumpAndSettle();
      expect(client.questionCalls.length, 2);
      expect(client.questionCalls.first.cancel, isFalse);
      expect(client.questionCalls.first.answers, ['Backend=Vulkan']);
      expect(client.questionCalls.last.cancel, isTrue);

      await tester.tap(find.text('Access'));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-needs-review-perm-perm_1')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-needs-review-cr-cr_1')),
        findsNothing,
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StudioProjectSettingsModal loads and saves Review & Automation policy',
    (tester) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final client = _AutoReviewMockStudioApiClient(
        target: ServerTarget.local(port: 28860),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioProjectSettingsModal(
              client: client,
              project: _AutoReviewMockStudioApiClient._project,
              initialSection: StudioSettingsSection.governance,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Review & Automation'), findsOneWidget);
      expect(find.byType(DropdownButtonFormField<String>), findsNothing);
      expect(find.byType(Switch), findsNothing);
      expect(
        find.byKey(const Key('studio-automation-mode-dropdown')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-automation-autocommit-switch')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-automation-rounds-field')),
        findsOneWidget,
      );
      expect(
        tester
            .getSize(find.byKey(const Key('studio-automation-mode-dropdown')))
            .height,
        AppControlSize.field,
      );
      expect(
        tester
            .getSize(find.byKey(const Key('studio-automation-rounds-field')))
            .height,
        AppControlSize.field,
      );

      await tester.enterText(
        find.byKey(const Key('studio-automation-rounds-field')),
        '5',
      );
      await tester.tap(
        find.byKey(const Key('studio-automation-autocommit-switch')),
      );
      await tester.pumpAndSettle();

      await tester.ensureVisible(
        find.byKey(const Key('studio-automation-save-btn')),
      );
      await tester.tap(find.byKey(const Key('studio-automation-save-btn')));
      await tester.pumpAndSettle();

      expect(client.savedAutomation, isNotNull);
      expect(client.savedAutomation!.mode, 'autonomous');
      expect(client.savedAutomation!.autoCommit, isFalse);
      expect(client.savedAutomation!.maxReviewRounds, 5);
      expect(client.savedAutomation!.reviewerRole, 'critic-qa');
      expect(find.text('Saved review automation policy.'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StudioBoardView renders bulk Backlog menu, Deps/Scope chips, and Review queue badge',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 900);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final client = _BulkBoardTestClient();
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(
              client: client,
              projectId: 'proj_1',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Scope: 1'), findsWidgets);
      expect(find.text('Deps: 1'), findsOneWidget);
      expect(find.text('Review queue #1'), findsOneWidget);
      expect(find.byKey(const Key('studio-backlog-schedule-all')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-backlog-schedule-all')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Run all (Director auto)'));
      await tester.pumpAndSettle();
      expect(client.lastBulkSchedule, 'auto');
    },
  );

  testWidgets(
    'CrDetailDialog bounds log and history height, splits logs by task, filters errors, and jumps from subtask',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 950);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final client = _SplitLogsMockClient();
      const cr = StudioChangeRequestInfo(
        id: 'cr_split',
        projectId: 'proj_1',
        issueKey: 'KAN-4',
        title: 'Split task logs verification',
        brief: 'Verify bounded logs and task channels.',
        status: 'in_review',
        executionMode: 'git_worktree',
        reviewRound: 1,
        reviewQueuePosition: 2,
        commitSha: 'abcdef1234567890',
        commits: const [
          StudioTicketCommitInfo(
            sha: 'abcdef1234567890',
            shortSha: 'abcdef1',
            summary: 'fix(audio): limiter ceiling (KAN-4)',
            committedAtMs: 1700000004600,
          ),
          StudioTicketCommitInfo(
            sha: '1122334455667788',
            shortSha: '1122334',
            summary: 'feat(audio): initial mix bus (KAN-4)',
            committedAtMs: 1700000002000,
          ),
        ],
        totalCostUsd: 1.25,
        dependsOn: ['KAN-1'],
        ownedPaths: ['src/audio/**'],
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: CrDetailDialog(
              client: client,
              projectId: 'proj_1',
              initialCr: cr,
              columns: StudioBoardColumnInfo.defaultColumns,
              availableAgents: const [(id: 'coder', label: 'Coder')],
              fallbackIssueKey: 'KAN-4',
              onShowDiff: (_) async {},
              onApply: (_) async {},
              onStop: (_) async {},
              onContinue: (_, {prompt}) async {},
              onRevert: (_) async => false,
              onRetrySubtask: (_, _, {prompt, freshSession = false}) async =>
                  true,
              onRequestChanges: (_) async {},
              onMoveToColumn: (_, _) async {},
              onChanged: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Commits (2)'), findsOneWidget);
      expect(find.textContaining('abcdef1'), findsOneWidget);
      expect(find.textContaining('1122334'), findsOneWidget);

      expect(
        find.byKey(const Key('studio-cr-detail-logs-viewport')),
        findsNothing,
      );
      expect(find.byKey(const Key('studio-cr-detail-history')), findsNothing);

      await tester.ensureVisible(
        find.byKey(const Key('studio-cr-open-history-cr_split')),
      );
      await tester.tap(find.byKey(const Key('studio-cr-open-history-cr_split')));
      await tester.pumpAndSettle();
      final historyDialogRect = tester.getRect(
        find.byKey(const Key('studio-cr-history-dialog')),
      );
      final historyBodyRect = tester.getRect(
        find.byKey(const Key('studio-cr-detail-history')),
      );
      expect(
        historyBodyRect.left - historyDialogRect.left,
        greaterThanOrEqualTo(16.0),
      );
      expect(
        historyDialogRect.right - historyBodyRect.right,
        greaterThanOrEqualTo(16.0),
      );
      expect(
        historyDialogRect.bottom - historyBodyRect.bottom,
        greaterThanOrEqualTo(16.0),
      );
      await tester.tap(find.byTooltip('Close').last);
      await tester.pumpAndSettle();

      await tester.ensureVisible(
        find.byKey(const Key('studio-cr-open-logs-cr_split')),
      );
      await tester.tap(find.byKey(const Key('studio-cr-open-logs-cr_split')));
      await tester.pumpAndSettle();

      expect(
        find.descendant(
          of: find.byKey(const Key('studio-cr-detail-logs-viewport')),
          matching: find.byType(SingleChildScrollView),
        ),
        findsOneWidget,
      );

      expect(find.byKey(const Key('studio-cr-log-tab-all')), findsOneWidget);
      expect(find.byKey(const Key('studio-cr-log-tab-ticket')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-cr-log-tab-subtask-st_1')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-cr-log-tab-subtask-st_2')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('studio-cr-log-tab-job-job_rev')),
        findsOneWidget,
      );
      expect(
        find.ancestor(
          of: find.byKey(const Key('studio-cr-log-tab-job-job_rev')),
          matching: find.byType(Wrap),
        ),
        findsWidgets,
      );
      expect(
        find.ancestor(
          of: find.byKey(const Key('studio-cr-log-tab-job-job_rev')),
          matching: find.byWidgetPredicate(
            (w) =>
                w is SingleChildScrollView &&
                w.scrollDirection == Axis.horizontal,
          ),
        ),
        findsNothing,
      );

      await tester.tap(find.byKey(const Key('studio-cr-log-tab-ticket')));
      await tester.pumpAndSettle();
      final logsFinder = find.byKey(const Key('studio-cr-detail-logs-viewport'));
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Ticket dispatched')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Subtask 1 line')),
        findsNothing,
      );

      await tester.tap(find.byKey(const Key('studio-cr-log-tab-subtask-st_1')));
      await tester.pumpAndSettle();
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Subtask 1 line 0')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Subtask 2 fatal')),
        findsNothing,
      );

      await tester.tap(find.byKey(const Key('studio-cr-log-tab-job-job_rev')));
      await tester.pumpAndSettle();
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Review verdict ready')),
        findsOneWidget,
      );

      await tester.tap(find.byTooltip('Close').last);
      await tester.pumpAndSettle();

      await tester.ensureVisible(
        find.byKey(const Key('studio-detail-subtask-logs-st_2')),
      );
      await tester.tap(find.byKey(const Key('studio-detail-subtask-logs-st_2')));
      await tester.pumpAndSettle();
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Subtask 2 info')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Subtask 2 fatal')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('studio-cr-log-level-error')));
      await tester.pumpAndSettle();
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Subtask 2 fatal')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: logsFinder, matching: find.textContaining('Subtask 2 info')),
        findsNothing,
      );

      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'CrDetailDialog keeps completed subtask details compact and opens subtask popup modal with summary and logs',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 950);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      const stDep = StudioCrSubtaskInfo(
        id: 'st_dep',
        changeRequestId: 'cr_sub',
        projectId: 'proj_sub',
        roleId: 'coder',
        title: 'Scaffold schema',
        status: 'completed',
        sortOrder: 0,
      );
      const stDone = StudioCrSubtaskInfo(
        id: 'st_done',
        changeRequestId: 'cr_sub',
        projectId: 'proj_sub',
        roleId: 'mcp-engineer',
        title: 'MCP-2 scaffold + check_msdf_glyphs',
        promptText: 'Implement the MSDF glyph validator server.',
        dependsOn: ['st_dep'],
        status: 'completed',
        sortOrder: 1,
        outputPaths: ['src/mcp/glyphs.ts', 'src/mcp/glyphs.test.ts'],
        handoffNote:
            'Completed full glyph check implementation.\n\n## Result\nAll 24 unit tests pass.',
        costUsd: 0.42,
      );
      const cr = StudioChangeRequestInfo(
        id: 'cr_sub',
        projectId: 'proj_sub',
        issueKey: 'KAN-77',
        title: 'Glyph validation tooling',
        brief: 'Compact subtask modal test.',
        status: 'in_progress',
        subtasks: [stDep, stDone],
      );
      final client = _MutableCrDetailMockClient(
        const StudioChangeRequestDetailInfo(
          changeRequest: cr,
          subtasks: [stDep, stDone],
          logs: [
            StudioCrLogEntryInfo(
              timestampMs: 1000,
              level: 'info',
              source: 'mcp-engineer',
              message: 'Glyph parser verified',
              subtaskId: 'st_done',
            ),
            StudioCrLogEntryInfo(
              timestampMs: 1100,
              level: 'error',
              source: 'mcp-engineer',
              message: 'Transient font probe error',
              subtaskId: 'st_done',
            ),
          ],
        ),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: CrDetailDialog(
              client: client,
              projectId: 'proj_sub',
              initialCr: cr,
              columns: StudioBoardColumnInfo.defaultColumns,
              availableAgents: const [(id: 'mcp-engineer', label: 'MCP')],
              fallbackIssueKey: 'KAN-77',
              onShowDiff: (_) async {},
              onApply: (_) async {},
              onStop: (_) async {},
              onContinue: (_, {prompt}) async {},
              onRevert: (_) async => false,
              onRetrySubtask: (_, _, {prompt, freshSession = false}) async =>
                  true,
              onRequestChanges: (_) async {},
              onMoveToColumn: (_, _) async {},
              onChanged: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(
        find.textContaining('Completed full glyph check implementation.'),
        findsNothing,
      );
      expect(find.text('src/mcp/glyphs.ts'), findsNothing);
      expect(find.text('Notes'), findsOneWidget);
      expect(find.text('2 files'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-detail-subtask-open-st_done')));
      await tester.pumpAndSettle();

      final modal = find.byKey(const Key('studio-subtask-detail-dialog-st_done'));
      expect(modal, findsOneWidget);
      expect(
        find.descendant(
          of: modal,
          matching: find.textContaining(
            'Completed full glyph check implementation.',
          ),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: modal, matching: find.text('src/mcp/glyphs.ts')),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: modal,
          matching: find.text('src/mcp/glyphs.test.ts'),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(of: modal, matching: find.text('Scaffold schema')),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: modal,
          matching: find.textContaining(
            'Implement the MSDF glyph validator server.',
          ),
        ),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('studio-subtask-modal-tab-logs')));
      await tester.pumpAndSettle();
      expect(
        find.descendant(
          of: modal,
          matching: find.textContaining('Glyph parser verified'),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: modal,
          matching: find.textContaining('Transient font probe error'),
        ),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('studio-cr-log-level-error')));
      await tester.pumpAndSettle();
      expect(
        find.descendant(
          of: modal,
          matching: find.textContaining('Transient font probe error'),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: modal,
          matching: find.textContaining('Glyph parser verified'),
        ),
        findsNothing,
      );

      await tester.tap(find.byTooltip('Close').last);
      await tester.pumpAndSettle();
      expect(modal, findsNothing);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'CrDetailDialog edits dependencies and file scope via popup modal',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 950);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final client = _JiraBoardMockClient(
        target: ServerTarget.local(port: 28860),
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioBoardView(client: client, projectId: 'stu_p3'),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-cr-menu-cr_1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('studio-cr-logs-cr_1')));
      await tester.pumpAndSettle();

      await tester.ensureVisible(
        find.byKey(const Key('studio-cr-open-scope-cr_1')),
      );
      await tester.tap(find.byKey(const Key('studio-cr-open-scope-cr_1')));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-cr-scope-dialog')), findsOneWidget);
      await tester.enterText(
        find.byKey(const Key('studio-cr-deps-cr_1')),
        'PRO-1, PRO-2',
      );
      await tester.enterText(
        find.byKey(const Key('studio-cr-owned-paths-cr_1')),
        'src/audio/**, assets/sfx/**',
      );
      await tester.tap(find.byKey(const Key('studio-cr-scope-save-cr_1')));
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-cr-scope-dialog')), findsNothing);
      expect(client.lastPatchedDependsOn, ['PRO-1', 'PRO-2']);
      expect(client.lastPatchedOwnedPaths, ['src/audio/**', 'assets/sfx/**']);
      expect(find.text('2 deps · 2 paths'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'CrDetailDialog shows readable escalated review preview, full report modal, and Back to In Progress',
    (tester) async {
      tester.view.physicalSize = const Size(1400, 950);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      const summary =
          'Max automated review rounds reached (3/3): Worst defect: the scene-code scan still excludes strings.ts by bare filename.\n\nAlso fix collectKeyReferences and update docs.';
      const cr = StudioChangeRequestInfo(
        id: 'cr_esc',
        projectId: 'proj_esc',
        issueKey: 'MCP-2',
        title: 'String table lint',
        brief: 'Scan nested scene files cleanly.',
        status: 'in_review',
        executionMode: 'checkpoint_direct',
        reviewRound: 3,
        lastReviewVerdict: 'escalated',
        lastReviewSummary: summary,
      );
      final client = _StaticCrDetailMockClient(cr);
      final receivedPrompts = <String?>[];

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: CrDetailDialog(
              client: client,
              projectId: 'proj_esc',
              initialCr: cr,
              columns: StudioBoardColumnInfo.defaultColumns,
              availableAgents: const [(id: 'mcp-engineer', label: 'MCP')],
              fallbackIssueKey: 'MCP-2',
              onShowDiff: (_) async {},
              onApply: (_) async {},
              onStop: (_) async {},
              onContinue: (_, {prompt}) async => receivedPrompts.add(prompt),
              onRevert: (_) async => false,
              onRetrySubtask: (_, _, {prompt, freshSession = false}) async =>
                  true,
              onRequestChanges: (_) async {},
              onMoveToColumn: (_, _) async {},
              onChanged: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Escalated for human review'), findsOneWidget);
      expect(
        find.byKey(const Key('studio-cr-detail-back-in-progress-cr_esc')),
        findsOneWidget,
      );
      expect(find.text('Request Changes'), findsNothing);
      expect(find.text('AI Review'), findsNothing);
      expect(find.text('Apply'), findsNothing);
      expect(find.text('Apply & Commit'), findsNothing);
      await tester.tap(
        find.byKey(const Key('studio-cr-detail-more-cr_esc')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Commit'), findsOneWidget);
      expect(find.text('Mark Done (No Commit)'), findsOneWidget);
      expect(find.text('Re-run AI Review'), findsOneWidget);
      await tester.tapAt(const Offset(10, 10));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-cr-open-review-report-cr_esc')),
        findsOneWidget,
      );

      await tester.enterText(
        find.byKey(const Key('studio-cr-continue-guidance')),
        'Match relative paths only',
      );
      await tester.tap(
        find.byKey(const Key('studio-cr-detail-back-in-progress-cr_esc')),
      );
      await tester.pumpAndSettle();
      expect(receivedPrompts, ['Match relative paths only']);

      await tester.tap(
        find.byKey(const Key('studio-cr-open-review-report-cr_esc')),
      );
      await tester.pumpAndSettle();
      final reportModal = find.byKey(
        const Key('studio-cr-review-report-dialog'),
      );
      expect(reportModal, findsOneWidget);
      expect(
        find.descendant(
          of: reportModal,
          matching: find.textContaining('collectKeyReferences'),
        ),
        findsOneWidget,
      );
      await tester.enterText(
        find.byKey(const Key('studio-cr-review-report-guidance-cr_esc')),
        'Add nested fixture test',
      );
      await tester.tap(
        find.byKey(
          const Key('studio-cr-review-report-back-in-progress-cr_esc'),
        ),
      );
      await tester.pumpAndSettle();
      expect(reportModal, findsNothing);
      expect(
        receivedPrompts,
        ['Match relative paths only', 'Add nested fixture test'],
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StudioReviewDrawerTab offers Back to In Progress for escalated change requests',
    (tester) async {
      final client = _EscalatedReviewTabMockClient();
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioReviewDrawerTab(
              client: client,
              projectId: 'stu_esc',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final btn = find.byKey(
        const Key('studio-needs-review-cr-back-in-progress-cr_esc'),
      );
      expect(btn, findsOneWidget);
      expect(find.text('Inspect Diff'), findsOneWidget);
      expect(find.text('Request Changes'), findsNothing);
      expect(find.text('AI Review'), findsNothing);
      expect(find.text('Apply'), findsNothing);
      expect(find.text('Apply & Commit'), findsNothing);
      await tester.tap(
        find.byKey(const Key('studio-needs-review-cr-more-cr_esc')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Commit'), findsOneWidget);
      expect(find.text('Mark Done (No Commit)'), findsOneWidget);
      expect(find.text('Re-run AI Review'), findsOneWidget);
      await tester.tap(
        find.byKey(const Key('studio-needs-review-cr-apply-commit-cr_esc')),
      );
      await tester.pumpAndSettle();
      expect(client.appliedCalls, [(crId: 'cr_esc', commit: true)]);

      await tester.tap(btn);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-back-in-progress-dialog')),
        findsOneWidget,
      );
      await tester.enterText(
        find.byKey(const Key('studio-back-in-progress-input')),
        'Use workspace-relative paths',
      );
      await tester.tap(
        find.byKey(const Key('studio-back-in-progress-confirm-btn')),
      );
      await tester.pumpAndSettle();
      expect(client.continuedCalls, [
        (crId: 'cr_esc', prompt: 'Use workspace-relative paths'),
      ]);

      await tester.tap(btn);
      await tester.pumpAndSettle();
      await tester.tap(
        find.byKey(const Key('studio-back-in-progress-confirm-btn')),
      );
      await tester.pumpAndSettle();
      expect(client.continuedCalls, [
        (crId: 'cr_esc', prompt: 'Use workspace-relative paths'),
        (crId: 'cr_esc', prompt: null),
      ]);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'StudioReviewDrawerTab shows Commit and AI Review for pending checkpoint_direct CR',
    (tester) async {
      final client = _AutoReviewMockStudioApiClient(
        target: ServerTarget.local(port: 28863),
        executionMode: 'checkpoint_direct',
        lastReviewVerdict: null,
        lastReviewSummary: '',
      );
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StudioReviewDrawerTab(
              client: client,
              projectId: 'stu_ar',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Commit'), findsOneWidget);
      expect(find.text('AI Review'), findsOneWidget);
      expect(find.text('Inspect Diff'), findsOneWidget);
      expect(find.text('Apply'), findsNothing);
      expect(find.text('Apply & Commit'), findsNothing);
      expect(find.text('Mark Done (No Commit)'), findsNothing);
      expect(find.text('Request Changes'), findsNothing);
      await tester.tap(
        find.byKey(const Key('studio-needs-review-cr-more-cr_ar')),
      );
      await tester.pumpAndSettle();
      expect(find.text('Mark Done (No Commit)'), findsOneWidget);
      expect(find.text('Request Changes'), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );
}

class _EscalatedReviewTabMockClient extends StudioApiClient {
  _EscalatedReviewTabMockClient()
    : super(target: ServerTarget.local(port: 28899));

  final List<({String crId, String? prompt})> continuedCalls = [];
  final List<({String crId, bool commit})> appliedCalls = [];

  @override
  Future<StudioNeedsReviewInfo> fetchNeedsReview(String projectId) async {
    return const StudioNeedsReviewInfo(
      changeRequests: [
        StudioNeedsReviewChangeRequestInfo(
          id: 'cr_esc',
          issueKey: 'MCP-2',
          title: 'String table lint',
          status: 'in_review',
          executionMode: 'checkpoint_direct',
          reviewRound: 3,
          maxReviewRounds: 3,
          lastReviewVerdict: 'escalated',
          lastReviewSummary:
              'Max automated review rounds reached (3/3): Fix bare filename exclusion.',
        ),
      ],
    );
  }

  @override
  Future<StudioChangeRequestInfo> applyChangeRequest(
    String projectId,
    String crId, {
    bool commit = false,
  }) async {
    appliedCalls.add((crId: crId, commit: commit));
    return StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      issueKey: 'MCP-2',
      title: 'String table lint',
      brief: '',
      status: 'applied',
      executionMode: 'checkpoint_direct',
    );
  }

  @override
  Future<StudioChangeRequestInfo> continueChangeRequest(
    String projectId,
    String crId, {
    String? prompt,
    String? schedule = 'auto',
  }) async {
    continuedCalls.add((crId: crId, prompt: prompt));
    return StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      issueKey: 'MCP-2',
      title: 'String table lint',
      brief: '',
      status: 'in_progress',
    );
  }
}

class _JiraBoardMockClient extends StudioApiClient {
  _JiraBoardMockClient({required super.target});

  int _seq = 10;
  String? lastMovedSubtaskId;
  String? lastMovedTargetCrId;
  String? lastPatchedPriority;
  String? lastPatchedAssignee;
  List<String>? lastPatchedDependsOn;
  List<String>? lastPatchedOwnedPaths;
  String? lastExecutedCrId;
  String? lastExecutedSchedule;
  final List<StudioBoardColumnInfo> _columns = [
    ...StudioBoardColumnInfo.defaultColumns,
  ];
  final List<StudioChangeRequestInfo> _crs = [
    const StudioChangeRequestInfo(
      id: 'cr_1',
      projectId: 'stu_p3',
      issueKey: 'KAN-1',
      title: 'Parent Alpha',
      brief: 'Build rules in `src/rules/` with pure integer math.',
      acceptanceCriteria: ['All tests pass via `bun test src/rules`'],
      status: 'planned',
      priority: 'urgent',
      assignee: 'gameplay-coder',
      origin: 'product_manager',
      subtasks: [
        StudioCrSubtaskInfo(
          id: 'st_1',
          changeRequestId: 'cr_1',
          projectId: 'stu_p3',
          roleId: 'dev',
          title: 'Subtask One',
          status: 'completed',
          sortOrder: 0,
        ),
        StudioCrSubtaskInfo(
          id: 'st_2',
          changeRequestId: 'cr_1',
          projectId: 'stu_p3',
          roleId: 'dev',
          title: 'Subtask Two',
          status: 'pending',
          sortOrder: 1,
        ),
      ],
    ),
    const StudioChangeRequestInfo(
      id: 'cr_2',
      projectId: 'stu_p3',
      issueKey: 'KAN-2',
      title: 'Parent Beta',
      brief: 'Beta brief',
      status: 'in_review',
      priority: 'low',
    ),
  ];

  @override
  Future<List<StudioBoardColumnInfo>> listBoardColumns(
    String projectId,
  ) async => List.of(_columns);

  @override
  Future<StudioBoardColumnInfo> createBoardColumn(
    String projectId, {
    required String label,
  }) async {
    final col = StudioBoardColumnInfo(
      id: label.toLowerCase().replaceAll(' ', '_'),
      label: label,
      sortOrder: _columns.length,
    );
    _columns.add(col);
    return col;
  }

  @override
  Future<List<StudioMilestoneInfo>> listMilestones(String projectId) async =>
      const [];

  @override
  Future<List<StudioChangeRequestInfo>> listChangeRequests(
    String projectId, {
    String? milestoneId,
    String? status,
  }) async => List.of(_crs);

  @override
  Future<StudioChangeRequestInfo> createChangeRequest(
    String projectId, {
    required String title,
    String brief = '',
    String? milestoneId,
    List<String> acceptanceCriteria = const [],
    List<String> dependsOn = const [],
    List<String> ownedPaths = const [],
    String? status,
    String? priority,
    String? assignee,
    String? columnId,
    String? executionMode,
  }) async {
    _seq += 1;
    final cr = StudioChangeRequestInfo(
      id: 'cr_$_seq',
      projectId: projectId,
      issueKey: 'KAN-${100 + _seq}',
      title: title,
      brief: brief,
      dependsOn: dependsOn,
      ownedPaths: ownedPaths,
      status: status ?? 'planned',
      priority: priority ?? 'medium',
      assignee: assignee,
      columnId: columnId,
    );
    _crs.add(cr);
    return cr;
  }

  @override
  Future<StudioCrSubtaskInfo> createChangeRequestSubtask(
    String projectId,
    String crId, {
    required String title,
    String? roleId,
    String? promptText,
    String? status,
  }) async {
    _seq += 1;
    final st = StudioCrSubtaskInfo(
      id: 'st_$_seq',
      changeRequestId: crId,
      projectId: projectId,
      roleId: roleId ?? 'dev',
      title: title,
      status: status ?? 'pending',
    );
    final idx = _crs.indexWhere((c) => c.id == crId);
    if (idx >= 0) {
      _crs[idx] = _crs[idx].copyWith(subtasks: [..._crs[idx].subtasks, st]);
    }
    return st;
  }

  @override
  Future<StudioCrSubtaskInfo> updateChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId, {
    String? title,
    String? roleId,
    String? promptText,
    String? status,
    int? sortOrder,
  }) async {
    final idx = _crs.indexWhere((c) => c.id == crId);
    final parent = _crs[idx];
    final stIdx = parent.subtasks.indexWhere((s) => s.id == subtaskId);
    final updated = parent.subtasks[stIdx].copyWith(
      title: title,
      status: status,
      sortOrder: sortOrder,
    );
    final next = List<StudioCrSubtaskInfo>.from(parent.subtasks);
    next[stIdx] = updated;
    _crs[idx] = parent.copyWith(subtasks: next);
    return updated;
  }

  @override
  Future<StudioCrSubtaskInfo> moveChangeRequestSubtask(
    String projectId,
    String subtaskId, {
    required String targetChangeRequestId,
    required int targetIndex,
  }) async {
    lastMovedSubtaskId = subtaskId;
    lastMovedTargetCrId = targetChangeRequestId;
    StudioCrSubtaskInfo? moved;
    for (var i = 0; i < _crs.length; i++) {
      final stIdx = _crs[i].subtasks.indexWhere((s) => s.id == subtaskId);
      if (stIdx >= 0) {
        final next = List<StudioCrSubtaskInfo>.from(_crs[i].subtasks);
        moved = next.removeAt(stIdx);
        _crs[i] = _crs[i].copyWith(subtasks: next);
        break;
      }
    }
    final tIdx = _crs.indexWhere((c) => c.id == targetChangeRequestId);
    final nextTarget = List<StudioCrSubtaskInfo>.from(_crs[tIdx].subtasks);
    final updated = moved!.copyWith(changeRequestId: targetChangeRequestId);
    nextTarget.insert(targetIndex.clamp(0, nextTarget.length), updated);
    _crs[tIdx] = _crs[tIdx].copyWith(subtasks: nextTarget);
    return updated;
  }

  @override
  Future<StudioChangeRequestDetailInfo> getChangeRequestDetail(
    String projectId,
    String crId,
  ) async {
    final cr = _crs.firstWhere((c) => c.id == crId);
    return StudioChangeRequestDetailInfo(
      changeRequest: cr,
      subtasks: cr.subtasks,
      logs: const [],
      history: [
        StudioTicketHistoryEntryInfo(
          timestampMs: 1700000000000,
          actor: 'product_manager',
          kind: 'created',
          summary: 'Created ticket ${cr.issueKey}',
        ),
      ],
    );
  }

  @override
  Future<StudioChangeRequestInfo> executeChangeRequest(
    String projectId,
    String crId, {
    String? executionMode,
    String? schedule,
    String? advisorRole,
  }) async {
    lastExecutedCrId = crId;
    lastExecutedSchedule = schedule;
    final idx = _crs.indexWhere((c) => c.id == crId);
    final updated = _crs[idx].copyWith(status: 'queued');
    _crs[idx] = updated;
    return updated;
  }

  @override
  Future<StudioChangeRequestInfo> updateChangeRequest(
    String projectId,
    String crId, {
    String? milestoneId,
    String? title,
    String? brief,
    List<String>? acceptanceCriteria,
    List<String>? dependsOn,
    List<String>? ownedPaths,
    String? status,
    String? priority,
    String? assignee,
    String? columnId,
    String? executionMode,
  }) async {
    if (priority != null) lastPatchedPriority = priority;
    if (assignee != null) lastPatchedAssignee = assignee;
    if (dependsOn != null) lastPatchedDependsOn = dependsOn;
    if (ownedPaths != null) lastPatchedOwnedPaths = ownedPaths;
    final idx = _crs.indexWhere((c) => c.id == crId);
    final updated = _crs[idx].copyWith(
      title: title,
      brief: brief,
      dependsOn: dependsOn,
      ownedPaths: ownedPaths,
      status: status,
      priority: priority,
      assignee: assignee,
      clearAssignee: assignee != null && assignee.isEmpty,
      columnId: columnId,
      clearColumnId: columnId != null && columnId.isEmpty,
    );
    _crs[idx] = updated;
    return updated;
  }

  @override
  Future<void> deleteChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId,
  ) async {
    final idx = _crs.indexWhere((c) => c.id == crId);
    if (idx < 0) return;
    _crs[idx] = _crs[idx].copyWith(
      subtasks: _crs[idx].subtasks
          .where((s) => s.id != subtaskId)
          .toList(growable: false),
    );
  }
}

class _SidebarAgentStyleMockClient extends StudioApiClient {
  _SidebarAgentStyleMockClient({
    required super.target,
    required int updatedAtMs,
  }) : threads = [
         StudioThreadInfo(
           id: 't_1',
           projectId: 'stu_style',
           kind: 'director',
           roleId: 'director',
           title: 'Active session',
           sessionId: 's_1',
           status: 'idle',
           updatedAtMs: updatedAtMs,
         ),
         StudioThreadInfo(
           id: 't_2',
           projectId: 'stu_style',
           kind: 'director',
           roleId: 'director',
           title: 'Idle session',
           sessionId: 's_2',
           status: 'idle',
           updatedAtMs: updatedAtMs,
         ),
         StudioThreadInfo(
           id: 't_3',
           projectId: 'stu_style',
           kind: 'director',
           roleId: 'director',
           title: 'Running session',
           sessionId: 's_3',
           status: 'running',
           updatedAtMs: updatedAtMs,
         ),
         StudioThreadInfo(
           id: 't_4',
           projectId: 'stu_style',
           kind: 'director',
           roleId: 'director',
           title: 'Fourth session',
           sessionId: 's_4',
           status: 'idle',
           updatedAtMs: updatedAtMs,
         ),
         StudioThreadInfo(
           id: 't_5',
           projectId: 'stu_style',
           kind: 'director',
           roleId: 'director',
           title: 'Fifth session',
           sessionId: 's_5',
           status: 'idle',
           updatedAtMs: updatedAtMs,
         ),
         StudioThreadInfo(
           id: 't_6',
           projectId: 'stu_style',
           kind: 'director',
           roleId: 'director',
           title: 'Overflow session',
           sessionId: 's_6',
           status: 'idle',
           updatedAtMs: updatedAtMs,
         ),
       ];

  static const _project = StudioProjectInfo(
    id: 'stu_style',
    rootPath: '/tmp/style-proj',
    name: 'Style Proj',
    studioKind: 'game',
    modules: ['game'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  final List<StudioThreadInfo> threads;

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => const Stream.empty();
}

class _SidebarCompactMockClient extends StudioApiClient {
  _SidebarCompactMockClient({required super.target});

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => const Stream.empty();

  static const _project = StudioProjectInfo(
    id: 'stu_sb',
    rootPath: '/tmp/sb-proj',
    name: 'Sidebar Proj',
    studioKind: 'game',
    modules: ['game', 'dev'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  String? lastCreatedTitle;
  String? lastCreatedId;
  String? lastCompactReplacedThreadId;
  final List<StudioThreadInfo> _threads = [];

  @override
  Future<List<StudioTemplateInfo>> fetchTemplates() async => const [];

  @override
  Future<List<StudioProjectInfo>> listProjects() async => const [_project];

  @override
  Future<StudioManifestDoc> getManifest(String projectId) async =>
      const StudioManifestDoc(
        projectId: 'stu_sb',
        relPath: 'studio.jsonc',
        content: '{}',
        sha256: 'abcdef1234567890',
        studioKind: 'game',
        modules: ['game', 'dev'],
      );

  @override
  Future<StudioNeedsReviewInfo> fetchNeedsReview(String projectId) async =>
      const StudioNeedsReviewInfo();

  @override
  Future<List<StudioThreadInfo>> listThreads(String projectId) async =>
      List.of(_threads);

  @override
  Future<StudioThreadInfo> createThread(
    String projectId, {
    String? kind,
    String? roleId,
    String? changeRequestId,
    String? title,
  }) async {
    lastCreatedTitle = title;
    final id = 't_sb_${_threads.length + 1}';
    lastCreatedId = id;
    final thread = StudioThreadInfo(
      id: id,
      projectId: projectId,
      kind: kind ?? 'director',
      roleId: roleId ?? 'director',
      title: title ?? 'New session',
      sessionId: 's_$id',
      status: 'idle',
      createdAtMs: 10,
      updatedAtMs: 10,
    );
    _threads.insert(0, thread);
    return thread;
  }

  @override
  Future<StudioCompactReplaceThreadResult> compactAndReplaceThread(
    String projectId,
    String threadId, {
    String? focus,
  }) async {
    lastCompactReplacedThreadId = threadId;
    _threads.removeWhere((t) => t.id == threadId);
    const replacement = StudioThreadInfo(
      id: 't_compacted',
      projectId: 'stu_sb',
      kind: 'director',
      roleId: 'director',
      title: 'Board · New session',
      sessionId: 's_compacted',
      status: 'idle',
      createdAtMs: 20,
      updatedAtMs: 20,
    );
    _threads.insert(0, replacement);
    return const StudioCompactReplaceThreadResult(
      thread: replacement,
      memorySummary: '[compacted-history]\nSaved goal',
      memorySaved: true,
    );
  }

  @override
  Future<StudioChatStateInfo> getThreadState(
    String projectId,
    String threadId,
  ) async => StudioChatStateInfo(
    projectId: projectId,
    sessionId: 's_$threadId',
    roleId: 'director',
    roleLabel: 'Director',
    provider: 'openai',
    model: 'gpt-5',
    status: 'idle',
  );
}

class _ScopedThreadsMockStudioApiClient extends StudioApiClient {
  _ScopedThreadsMockStudioApiClient({required super.target});

  String? lastCreatedTitle;
  final List<StudioThreadInfo> _threads = [
    const StudioThreadInfo(
      id: 't_chat',
      projectId: 'stu_scoped',
      kind: 'director',
      roleId: 'director',
      title: 'Director 1',
      sessionId: 's_chat',
      status: 'idle',
      createdAtMs: 1,
      updatedAtMs: 1,
    ),
    const StudioThreadInfo(
      id: 't_board',
      projectId: 'stu_scoped',
      kind: 'director',
      roleId: 'director',
      title: 'Board · Director 1',
      sessionId: 's_board',
      status: 'idle',
      createdAtMs: 2,
      updatedAtMs: 2,
    ),
    const StudioThreadInfo(
      id: 't_changes',
      projectId: 'stu_scoped',
      kind: 'director',
      roleId: 'director',
      title: 'Changes · Director 1',
      sessionId: 's_changes',
      status: 'idle',
      createdAtMs: 3,
      updatedAtMs: 3,
    ),
  ];

  @override
  Future<List<StudioThreadInfo>> listThreads(String projectId) async =>
      List.of(_threads);

  @override
  Future<StudioThreadInfo> createThread(
    String projectId, {
    String? kind,
    String? roleId,
    String? changeRequestId,
    String? title,
  }) async {
    lastCreatedTitle = title;
    final created = StudioThreadInfo(
      id: 't_new_${_threads.length}',
      projectId: projectId,
      kind: kind ?? 'director',
      roleId: roleId ?? 'director',
      title: title ?? 'New',
      sessionId: 's_new_${_threads.length}',
      status: 'idle',
      createdAtMs: 10,
      updatedAtMs: 10,
    );
    _threads.insert(0, created);
    return created;
  }

  @override
  Future<StudioChatStateInfo> getThreadState(
    String projectId,
    String threadId,
  ) async => StudioChatStateInfo(
    projectId: projectId,
    sessionId: 's_$threadId',
    roleId: 'director',
    roleLabel: 'Director',
    provider: 'openai',
    model: 'gpt-5',
    status: 'idle',
  );
}

class _SidebarTestStudioApiClient extends StudioApiClient {
  _SidebarTestStudioApiClient({required super.target});

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => const Stream.empty();

  static const _project = StudioProjectInfo(
    id: 'stu_sb',
    rootPath: '/tmp/sb-proj',
    name: 'Sidebar Proj',
    studioKind: 'game',
    modules: ['game', 'dev'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  @override
  Future<List<StudioTemplateInfo>> fetchTemplates() async => const [];

  @override
  Future<List<StudioProjectInfo>> listProjects() async => const [_project];

  @override
  Future<StudioManifestDoc> getManifest(String projectId) async =>
      const StudioManifestDoc(
        projectId: 'stu_sb',
        relPath: 'studio.jsonc',
        content: '{}',
        sha256: 'abcdef1234567890',
        studioKind: 'game',
        modules: ['game', 'dev'],
      );

  @override
  Future<StudioNeedsReviewInfo> fetchNeedsReview(String projectId) async =>
      const StudioNeedsReviewInfo();
}

class _MultiThreadScrollMockClient extends StudioApiClient {
  _MultiThreadScrollMockClient({required super.target});

  static const _project = StudioProjectInfo(
    id: 'stu_scroll',
    rootPath: '/tmp/scroll',
    name: 'Scroll Proj',
    studioKind: 'game',
    modules: ['game'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  static StudioChatStateInfo _stateFor(String sessionId, String prefix) {
    return StudioChatStateInfo(
      projectId: 'stu_scroll',
      sessionId: sessionId,
      roleId: 'director',
      roleLabel: 'Director',
      provider: 'openai',
      model: 'gpt-5',
      status: 'idle',
      entries: [
        for (var i = 0; i < 40; i++)
          StudioChatEntryInfo(
            id: '$prefix-$i',
            kind: i.isEven ? 'user' : 'assistant',
            role: i.isEven ? 'operator' : 'director',
            text: i < 20
                ? '$prefix short $i'
                : List.filled(18, '$prefix long line $i').join('\n'),
            atMs: i + 1,
          ),
      ],
    );
  }

  @override
  Future<StudioChatStateInfo> getThreadState(
    String projectId,
    String threadId,
  ) async {
    return threadId == 'thr_b'
        ? _stateFor('sess_b', 'B')
        : _stateFor('sess_a', 'A');
  }
}

class _PausedBannerStudioApiClient extends StudioApiClient {
  _PausedBannerStudioApiClient({required super.target});

  final List<String> continuedCrIds = [];
  StudioChangeRequestInfo _cr = const StudioChangeRequestInfo(
    id: 'cr_paused',
    projectId: 'stu_p_paused',
    issueKey: 'KAN-7',
    title: 'Interrupted lighting pass',
    brief: 'Finish baked shadows.',
    status: 'paused',
    executionMode: 'git_worktree',
    columnId: 'todo',
    updatedAtMs: 2000,
  );

  static final StudioProjectInfo _project = StudioProjectInfo(
    id: 'stu_p_paused',
    rootPath: '/tmp/paused-proj',
    name: 'Paused Proj',
    studioKind: 'game',
    modules: const ['game'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => const Stream<SseEvent>.empty();

  @override
  Future<List<StudioTemplateInfo>> fetchTemplates() async => const [];

  @override
  Future<List<StudioProjectInfo>> listProjects() async => [_project];

  @override
  Future<StudioManifestDoc> getManifest(String projectId) async =>
      const StudioManifestDoc(
        projectId: 'stu_p_paused',
        relPath: 'studio.jsonc',
        content: '{}',
        sha256: 'abc',
        studioKind: 'game',
        modules: ['game'],
      );

  @override
  Future<List<StudioAssetInfo>> listAssets(
    String projectId, {
    String? kind,
    String? parseState,
    int limit = 200,
    int offset = 0,
  }) async => const [];

  @override
  Future<StudioDirListing> listProjectFiles(
    String projectId, {
    String path = '',
    bool showHidden = false,
  }) async => StudioDirListing(
    projectId: projectId,
    rootPath: '/tmp/paused-proj',
    relPath: path,
    entries: const [],
  );

  @override
  Future<List<StudioThreadInfo>> listThreads(String projectId) async => const [];

  @override
  Future<StudioNeedsReviewInfo> fetchNeedsReview(String projectId) async =>
      const StudioNeedsReviewInfo();

  @override
  Future<List<StudioBoardColumnInfo>> listBoardColumns(
    String projectId,
  ) async => StudioBoardColumnInfo.defaultColumns;

  @override
  Future<List<StudioChangeRequestInfo>> listChangeRequests(
    String projectId, {
    String? status,
    String? milestoneId,
  }) async => [_cr];

  @override
  Future<List<StudioMilestoneInfo>> listMilestones(String projectId) async =>
      const [];

  @override
  Future<StudioChangeRequestInfo> continueChangeRequest(
    String projectId,
    String crId, {
    String? prompt,
    String? schedule,
  }) async {
    continuedCrIds.add(crId);
    _cr = _cr.copyWith(status: 'in_progress', columnId: 'in_progress');
    return _cr;
  }
}

class _StaticCrDetailMockClient extends StudioApiClient {
  _StaticCrDetailMockClient(this.cr) : super(target: ServerTarget.local(port: 1));

  final StudioChangeRequestInfo cr;

  @override
  Future<StudioChangeRequestDetailInfo> getChangeRequestDetail(
    String projectId,
    String crId,
  ) async => StudioChangeRequestDetailInfo(changeRequest: cr);
}

class _MutableCrDetailMockClient extends StudioApiClient {
  _MutableCrDetailMockClient(this.detail)
    : super(target: ServerTarget.local(port: 1));

  StudioChangeRequestDetailInfo detail;

  @override
  Future<StudioChangeRequestDetailInfo> getChangeRequestDetail(
    String projectId,
    String crId,
  ) async => detail;
}

class _Phase4OnboardingMockClient extends StudioApiClient {
  _Phase4OnboardingMockClient({required super.target});

  static const _project = StudioProjectInfo(
    id: 'stu_p4',
    rootPath: '/tmp/p4',
    name: 'Tower Defense',
    studioKind: 'game',
    modules: ['game'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  bool constitutionDrafted = false;
  int milestonesCreated = 0;
  StudioNetworkPolicyInfo networkPolicy = const StudioNetworkPolicyInfo();
  final List<String> installedBinaryIds = [];
  final List<String> decidedPermissionIds = [];
  bool _bunInstalled = false;
  bool _permPending = true;

  @override
  Future<StudioNetworkPolicyInfo> getProjectNetworkPolicy(
    String projectId,
  ) async => networkPolicy;

  @override
  Future<StudioNetworkPolicyInfo> updateProjectNetworkPolicy(
    String projectId, {
    required String mode,
    required List<String> allowlist,
  }) async {
    networkPolicy = StudioNetworkPolicyInfo(mode: mode, allowlist: allowlist);
    return networkPolicy;
  }

  @override
  Future<List<StudioBinaryStatusInfo>> listProjectBinaries(
    String projectId,
  ) async => [
    StudioBinaryStatusInfo(
      id: 'bun',
      label: 'Bun',
      description: 'Standalone JS runtime and package manager',
      replaces: 'npm, npx, node',
      executable: 'bun',
      preferredRelPath: '.meerai/bin/bun',
      source: _bunInstalled ? 'project' : 'none',
      resolvedPath: _bunInstalled ? '/tmp/p4/.meerai/bin/bun' : null,
      projectBinPath: '/tmp/p4/.meerai/bin/bun',
      recommendedHosts: const ['registry.npmjs.org'],
      installable: true,
    ),
  ];

  @override
  Future<StudioBinaryStatusInfo> installProjectBinary(
    String projectId,
    String binaryId,
  ) async {
    installedBinaryIds.add(binaryId);
    _bunInstalled = true;
    return (await listProjectBinaries(projectId)).first;
  }

  @override
  Future<StudioBinaryStatusInfo> removeProjectBinary(
    String projectId,
    String binaryId,
  ) async {
    _bunInstalled = false;
    return (await listProjectBinaries(projectId)).first;
  }

  @override
  Future<List<StudioPermissionRequestInfo>> listPermissionRequests(
    String projectId, {
    bool pendingOnly = false,
  }) async {
    if (!_permPending && pendingOnly) return const [];
    return [
      StudioPermissionRequestInfo(
        id: 'sperm_1',
        projectId: projectId,
        roleId: 'product-manager',
        kind: 'network',
        target: r'^registry\.npmjs\.org$',
        reason: 'install three',
        status: _permPending ? 'pending' : 'approved',
      ),
    ];
  }

  @override
  Future<StudioPermissionRequestInfo> decidePermissionRequest(
    String projectId,
    String requestId, {
    required bool approve,
    String? note,
  }) async {
    decidedPermissionIds.add('$requestId:$approve');
    _permPending = false;
    return StudioPermissionRequestInfo(
      id: requestId,
      projectId: projectId,
      roleId: 'product-manager',
      kind: 'network',
      target: r'^registry\.npmjs\.org$',
      reason: 'install three',
      status: approve ? 'approved' : 'denied',
      decisionNote: note,
    );
  }

  @override
  Future<StudioNeedsReviewInfo> fetchNeedsReview(String projectId) async =>
      StudioNeedsReviewInfo(
        permissionRequests: await listPermissionRequests(
          projectId,
          pendingOnly: true,
        ),
      );

  @override
  Future<StudioGitDefaults> getGitDefaults() async => const StudioGitDefaults();

  @override
  Future<StudioProjectInfo> createProject({
    required String name,
    required String rootPath,
    required String templateId,
    String? studioKind,
    List<String>? modules,
    String? targetRuntime,
    bool scaffold = true,
    String? gitUserName,
    String? gitUserEmail,
  }) async => _project;

  @override
  Future<StudioConstitutionDoc> getConstitution(String projectId) async =>
      const StudioConstitutionDoc(
        projectId: 'stu_p4',
        relPath: 'CONSTITUTION.md',
        content: '# Init\n',
        sha256: 'sha_0',
      );

  @override
  Future<StudioConstitutionDoc> updateConstitution(
    String projectId, {
    required String content,
    String? baseSha256,
  }) async {
    constitutionDrafted = true;
    return StudioConstitutionDoc(
      projectId: projectId,
      relPath: 'CONSTITUTION.md',
      content: content,
      sha256: 'sha_1',
    );
  }

  @override
  Future<StudioMilestoneInfo> createMilestone(
    String projectId, {
    required String title,
    String description = '',
    int sortOrder = 0,
    String? targetDate,
  }) async {
    milestonesCreated++;
    return StudioMilestoneInfo(
      id: 'sms_$milestonesCreated',
      projectId: projectId,
      title: title,
      description: description,
      sortOrder: sortOrder,
    );
  }

  @override
  Future<List<StudioCustomToolInfo>> listCustomTools(String projectId) async =>
      const [];

  @override
  Future<List<StudioSkillInfo>> listProjectSkills(String projectId) async =>
      const [];

  @override
  Future<StudioRoleInstructionsInfo> getRoleInstructions(
    String projectId,
    String roleId,
  ) async => const StudioRoleInstructionsInfo(
    projectId: 'stu_p4',
    roleId: 'director',
    relPath: 'studio/prompts/director.md',
    content: '',
  );
}

class _Phase3MockStudioApiClient extends StudioApiClient {
  _Phase3MockStudioApiClient({required super.target});

  String? executedCrId;
  String? lastExecuteSchedule;
  String? appliedCrId;
  String? stoppedCrId;
  String? continuedCrId;
  String? revertedCrId;
  String? lastSteerPrompt;
  List<String>? lastReorderedIds;
  bool includeSecondCr = false;
  String? createdCrTitle;
  String? createdExecutionMode;
  bool orchestrateTodoCalled = false;
  String? pinToCrReviewId;
  String? stagedPath;
  bool? stagedValue;
  String _crStatus = 'planned';
  String _cr2Status = 'planned';
  List<String> _order = ['scr_1', 'scr_2'];
  set initialStatus(String value) => _crStatus = value;
  final List<String> updatedStatuses = [];
  final List<String> retriedSubtaskIds = [];
  List<StudioCrSubtaskInfo>? customSubtasks;

  @override
  Future<StudioCrSubtaskInfo> retryChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId, {
    String? prompt,
    bool freshSession = false,
  }) async {
    retriedSubtaskIds.add(subtaskId);
    final list = customSubtasks;
    if (list != null) {
      final updated = list
          .map(
            (s) => s.id == subtaskId
                ? StudioCrSubtaskInfo(
                    id: s.id,
                    changeRequestId: s.changeRequestId,
                    projectId: s.projectId,
                    roleId: s.roleId,
                    title: s.title,
                    promptText: s.promptText,
                    dependsOn: s.dependsOn,
                    status: 'running',
                    costUsd: s.costUsd,
                  )
                : s,
          )
          .toList(growable: false);
      customSubtasks = updated;
      return updated.firstWhere((s) => s.id == subtaskId);
    }
    return StudioCrSubtaskInfo(
      id: subtaskId,
      changeRequestId: crId,
      projectId: projectId,
      roleId: 'director',
      title: 'Retried subtask',
      status: 'running',
    );
  }

  @override
  Future<List<StudioChangeRequestInfo>> reorderChangeRequests(
    String projectId,
    List<String> orderedIds,
  ) async {
    lastReorderedIds = List.of(orderedIds);
    _order = List.of(orderedIds);
    return listChangeRequests(projectId);
  }

  @override
  Future<StudioChangeRequestInfo> stopChangeRequest(
    String projectId,
    String crId,
  ) async {
    stoppedCrId = crId;
    if (crId == 'scr_1') _crStatus = 'paused';
    if (crId == 'scr_2') _cr2Status = 'paused';
    return StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      title: crId == 'scr_1' ? 'Add hero rig' : 'Add audio cue',
      status: 'paused',
      executionMode: 'git_worktree',
      baseCheckpointId: 'cp_base',
    );
  }

  @override
  Future<StudioChangeRequestInfo> continueChangeRequest(
    String projectId,
    String crId, {
    String? prompt,
    String? schedule,
  }) async {
    continuedCrId = crId;
    if (crId == 'scr_1') _crStatus = 'in_progress';
    if (crId == 'scr_2') _cr2Status = 'in_progress';
    return StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      title: crId == 'scr_1' ? 'Add hero rig' : 'Add audio cue',
      status: 'in_progress',
      executionMode: 'git_worktree',
      baseCheckpointId: 'cp_base',
    );
  }

  @override
  Future<int> steerChangeRequest(
    String projectId,
    String crId, {
    required String prompt,
  }) async {
    lastSteerPrompt = prompt;
    return 1;
  }

  @override
  Future<StudioChangeRequestInfo> revertChangeRequest(
    String projectId,
    String crId, {
    bool force = false,
  }) async {
    revertedCrId = crId;
    if (crId == 'scr_1') _crStatus = 'planned';
    if (crId == 'scr_2') _cr2Status = 'planned';
    return StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      title: crId == 'scr_1' ? 'Add hero rig' : 'Add audio cue',
      status: 'planned',
      executionMode: 'git_worktree',
    );
  }

  @override
  Future<StudioChangeRequestDetailInfo> getChangeRequestDetail(
    String projectId,
    String crId,
  ) async => StudioChangeRequestDetailInfo(
    changeRequest: StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      milestoneId: 'sms_1',
      title: 'Add hero rig',
      brief: 'Create base skeletal rig',
      status: _crStatus,
      executionMode: 'git_worktree',
      totalCostUsd: 0.42,
    ),
    subtasks: customSubtasks ??
        [
          StudioCrSubtaskInfo(
            id: 'sst_1',
            changeRequestId: crId,
            projectId: projectId,
            roleId: 'director',
            title: 'Build hero rig',
            status: _crStatus == 'queued' ? 'pending' : 'running',
            costUsd: 0.42,
            handoffNote: 'Waiting for ongoing CR',
          ),
        ],
    logs: const [
      StudioCrLogEntryInfo(
        timestampMs: 1700000000000,
        level: 'decision',
        source: 'product-manager',
        message: 'Queued in To Do to avoid touching src/main.ts',
      ),
    ],
  );

  @override
  Future<StudioChangeRequestInfo> updateChangeRequest(
    String projectId,
    String crId, {
    String? milestoneId,
    String? title,
    String? brief,
    List<String>? acceptanceCriteria,
    List<String>? dependsOn,
    List<String>? ownedPaths,
    String? status,
    String? priority,
    String? assignee,
    String? columnId,
    String? executionMode,
  }) async {
    if (status != null) {
      _crStatus = status;
      updatedStatuses.add(status);
    }
    return StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      milestoneId: milestoneId ?? 'sms_1',
      title: title ?? 'Add hero rig',
      brief: brief ?? 'Create base skeletal rig',
      status: _crStatus,
      executionMode: executionMode ?? 'git_worktree',
    );
  }

  @override
  Future<List<StudioMilestoneInfo>> listMilestones(String projectId) async =>
      const [
        StudioMilestoneInfo(
          id: 'sms_1',
          projectId: 'stu_p3',
          title: 'Vertical Slice',
          status: 'active',
        ),
      ];

  @override
  Future<List<StudioChangeRequestInfo>> listChangeRequests(
    String projectId, {
    String? milestoneId,
    String? status,
  }) async {
    final map = <String, StudioChangeRequestInfo>{
      'scr_1': StudioChangeRequestInfo(
        id: 'scr_1',
        projectId: 'stu_p3',
        milestoneId: 'sms_1',
        title: 'Add hero rig',
        brief: 'Create base skeletal rig',
        status: _crStatus,
        executionMode: 'git_worktree',
        baseCheckpointId: _crStatus == 'planned' ? null : 'cp_base',
        subtasks: customSubtasks ?? const [],
      ),
      if (includeSecondCr)
        'scr_2': StudioChangeRequestInfo(
          id: 'scr_2',
          projectId: 'stu_p3',
          milestoneId: 'sms_1',
          title: 'Add audio cue',
          brief: 'Create hero footstep cue',
          status: _cr2Status,
          executionMode: 'checkpoint_direct',
        ),
    };
    return [
      for (final id in _order)
        if (map.containsKey(id)) map[id]!,
    ];
  }

  @override
  Future<StudioChangeRequestInfo> createChangeRequest(
    String projectId, {
    required String title,
    String brief = '',
    String? milestoneId,
    List<String> acceptanceCriteria = const [],
    List<String> dependsOn = const [],
    List<String> ownedPaths = const [],
    String? status,
    String? priority,
    String? assignee,
    String? columnId,
    String? executionMode,
  }) async {
    createdCrTitle = title;
    createdExecutionMode = executionMode;
    return StudioChangeRequestInfo(
      id: 'scr_2',
      projectId: projectId,
      title: title,
      brief: brief,
      dependsOn: dependsOn,
      ownedPaths: ownedPaths,
      status: 'planned',
      executionMode: executionMode ?? 'auto',
    );
  }

  @override
  Future<({List<StudioChangeRequestInfo> started, List<StudioChangeRequestInfo> queued, List<String> skipped})>
  orchestrateTodoChangeRequests(String projectId) async {
    orchestrateTodoCalled = true;
    return (started: const <StudioChangeRequestInfo>[], queued: const <StudioChangeRequestInfo>[], skipped: const <String>[]);
  }

  @override
  Future<StudioChangeRequestInfo> executeChangeRequest(
    String projectId,
    String crId, {
    String? executionMode,
    String? schedule,
    String? advisorRole,
  }) async {
    executedCrId = crId;
    lastExecuteSchedule = schedule;
    _crStatus = schedule == 'queue' ? 'queued' : 'in_progress';
    return StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      title: 'Add hero rig',
      status: _crStatus,
      executionMode: executionMode ?? 'git_worktree',
    );
  }

  @override
  Future<StudioChangeRequestInfo> applyChangeRequest(
    String projectId,
    String crId, {
    bool commit = false,
  }) async {
    appliedCrId = crId;
    _crStatus = 'applied';
    return StudioChangeRequestInfo(
      id: crId,
      projectId: projectId,
      title: 'Add hero rig',
      status: _crStatus,
      executionMode: 'git_worktree',
    );
  }

  @override
  Future<List<StudioReviewInfo>> listReviews(
    String projectId, {
    String? status,
  }) async => const [
    StudioReviewInfo(
      id: 'rev_1',
      projectId: 'stu_p3',
      assetId: 'asset_1',
      title: 'Fix shadow acne',
      status: 'open',
      severity: 'major',
      anchorKind: 'camera_3d',
      anchorJson: '{}',
      createdAtMs: 1,
      updatedAtMs: 1,
    ),
  ];

  @override
  Future<StudioChangeRequestInfo> createChangeRequestFromReview(
    String projectId,
    String reviewId, {
    String? milestoneId,
  }) async {
    pinToCrReviewId = reviewId;
    return StudioChangeRequestInfo(
      id: 'scr_pin',
      projectId: projectId,
      title: 'Fix: Fix shadow acne',
      status: 'planned',
      executionMode: 'checkpoint_direct',
    );
  }

  @override
  Future<StudioGitChangesInfo> listGitChanges(String projectId) async =>
      const StudioGitChangesInfo(
        projectId: 'stu_p3',
        isGitRepo: true,
        entries: [
          StudioGitChangeEntryInfo(
            status: 'M',
            path: 'assets/hero.md',
            staged: false,
            unstaged: true,
          ),
        ],
      );

  @override
  Future<StudioGitFileDiffInfo> getGitFileDiff(
    String projectId, {
    required String path,
    String status = 'M',
  }) async => const StudioGitFileDiffInfo(
    path: 'assets/hero.md',
    status: 'M',
    additions: 1,
    deletions: 0,
    rows: [
      StudioGitDiffRowInfo(
        kind: 'added',
        right: StudioGitDiffCellInfo(lineNo: 1, text: '# Hero updated'),
      ),
    ],
  );

  @override
  Future<void> stageGitFile(
    String projectId, {
    required String path,
    required bool staged,
  }) async {
    stagedPath = path;
    stagedValue = staged;
  }
}

class _Phase2MockStudioApiClient extends StudioApiClient {
  _Phase2MockStudioApiClient({required super.target});

  static const _project = StudioProjectInfo(
    id: 'stu_p2',
    rootPath: '/tmp/p2',
    name: 'Phase 2 Demo',
    studioKind: 'game',
    modules: ['game'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  String? lastAnsweredRequestId;
  List<String> lastAnsweredValues = const [];
  String? lastUpdatedBaseSha;
  String? lastUpdatedContent;

  @override
  Future<StudioChatStateInfo> getThreadState(
    String projectId,
    String threadId,
  ) async => const StudioChatStateInfo(
    projectId: 'stu_p2',
    sessionId: 'sess_1',
    roleId: 'director',
    roleLabel: 'Director',
    provider: 'openai',
    model: 'gpt-4o',
    status: 'idle',
  );

  @override
  Future<void> answerThreadQuestion(
    String projectId,
    String threadId, {
    required String requestId,
    required List<StudioQuestionAnswerItem> answers,
    bool cancel = false,
  }) async {
    lastAnsweredRequestId = requestId;
    lastAnsweredValues = answers.expand((a) => a.selected).toList();
  }

  @override
  Future<StudioConstitutionDoc> getConstitution(String projectId) async =>
      const StudioConstitutionDoc(
        projectId: 'stu_p2',
        relPath: 'CONSTITUTION.md',
        content: '# Game Constitution\n',
        sha256: 'sha_v1',
      );

  @override
  Future<StudioConstitutionProposalInfo> proposeConstitutionUpdate(
    String projectId, {
    required String prompt,
  }) async => StudioConstitutionProposalInfo(
    baseSha256: 'sha_v1',
    currentVersion: 1,
    proposedContent: '# Game Constitution\n\n## Revision v2\n\n- $prompt\n',
    diffLines: [
      const StudioConstitutionDiffLineInfo(
        kind: 'context',
        text: '# Game Constitution',
      ),
      StudioConstitutionDiffLineInfo(kind: 'added', text: '- $prompt'),
    ],
    generatedBy: 'structured',
  );

  @override
  Future<StudioConstitutionDoc> updateConstitution(
    String projectId, {
    required String content,
    String? baseSha256,
  }) async {
    lastUpdatedBaseSha = baseSha256;
    lastUpdatedContent = content;
    return StudioConstitutionDoc(
      projectId: projectId,
      relPath: 'CONSTITUTION.md',
      content: content,
      sha256: 'sha_v2',
    );
  }
}

class _McpVaultMockStudioApiClient extends StudioApiClient {
  _McpVaultMockStudioApiClient({required super.target});

  @override
  Future<List<StudioProjectInfo>> listProjects() async => const [
    StudioProjectInfo(
      id: 'stu_1',
      rootPath: '/tmp/proj',
      name: 'Demo Studio',
      studioKind: 'game',
      modules: ['game'],
      createdAtMs: 1,
      updatedAtMs: 1,
    ),
  ];

  @override
  Future<List<StudioMcpPresetInfo>> fetchMcpCatalog({
    String? projectId,
    String? scope,
  }) async => const [
    StudioMcpPresetInfo(
      id: 'my-tools',
      name: 'my-tools',
      category: 'custom',
      kind: 'utility',
      transports: ['stdio'],
      authModes: ['none'],
      defaultApprovalMode: 'ask',
      isOpenWeights: false,
      estimatedUnitCostUsd: 0.0,
      requiresExplicitApproval: false,
      enabled: true,
      configured: true,
      trusted: false,
      status: 'untrusted',
      hasCredentials: false,
    ),
  ];
}

class _SearchMockStudioApiClient extends StudioApiClient {
  _SearchMockStudioApiClient({required super.target});

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => const Stream.empty();

  static const _project = StudioProjectInfo(
    id: 'stu_s',
    rootPath: '/tmp/search-proj',
    name: 'Search Proj',
    studioKind: 'game',
    modules: ['game'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  @override
  Future<List<StudioTemplateInfo>> fetchTemplates() async => const [];

  @override
  Future<List<StudioProjectInfo>> listProjects() async => const [_project];

  @override
  Future<StudioManifestDoc> getManifest(String projectId) async =>
      const StudioManifestDoc(
        projectId: 'stu_s',
        relPath: 'studio.jsonc',
        content: '{}',
        sha256: 'sha',
        studioKind: 'game',
        modules: ['game'],
      );

  @override
  Future<List<StudioAssetInfo>> listAssets(
    String projectId, {
    String? kind,
  }) async => const [
    StudioAssetInfo(
      id: 'a_hero',
      projectId: 'stu_s',
      relPath: 'assets/hero.png',
      kind: 'sprite',
      contentSha256: 'h1',
      sizeBytes: 32,
      metadataJson: '{}',
      diagnosticsJson: '[]',
      parseState: 'ok',
      updatedAtMs: 1,
    ),
    StudioAssetInfo(
      id: 'a_doc',
      projectId: 'stu_s',
      relPath: 'docs/notes.md',
      kind: 'story',
      contentSha256: 'h2',
      sizeBytes: 32,
      metadataJson: '{}',
      diagnosticsJson: '[]',
      parseState: 'ok',
      updatedAtMs: 1,
    ),
  ];
}

class _LiveBoardSseMockClient extends StudioApiClient {
  _LiveBoardSseMockClient({required super.target});

  final StreamController<SseEvent> _events =
      StreamController<SseEvent>.broadcast();
  List<StudioMilestoneInfo> milestones = const [];
  List<StudioChangeRequestInfo> changeRequests = const [];

  void emitEvent(String data) {
    _events.add(SseEvent(data: data));
  }

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => _events.stream;

  @override
  Future<List<StudioMilestoneInfo>> listMilestones(String projectId) async =>
      milestones;

  @override
  Future<List<StudioChangeRequestInfo>> listChangeRequests(
    String projectId, {
    String? milestoneId,
    String? status,
  }) async => changeRequests;

  @override
  void dispose() {
    unawaited(_events.close());
    super.dispose();
  }
}

class _AutoReviewMockStudioApiClient extends StudioApiClient {
  _AutoReviewMockStudioApiClient({
    required super.target,
    this.reviewerRunning = false,
    this.executionMode = 'git_worktree',
    this.lastReviewVerdict = 'approved',
    this.lastReviewSummary = 'Verified shader and tests pass.',
  });

  final bool reviewerRunning;
  final String executionMode;
  final String? lastReviewVerdict;
  final String lastReviewSummary;

  static const _project = StudioProjectInfo(
    id: 'stu_ar',
    rootPath: '/tmp/auto-review-proj',
    name: 'Auto Review Proj',
    studioKind: 'game',
    modules: ['game'],
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  int diffCalls = 0;
  final List<String> reviewedCrIds = [];
  final List<({String crId, bool commit})> appliedCalls = [];
  StudioAutomationPolicyInfo _policy = const StudioAutomationPolicyInfo(
    mode: 'autonomous',
    autoCommit: true,
    maxReviewRounds: 3,
    reviewerRole: 'critic-qa',
  );
  StudioAutomationPolicyInfo? savedAutomation;

  @override
  Future<StudioNeedsReviewInfo> fetchNeedsReview(String projectId) async {
    return StudioNeedsReviewInfo(
      changeRequestsInReview: const ['cr_ar'],
      changeRequests: [
        StudioNeedsReviewChangeRequestInfo(
          id: 'cr_ar',
          issueKey: 'GAM-1',
          title: 'Add hero shader',
          status: 'in_review',
          executionMode: executionMode,
          reviewRound: 1,
          maxReviewRounds: 3,
          reviewerRunning: reviewerRunning,
          lastReviewVerdict: lastReviewVerdict,
          lastReviewSummary: lastReviewSummary,
          subtasksCompleted: 2,
          subtasksTotal: 2,
          filesChanged: 2,
          updatedAtMs: 100,
        ),
      ],
    );
  }

  @override
  Future<StudioCrDiffInfo> diffChangeRequest(
    String projectId,
    String crId, {
    bool includePatch = true,
  }) async {
    diffCalls += 1;
    return const StudioCrDiffInfo(
      changeRequestId: 'cr_ar',
      executionMode: 'git_worktree',
      filesChanged: 1,
      files: [
        StudioCrDiffFileInfo(
          path: 'src/hero.wgsl',
          kind: 'added',
          addedLines: 12,
          deletedLines: 0,
        ),
      ],
      patch: '+@fragment fn main() -> @location(0) vec4f { return vec4f(1.0); }',
    );
  }

  @override
  Future<StudioChangeRequestInfo> triggerChangeRequestReview(
    String projectId,
    String crId,
  ) async {
    reviewedCrIds.add(crId);
    return const StudioChangeRequestInfo(
      id: 'cr_ar',
      projectId: 'stu_ar',
      issueKey: 'GAM-1',
      title: 'Add hero shader',
      status: 'in_review',
      reviewRound: 2,
    );
  }

  @override
  Future<StudioChangeRequestInfo> applyChangeRequest(
    String projectId,
    String crId, {
    bool commit = false,
  }) async {
    appliedCalls.add((crId: crId, commit: commit));
    return const StudioChangeRequestInfo(
      id: 'cr_ar',
      projectId: 'stu_ar',
      issueKey: 'GAM-1',
      title: 'Add hero shader',
      status: 'applied',
      commitSha: 'abcdef1234567890',
    );
  }

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async {
    return const ProvidersCatalog(providers: []);
  }

  @override
  Future<List<StudioCustomToolInfo>> listCustomTools(String projectId) async =>
      const [];

  @override
  Future<List<StudioSkillInfo>> listProjectSkills(String projectId) async =>
      const [];

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async =>
      const [];

  @override
  Future<StudioNetworkPolicyInfo> getProjectNetworkPolicy(
    String projectId,
  ) async => const StudioNetworkPolicyInfo(mode: 'deny', allowlist: []);

  @override
  Future<StudioAutomationPolicyInfo> getProjectAutomationPolicy(
    String projectId,
  ) async => _policy;

  @override
  Future<StudioAutomationPolicyInfo> updateProjectAutomationPolicy(
    String projectId, {
    required String mode,
    required bool autoCommit,
    required int maxReviewRounds,
    required String reviewerRole,
  }) async {
    final next = StudioAutomationPolicyInfo(
      mode: mode,
      autoCommit: autoCommit,
      maxReviewRounds: maxReviewRounds,
      reviewerRole: reviewerRole,
    );
    _policy = next;
    savedAutomation = next;
    return next;
  }

  @override
  Future<List<StudioBinaryStatusInfo>> listProjectBinaries(
    String projectId,
  ) async => const [];

  @override
  Future<List<StudioPermissionRequestInfo>> listPermissionRequests(
    String projectId, {
    bool pendingOnly = true,
  }) async => const [];

  @override
  Future<StudioRoleInstructionsInfo> getRoleInstructions(
    String projectId,
    String roleId,
  ) async => StudioRoleInstructionsInfo(
    projectId: projectId,
    roleId: roleId,
    relPath: 'studio/prompts/$roleId.md',
    content: '',
  );
}

class _BulkBoardTestClient extends StudioApiClient {
  _BulkBoardTestClient() : super(target: ServerTarget.local(port: 28862));

  String? lastBulkSchedule;

  @override
  Future<List<StudioBoardColumnInfo>> listBoardColumns(String projectId) async =>
      StudioBoardColumnInfo.defaultColumns;

  @override
  Future<List<StudioMilestoneInfo>> listMilestones(String projectId) async =>
      const [];

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async =>
      const [];

  @override
  Future<List<StudioChangeRequestInfo>> listChangeRequests(
    String projectId, {
    String? milestoneId,
    String? status,
  }) async => const [
    StudioChangeRequestInfo(
      id: 'scr_b1',
      projectId: 'proj_1',
      issueKey: 'KAN-1',
      title: 'Audio pass',
      status: 'planned',
      ownedPaths: ['src/audio/**'],
    ),
    StudioChangeRequestInfo(
      id: 'scr_r1',
      projectId: 'proj_1',
      issueKey: 'KAN-2',
      title: 'Physics pass',
      status: 'in_review',
      dependsOn: ['scr_b1'],
      ownedPaths: ['src/physics/**'],
      reviewQueuePosition: 1,
    ),
  ];

  @override
  Future<({List<StudioChangeRequestInfo> started, List<StudioChangeRequestInfo> queued, List<String> skipped})>
  scheduleBulkChangeRequests(
    String projectId, {
    String schedule = 'auto',
    List<String>? crIds,
  }) async {
    lastBulkSchedule = schedule;
    return (
      started: const <StudioChangeRequestInfo>[],
      queued: const <StudioChangeRequestInfo>[],
      skipped: const <String>[],
    );
  }
}

class _SplitLogsMockClient extends StudioApiClient {
  _SplitLogsMockClient() : super(target: ServerTarget.local(port: 28895));

  @override
  Future<StudioChangeRequestDetailInfo> getChangeRequestDetail(
    String projectId,
    String crId,
  ) async {
    final subtasks = [
      StudioCrSubtaskInfo(
        id: 'st_1',
        changeRequestId: crId,
        projectId: projectId,
        roleId: 'coder',
        title: 'Build synth',
        status: 'completed',
        costUsd: 0.50,
      ),
      StudioCrSubtaskInfo(
        id: 'st_2',
        changeRequestId: crId,
        projectId: projectId,
        roleId: 'coder',
        title: 'Mix bus',
        status: 'failed',
        costUsd: 0.75,
        handoffNote: 'Gain stage overflow',
      ),
    ];
    final jobs = [
      StudioJobInfo(
        id: 'job_rev',
        projectId: projectId,
        jobKind: 'cr_review',
        workerRole: 'critic-qa',
        status: 'completed',
        promptText: 'Review diff',
        paramsJson: '{}',
        costUsd: 0.12,
        createdAtMs: 1700000000000,
        completedAtMs: 1700000004500,
      ),
    ];
    final logs = <StudioCrLogEntryInfo>[
      const StudioCrLogEntryInfo(
        timestampMs: 1700000000100,
        level: 'decision',
        source: 'scheduler',
        message: 'Ticket dispatched to worker pool',
      ),
      for (var i = 0; i < 36; i++)
        StudioCrLogEntryInfo(
          timestampMs: 1700000000200 + i * 100,
          level: 'info',
          source: 'coder',
          message: 'Subtask 1 line $i',
          subtaskId: 'st_1',
        ),
      const StudioCrLogEntryInfo(
        timestampMs: 1700000004000,
        level: 'info',
        source: 'coder',
        message: 'Subtask 2 info warmup',
        subtaskId: 'st_2',
      ),
      const StudioCrLogEntryInfo(
        timestampMs: 1700000004100,
        level: 'error',
        source: 'coder',
        message: 'Subtask 2 fatal clipping error',
        subtaskId: 'st_2',
      ),
      const StudioCrLogEntryInfo(
        timestampMs: 1700000004500,
        level: 'output',
        source: 'critic-qa',
        message: 'Review verdict ready',
        jobId: 'job_rev',
      ),
    ];
    final history = [
      for (var i = 0; i < 30; i++)
        StudioTicketHistoryEntryInfo(
          timestampMs: 1700000000000 + i * 1000,
          actor: 'operator',
          kind: 'updated',
          summary: 'History entry $i',
        ),
    ];
    return StudioChangeRequestDetailInfo(
      changeRequest: StudioChangeRequestInfo(
        id: crId,
        projectId: projectId,
        issueKey: 'KAN-4',
        title: 'Split task logs verification',
        brief: 'Verify bounded logs and task channels.',
        status: 'in_review',
        executionMode: 'git_worktree',
        reviewRound: 1,
        reviewQueuePosition: 2,
        commitSha: 'abcdef1234567890',
        commits: const [
          StudioTicketCommitInfo(
            sha: 'abcdef1234567890',
            shortSha: 'abcdef1',
            summary: 'fix(audio): limiter ceiling (KAN-4)',
            committedAtMs: 1700000004600,
          ),
          StudioTicketCommitInfo(
            sha: '1122334455667788',
            shortSha: '1122334',
            summary: 'feat(audio): initial mix bus (KAN-4)',
            committedAtMs: 1700000002000,
          ),
        ],
        totalCostUsd: 1.25,
        dependsOn: const ['KAN-1'],
        ownedPaths: const ['src/audio/**'],
        subtasks: subtasks,
      ),
      subtasks: subtasks,
      jobs: jobs,
      logs: logs,
      history: history,
    );
  }
}

class _StudioReviewInteractiveMockClient extends StudioApiClient {
  _StudioReviewInteractiveMockClient({required super.target});

  bool failNextApprove = false;
  final List<
    ({
      String sessionId,
      String requestId,
      String decision,
      String? scope,
      String? reason,
    })
  >
  approvalCalls = [];
  final List<({String sessionId, String requestId, List<String> answers, bool cancel})>
  questionCalls = [];

  @override
  Future<StudioNeedsReviewInfo> fetchNeedsReview(String projectId) async {
    return const StudioNeedsReviewInfo(
      permissionRequests: [
        StudioPermissionRequestInfo(
          id: 'perm_1',
          projectId: 'stu_int',
          roleId: 'coder',
          kind: 'network',
          target: 'api.example.com',
          reason: 'Fetch assets',
        ),
      ],
      approvals: [
        StudioNeedsReviewApprovalInfo(
          projectId: 'stu_int',
          sessionId: 'sess_a',
          roleId: 'coder',
          requestId: 'apr_1',
          toolName: 'code-shell',
          summary: 'rm -rf tmp/',
          effect: 'execute',
        ),
      ],
      questions: [
        StudioNeedsReviewQuestionInfo(
          projectId: 'stu_int',
          sessionId: 'sess_q',
          roleId: 'director',
          requestId: 'q_1',
          questions: [
            StudioChatQuestionPromptInfo(
              header: 'Backend',
              question: 'Which backend should we target?',
              options: [
                StudioChatQuestionOptionInfo(
                  label: 'Vulkan',
                  description: 'Cross-platform',
                ),
                StudioChatQuestionOptionInfo(
                  label: 'Metal',
                  description: 'macOS native',
                ),
              ],
            ),
          ],
        ),
      ],
      changeRequests: [
        StudioNeedsReviewChangeRequestInfo(
          id: 'cr_1',
          issueKey: 'GAM-42',
          title: 'Refactor lighting',
          status: 'in_review',
        ),
      ],
    );
  }

  @override
  Future<void> approveSession(
    String projectId,
    String sessionId, {
    required String requestId,
    required String decision,
    String? scope,
    String? reason,
  }) async {
    if (failNextApprove) {
      failNextApprove = false;
      throw StateError('Approval failed');
    }
    approvalCalls.add((
      sessionId: sessionId,
      requestId: requestId,
      decision: decision,
      scope: scope,
      reason: reason,
    ));
  }

  @override
  Future<void> answerSessionQuestion(
    String projectId,
    String sessionId, {
    required String requestId,
    required List<StudioQuestionAnswerItem> answers,
    bool cancel = false,
  }) async {
    questionCalls.add((
      sessionId: sessionId,
      requestId: requestId,
      answers: answers.map((a) => '${a.header}=${a.selected.join(',')}').toList(),
      cancel: cancel,
    ));
  }
}
