import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/hub_api_client.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/sse_client.dart';
import 'package:meerai_desktop/bridge/rust_bridge.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/daemon_lock.dart';
import 'package:meerai_desktop/features/hub/hub_mode_view.dart';
import 'package:meerai_desktop/features/hub/hub_settings_sections.dart';
import 'package:meerai_desktop/features/hub/hub_workspace_settings_dialog.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

import 'daemon_controller_test.dart';

class FakeHubApiClient extends HubApiClient {
  FakeHubApiClient({required super.target});

  final StreamController<SseEvent> sseController =
      StreamController<SseEvent>.broadcast();

  final List<HubWorkspace> workspaces = [];
  final List<HubAgent> agents = [];
  final List<WorkerTypeSummary> workerTypes = [];
  final List<HubRun> runs = [];
  final List<HubThreadSummary> threads = [];
  final Map<String, HubSessionEvents> sessionEvents = {};
  final List<HubInboxItem> inboxItems = [];
  final List<HubPermissionRequest> permissionRequests = [];
  final List<HubEnvRequest> envRequests = [];
  final List<HubTrigger> triggers = [];
  final List<HubMemory> memories = [];
  final List<HubWorkspaceBinaryStatus> workspaceBinaries = [];
  HubWorkspaceCatalog? catalog;

  final List<(String sessionId, String requestId, String decision)> decisions =
      [];
  final List<String?> permissionStatusQueries = [];
  final List<String?> envStatusQueries = [];
  final List<(String workspace, String binaryId)> installedBinaries = [];
  final List<(String workspace, String binaryId)> removedBinaries = [];
  final List<String> deletedThreads = [];
  final List<(String sessionId, String? focus, String? scope)>
  summarizedDeletedThreads = [];
  final List<String> createdThreadsForAgents = [];
  final List<String> ensuredOrchestrators = [];
  final List<(String agentId, Map<String, dynamic> patch)> updatedAgents = [];
  final List<(String workspace, String workerType)> spawnedWorkers = [];
  final List<(String workspace, String workerType, String? instructions)>
  savedPrompts = [];
  final List<String> deletedWorkspaces = [];
  int _nextThreadSeq = 1;
  int _nextWorkerSeq = 1;
  int workerTranscriptFetches = 0;

  @override
  Future<List<HubWorkspace>> listWorkspaces() async =>
      List.unmodifiable(workspaces);

  @override
  Future<HfDownloadStatus> fetchHfDownloadStatus() async =>
      const HfDownloadStatus(state: 'idle');

  @override
  Future<HfLibrarySnapshot> fetchHfModels() async => const HfLibrarySnapshot();

  @override
  Future<List<HubAgent>> listAgents({
    String? workspace,
    bool includeTerminated = false,
  }) async {
    return agents
        .where((a) {
          if (workspace != null && a.workspace != workspace) return false;
          if (!includeTerminated && a.isTerminated) return false;
          return true;
        })
        .toList(growable: false);
  }

  @override
  Future<List<WorkerTypeSummary>> listWorkerTypes(String workspace) async =>
      List.unmodifiable(workerTypes);

  @override
  Future<List<HubRun>> listRuns({
    String? workspace,
    String? agentId,
    bool includeDismissed = false,
    String? state,
    String? origin,
    int? limit,
    int? offset,
  }) async => List.unmodifiable(runs);

  @override
  Future<List<HubThreadSummary>> listAgentThreads(String agentId) async =>
      threads
          .where((t) => t.agentId.isEmpty || t.agentId == agentId)
          .toList(growable: false);

  @override
  Future<List<HubInboxItem>> listInbox({String? workspace}) async =>
      List.unmodifiable(inboxItems);

  @override
  Future<List<HubWorkspaceBinaryStatus>> listWorkspaceBinaries(
    String workspace,
  ) async => List.unmodifiable(workspaceBinaries);

  @override
  Future<HubWorkspaceBinaryStatus> installWorkspaceBinary({
    required String workspace,
    required String binaryId,
  }) async {
    installedBinaries.add((workspace, binaryId));
    final idx = workspaceBinaries.indexWhere((b) => b.id == binaryId);
    final updated = idx >= 0
        ? HubWorkspaceBinaryStatus(
            id: workspaceBinaries[idx].id,
            label: workspaceBinaries[idx].label,
            description: workspaceBinaries[idx].description,
            replaces: workspaceBinaries[idx].replaces,
            executable: workspaceBinaries[idx].executable,
            preferredRelPath: workspaceBinaries[idx].preferredRelPath,
            source: 'workspace',
            resolvedPath: workspaceBinaries[idx].workspaceBinPath,
            workspaceBinPath: workspaceBinaries[idx].workspaceBinPath,
            cacheBinPath: workspaceBinaries[idx].cacheBinPath,
            recommendedHosts: workspaceBinaries[idx].recommendedHosts,
            installable: workspaceBinaries[idx].installable,
          )
        : HubWorkspaceBinaryStatus(
            id: binaryId,
            label: binaryId,
            description: '',
            replaces: '',
            executable: binaryId,
            preferredRelPath: '.meerai/bin/$binaryId',
            source: 'workspace',
            resolvedPath: '$workspace/.meerai/bin/$binaryId',
            workspaceBinPath: '$workspace/.meerai/bin/$binaryId',
            installable: true,
          );
    if (idx >= 0) {
      workspaceBinaries[idx] = updated;
    } else {
      workspaceBinaries.add(updated);
    }
    return updated;
  }

  @override
  Future<HubWorkspaceBinaryStatus> removeWorkspaceBinary({
    required String workspace,
    required String binaryId,
  }) async {
    removedBinaries.add((workspace, binaryId));
    final idx = workspaceBinaries.indexWhere((b) => b.id == binaryId);
    final updated = idx >= 0
        ? HubWorkspaceBinaryStatus(
            id: workspaceBinaries[idx].id,
            label: workspaceBinaries[idx].label,
            description: workspaceBinaries[idx].description,
            replaces: workspaceBinaries[idx].replaces,
            executable: workspaceBinaries[idx].executable,
            preferredRelPath: workspaceBinaries[idx].preferredRelPath,
            source: 'hub_cache',
            resolvedPath: workspaceBinaries[idx].cacheBinPath,
            workspaceBinPath: workspaceBinaries[idx].workspaceBinPath,
            cacheBinPath: workspaceBinaries[idx].cacheBinPath,
            recommendedHosts: workspaceBinaries[idx].recommendedHosts,
            installable: workspaceBinaries[idx].installable,
          )
        : HubWorkspaceBinaryStatus(
            id: binaryId,
            label: binaryId,
            description: '',
            replaces: '',
            executable: binaryId,
            preferredRelPath: '.meerai/bin/$binaryId',
            source: 'none',
            workspaceBinPath: '$workspace/.meerai/bin/$binaryId',
            installable: true,
          );
    if (idx >= 0) {
      workspaceBinaries[idx] = updated;
    }
    return updated;
  }

  @override
  Future<List<HubPermissionRequest>> listPermissionRequests({
    String? workspace,
    String? status,
  }) async {
    permissionStatusQueries.add(status);
    return List.unmodifiable(permissionRequests);
  }

  @override
  Future<List<HubEnvRequest>> listEnvRequests({
    String? workspace,
    String? status,
  }) async {
    envStatusQueries.add(status);
    return List.unmodifiable(envRequests);
  }

  @override
  Future<List<HubTrigger>> listTriggers({
    String? workspace,
    String? agentId,
  }) async => List.unmodifiable(triggers);

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      const ProvidersCatalog();

  @override
  Future<List<HubNotification>> listNotifications() async => const [];

  @override
  Future<List<HubMemory>> listMemories(
    String workspace, {
    String? scope,
    String? query,
  }) async {
    if (scope == null || scope.isEmpty) return List.unmodifiable(memories);
    return memories.where((m) => m.scope == scope).toList(growable: false);
  }

  @override
  Future<HubWorkspaceCatalog> fetchWorkspaceCatalog(String workspace) async {
    return catalog ?? HubWorkspaceCatalog(workspace: workspace);
  }

  @override
  Future<HubSessionEvents> fetchSessionEvents(
    String sessionId, {
    int? before,
    int? limit,
  }) async {
    if (sessionId == 'worker-sess-1') {
      workerTranscriptFetches++;
    }
    return sessionEvents[sessionId] ?? HubSessionEvents(sessionId: sessionId);
  }

  @override
  Future<Map<String, dynamic>> runAgent(
    String agentId,
    String prompt, {
    bool newThread = false,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    const sid = 'sec-sess-1';
    threads.add(
      const HubThreadSummary(
        sessionId: sid,
        agentId: 'orch-1',
        title: 'Refactor auth',
      ),
    );
    sessionEvents[sid] = HubSessionEvents(
      sessionId: sid,
      status: 'idle',
      entries: [
        HubTranscriptEntry(type: 'user', id: 'u1', text: prompt),
        const HubTranscriptEntry(
          type: 'assistant',
          id: 'a1',
          text: 'Spawning an **implementer** worker for your request.',
        ),
      ],
    );
    agents.add(
      const HubAgent(
        id: 'worker-1',
        name: 'impl-auth',
        workspace: '/repo/demo',
        role: 'worker',
        state: 'active',
        workerType: 'implementer',
        lifecycle: 'ephemeral',
      ),
    );
    runs.add(
      const HubRun(
        id: 'run-w1',
        agentId: 'worker-1',
        sessionId: 'worker-sess-1',
        prompt: 'Update auth.rs',
        state: 'parked',
        parkedReason: 'approval',
      ),
    );
    sessionEvents['worker-sess-1'] = const HubSessionEvents(
      sessionId: 'worker-sess-1',
      status: 'idle',
      entries: [
        HubTranscriptEntry(
          type: 'assistant',
          id: 'wa1',
          text: 'Prepared edit to `auth.rs`. Awaiting approval.',
        ),
      ],
    );
    inboxItems.add(
      const HubInboxItem(
        kind: 'approval',
        sessionId: 'worker-sess-1',
        requestId: 'req-1',
        agentId: 'worker-1',
        agentName: 'impl-auth',
        workspace: '/repo/demo',
        runId: 'run-w1',
        title: 'Edit auth.rs',
        detail: 'Write 12 lines to src/auth.rs',
      ),
    );
    return {'session_id': sid};
  }

  @override
  Future<void> decideApproval(
    String sessionId,
    String requestId,
    String decisionType, {
    String? reason,
    String? scope,
    bool rerun = false,
    String? prompt,
  }) async {
    decisions.add((sessionId, requestId, decisionType));
    inboxItems.removeWhere((i) => i.requestId == requestId);
    final idx = agents.indexWhere((a) => a.id == 'worker-1');
    if (idx != -1) {
      agents[idx] = const HubAgent(
        id: 'worker-1',
        name: 'impl-auth',
        workspace: '/repo/demo',
        role: 'worker',
        state: 'terminated',
        workerType: 'implementer',
        lifecycle: 'ephemeral',
      );
    }
    final rIdx = runs.indexWhere((r) => r.id == 'run-w1');
    if (rIdx != -1) {
      runs[rIdx] = const HubRun(
        id: 'run-w1',
        agentId: 'worker-1',
        sessionId: 'worker-sess-1',
        prompt: 'Update auth.rs',
        state: 'done',
      );
    }
    sseController.add(
      const SseEvent(
        id: '2',
        data: '{"type":"run_updated","data":{"run":{"id":"run-w1"}}}',
      ),
    );
  }

  @override
  Future<HubThreadSummary> createAgentThread(
    String agentId, {
    String? title,
  }) async {
    createdThreadsForAgents.add(agentId);
    final sid = 'new-sess-${_nextThreadSeq++}';
    final created = HubThreadSummary(
      sessionId: sid,
      agentId: agentId,
      title: title,
      updatedAtMs: 5000 + _nextThreadSeq,
    );
    threads.insert(0, created);
    sessionEvents[sid] = HubSessionEvents(sessionId: sid);
    return created;
  }

  @override
  Future<HubAgent> ensureWorkspaceOrchestrator(String workspace) async {
    ensuredOrchestrators.add(workspace);
    final existingIdx = agents.indexWhere(
      (a) => a.workspace == workspace && a.isOrchestrator,
    );
    if (existingIdx != -1) {
      final prev = agents[existingIdx];
      final resumed = HubAgent(
        id: prev.id,
        name: prev.name,
        workspace: prev.workspace,
        role: 'orchestrator',
        state: 'active',
        lifecycle: 'orchestrator',
        instructions: prev.instructions,
      );
      agents[existingIdx] = resumed;
      return resumed;
    }
    final created = HubAgent(
      id: 'orch-ensured-${_nextWorkerSeq++}',
      name: 'assistant',
      workspace: workspace,
      role: 'orchestrator',
      state: 'active',
      lifecycle: 'orchestrator',
    );
    agents.insert(0, created);
    final wsIdx = workspaces.indexWhere((w) => w.workspace == workspace);
    if (wsIdx != -1) {
      final ws = workspaces[wsIdx];
      workspaces[wsIdx] = HubWorkspace(
        workspace: ws.workspace,
        name: ws.name,
        defaultProvider: ws.defaultProvider,
        defaultModel: ws.defaultModel,
        defaultEffort: ws.defaultEffort,
        orchestrator: created,
      );
    }
    return created;
  }

  @override
  Future<HubAgent> updateAgent(
    String agentId,
    Map<String, dynamic> patch,
  ) async {
    updatedAgents.add((agentId, patch));
    final idx = agents.indexWhere((a) => a.id == agentId);
    final prev = agents[idx];
    final next = HubAgent(
      id: prev.id,
      name: prev.name,
      workspace: prev.workspace,
      role: prev.role,
      state: prev.state,
      workerType: prev.workerType,
      lifecycle: prev.lifecycle,
      instructions: patch.containsKey('instructions')
          ? patch['instructions']?.toString()
          : prev.instructions,
      provider: patch.containsKey('provider')
          ? patch['provider']?.toString()
          : prev.provider,
      model: patch.containsKey('model')
          ? patch['model']?.toString()
          : prev.model,
      effort: patch.containsKey('effort')
          ? patch['effort']?.toString()
          : prev.effort,
      temperature: patch.containsKey('temperature')
          ? (patch['temperature'] as num?)?.toDouble()
          : prev.temperature,
      toolProfile: patch['tool_profile']?.toString() ?? prev.toolProfile,
      approvalMode: patch['approval_mode']?.toString() ?? prev.approvalMode,
      workspaceIsolation:
          patch['workspace_isolation']?.toString() ?? prev.workspaceIsolation,
      notifyManager: patch['notify_manager']?.toString() ?? prev.notifyManager,
    );
    agents[idx] = next;
    return next;
  }

  @override
  Future<HubAgent> spawnWorker({
    required String workspace,
    required String workerType,
    String? instructionsExtra,
    String? provider,
    String? model,
    int? idleTtlSecs,
    String? workspaceIsolation,
  }) async {
    spawnedWorkers.add((workspace, workerType));
    final id = 'spawned-$workerType-${_nextWorkerSeq++}';
    final worker = HubAgent(
      id: id,
      name: '$workerType-${_nextWorkerSeq - 1}',
      workspace: workspace,
      role: 'worker',
      state: 'active',
      workerType: workerType,
      lifecycle: 'ephemeral',
      approvalMode: 'ask',
      toolProfile: workerType == 'explorer' ? 'readonly' : 'full',
    );
    agents.add(worker);
    return worker;
  }

  @override
  Future<List<WorkerTypeSummary>> saveWorkerTypePrompt({
    required String workspace,
    required String workerType,
    String? instructions,
    bool? updateInstructions,
    bool updateConfig = false,
    bool resetConfig = false,
    String? provider,
    String? model,
    String? effort,
    double? temperature,
    String? toolProfile,
    String? approvalMode,
    String? workspaceIsolation,
    String? notifyManager,
  }) async {
    savedPrompts.add((workspace, workerType, instructions));
    return List.unmodifiable(workerTypes);
  }

  @override
  Future<HubMemory> saveMemory({
    required String workspace,
    String? scope,
    String? id,
    required String kind,
    required String title,
    required String body,
    bool pinned = false,
  }) async {
    final resolvedScope = (scope == null || scope.isEmpty)
        ? 'workspace'
        : scope;
    if (id != null && id.isNotEmpty) {
      final idx = memories.indexWhere((m) => m.id == id);
      if (idx != -1) {
        final updated = HubMemory(
          id: id,
          projectRoot: workspace,
          scope: resolvedScope,
          kind: kind,
          title: title,
          body: body,
          pinned: pinned,
        );
        memories[idx] = updated;
        return updated;
      }
    }
    final created = HubMemory(
      id: 'mem-${memories.length + 1}',
      projectRoot: workspace,
      scope: resolvedScope,
      kind: kind,
      title: title,
      body: body,
      pinned: pinned,
    );
    memories.add(created);
    return created;
  }

  @override
  Future<void> deleteThread(String sessionId) async {
    deletedThreads.add(sessionId);
    threads.removeWhere((t) => t.sessionId == sessionId);
  }

  @override
  Future<HubSummarizeDeleteResult> summarizeAndDeleteThread(
    String sessionId, {
    String? focus,
    String? scope,
  }) async {
    summarizedDeletedThreads.add((sessionId, focus, scope));
    threads.removeWhere((t) => t.sessionId == sessionId);
    final resolvedScope = (scope == null || scope.isEmpty)
        ? 'workspace'
        : scope;
    final mem = HubMemory(
      id: 'sum-${memories.length + 1}',
      projectRoot: workspaces.first.workspace,
      scope: resolvedScope,
      kind: 'progress',
      title: 'Summary of $sessionId',
      body: focus ?? 'Summary kept in Hub Brain.',
    );
    memories.add(mem);
    return HubSummarizeDeleteResult(
      deleted: true,
      summary: mem.body,
      usedModel: false,
      memory: mem,
    );
  }

  @override
  Future<void> deleteWorkspace(String workspace) async {
    deletedWorkspaces.add(workspace);
    workspaces.removeWhere((w) => w.workspace == workspace);
  }

  @override
  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) => sseController.stream;

  @override
  void close() {
    unawaited(sseController.close());
    super.close();
  }
}

void main() {
  testWidgets(
    'AC-8: Secretary chat spawns inline worker and approval cards, approves live, and confirms destructive actions',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 820));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final bridge = MeeraiRustBridge.open();
      expect(bridge.isNativeLoaded, isTrue);

      late Directory tempDir;
      late DaemonController daemonController;
      late FakeHubApiClient fakeHub;

      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_hub_test_');
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config/meerai',
          dataDir: '${tempDir.path}/data/meerai',
        );
        final api = FakeDaemonApiClient()
          ..health = const HealthInfo(
            status: 'ok',
            port: 28860,
            exposure: 'local_only',
            hubEnabled: true,
          );
        daemonController = DaemonController(
          paths: paths,
          apiClient: api,
          secretStore: FakeSecretStore(),
          lockReader: FakeDaemonLockReader()
            ..nextLock = const DaemonLockInfo(
              pid: 5555,
              port: 28860,
              startedAtMs: 1000,
            ),
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await daemonController.initialize();
      });

      fakeHub = FakeHubApiClient(target: ServerTarget.local(port: 28860));
      const orch = HubAgent(
        id: 'orch-1',
        name: 'secretary',
        workspace: '/repo/demo',
        role: 'orchestrator',
        state: 'active',
        lifecycle: 'orchestrator',
      );
      fakeHub.workspaces.add(
        const HubWorkspace(
          workspace: '/repo/demo',
          name: 'demo',
          orchestrator: orch,
          discovery: HubWorkspaceDiscovery(mcpTrust: 'needs_trust'),
        ),
      );
      fakeHub.agents.add(orch);
      fakeHub.agents.add(
        const HubAgent(
          id: 'old-worker',
          name: 'PackVision-explorer',
          workspace: '/repo/demo',
          role: 'worker',
          state: 'terminated',
          workerType: 'custom',
          lifecycle: 'ephemeral',
        ),
      );
      fakeHub.workerTypes.add(
        const WorkerTypeSummary(
          id: 'implementer',
          title: 'Implementer',
          summary: 'Writes code',
          toolProfile: 'full',
          approvalMode: 'ask',
        ),
      );
      fakeHub.memories.add(
        const HubMemory(
          id: 'mem-1',
          projectRoot: '/repo/demo',
          scope: 'worker_type:implementer',
          kind: 'fact',
          title: 'Auth convention',
          body: 'Use constant-time token comparison.',
        ),
      );

      fakeHub.permissionRequests.addAll(const [
        HubPermissionRequest(
          id: 'perm-pending',
          workspace: '/repo/demo',
          workerId: 'w-1',
          workerName: 'worker-1',
          kind: 'tool',
          target: 'shell',
          requestedLevel: 'allow',
          reason: 'Run tests',
          status: 'pending_orchestrator',
        ),
        HubPermissionRequest(
          id: 'perm-denied',
          workspace: '/repo/demo',
          workerId: 'w-1',
          workerName: 'worker-1',
          kind: 'tool',
          target: 'rm',
          requestedLevel: 'allow',
          reason: 'Already resolved',
          status: 'denied',
        ),
      ]);
      fakeHub.envRequests.addAll(const [
        HubEnvRequest(
          id: 'env-resolved',
          workspace: '/repo/demo',
          workerId: 'w-1',
          workerName: 'worker-1',
          key: 'OLD_TOKEN',
          description: 'Already resolved',
          isSecret: true,
          kind: 'missing',
          reason: 'done',
          status: 'approved',
        ),
      ]);

      addTearDown(() async {
        await tester.runAsync(() async {
          daemonController.dispose();
          if (await tempDir.exists()) {
            await tempDir.delete(recursive: true);
          }
        });
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.light),
          home: Scaffold(
            body: HubModeView(
              daemonController: daemonController,
              bridge: bridge,
              clientFactory: (_) => fakeHub,
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(fakeHub.permissionStatusQueries, isNotEmpty);
      expect(fakeHub.permissionStatusQueries, everyElement(isNull));
      expect(fakeHub.envStatusQueries, isNotEmpty);
      expect(fakeHub.envStatusQueries, everyElement(isNull));
      expect(
        find.byKey(const Key('permission-card-perm-pending')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('permission-card-perm-denied')),
        findsNothing,
      );
      expect(find.byKey(const Key('env-card-env-resolved')), findsNothing);
      expect(find.byKey(const Key('worker-card-old-worker')), findsNothing);

      expect(find.byKey(const Key('hub-tab-team')), findsNothing);
      expect(find.byKey(const Key('hub-tab-work')), findsNothing);
      expect(find.byKey(const Key('hub-tab-workspace')), findsNothing);
      expect(find.text('How can I help with demo?'), findsNothing);
      fakeHub.permissionRequests.clear();
      fakeHub.envRequests.clear();

      await tester.enterText(
        find.byKey(const Key('hub-composer-input')),
        'Update auth handling',
      );
      await tester.tap(find.byKey(const Key('hub-send-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      expect(find.text('Update auth handling'), findsOneWidget);
      expect(find.byKey(const Key('hub-helpers-bar-toggle')), findsOneWidget);
      expect(find.byKey(const Key('worker-card-old-worker')), findsNothing);
      expect(find.byKey(const Key('inbox-card-req-1')), findsOneWidget);

      await tester.tap(find.byKey(const Key('hub-helpers-bar-toggle')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      expect(find.textContaining('Implementer'), findsAtLeastNWidgets(1));
      expect(find.byKey(const Key('worker-card-worker-1')), findsOneWidget);
      expect(find.byKey(const Key('worker-card-old-worker')), findsNothing);

      await tester.tap(find.byKey(const Key('worker-card-toggle-worker-1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(fakeHub.workerTranscriptFetches, 1);
      expect(find.textContaining('Awaiting approval'), findsOneWidget);

      await tester.tap(find.byKey(const Key('approve-req-1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      expect(fakeHub.decisions, [('worker-sess-1', 'req-1', 'accept')]);
      expect(find.byKey(const Key('inbox-card-req-1')), findsNothing);
      expect(find.byKey(const Key('worker-card-worker-1')), findsNothing);
      expect(find.text('Stopped'), findsNothing);

      await tester.tap(find.byKey(const Key('delete-thread-sec-sess-1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.text('Delete conversation?'), findsOneWidget);
      expect(
        find.byKey(const Key('confirm-summarize-delete-thread-button')),
        findsOneWidget,
      );
      await tester.tap(find.text('Cancel'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(fakeHub.deletedThreads, isEmpty);

      await tester.tap(find.byKey(const Key('delete-thread-sec-sess-1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      await tester.tap(find.byKey(const Key('confirm-delete-thread-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(fakeHub.deletedThreads, ['sec-sess-1']);

      await tester.tap(find.byKey(const Key('hub-workspace-settings-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(find.byKey(const Key('ws-settings-search')), findsOneWidget);
      expect(find.text('Hub Workspace'), findsOneWidget);
      expect(find.byKey(const Key('ws-nav-general')), findsOneWidget);
      expect(find.byKey(const Key('ws-nav-team')), findsOneWidget);
      expect(find.byKey(const Key('ws-nav-tasks')), findsOneWidget);
      expect(find.byKey(const Key('ws-nav-automations')), findsOneWidget);
      expect(find.byKey(const Key('ws-nav-knowledge')), findsOneWidget);
      expect(find.byKey(const Key('ws-nav-safety')), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('ws-settings-search')),
        'automations',
      );
      await tester.pump();
      expect(find.byKey(const Key('ws-nav-automations')), findsOneWidget);
      expect(find.byKey(const Key('ws-nav-team')), findsNothing);
      await tester.enterText(find.byKey(const Key('ws-settings-search')), '');
      await tester.pump();

      await tester.tap(find.byKey(const Key('ws-nav-team')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(
        find.descendant(
          of: find.byType(HubWorkspaceSettingsDialog),
          matching: find.text('Assistant'),
        ),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('ws-nav-automations')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(
        find.byKey(const Key('hub-automation-preset-dropdown')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('ws-nav-knowledge')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tap(find.byKey(const Key('hub-memory-scope-dropdown')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(find.text('Implementer memory'), findsAtLeastNWidgets(1));
      await tester.tap(find.text('Implementer memory').last);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(find.text('Auth convention'), findsOneWidget);

      await tester.tap(find.byKey(const Key('ws-nav-general')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      final generalListView = find
          .descendant(
            of: find.byType(HubWorkspaceSettingsDialog),
            matching: find.byType(ListView),
          )
          .last;
      final generalScrollable = find
          .descendant(of: generalListView, matching: find.byType(Scrollable))
          .first;
      await tester.scrollUntilVisible(
        find.byKey(const Key('delete-workspace-button')),
        200,
        scrollable: generalScrollable,
      );
      await tester.pump();
      await tester.tap(find.byKey(const Key('delete-workspace-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.text('Delete workspace?'), findsOneWidget);
      await tester.tap(find.text('Cancel'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(fakeHub.deletedWorkspaces, isEmpty);

      await tester.tap(find.byKey(const Key('delete-workspace-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      await tester.tap(
        find.byKey(const Key('confirm-delete-workspace-button')),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(fakeHub.deletedWorkspaces, ['/repo/demo']);
    },
  );

  test('formatHumanSchedule converts cron expressions into plain English', () {
    expect(formatHumanSchedule('0 * * * *'), 'Every hour');
    expect(formatHumanSchedule('*/15 * * * *'), 'Every 15 minutes');
    expect(formatHumanSchedule('0 7 * * *'), 'Every day at 7:00');
    expect(formatHumanSchedule('30 9 * * 1-5'), 'Weekdays at 9:30');
    expect(formatHumanSchedule('0 8 * * 1'), 'Every Monday at 8:00');
    expect(formatHumanSchedule('0 8 1 * *'), '0 8 1 * *');
  });

  testWidgets(
    'HubWorkspaceRail lists all workspaces and keeps order on selection',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 820));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory tempDir;
      late DaemonController daemonController;

      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp(
          'meerai_hub_rail_test_',
        );
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config/meerai',
          dataDir: '${tempDir.path}/data/meerai',
        );
        final api = FakeDaemonApiClient()
          ..health = const HealthInfo(
            status: 'ok',
            port: 28860,
            exposure: 'local_only',
            hubEnabled: true,
          );
        daemonController = DaemonController(
          paths: paths,
          apiClient: api,
          secretStore: FakeSecretStore(),
          lockReader: FakeDaemonLockReader()
            ..nextLock = const DaemonLockInfo(
              pid: 5556,
              port: 28860,
              startedAtMs: 1000,
            ),
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await daemonController.initialize();
      });

      final fakeHub = FakeHubApiClient(target: ServerTarget.local(port: 28860));
      const demoOrch = HubAgent(
        id: 'orch-demo',
        name: 'assistant',
        workspace: '/repo/demo',
        role: 'orchestrator',
        state: 'active',
        lifecycle: 'orchestrator',
      );
      const opsOrch = HubAgent(
        id: 'orch-ops',
        name: 'assistant',
        workspace: '/repo/ops',
        role: 'orchestrator',
        state: 'active',
        lifecycle: 'orchestrator',
      );
      fakeHub.workspaces.addAll(const [
        HubWorkspace(
          workspace: '/repo/demo',
          name: 'demo',
          orchestrator: demoOrch,
        ),
        HubWorkspace(
          workspace: '/repo/ops',
          name: 'ops',
          orchestrator: opsOrch,
        ),
      ]);
      fakeHub.agents.addAll(const [demoOrch, opsOrch]);
      fakeHub.threads.addAll(const [
        HubThreadSummary(
          sessionId: 'demo-chat-1',
          agentId: 'orch-demo',
          title: 'Demo planning',
          updatedAtMs: 2000,
        ),
        HubThreadSummary(
          sessionId: 'ops-chat-1',
          agentId: 'orch-ops',
          title: 'Ops triage',
          updatedAtMs: 1000,
        ),
      ]);

      addTearDown(() async {
        await tester.runAsync(() async {
          daemonController.dispose();
          if (await tempDir.exists()) {
            await tempDir.delete(recursive: true);
          }
        });
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: HubModeView(
              daemonController: daemonController,
              bridge: MeeraiRustBridge.open(),
              clientFactory: (_) => fakeHub,
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      expect(find.byKey(const Key('hub-workspace-dropdown')), findsNothing);
      expect(find.byKey(const Key('hub-workspace-group-demo')), findsOneWidget);
      expect(find.byKey(const Key('hub-workspace-group-ops')), findsOneWidget);
      expect(find.text('Demo planning'), findsOneWidget);
      expect(find.text('Ops triage'), findsOneWidget);

      final demoYBefore = tester
          .getTopLeft(find.byKey(const Key('hub-workspace-group-demo')))
          .dy;
      final opsYBefore = tester
          .getTopLeft(find.byKey(const Key('hub-workspace-group-ops')))
          .dy;
      expect(demoYBefore, lessThan(opsYBefore));

      await tester.tap(find.text('Ops triage'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      expect(
        tester.getTopLeft(find.byKey(const Key('hub-workspace-group-demo'))).dy,
        demoYBefore,
      );
      expect(
        tester.getTopLeft(find.byKey(const Key('hub-workspace-group-ops'))).dy,
        opsYBefore,
      );
    },
  );
}
