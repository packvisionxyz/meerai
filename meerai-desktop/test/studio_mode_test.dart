import 'dart:async';
import 'dart:convert';

import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/sse_client.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/features/studio/studio_controller.dart';
import 'package:meerai_desktop/features/studio/studio_template_gallery_dialog.dart';
import 'package:meerai_desktop/features/studio/viewports/studio_board_view.dart';
import 'package:meerai_desktop/features/studio/viewports/worker_jobs_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

class _FakeStudioBoardApiClient extends StudioApiClient {
  _FakeStudioBoardApiClient(this._changeRequests)
    : super(target: ServerTarget.local(port: 1));

  final List<StudioChangeRequestInfo> _changeRequests;
  final List<List<String>> reorderCalls = [];
  final List<({String subtaskId, String targetCrId, int targetIndex})>
  moveSubtaskCalls = [];

  @override
  Future<List<StudioBoardColumnInfo>> listBoardColumns(
    String projectId,
  ) async => StudioBoardColumnInfo.defaultColumns;

  @override
  Future<List<StudioInitiativeInfo>> listInitiatives(String projectId) async =>
      const [];

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async =>
      const [];

  @override
  Future<List<StudioChangeRequestInfo>> listChangeRequests(
    String projectId, {
    String? initiativeId,
    String? epicId,
    String? status,
  }) async => _changeRequests;

  @override
  Future<StudioChangeRequestDetailInfo> getChangeRequestDetail(
    String projectId,
    String crId, {
    int? logLimit,
    String? logBefore,
  }) async {
    final cr = _changeRequests.firstWhere((c) => c.id == crId);
    return StudioChangeRequestDetailInfo(
      changeRequest: cr,
      subtasks: cr.subtasks,
    );
  }

  @override
  Future<List<StudioChangeRequestInfo>> reorderChangeRequests(
    String projectId,
    List<String> orderedIds,
  ) async {
    reorderCalls.add(List<String>.from(orderedIds));
    return _changeRequests;
  }

  @override
  Future<StudioCrSubtaskInfo> moveChangeRequestSubtask(
    String projectId,
    String subtaskId, {
    required String targetChangeRequestId,
    required int targetIndex,
  }) async {
    moveSubtaskCalls.add((
      subtaskId: subtaskId,
      targetCrId: targetChangeRequestId,
      targetIndex: targetIndex,
    ));
    final cr = _changeRequests.firstWhere((c) => c.id == targetChangeRequestId);
    return cr.subtasks.firstWhere((s) => s.id == subtaskId);
  }
}

class _FakeStudioSseApiClient extends StudioApiClient {
  _FakeStudioSseApiClient() : super(target: ServerTarget.local(port: 1));

  final StreamController<SseEvent> sseController =
      StreamController<SseEvent>.broadcast();
  List<StudioJobInfo> jobs = const [];
  final StudioProjectInfo project = const StudioProjectInfo(
    id: 'stu_1',
    name: 'Test Studio',
    rootPath: '/tmp/studio-test',
    studioKind: 'dev',
    modules: ['dev'],
    targetRuntime: 'web',
    createdAtMs: 1,
    updatedAtMs: 1,
  );

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => sseController.stream;

  @override
  Future<List<StudioTemplateInfo>> fetchTemplates() async => const [];

  @override
  Future<List<StudioProjectInfo>> listProjects() async => [project];

  @override
  Future<StudioManifestDoc> getManifest(String projectId) async =>
      throw StateError('not needed');

  @override
  Future<List<StudioAssetInfo>> listAssets(
    String projectId, {
    String? kind,
  }) async => const [];

  @override
  Future<List<StudioProjectRepoInfo>> listProjectRepos(
    String projectId,
  ) async => const [];

  @override
  Future<StudioDirListing> listProjectFiles(
    String projectId, {
    String path = '',
    String? repo,
    bool showHidden = false,
  }) async => const StudioDirListing(
    projectId: 'stu_1',
    rootPath: '/tmp/studio-test',
    relPath: '',
    entries: [],
  );

  @override
  Future<List<StudioJobInfo>> listJobs(
    String projectId, {
    int limit = 100,
  }) async => jobs;
}

void main() {
  test(
    'studioCategoriesForModules adapts rail dynamically and StudioController reacts to SSE events',
    () async {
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
      expect(
        hybridCats,
        containsAll(['game_3d', 'video_timeline', 'audio_daw']),
      );

      final client = _FakeStudioSseApiClient();
      final controller = StudioController(client: client);
      addTearDown(() {
        controller.dispose();
        unawaited(client.sseController.close());
        client.dispose();
      });

      await controller.refresh();
      expect(controller.activeProject?.id, 'stu_1');

      client.jobs = const [
        StudioJobInfo(
          id: 'job_1',
          projectId: 'stu_1',
          jobKind: 'generate',
          workerRole: 'dev',
          status: 'running',
          promptText: 'implement',
          paramsJson: '{}',
          createdAtMs: 100,
        ),
      ];
      final initialBoardRev = controller.boardRevision;
      final initialRunsRev = controller.runsRevision;
      final initialThreadsRev = controller.threadsRevision;
      final initialWorkspaceRev = controller.workspaceRevision;

      client.sseController.add(
        SseEvent(
          data: jsonEncode({
            'type': 'job_activity_updated',
            'data': {
              'project_id': 'stu_1',
              'job_id': 'job_1',
              'status': 'running',
            },
          }),
        ),
      );
      await Future<void>.delayed(Duration.zero);
      await Future<void>.delayed(Duration.zero);
      expect(controller.boardRevision, initialBoardRev);
      expect(controller.runsRevision, initialRunsRev + 1);
      expect(controller.runningJobs.map((j) => j.id), ['job_1']);

      client.jobs = const [
        StudioJobInfo(
          id: 'job_1',
          projectId: 'stu_1',
          jobKind: 'generate',
          workerRole: 'dev',
          status: 'completed',
          promptText: 'implement',
          paramsJson: '{}',
          createdAtMs: 100,
        ),
      ];
      client.sseController.add(
        SseEvent(
          data: jsonEncode({
            'type': 'job_updated',
            'data': {
              'project_id': 'stu_1',
              'job_id': 'job_1',
              'status': 'completed',
            },
          }),
        ),
      );
      await Future<void>.delayed(Duration.zero);
      await Future<void>.delayed(Duration.zero);
      expect(controller.boardRevision, initialBoardRev + 1);
      expect(controller.runningJobs, isEmpty);

      client.sseController.add(
        SseEvent(
          data: jsonEncode({
            'type': 'thread_updated',
            'data': {
              'project_id': 'stu_1',
              'thread_id': 'thr_1',
              'status': 'idle',
            },
          }),
        ),
      );
      client.sseController.add(
        SseEvent(
          data: jsonEncode({
            'type': 'workspace_changed',
            'data': {
              'project_id': 'stu_1',
              'paths': ['src/main.ts'],
            },
          }),
        ),
      );
      await Future<void>.delayed(Duration.zero);
      expect(controller.threadsRevision, initialThreadsRev + 1);
      expect(controller.workspaceRevision, initialWorkspaceRev + 1);

      final beforeResync = controller.boardRevision;
      client.sseController.add(
        SseEvent(data: jsonEncode({'type': 'resync_required'})),
      );
      await Future<void>.delayed(Duration.zero);
      expect(controller.boardRevision, beforeResync + 1);
    },
  );

  testWidgets(
    'TemplateGalleryDialog and WorkerJobsView render modules, spend caps, and jobs',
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
          targetRuntime: 'ts_webgpu',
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
      expect(find.byKey(const Key('studio-worker-dev')), findsOneWidget);
      await tester.scrollUntilVisible(
        find.text('Game'),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expect(find.text('Game'), findsOneWidget);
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
    },
  );

  testWidgets(
    'StudioBoardView expands subtasks cleanly and sorts Done column by completedAtMs descending',
    (tester) async {
      FocusManager.instance.highlightStrategy =
          FocusHighlightStrategy.alwaysTraditional;
      addTearDown(() {
        FocusManager.instance.highlightStrategy =
            FocusHighlightStrategy.automatic;
      });
      final subtasks1 = [
        for (var i = 1; i <= 4; i++)
          StudioCrSubtaskInfo(
            id: 'st_1_$i',
            changeRequestId: 'cr_1',
            projectId: 'stu_1',
            roleId: 'dev',
            title: 'Subtask $i',
            status: 'pending',
            sortOrder: i,
          ),
      ];
      final subtasks2 = [
        const StudioCrSubtaskInfo(
          id: 'st_2_1',
          changeRequestId: 'cr_2',
          projectId: 'stu_1',
          roleId: 'dev',
          title: 'Running task',
          status: 'running',
          sortOrder: 1,
        ),
        for (var i = 2; i <= 4; i++)
          StudioCrSubtaskInfo(
            id: 'st_2_$i',
            changeRequestId: 'cr_2',
            projectId: 'stu_1',
            roleId: 'dev',
            title: 'Follow-up $i',
            status: 'pending',
            sortOrder: i,
          ),
      ];
      final client = _FakeStudioBoardApiClient([
        StudioChangeRequestInfo(
          id: 'cr_1',
          projectId: 'stu_1',
          issueKey: 'STU-1',
          title: 'Ticket one',
          status: 'planned',
          subtasks: subtasks1,
        ),
        StudioChangeRequestInfo(
          id: 'cr_2',
          projectId: 'stu_1',
          issueKey: 'STU-2',
          title: 'Ticket two',
          status: 'in_progress',
          subtasks: subtasks2,
        ),
      ]);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 1400,
              height: 900,
              child: StudioBoardView(client: client, projectId: 'stu_1'),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final expand1 = find.byKey(const Key('studio-cr-expand-cr_1'));
      final expand2 = find.byKey(const Key('studio-cr-expand-cr_2'));
      final subtask1Row = find.byKey(const Key('studio-subtask-row-st_1_1'));
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      addTearDown(mouse.removePointer);
      await mouse.addPointer(location: Offset.zero);

      await tester.tap(expand1, kind: PointerDeviceKind.mouse);
      for (var i = 0; i < 4; i++) {
        await tester.pump(const Duration(milliseconds: 40));
      }
      await tester.pumpAndSettle();
      expect(subtask1Row, findsOneWidget);

      await mouse.moveTo(tester.getCenter(subtask1Row));
      await tester.pump();
      await mouse.moveTo(tester.getCenter(expand1));
      await tester.pump();

      await tester.tap(
        find.byKey(const Key('studio-card-add-subtask-btn-cr_1')),
        kind: PointerDeviceKind.mouse,
      );
      await tester.pumpAndSettle();

      await tester.tap(expand1, kind: PointerDeviceKind.mouse);
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 40));
      }
      await tester.pumpAndSettle();
      expect(subtask1Row, findsNothing);

      await tester.tap(expand2, kind: PointerDeviceKind.mouse);
      for (var i = 0; i < 4; i++) {
        await tester.pump(const Duration(milliseconds: 40));
      }
      await tester.pumpAndSettle();

      await tester.tap(expand2, kind: PointerDeviceKind.mouse);
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 40));
      }
      await tester.pumpAndSettle();

      await tester.tap(expand2, kind: PointerDeviceKind.mouse);
      await tester.pump(const Duration(milliseconds: 40));
      await tester.tap(expand2, kind: PointerDeviceKind.mouse);
      await tester.pump(const Duration(milliseconds: 40));
      await tester.tap(expand2, kind: PointerDeviceKind.mouse);
      await tester.pumpAndSettle();
      await tester.tap(expand2, kind: PointerDeviceKind.mouse);
      await tester.pumpAndSettle();

      expect(expand1, findsOneWidget);
      expect(expand2, findsOneWidget);

      final doneClient = _FakeStudioBoardApiClient([
        const StudioChangeRequestInfo(
          id: 'done_oldest_completed',
          projectId: 'stu_1',
          issueKey: 'STU-1',
          title: 'Oldest completed',
          status: 'applied',
          sortOrder: 0,
          createdAtMs: 1000,
          updatedAtMs: 9000,
          completedAtMs: 2000,
        ),
        const StudioChangeRequestInfo(
          id: 'done_newest_completed',
          projectId: 'stu_1',
          issueKey: 'STU-2',
          title: 'Newest completed',
          status: 'applied',
          sortOrder: 2,
          createdAtMs: 1500,
          updatedAtMs: 5000,
          completedAtMs: 5000,
        ),
        const StudioChangeRequestInfo(
          id: 'done_mid_completed',
          projectId: 'stu_1',
          issueKey: 'STU-3',
          title: 'Middle completed',
          status: 'applied',
          sortOrder: 1,
          createdAtMs: 1200,
          updatedAtMs: 3500,
          completedAtMs: 3500,
        ),
      ]);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 1400,
              height: 700,
              child: StudioBoardView(
                key: const ValueKey('done-sort-board'),
                client: doneClient,
                projectId: 'stu_1',
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final newestY = tester
          .getTopLeft(
            find.byKey(const Key('studio-cr-card-done_newest_completed')),
          )
          .dy;
      final midY = tester
          .getTopLeft(
            find.byKey(const Key('studio-cr-card-done_mid_completed')),
          )
          .dy;
      final oldestY = tester
          .getTopLeft(
            find.byKey(const Key('studio-cr-card-done_oldest_completed')),
          )
          .dy;
      expect(newestY, lessThan(midY));
      expect(midY, lessThan(oldestY));
    },
  );

  testWidgets(
    'Long ticket and subtask queues auto-scroll during drag and reorder accurately',
    (tester) async {
      final subtasks = [
        for (var i = 0; i < 14; i++)
          StudioCrSubtaskInfo(
            id: 'st_$i',
            changeRequestId: 'cr_0',
            projectId: 'stu_1',
            roleId: 'dev',
            title: 'Subtask $i',
            status: 'pending',
            sortOrder: i,
          ),
      ];
      final crs = [
        for (var i = 0; i < 16; i++)
          StudioChangeRequestInfo(
            id: 'cr_$i',
            projectId: 'stu_1',
            issueKey: 'STU-${i + 1}',
            title: 'Ticket $i',
            status: 'planned',
            subtasks: i == 0 ? subtasks : const [],
          ),
      ];
      final client = _FakeStudioBoardApiClient(crs);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 1200,
              height: 520,
              child: StudioBoardView(client: client, projectId: 'stu_1'),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final boardScroll = find.byKey(const Key('studio-board-v-scroll'));
      final boardRect = tester.getRect(boardScroll);
      final boardScrollable = find
          .descendant(of: boardScroll, matching: find.byType(Scrollable))
          .first;
      final boardPos = tester.state<ScrollableState>(boardScrollable).position;
      expect(boardPos.pixels, 0.0);

      final firstCard = find.byKey(const Key('studio-cr-card-cr_0'));
      final drag = await tester.startGesture(tester.getCenter(firstCard));
      await drag.moveTo(Offset(boardRect.left + 150, boardRect.bottom - 18));
      for (var i = 0; i < 12; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(boardPos.pixels, greaterThan(0));

      final targetIdx = 5;
      final targetFinder = find.byKey(
        Key('studio-board-card-target-backlog-$targetIdx'),
      );
      final targetRect = tester.getRect(targetFinder);
      expect(targetRect.bottom, lessThanOrEqualTo(boardRect.bottom));
      expect(targetRect.top, greaterThanOrEqualTo(boardRect.top));
      await drag.moveTo(Offset(targetRect.center.dx, targetRect.bottom - 12));
      await tester.pump(const Duration(milliseconds: 50));
      await drag.up();
      await tester.pumpAndSettle();

      expect(client.reorderCalls, isNotEmpty);
      final expectedOrder = [
        for (var i = 1; i <= targetIdx; i++) 'cr_$i',
        'cr_0',
        for (var i = targetIdx + 1; i < 16; i++) 'cr_$i',
      ];
      expect(client.reorderCalls.last, expectedOrder);

      final movedFirstCard = find.byKey(const Key('studio-cr-card-cr_0'));
      await tester.tap(movedFirstCard);
      await tester.pumpAndSettle();

      final dialogScrollables = find.descendant(
        of: find.byType(Dialog),
        matching: find.byType(Scrollable),
      );
      final mainScrollable = dialogScrollables.first;
      final mainScrollRect = tester.getRect(mainScrollable);
      final mainPos = tester.state<ScrollableState>(mainScrollable).position;
      expect(mainPos.pixels, 0.0);

      final firstSubtask = find.byKey(const Key('studio-cr-subtask-row-st_0'));
      await tester.ensureVisible(firstSubtask);
      await tester.pumpAndSettle();
      final subStartPos = mainPos.pixels;
      final subDrag = await tester.startGesture(tester.getCenter(firstSubtask));
      await subDrag.moveTo(
        Offset(mainScrollRect.center.dx, mainScrollRect.bottom - 14),
      );
      for (
        var i = 0;
        i < 40 && mainPos.pixels < mainPos.maxScrollExtent - 20;
        i++
      ) {
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(mainPos.pixels, greaterThan(subStartPos));

      final tailDrop = find.byKey(
        const Key('studio-detail-subtask-tail-drop'),
      );
      await tester.pump(const Duration(milliseconds: 50));
      expect(tailDrop, findsOneWidget);
      await subDrag.moveTo(tester.getCenter(tailDrop));
      await tester.pump(const Duration(milliseconds: 50));
      await subDrag.up();
      await tester.pumpAndSettle();

      expect(client.moveSubtaskCalls, isNotEmpty);
      expect(client.moveSubtaskCalls.last.subtaskId, 'st_0');
      expect(client.moveSubtaskCalls.last.targetCrId, 'cr_0');
      expect(client.moveSubtaskCalls.last.targetIndex, 13);
    },
  );
}
