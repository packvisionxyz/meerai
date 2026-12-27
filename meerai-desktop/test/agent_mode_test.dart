import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/agent_api_client.dart';
import 'package:meerai_desktop/api/api_errors.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/sse_client.dart';
import 'package:meerai_desktop/bridge/rust_bridge.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/daemon_lock.dart';
import 'package:meerai_desktop/shell/file_drop_service.dart';
import 'package:meerai_desktop/features/agent/agent_controller.dart';
import 'package:meerai_desktop/features/agent/agent_drawer_panel.dart';
import 'package:meerai_desktop/features/agent/agent_mode_view.dart';
import 'package:meerai_desktop/features/agent/agent_session_rail.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/model_picker_dialog.dart';
import 'package:meerai_desktop/ui/widgets/composer_draft_store.dart';

import 'daemon_controller_test.dart';

class FakeAgentApiClient extends AgentApiClient {
  FakeAgentApiClient({required super.target});

  final StreamController<SseEvent> sseController =
      StreamController<SseEvent>.broadcast();

  String workspaceRoot = '/repo/agent-demo';
  String gitBranch = 'main';
  final List<String> workspaceFiles = ['src/main.rs', 'README.md'];
  final List<AgentFileChange> fileChanges = [
    const AgentFileChange(status: 'M', path: 'src/main.rs', unstaged: true),
    const AgentFileChange(status: 'M', path: 'README.md', unstaged: true),
  ];
  final List<AgentTranscriptEntry> entries = [];
  final List<AgentApprovalRequest> approvals = [];
  final List<(String reqId, String decision, String? scope)> approvalDecisions =
      [];
  final List<(String path, bool stage)> stageCalls = [];
  final List<(String turnId, String scope)> rewindCalls = [];
  final List<String> switchedWorkspaces = [];
  final List<String> promptsSent = [];
  final List<List<Map<String, dynamic>>> attachmentsSent = [];
  final List<(String sessionId, String? turnId)> forkCalls = [];

  AgentSessionSummary get _summary => AgentSessionSummary(
        id: 'ses-1',
        title: 'Demo session',
        provider: 'anthropic',
        model: 'claude-sonnet',
        cwd: workspaceRoot,
        approvalMode: 'ask',
        status: 'idle',
      );

  AgentSessionDetail get _detail => AgentSessionDetail(
        summary: _summary,
        entries: List.unmodifiable(entries),
        pendingApprovals: List.unmodifiable(approvals),
      );

  @override
  Future<AgentSnapshot> fetchSnapshot() async {
    return AgentSnapshot(
      eventId: 1,
      activeSessionId: 'ses-1',
      sessions: [_summary],
      activeSession: _detail,
      fileChanges: List.unmodifiable(fileChanges),
      hostInfo: AgentHostInfo(
        workspaceRoot: workspaceRoot,
        gitBranch: gitBranch,
      ),
    );
  }

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async =>
      _detail;

  @override
  Future<List<CommandItem>> fetchCommands() async => const [];

  @override
  Future<List<String>> listWorkspaceFiles() async =>
      List.unmodifiable(workspaceFiles);

  @override
  Future<List<AgentFileChange>> listFileChanges() async =>
      List.unmodifiable(fileChanges);

  @override
  Future<List<AgentStoredSession>> listSessionHistory() async => const [];

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      const ProvidersCatalog();

  @override
  Future<HfDownloadStatus> fetchHfDownloadStatus() async =>
      const HfDownloadStatus(state: 'idle');

  @override
  Future<HfLibrarySnapshot> fetchHfModels() async =>
      const HfLibrarySnapshot();

  @override
  Future<AgentSessionSummary> createSession({
    String? cwd,
    String? acpPreset,
  }) async {
    if (cwd != null && cwd.isNotEmpty) {
      workspaceRoot = cwd;
    }
    return _summary;
  }

  @override
  Future<AgentSessionSummary> switchWorkspace(
    String sessionId,
    String path,
  ) async {
    switchedWorkspaces.add(path);
    workspaceRoot = path;
    return _summary;
  }

  @override
  Future<AgentSessionSummary> forkSession(
    String sessionId, {
    String? turnId,
  }) async {
    forkCalls.add((sessionId, turnId));
    return _summary;
  }

  @override
  Future<void> submitPrompt(
    String sessionId,
    String text, {
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    promptsSent.add(text);
    attachmentsSent.add(List<Map<String, dynamic>>.from(attachments));
    entries.add(
      AgentTranscriptEntry(
        type: 'user',
        id: 'u1',
        turnId: 'turn-1',
        text: text,
      ),
    );
    entries.add(
      const AgentTranscriptEntry(
        type: 'assistant',
        id: 'a1',
        text: 'Prepared edit.\n\n```rust\nfn main() {}\n```',
      ),
    );
    approvals.add(
      const AgentApprovalRequest(
        requestId: 'apr-1',
        turnId: 'turn-1',
        kind: 'toolCall',
        title: 'Write src/main.rs',
        detail: 'Replace greeting in src/main.rs',
      ),
    );
  }

  @override
  Future<void> decideApproval(
    String sessionId,
    String requestId,
    String decisionType, {
    String? scope,
    String? reason,
  }) async {
    approvalDecisions.add((requestId, decisionType, scope));
    approvals.removeWhere((a) => a.requestId == requestId);
    const toolEntry = AgentTranscriptEntry(
      type: 'tool',
      id: 'tool-write-1',
      turnId: 'turn-1',
      name: 'code-write_file',
      args: '{"path":"src/main.rs"}',
      status: 'completed',
    );
    entries.add(toolEntry);
    sseController.add(
      SseEvent(
        id: 'tool-write-1',
        data: jsonEncode({
          'type': 'entryCompleted',
          'data': {
            'sessionId': sessionId,
            'entry': {
              'type': 'tool',
              'id': 'tool-write-1',
              'turnId': 'turn-1',
              'name': 'code-write_file',
              'args': '{"path":"src/main.rs"}',
              'status': 'completed',
            },
          },
        }),
      ),
    );
  }

  @override
  Future<AgentFileDiff> fetchFileDiff(
    String path, {
    String status = 'M',
  }) async {
    return AgentFileDiff(
      path: path,
      status: 'M',
      additions: 1,
      deletions: 1,
      rows: const [
        AgentDiffRow(kind: 'hunkHeader', hunkText: '@@ -1 +1 @@'),
        AgentDiffRow(kind: 'removed', leftText: '-fn old() {}'),
        AgentDiffRow(kind: 'added', rightText: '+fn main() {}'),
      ],
    );
  }

  @override
  Future<void> stageFile(String path, {required bool stage}) async {
    stageCalls.add((path, stage));
    final idx = fileChanges.indexWhere((c) => c.path == path);
    if (idx != -1) {
      fileChanges[idx] = AgentFileChange(
        status: 'M',
        path: path,
        staged: stage,
        unstaged: !stage,
      );
    }
  }

  @override
  Future<String?> rewindSession(
    String sessionId,
    String turnId, {
    String scope = 'both',
  }) async {
    rewindCalls.add((turnId, scope));
    return 'Fix src/main.rs';
  }

  @override
  Stream<SseEvent> subscribeEvents({String? lastEventId}) =>
      sseController.stream;

  @override
  void close() {
    unawaited(sseController.close());
    super.close();
  }
}

void main() {
  setUp(() => ComposerDraftStore.instance.clearAll());

  testWidgets(
      'AC-9: Agent mode supports / and @ autocomplete, TUI-parity approvals, diff staging, and confirmed rewind',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(1280, 820));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final bridge = MeeraiRustBridge.open();
    expect(bridge.isNativeLoaded, isTrue);

    late Directory tempDir;
    late DaemonController daemonController;

    await tester.runAsync(() async {
      tempDir = await Directory.systemTemp.createTemp('meerai_agent_test_');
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
            pid: 6666,
            port: 28860,
            startedAtMs: 1000,
          ),
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await daemonController.initialize();
    });

    final fakeAgent = FakeAgentApiClient(target: ServerTarget.local(port: 28860));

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
          body: AgentModeView(
            daemonController: daemonController,
            bridge: bridge,
            clientFactory: (_) => fakeAgent,
          ),
        ),
      ),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 120));

    expect(find.text('agent-demo'), findsAtLeastNWidgets(1));

    await tester.tap(find.byKey(const Key('agent-open-folder-button')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    await tester.enterText(
      find.byKey(const Key('agent-workspace-path-input')),
      '/repo/next-workspace',
    );
    await tester.tap(find.byKey(const Key('confirm-open-workspace-button')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(fakeAgent.switchedWorkspaces, ['/repo/next-workspace']);

    await tester.enterText(
      find.byKey(const Key('agent-composer-input')),
      '/he',
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(const Key('slash-autocomplete-popup')), findsOneWidget);
    expect(find.text('/help'), findsOneWidget);

    await tester.enterText(
      find.byKey(const Key('agent-composer-input')),
      '@main',
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(const Key('mention-autocomplete-popup')), findsOneWidget);
    expect(find.text('src/main.rs'), findsOneWidget);

    await tester.enterText(
      find.byKey(const Key('agent-composer-input')),
      'Update src/main.rs',
    );
    await tester.tap(find.byKey(const Key('agent-send-button')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));

    expect(fakeAgent.promptsSent, ['Update src/main.rs']);
    expect(find.text('Update src/main.rs'), findsOneWidget);
    expect(find.byKey(const Key('agent-approval-apr-1')), findsOneWidget);
    expect(find.text('Allow once (y)'), findsOneWidget);
    expect(find.text('Allow turn (t)'), findsOneWidget);
    expect(find.text('Allow session (a)'), findsOneWidget);
    expect(find.text('Decline (n)'), findsOneWidget);

    await tester.tap(find.byKey(const Key('agent-approve-a-apr-1')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(
      fakeAgent.approvalDecisions,
      [('apr-1', 'acceptForSession', 'session')],
    );
    expect(find.byKey(const Key('agent-approval-apr-1')), findsNothing);

    await tester.tap(find.byKey(const Key('agent-open-files-button')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(find.byKey(const Key('agent-drawer-panel')), findsOneWidget);
    expect(find.byKey(const Key('agent-drawer-tab-files')), findsOneWidget);

    await tester.tap(find.byKey(const Key('agent-open-diff-button')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(find.byKey(const Key('agent-drawer-panel')), findsOneWidget);
    final drawerPanel = tester.widget<Container>(
      find.byKey(const Key('agent-drawer-panel')),
    );
    expect(drawerPanel.color, Colors.transparent);
    final drawerTabBar = tester.widget<Container>(
      find.byKey(const Key('agent-drawer-tab-bar')),
    );
    expect(drawerTabBar.color, Colors.transparent);
    expect(drawerTabBar.decoration, isNull);
    expect(find.byKey(const Key('drawer-quick-actions-row')), findsOneWidget);
    expect(find.byKey(const Key('drawer-tab-strip-row')), findsOneWidget);
    final quickRect = tester.getRect(
      find.byKey(const Key('drawer-quick-actions-row')),
    );
    final stripRect = tester.getRect(
      find.byKey(const Key('drawer-tab-strip-row')),
    );
    expect(stripRect.top, greaterThanOrEqualTo(quickRect.bottom));
    expect(stripRect.width, equals(quickRect.width));
    expect(find.byKey(const Key('diff-file-README.md')), findsOneWidget);
    await tester.tap(find.byKey(const Key('diff-file-src/main.rs')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(find.textContaining('+fn main() {}'), findsOneWidget);

    await tester.tap(find.byKey(const Key('stage-file-src/main.rs')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(fakeAgent.stageCalls, [('src/main.rs', true)]);

    await tester.tap(find.byKey(const Key('rewind-turn-turn-1')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    expect(find.text('Rewind turn?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(fakeAgent.rewindCalls, isEmpty);

    await tester.tap(find.byKey(const Key('rewind-turn-turn-1')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    await tester.tap(find.byKey(const Key('confirm-rewind-button')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(fakeAgent.rewindCalls, [('turn-1', 'both')]);

    expect(find.text('New task'), findsOneWidget);
    expect(
      find.byKey(const Key('agent-project-group-next-workspace')),
      findsOneWidget,
    );
    expect(find.byKey(const Key('pinned-prompt-card')), findsNothing);
    expect(find.text('Update src/main.rs'), findsOneWidget);
    expect(find.byKey(const Key('diff-mode-toggle')), findsOneWidget);
    await tester.tap(find.text('Split'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(tester.takeException(), isNull);

    await tester.tap(find.byKey(const Key('agent-drawer-tab-artifact')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(const Key('agent-drawer-tab-artifact')), findsOneWidget);

    await tester.tap(find.byKey(const Key('agent-drawer-new-tab')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(const Key('agent-drawer-launcher-search')), findsOneWidget);

    await tester.tap(find.byKey(const Key('launcher-open-context')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('Context window'), findsOneWidget);

    await tester.tap(find.byKey(const Key('agent-drawer-tab-terminal')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(find.text('Terminal'), findsAtLeastNWidgets(1));
    expect(find.byKey(const Key('agent-terminal-input')), findsNothing);
    expect(tester.takeException(), isNull);

    final terminalTabChip = find.byWidgetPredicate(
      (w) =>
          w.key is ValueKey<String> &&
          (w.key as ValueKey<String>).value.startsWith('agent-drawer-tab-terminal-'),
    );
    expect(terminalTabChip, findsOneWidget);
    final terminalKey = tester.widget(terminalTabChip).key as ValueKey<String>;
    final terminalTabId = terminalKey.value.replaceFirst(
      'agent-drawer-tab-terminal-',
      '',
    );

    await tester.tap(find.byKey(const Key('agent-drawer-tab-artifact')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(find.byKey(const Key('agent-drawer-tab-terminal')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(terminalKey), findsOneWidget);
    expect(terminalTabChip, findsOneWidget);

    await tester.tap(find.byTooltip('Hide pane'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(const Key('agent-drawer-panel')), findsNothing);

    await tester.tap(find.byKey(const Key('agent-open-files-button')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    expect(find.byKey(const Key('agent-drawer-panel')), findsOneWidget);
    expect(find.byKey(const Key('agent-drawer-tab-files')), findsOneWidget);

    await tester.tap(find.byKey(const Key('agent-open-diff-button')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(terminalKey), findsOneWidget);

    final closeFinder = find.byKey(Key('close-drawer-tab-$terminalTabId'));
    final opacityBefore = tester
        .widget<AnimatedOpacity>(
          find.ancestor(
            of: closeFinder,
            matching: find.byType(AnimatedOpacity),
          ).first,
        )
        .opacity;
    expect(opacityBefore, 0.0);

    await tester.ensureVisible(find.byKey(terminalKey));
    await tester.pump();
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    await tester.pump();
    addTearDown(mouse.removePointer);
    await mouse.moveTo(tester.getCenter(find.byKey(terminalKey)));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 150));
    final opacityHovered = tester
        .widget<AnimatedOpacity>(
          find.ancestor(
            of: closeFinder,
            matching: find.byType(AnimatedOpacity),
          ).first,
        )
        .opacity;
    expect(opacityHovered, 1.0);

    final midClick = await tester.startGesture(
      tester.getCenter(find.byKey(terminalKey)),
      kind: PointerDeviceKind.mouse,
      buttons: kMiddleMouseButton,
    );
    await midClick.up();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(terminalKey), findsNothing);
    expect(tester.takeException(), isNull);
  });

  test('formatApiError converts SocketException into a clean message', () {
    final msg = formatApiError(
      const SocketException(
        'Write failed',
        osError: OSError('Broken pipe', 32),
      ),
    );
    expect(msg, isNot(contains('Broken pipe')));
    expect(msg, isNot(contains('errno')));
    expect(msg, contains('Could not reach the local Meerai service'));
  });

  testWidgets('AgentSessionRail groups sessions by working directory',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(1200, 780));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    late Directory tempDir;
    late DaemonController daemonController;
    late FakeAgentApiClient fakeAgent;

    await tester.runAsync(() async {
      tempDir = await Directory.systemTemp.createTemp('meerai_group_test_');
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
            pid: 4321,
            port: 28860,
            startedAtMs: 1000,
          ),
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
        healthPollInterval: const Duration(milliseconds: 5),
      );
      await daemonController.initialize();
    });

    final bridge = MeeraiRustBridge.open();
    final target = daemonController.serverTarget;
    fakeAgent = _MultiCwdAgentApiClient(target: target);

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
          body: AgentModeView(
            daemonController: daemonController,
            bridge: bridge,
            clientFactory: (_) => fakeAgent,
          ),
        ),
      ),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 120));

    expect(
      find.byKey(const Key('agent-project-group-agent-demo')),
      findsOneWidget,
    );
    expect(
      find.byKey(const Key('agent-project-group-packvision')),
      findsOneWidget,
    );
    expect(find.text('Fix hub bridge'), findsOneWidget);
    expect(find.text('New task'), findsAtLeastNWidgets(2));

    final agentDemoGroupYBefore = tester
        .getTopLeft(find.byKey(const Key('agent-project-group-agent-demo')))
        .dy;
    final packvisionGroupYBefore = tester
        .getTopLeft(find.byKey(const Key('agent-project-group-packvision')))
        .dy;
    final olderRowYBefore = tester.getTopLeft(find.text('Older task')).dy;
    final newerRowYBefore = tester.getTopLeft(find.text('Newer task')).dy;
    expect(agentDemoGroupYBefore, lessThan(packvisionGroupYBefore));
    expect(newerRowYBefore, lessThan(olderRowYBefore));

    await tester.tap(find.text('Older task'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 120));
    expect(tester.getTopLeft(find.text('Older task')).dy, olderRowYBefore);
    expect(tester.getTopLeft(find.text('Newer task')).dy, newerRowYBefore);

    await tester.tap(find.text('Fix hub bridge'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 120));
    expect(
      tester
          .getTopLeft(find.byKey(const Key('agent-project-group-agent-demo')))
          .dy,
      agentDemoGroupYBefore,
    );
    expect(
      tester
          .getTopLeft(find.byKey(const Key('agent-project-group-packvision')))
          .dy,
      packvisionGroupYBefore,
    );
  });

  _registerEmptyAgentTests();
}

class _MultiCwdAgentApiClient extends FakeAgentApiClient {
  _MultiCwdAgentApiClient({required super.target});

  String _activeId = 'ses-a1b2c3d4-0';

  static const List<AgentStoredSession> _stored = [
    AgentStoredSession(
      id: 'ses-a1b2c3d4-0',
      title: 'ses-a1b2c3d4-0',
      cwd: '/repo/agent-demo',
      updatedAtMs: 3000,
    ),
    AgentStoredSession(
      id: 'ses-newer-1',
      title: 'Newer task',
      cwd: '/repo/agent-demo',
      updatedAtMs: 2500,
    ),
    AgentStoredSession(
      id: 'ses-older-1',
      title: 'Older task',
      cwd: '/repo/agent-demo',
      updatedAtMs: 1500,
    ),
    AgentStoredSession(
      id: 'ses-other-1',
      title: 'Fix hub bridge',
      cwd: '/repo/packvision',
      updatedAtMs: 1000,
    ),
  ];

  AgentSessionSummary _summaryFor(String id) {
    final stored = _stored.firstWhere(
      (s) => s.id == id,
      orElse: () => _stored.first,
    );
    return AgentSessionSummary(
      id: stored.id,
      title: stored.title,
      provider: 'anthropic',
      model: 'claude-sonnet',
      cwd: stored.cwd,
      approvalMode: 'ask',
      status: stored.id == 'ses-older-1' ? 'running' : 'idle',
      updatedAtMs: stored.updatedAtMs,
    );
  }

  AgentSessionDetail _detailFor(String id) =>
      AgentSessionDetail(summary: _summaryFor(id));

  @override
  Future<AgentSnapshot> fetchSnapshot() async {
    return AgentSnapshot(
      eventId: 1,
      activeSessionId: _activeId,
      sessions: [_summaryFor(_activeId)],
      activeSession: _detailFor(_activeId),
      fileChanges: const [],
      hostInfo: const AgentHostInfo(
        workspaceRoot: '/repo/agent-demo',
        gitBranch: 'main',
      ),
    );
  }

  @override
  Future<AgentSessionSummary> openSession(String sessionId) async {
    _activeId = sessionId;
    return _summaryFor(sessionId);
  }

  @override
  Future<AgentSessionSummary> activateSession(String sessionId) async {
    _activeId = sessionId;
    return _summaryFor(sessionId);
  }

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async =>
      _detailFor(sessionId);

  @override
  Future<List<AgentStoredSession>> listSessionHistory() async => _stored;
}

class _EmptyAgentApiClient extends AgentApiClient {
  _EmptyAgentApiClient({required super.target});

  final StreamController<SseEvent> sseController =
      StreamController<SseEvent>.broadcast();

  int createCalls = 0;
  final List<(String sessionId, String provider, String model)> setModelCalls =
      [];
  final List<(String sessionId, String? effort, double? temperature)>
  setSamplingCalls = [];
  final List<(String sessionId, String mode)> setModeCalls = [];
  AgentSessionSummary? _session;

  @override
  Stream<SseEvent> subscribeEvents({String? lastEventId}) =>
      sseController.stream;

  @override
  Future<AgentSnapshot> fetchSnapshot() async => AgentSnapshot(
    eventId: 1,
    activeSessionId: _session?.id,
    sessions: _session == null ? const [] : [_session!],
    activeSession: _session == null
        ? null
        : AgentSessionDetail(summary: _session!),
    hostInfo: const AgentHostInfo(workspaceRoot: '/repo/empty'),
  );

  @override
  Future<List<CommandItem>> fetchCommands() async => const [];

  @override
  Future<List<String>> listWorkspaceFiles() async => const [];

  @override
  Future<List<AgentFileChange>> listFileChanges() async => const [];

  @override
  Future<List<AgentStoredSession>> listSessionHistory() async => const [];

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
            id: 'gemini',
            displayName: 'Gemini',
            configured: true,
          ),
        ],
        models: [
          ModelItem(
            id: 'gpt-5',
            provider: 'openai',
            displayName: 'GPT-5',
            contextWindowTokens: 128000,
          ),
          ModelItem(
            id: 'gemini-2.5-pro',
            provider: 'gemini',
            displayName: 'Gemini 2.5 Pro',
            contextWindowTokens: 1000000,
          ),
        ],
        defaultProvider: 'openai',
      );

  @override
  Future<AgentSessionSummary> createSession({
    String? cwd,
    String? acpPreset,
  }) async {
    createCalls++;
    _session = const AgentSessionSummary(
      id: 'ses-new',
      title: 'New task',
      provider: 'openai',
      model: 'gpt-5',
      cwd: '/repo/empty',
      approvalMode: 'ask',
      status: 'idle',
    );
    return _session!;
  }

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async =>
      AgentSessionDetail(summary: _session!);

  @override
  Future<AgentSessionSummary> setModel(
    String sessionId,
    String provider,
    String model,
  ) async {
    setModelCalls.add((sessionId, provider, model));
    _session = _session!.copyWith(provider: provider, model: model);
    return _session!;
  }

  @override
  Future<AgentSessionSummary> setSampling(
    String sessionId, {
    String? effort,
    double? temperature,
  }) async {
    setSamplingCalls.add((sessionId, effort, temperature));
    _session = _session!.copyWith(
      effort: effort ?? _session!.effort,
      temperature: temperature ?? _session!.temperature,
    );
    return _session!;
  }

  @override
  Future<void> setMode(String sessionId, String mode) async {
    setModeCalls.add((sessionId, mode));
    _session = _session!.copyWith(approvalMode: mode);
  }

  @override
  void close() {
    sseController.close();
    super.close();
  }
}

void _registerEmptyAgentTests() {
  test(
    'AgentController auto-creates session when setting model, sampling, or mode on empty chat',
    () async {
      final client = _EmptyAgentApiClient(
        target: ServerTarget.local(port: 28860),
      );
      final controller = AgentController(client: client);
      addTearDown(() {
        controller.dispose();
        client.close();
      });

      await controller.initialize();
      expect(controller.activeSessionId, isNull);

      await controller.setModel('gemini', 'gemini-2.5-pro');
      expect(client.createCalls, 1);
      expect(client.setModelCalls, [('ses-new', 'gemini', 'gemini-2.5-pro')]);
      expect(controller.activeSession?.summary.provider, 'gemini');
      expect(controller.activeSession?.summary.model, 'gemini-2.5-pro');

      await controller.setEffort('high');
      await controller.setTemperature(0.4);
      await controller.setMode('plan');
      expect(client.createCalls, 1);
      expect(client.setSamplingCalls, [
        ('ses-new', 'high', null),
        ('ses-new', null, 0.4),
      ]);
      expect(client.setModeCalls, [('ses-new', 'plan')]);
      expect(controller.activeSession?.summary.approvalMode, 'plan');
    },
  );

  testWidgets(
    'ModelPickerDialog filters by provider and keeps model list visible with many recent chips',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(900, 760));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      (String, String)? selected;
      final catalog = ProvidersCatalog(
        providers: const [
          ProviderSummary(
            id: 'openai',
            displayName: 'OpenAI',
            configured: true,
          ),
          ProviderSummary(
            id: 'gemini',
            displayName: 'Gemini',
            configured: true,
          ),
        ],
        models: const [
          ModelItem(
            id: 'gpt-5',
            provider: 'openai',
            displayName: 'GPT-5',
            contextWindowTokens: 128000,
          ),
          ModelItem(
            id: 'gemini-2.5-pro',
            provider: 'gemini',
            displayName: 'Gemini 2.5 Pro',
            contextWindowTokens: 1000000,
          ),
        ],
        recentModels: {
          'openai': [for (var i = 0; i < 16; i++) 'recent-model-$i'],
        },
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Builder(
              builder: (context) => ModelPickerDialog(
                activeProvider: null,
                activeModel: null,
                activeEffort: 'low',
                activeTemperature: null,
                loadCatalog: () async => catalog,
                onSelectModel: (p, m) async => selected = (p, m),
                onChangeEffort: (_) async {},
                onChangeTemperature: (_) async {},
                onOpenProviders: (_) {},
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final listFinder = find.byType(ListView);
      expect(tester.getSize(listFinder).height, greaterThanOrEqualTo(150));
      expect(find.byKey(const Key('model-row-openai/gpt-5')), findsOneWidget);
      expect(
        find.byKey(const Key('model-row-gemini/gemini-2.5-pro')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('model-picker-provider-filter')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Gemini').last);
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('model-row-openai/gpt-5')), findsNothing);
      expect(
        find.byKey(const Key('model-row-gemini/gemini-2.5-pro')),
        findsOneWidget,
      );

      await tester.tap(
        find.byKey(const Key('model-row-gemini/gemini-2.5-pro')),
      );
      await tester.pumpAndSettle();
      expect(selected, ('gemini', 'gemini-2.5-pro'));
    },
  );

  testWidgets(
    'AgentSessionRail limits visible rows, toggles Show more/less, and reorders by drag',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(360, 820));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final fake = _OverflowAgentApiClient(
        target: ServerTarget.local(port: 28860),
      );
      final agentController = AgentController(client: fake);
      await tester.runAsync(() async {
        await agentController.initialize();
      });
      addTearDown(agentController.dispose);

      String? reorderedKey;
      List<String>? reorderedIds;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: AgentSessionRail(
              controller: agentController,
              onReorderSessions: (groupKey, orderedIds) {
                reorderedKey = groupKey;
                reorderedIds = orderedIds;
              },
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Task 1'), findsOneWidget);
      expect(find.text('Task 5'), findsOneWidget);
      expect(find.text('Task 6'), findsNothing);
      expect(find.text('Task 7'), findsNothing);
      expect(find.text('Show 2 more'), findsOneWidget);

      await tester.tap(find.byKey(const Key('agent-show-more-demo')));
      await tester.pumpAndSettle();

      expect(find.text('Task 6'), findsOneWidget);
      expect(find.text('Task 7'), findsOneWidget);
      expect(find.text('Show less'), findsOneWidget);

      await tester.tap(find.byKey(const Key('agent-show-more-demo')));
      await tester.pumpAndSettle();

      expect(find.text('Task 6'), findsNothing);
      expect(find.text('Show 2 more'), findsOneWidget);

      await tester.tap(find.text('Task 2'));
      await tester.pump();
      expect(fake.selectedIds, contains('ses-2'));

      final source = find.byKey(const Key('session-row-ses-3'));
      final target = find.byKey(const Key('session-row-ses-1'));
      final start = tester.getCenter(source);
      final end = tester.getCenter(target);
      final gesture = await tester.startGesture(start);
      await tester.pump(const Duration(milliseconds: 50));
      await gesture.moveTo(end);
      await tester.pump(const Duration(milliseconds: 50));
      await gesture.up();
      await tester.pumpAndSettle();

      expect(reorderedKey, 'agent:/repo/demo');
      expect(
        reorderedIds,
        ['ses-3', 'ses-1', 'ses-2', 'ses-4', 'ses-5', 'ses-6', 'ses-7'],
      );
      expect(
        tester.getTopLeft(find.byKey(const Key('session-row-ses-3'))).dy,
        lessThan(
          tester.getTopLeft(find.byKey(const Key('session-row-ses-1'))).dy,
        ),
      );
    },
  );

  testWidgets(
    'OS file and folder drag-and-drop highlights targets, attaches with kind, and opens workspace from sidebar',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 780));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      addTearDown(() => DesktopFileDropService.instance.resetForTest());

      late Directory tempDir;
      late File tempFile;
      late Directory droppedFolder;
      late DaemonController daemonController;

      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_drop_test_');
        tempFile = File('${tempDir.path}/notes.md');
        await tempFile.writeAsString('# notes');
        droppedFolder = Directory('${tempDir.path}/sample_repo');
        await droppedFolder.create();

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
              pid: 4322,
              port: 28860,
              startedAtMs: 1000,
            ),
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await daemonController.initialize();
      });

      final fakeAgent = FakeAgentApiClient(
        target: daemonController.serverTarget,
      );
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
            body: AgentModeView(
              daemonController: daemonController,
              bridge: MeeraiRustBridge.open(),
              clientFactory: (_) => fakeAgent,
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      await DesktopFileDropService.instance.handleMethodCall(
        const MethodCall('dragEntered', {
          'x': 600.0,
          'y': 200.0,
          'count': 2,
          'hasDirectory': false,
        }),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.byKey(const Key('agent-file-drop-overlay')), findsOneWidget);
      expect(find.byKey(const Key('agent-thread-drop-bg')), findsOneWidget);
      expect(find.byKey(const Key('composer-drop-highlight')), findsOneWidget);
      expect(find.byKey(const Key('agent-history-drop-bg')), findsNothing);
      expect(find.byKey(const Key('composer-drop-hint')), findsNothing);
      expect(find.text('Drop 2 items to attach'), findsOneWidget);

      final composerDecorated = tester.widget<AnimatedContainer>(
        find.byKey(const Key('composer-drop-highlight')),
      );
      final composerDecoration = composerDecorated.decoration! as BoxDecoration;
      expect(composerDecoration.color, isNot(AppColors.dark.card));
      expect(
        (composerDecoration.border! as Border).top.color,
        AppColors.dark.activeAccent,
      );
      expect((composerDecoration.border! as Border).top.width, 1.5);

      final composerCenter = tester.getCenter(
        find.byKey(const Key('agent-composer-input')),
      );
      await DesktopFileDropService.instance.handleMethodCall(
        MethodCall('dragUpdated', {
          'x': composerCenter.dx,
          'y': composerCenter.dy,
          'count': 2,
          'hasDirectory': false,
        }),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.byKey(const Key('composer-drop-highlight')), findsOneWidget);
      expect(find.byKey(const Key('agent-thread-drop-bg')), findsOneWidget);
      expect(find.byKey(const Key('agent-file-drop-overlay')), findsOneWidget);
      expect(find.byKey(const Key('agent-history-drop-bg')), findsNothing);

      await DesktopFileDropService.instance.handleMethodCall(
        const MethodCall('dragExited', null),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.byKey(const Key('agent-file-drop-overlay')), findsNothing);
      expect(find.byKey(const Key('agent-thread-drop-bg')), findsNothing);
      expect(find.byKey(const Key('agent-history-drop-bg')), findsNothing);
      expect(find.byKey(const Key('composer-drop-highlight')), findsNothing);
      expect(find.byKey(const Key('composer-drop-hint')), findsNothing);

      await DesktopFileDropService.instance.handleMethodCall(
        MethodCall('filesDropped', {
          'paths': [tempFile.path, droppedFolder.path],
          'x': composerCenter.dx,
          'y': composerCenter.dy,
        }),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.text('notes.md'), findsOneWidget);
      expect(find.text('sample_repo'), findsOneWidget);
      expect(
        find.byKey(const Key('composer-attachments-divider')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('agent-send-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(fakeAgent.promptsSent, ['']);
      expect(fakeAgent.attachmentsSent.single, [
        {'path': tempFile.path, 'kind': 'file'},
        {'path': droppedFolder.path, 'kind': 'dir'},
      ]);

      expect(find.byKey(const Key('copy-entry-u1')), findsNothing);
      expect(find.byKey(const Key('fork-turn-turn-1')), findsNothing);
      expect(find.byKey(const Key('copy-assistant-a1')), findsOneWidget);
      expect(find.byKey(const Key('fork-assistant-a1')), findsOneWidget);
      await tester.tap(find.byKey(const Key('fork-assistant-a1')));
      await tester.pump();
      expect(fakeAgent.forkCalls, [('ses-1', 'turn-1')]);

      await DesktopFileDropService.instance.handleMethodCall(
        const MethodCall('dragEntered', {
          'x': 100.0,
          'y': 300.0,
          'count': 1,
          'hasDirectory': true,
        }),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(
        find.byKey(const Key('agent-sidebar-folder-drop-overlay')),
        findsOneWidget,
      );
      expect(find.text('Drop folder to open workspace'), findsOneWidget);

      await DesktopFileDropService.instance.handleMethodCall(
        MethodCall('filesDropped', {
          'paths': [droppedFolder.path],
          'x': 100.0,
          'y': 300.0,
        }),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.text('Switch workspace?'), findsOneWidget);
      await tester.tap(find.byKey(const Key('confirm-switch-workspace-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(fakeAgent.switchedWorkspaces, [droppedFolder.path]);

      await DesktopFileDropService.instance.handleMethodCall(
        MethodCall('filesDropped', [tempFile.path]),
      );
      await tester.pump();
      expect(find.text('notes.md'), findsOneWidget);
    },
  );

  test(
    'AgentApiClient sends explicit Content-Length without chunked encoding',
    () async {
      await HttpOverrides.runWithHttpOverrides(() async {
        final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
        addTearDown(() => server.close(force: true));

        final captured = <({
          String method,
          String path,
          String? contentType,
          int contentLength,
          String? transferEncoding,
          String body,
        })>[];
        final sub = server.listen((req) async {
          final body = await utf8.decoder.bind(req).join();
          captured.add((
            method: req.method,
            path: req.uri.path,
            contentType: req.headers.contentType?.mimeType,
            contentLength: req.contentLength,
            transferEncoding:
                req.headers.value(HttpHeaders.transferEncodingHeader),
            body: body,
          ));
          req.response.statusCode = HttpStatus.ok;
          req.response.headers.contentType = ContentType.json;
          req.response.write('{"session":{"id":"ses-1","status":"idle"}}');
          await req.response.close();
        });
        addTearDown(sub.cancel);

        final client = AgentApiClient(
          target: ServerTarget.local(port: server.port),
        );

        await client.openSession('ses-1');
        await client.activateSession('ses-1');
        await client.submitPrompt('ses-1', 'hello');

        expect(captured, hasLength(3));
        for (final req in captured) {
          expect(req.contentType, 'application/json');
          expect(req.transferEncoding, isNull);
        }
        expect(captured[0].path, '/api/sessions/ses-1/open');
        expect(captured[0].contentLength, 0);
        expect(captured[0].body, isEmpty);

        expect(captured[1].path, '/api/sessions/ses-1/activate');
        expect(captured[1].contentLength, 0);
        expect(captured[1].body, isEmpty);

        expect(captured[2].path, '/api/sessions/ses-1/prompt');
        expect(
          captured[2].contentLength,
          utf8.encode(captured[2].body).length,
        );
        expect(captured[2].contentLength, greaterThan(0));
      }, _RealHttpOverrides());
    },
  );

  testWidgets(
    'AgentSessionRail collapses Show less immediately without leaving empty space',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(300, 520));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final fake = _LargeOverflowAgentApiClient(
        target: ServerTarget.local(port: 28860),
      );
      final agentController = AgentController(client: fake);
      await tester.runAsync(() async {
        await agentController.initialize();
      });
      addTearDown(agentController.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: AgentSessionRail(controller: agentController),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('agent-show-more-alpha')));
      await tester.pump();

      expect(find.text('Show less'), findsOneWidget);

      await Scrollable.ensureVisible(
        tester.element(find.byKey(const Key('agent-show-more-alpha'))),
        alignment: 0.5,
      );
      await tester.pump();
      await tester.tap(find.byKey(const Key('agent-show-more-alpha')));
      await tester.pump();
      await tester.pump();

      expect(tester.takeException(), isNull);
      expect(
        tester.getTopLeft(find.byKey(const Key('agent-project-group-alpha'))).dy,
        greaterThanOrEqualTo(0),
      );
      final toggleBottom = tester
          .getBottomLeft(find.byKey(const Key('agent-show-more-alpha')))
          .dy;
      final secondHeaderTop = tester
          .getTopLeft(find.byKey(const Key('agent-project-group-spy')))
          .dy;
      expect(secondHeaderTop - toggleBottom, lessThan(40));
    },
  );

  test('AgentController exposes all workspace fileChanges across sessions and applyAllChanges stages them', () async {
    final fake = _SessionScopedChangesClient(
      target: ServerTarget.local(port: 28860),
    );
    final controller = AgentController(client: fake);
    addTearDown(() {
      controller.dispose();
      fake.close();
    });

    await controller.initialize();
    await Future<void>.delayed(Duration.zero);

    expect(controller.activeSessionId, 'ses-empty');
    expect(controller.workspaceFileChanges, hasLength(2));
    expect(
      controller.fileChanges.map((c) => c.path).toList(),
      ['src/main.rs', 'README.md'],
    );

    fake.sseController.add(
      SseEvent(
        id: '2',
        data: jsonEncode({
          'type': 'fileChangesUpdated',
          'data': {
            'changes': [
              {'status': 'M', 'path': 'src/main.rs', 'unstaged': true},
              {'status': 'M', 'path': 'README.md', 'unstaged': true},
              {'status': '??', 'path': 'tmp/external.txt', 'unstaged': true},
            ],
          },
        }),
      ),
    );
    await Future<void>.delayed(Duration.zero);
    expect(
      controller.fileChanges.map((c) => c.path).toList(),
      ['src/main.rs', 'README.md', 'tmp/external.txt'],
    );

    await controller.selectSession('ses-edited');
    expect(
      controller.fileChanges.map((c) => c.path).toList(),
      ['src/main.rs', 'README.md', 'tmp/external.txt'],
    );

    await controller.applyAllChanges();
    expect(
      fake.stageCalls,
      [('src/main.rs', true), ('README.md', true), ('tmp/external.txt', true)],
    );
  });

  test(
    'AgentController scopes artifact comments per session, formats quotes, and skips resolved comments',
    () async {
      final fake = _SessionScopedChangesClient(
        target: ServerTarget(baseUri: Uri.parse('http://127.0.0.1:28860')),
      );
      final controller = AgentController(client: fake);
      addTearDown(controller.dispose);
      await controller.initialize();

      const artifactPath = '.meerai/artifacts/ses-empty/plan.md';
      controller.addArtifactComment(
        artifactPath,
        text: 'Clarify the rollback step',
        section: 'Risks',
        quote: 'Rollback happens manually.',
      );
      controller.addArtifactComment(
        artifactPath,
        text: 'Looks good overall, add owner names.',
      );
      controller.addArtifactComment(
        artifactPath,
        text: 'Already addressed typo.',
      );
      final comments = controller.artifactComments(artifactPath);
      expect(comments, hasLength(3));
      controller.toggleArtifactCommentResolved(artifactPath, comments[2].id);
      expect(controller.artifactComments(artifactPath)[2].resolved, isTrue);

      final sent = await controller.sendArtifactComments(
        artifactPath,
        contentSummary: 'Plan',
      );
      expect(sent, isTrue);
      final prompt = fake.promptsSent.last;
      expect(prompt, contains('[Risks] Regarding: "Rollback happens manually."'));
      expect(prompt, contains('Comment: Clarify the rollback step'));
      expect(prompt, contains('[Whole document] Looks good overall, add owner names.'));
      expect(prompt, isNot(contains('Already addressed typo.')));

      await controller.selectSession('ses-edited');
      expect(controller.artifactComments(artifactPath), isEmpty);
      expect(
        controller.artifactStatus(artifactPath),
        ArtifactReviewStatus.draft,
      );

      await controller.selectSession('ses-empty');
      expect(controller.artifactComments(artifactPath), hasLength(3));
    },
  );

  testWidgets(
    'AgentDrawerPanel isolates Artifacts tab to the active session directory',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 820));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final tempDir = Directory.systemTemp.createTempSync('meerai_art_scope_');
      addTearDown(() {
        if (tempDir.existsSync()) {
          tempDir.deleteSync(recursive: true);
        }
      });

      final sesADir = Directory('${tempDir.path}/.meerai/artifacts/ses-a');
      final sesBDir = Directory('${tempDir.path}/.meerai/artifacts/ses-b');
      sesADir.createSync(recursive: true);
      sesBDir.createSync(recursive: true);
      File('${sesADir.path}/alpha-plan.md')
          .writeAsStringSync('# Alpha Plan\n\nScoped to session A.\n');
      File('${sesBDir.path}/beta-plan.md')
          .writeAsStringSync('# Beta Plan\n\nScoped to session B.\n');

      final fake = _ArtifactScopedClient(
        artifactWorkspaceRoot: tempDir.path,
        target: ServerTarget(baseUri: Uri.parse('http://127.0.0.1:28860')),
      );
      final controller = AgentController(client: fake);
      addTearDown(controller.dispose);
      await tester.runAsync(() => controller.initialize());

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: AgentDrawerPanel(
              controller: controller,
              tabs: const [
                AgentRightTabInstance(
                  id: 'tab-art',
                  kind: AgentDrawerTab.artifact,
                  title: 'Artifacts',
                ),
              ],
              activeTabId: 'tab-art',
              onSelectTab: (_) {},
              onCloseTab: (_) {},
              onNewLauncherTab: () {},
              onOpenKind: (_) {},
              onOpenFile: (_) {},
              onClose: () {},
            ),
          ),
        ),
      );
      for (
        var i = 0;
        i < 15 && find.text('alpha-plan.md').evaluate().isEmpty;
        i++
      ) {
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)),
        );
        await tester.pump();
      }

      expect(find.text('alpha-plan.md'), findsWidgets);
      expect(find.text('beta-plan.md'), findsNothing);
      expect(find.byKey(const Key('artifact-toggle-comments-button')), findsOneWidget);

      await tester.tap(find.byKey(const Key('artifact-toggle-comments-button')));
      await tester.pump();
      expect(find.byKey(const Key('artifact-comments-panel')), findsOneWidget);
      await tester.enterText(
        find.byKey(const Key('artifact-comment-input')),
        'Tighten scope section',
      );
      await tester.tap(find.byKey(const Key('artifact-add-comment-button')));
      await tester.pump();
      expect(find.text('Whole document'), findsWidgets);
      expect(find.text('Tighten scope section'), findsOneWidget);
    },
  );

  testWidgets(
    'AgentSessionRail keeps branch label visible alongside folder name on hover',
    (tester) async {
      final fake = FakeAgentApiClient(
        target: ServerTarget(baseUri: Uri.parse('http://127.0.0.1:28860')),
      )..gitBranch = 'main';
      final controller = AgentController(client: fake);
      addTearDown(controller.dispose);
      await tester.runAsync(() => controller.initialize());

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 240,
              height: 480,
              child: AgentSessionRail(controller: controller),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('main'), findsOneWidget);
      final groupHeader = find.byKey(const Key('agent-project-group-agent-demo'));
      expect(groupHeader, findsOneWidget);
      final addButton = find.byKey(const Key('agent-new-session-in-agent-demo'));
      final menuButton = find.byKey(const Key('project-menu-agent-demo'));
      expect(addButton, findsOneWidget);
      expect(menuButton, findsOneWidget);
      final opacityBefore = tester.widget<AnimatedOpacity>(
        find.ancestor(of: addButton, matching: find.byType(AnimatedOpacity)),
      );
      final menuOpacityBefore = tester.widget<AnimatedOpacity>(
        find.ancestor(of: menuButton, matching: find.byType(AnimatedOpacity)),
      );
      expect(opacityBefore.opacity, 0.0);
      expect(menuOpacityBefore.opacity, 0.0);

      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: Offset.zero);
      addTearDown(mouse.removePointer);
      await mouse.moveTo(tester.getCenter(groupHeader));
      await tester.pumpAndSettle();

      expect(find.text('main'), findsOneWidget);
      final opacityAfter = tester.widget<AnimatedOpacity>(
        find.ancestor(of: addButton, matching: find.byType(AnimatedOpacity)),
      );
      final menuOpacityAfter = tester.widget<AnimatedOpacity>(
        find.ancestor(of: menuButton, matching: find.byType(AnimatedOpacity)),
      );
      expect(opacityAfter.opacity, 1.0);
      expect(menuOpacityAfter.opacity, 1.0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'AgentSessionRail shows working dots, filters, switches grouping, and manages hidden directories',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 760));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final fake = _MultiProjectWorkingAgentClient(
        target: ServerTarget(baseUri: Uri.parse('http://127.0.0.1:28860')),
      );
      final controller = AgentController(client: fake);
      addTearDown(controller.dispose);
      await tester.runAsync(() => controller.initialize());

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 260,
              height: 600,
              child: AgentSessionRail(controller: controller),
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(find.byKey(const Key('session-loading-ses-run')), findsOneWidget);
      expect(find.byKey(const Key('session-loading-ses-idle')), findsNothing);

      await tester.tap(find.byKey(const Key('session-menu-ses-run')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      await tester.tap(find.text('View summary…'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('session-summary-dialog')), findsOneWidget);
      expect(find.text('Agent session'), findsOneWidget);
      await tester.tap(find.byKey(const Key('session-summary-close-btn')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('session-summary-dialog')), findsNothing);

      await tester.tap(find.byKey(const Key('agent-projects-manage-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 160));
      await tester.tap(find.byKey(const Key('rail-menu-filters')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('rail-menu-filter-working')));
      await tester.pump();
      expect(find.text('Working task'), findsOneWidget);
      expect(find.text('Idle task'), findsNothing);

      await tester.tap(find.byKey(const Key('rail-menu-filter-all')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('rail-menu-group-by')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('rail-menu-group-flat')));
      await tester.pump();
      expect(find.byKey(const Key('agent-project-group-alpha')), findsNothing);
      expect(find.text('Idle task'), findsOneWidget);

      await tester.tap(find.byKey(const Key('rail-menu-group-directory')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('rail-menu-manage-dirs')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('manage-working-dirs-dialog')), findsOneWidget);
      expect(find.byKey(const Key('managed-dir-row-alpha')), findsOneWidget);
      expect(find.byKey(const Key('managed-dir-row-beta')), findsOneWidget);

      await tester.tap(find.byKey(const Key('toggle-hide-dir-beta')));
      await tester.pump();
      await tester.tap(find.text('Done'));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('agent-project-group-beta')), findsNothing);
      expect(find.byKey(const Key('agent-project-group-alpha')), findsOneWidget);
    },
  );

  test('ProvidersCatalog.fromJson parses defaultModel and default_model', () {
    final camel = ProvidersCatalog.fromJson(const {
      'defaultProvider': 'anthropic',
      'defaultModel': 'claude-sonnet-4-5',
    });
    expect(camel.defaultProvider, 'anthropic');
    expect(camel.defaultModel, 'claude-sonnet-4-5');

    final snake = ProvidersCatalog.fromJson(const {
      'default_provider': 'openai',
      'default_model': 'gpt-4.1',
    });
    expect(snake.defaultProvider, 'openai');
    expect(snake.defaultModel, 'gpt-4.1');
  });

  testWidgets(
    'AgentModeView shows providersCatalog.defaultModel when no session is open',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1280, 820));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final bridge = MeeraiRustBridge.open();
      expect(bridge.isNativeLoaded, isTrue);
      late Directory tempDir;
      late DaemonController daemonController;

      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_default_model_');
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
              pid: 6666,
              port: 28860,
              startedAtMs: 1000,
            ),
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await daemonController.initialize();
      });

      final emptyClient = _DefaultModelEmptyAgentClient(
        target: ServerTarget.local(port: 28860),
      );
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
            body: AgentModeView(
              daemonController: daemonController,
              bridge: bridge,
              clientFactory: (_) => emptyClient,
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));

      expect(
        find.descendant(
          of: find.byKey(const Key('agent-composer-model-button')),
          matching: find.text('claude-sonnet-4-5'),
        ),
        findsOneWidget,
      );
      expect(find.text('Select model'), findsNothing);
    },
  );

  testWidgets(
    'queuing a message while running shows queued panel and edit restores it to composer',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 800));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory tempDir;
      late DaemonController controller;
      final bridge = MeeraiRustBridge.instance;
      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_queue_');
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config',
          dataDir: '${tempDir.path}/data',
        );
        final api = FakeDaemonApiClient()
          ..health = const HealthInfo(
            status: 'ok',
            port: 28860,
            exposure: 'local_only',
            hubEnabled: true,
          );
        controller = DaemonController(
          paths: paths,
          apiClient: api,
          secretStore: FakeSecretStore(),
          lockReader: FakeDaemonLockReader()
            ..nextLock = const DaemonLockInfo(
              pid: 6667,
              port: 28860,
              startedAtMs: 1000,
            ),
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await controller.initialize();
      });
      addTearDown(() async {
        await tester.runAsync(() async {
          controller.dispose();
          if (await tempDir.exists()) {
            await tempDir.delete(recursive: true);
          }
        });
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: AgentModeView(
              daemonController: controller,
              bridge: bridge,
              clientFactory: (target) =>
                  _MultiProjectWorkingAgentClient(target: target),
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 120));

      await tester.enterText(
        find.byKey(const Key('agent-composer-input')),
        'Follow up after this turn',
      );
      await tester.pump();
      await tester.tap(find.byKey(const Key('agent-send-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      expect(find.byKey(const Key('composer-queued-panel')), findsOneWidget);
      expect(find.text('Queued Messages'), findsOneWidget);
      expect(find.text('Follow up after this turn'), findsOneWidget);

      await tester.tap(find.byKey(const Key('composer-queued-edit-0')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      expect(find.byKey(const Key('composer-queued-panel')), findsNothing);
      final field = tester.widget<TextField>(
        find.byKey(const Key('agent-composer-input')),
      );
      expect(field.controller?.text, 'Follow up after this turn');
    },
  );

  testWidgets(
    'AgentModeView preserves drafts and attachments across sessions, workspace switches, and auto-created sessions',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 780));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final draftStore = ComposerDraftStore();
      final bridge = MeeraiRustBridge.instance;
      late Directory tempDir;
      late DaemonController controller;
      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_agent_draft_');
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config/meerai',
          dataDir: '${tempDir.path}/data/meerai',
        );
        final api = FakeDaemonApiClient()
          ..health = const HealthInfo(
            status: 'ok',
            port: 28862,
            exposure: 'local_only',
            hubEnabled: true,
          );
        controller = DaemonController(
          paths: paths,
          apiClient: api,
          secretStore: FakeSecretStore(),
          lockReader: FakeDaemonLockReader()
            ..nextLock = const DaemonLockInfo(
              pid: 6668,
              port: 28862,
              startedAtMs: 1000,
            ),
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await controller.initialize();
      });
      addTearDown(() async {
        await tester.runAsync(() async {
          controller.dispose();
          if (await tempDir.exists()) {
            await tempDir.delete(recursive: true);
          }
        });
      });

      late _MultiSessionDraftAgentClient fakeAgent;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: AgentModeView(
              daemonController: controller,
              bridge: bridge,
              draftStore: draftStore,
              pickFile: ({
                String? initialDirectory,
                List<String> allowedExtensions = const [],
              }) async => '/repo/alpha/spec.md',
              clientFactory: (target) {
                fakeAgent = _MultiSessionDraftAgentClient(target: target);
                return fakeAgent;
              },
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      await tester.enterText(
        find.byKey(const Key('agent-composer-input')),
        'draft for session 1',
      );
      await tester.pump();
      await tester.tap(find.byKey(const Key('composer-attach-button')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('composer-attach-file')));
      await tester.pumpAndSettle();
      expect(find.text('spec.md'), findsOneWidget);
      expect(draftStore.valueFor('agent:session:ses-1').text, 'draft for session 1');
      expect(draftStore.attachmentsFor('agent:session:ses-1'), ['/repo/alpha/spec.md']);

      await tester.tap(find.byKey(const Key('session-row-ses-2')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('agent-composer-input')))
            .controller
            ?.text,
        '',
      );
      expect(find.text('spec.md'), findsNothing);

      await tester.enterText(
        find.byKey(const Key('agent-composer-input')),
        'draft for session 2',
      );
      await tester.pump();

      await tester.tap(find.byKey(const Key('session-row-ses-1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('agent-composer-input')))
            .controller
            ?.text,
        'draft for session 1',
      );
      expect(find.text('spec.md'), findsOneWidget);

      await fakeAgent.switchWorkspace('ses-1', '/repo/beta');
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: AgentModeView(
              key: const Key('agent-empty-migration'),
              daemonController: controller,
              bridge: bridge,
              draftStore: draftStore,
              clientFactory: (target) =>
                  _EmptyAutoCreateAgentClient(target: target),
            ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      await tester.enterText(
        find.byKey(const Key('agent-composer-input')),
        'draft before auto session',
      );
      await tester.pump();
      expect(
        draftStore.valueFor('agent:new:/repo/empty').text,
        'draft before auto session',
      );

      await tester.tap(find.byKey(const Key('agent-approval-mode-menu')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      expect(
        draftStore.valueFor('agent:session:ses-created').text,
        'draft before auto session',
      );
      expect(draftStore.valueFor('agent:new:/repo/empty').text, isEmpty);
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('agent-composer-input')))
            .controller
            ?.text,
        'draft before auto session',
      );
    },
  );
}

class _MultiSessionDraftAgentClient extends FakeAgentApiClient {
  _MultiSessionDraftAgentClient({required super.target});

  String _activeId = 'ses-1';
  final Map<String, AgentSessionSummary> _sessions = {
    'ses-1': const AgentSessionSummary(
      id: 'ses-1',
      title: 'Session One',
      cwd: '/repo/alpha',
      status: 'idle',
      updatedAtMs: 5000,
    ),
    'ses-2': const AgentSessionSummary(
      id: 'ses-2',
      title: 'Session Two',
      cwd: '/repo/alpha',
      status: 'idle',
      updatedAtMs: 4000,
    ),
  };

  @override
  Future<AgentSnapshot> fetchSnapshot() async => AgentSnapshot(
    eventId: 1,
    activeSessionId: _activeId,
    sessions: _sessions.values.toList(growable: false),
    activeSession: AgentSessionDetail(summary: _sessions[_activeId]!),
    hostInfo: AgentHostInfo(
      workspaceRoot: _sessions[_activeId]!.cwd ?? '/repo/alpha',
      gitBranch: 'main',
    ),
  );

  @override
  Future<AgentSessionSummary> activateSession(String sessionId) async {
    _activeId = sessionId;
    return _sessions[sessionId]!;
  }

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async =>
      AgentSessionDetail(summary: _sessions[sessionId]!);

  @override
  Future<AgentSessionSummary> switchWorkspace(
    String sessionId,
    String path,
  ) async {
    final prev = _sessions[sessionId]!;
    final updated = prev.copyWith(cwd: path);
    _sessions[sessionId] = updated;
    return updated;
  }
}

class _EmptyAutoCreateAgentClient extends FakeAgentApiClient {
  _EmptyAutoCreateAgentClient({required super.target});

  AgentSessionSummary? _created;

  @override
  Future<AgentSnapshot> fetchSnapshot() async => AgentSnapshot(
    eventId: 1,
    activeSessionId: _created?.id,
    sessions: _created == null ? const [] : [_created!],
    activeSession: _created == null ? null : AgentSessionDetail(summary: _created!),
    hostInfo: const AgentHostInfo(
      workspaceRoot: '/repo/empty',
      gitBranch: 'main',
    ),
  );

  @override
  Future<AgentSessionSummary> createSession({
    String? cwd,
    String? acpPreset,
  }) async {
    _created = const AgentSessionSummary(
      id: 'ses-created',
      title: 'New task',
      cwd: '/repo/empty',
      status: 'idle',
      approvalMode: 'ask',
    );
    return _created!;
  }

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async =>
      AgentSessionDetail(summary: _created!);

  @override
  Future<void> setMode(String sessionId, String mode) async {
    _created = _created!.copyWith(approvalMode: mode);
  }
}

class _DefaultModelEmptyAgentClient extends _EmptyAgentApiClient {
  _DefaultModelEmptyAgentClient({required super.target});

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      const ProvidersCatalog(
        defaultProvider: 'anthropic',
        defaultModel: 'claude-sonnet-4-5',
        providers: [
          ProviderSummary(
            id: 'anthropic',
            displayName: 'Anthropic',
            configured: true,
          ),
        ],
        models: [
          ModelItem(
            id: 'claude-sonnet-4-5',
            provider: 'anthropic',
            displayName: 'claude-sonnet-4-5',
          ),
        ],
      );
}

class _MultiProjectWorkingAgentClient extends FakeAgentApiClient {
  _MultiProjectWorkingAgentClient({required super.target});

  final AgentSessionSummary _active = const AgentSessionSummary(
    id: 'ses-run',
    title: 'Working task',
    cwd: '/repo/alpha',
    status: 'running',
    updatedAtMs: 5000,
  );

  final AgentSessionSummary _other = const AgentSessionSummary(
    id: 'ses-idle',
    title: 'Idle task',
    cwd: '/repo/beta',
    status: 'idle',
    updatedAtMs: 4000,
  );

  @override
  Future<AgentSnapshot> fetchSnapshot() async {
    return AgentSnapshot(
      activeSessionId: _active.id,
      sessions: [_active, _other],
      activeSession: AgentSessionDetail(summary: _active),
      hostInfo: const AgentHostInfo(
        workspaceRoot: '/repo/alpha',
        gitBranch: 'main',
      ),
    );
  }

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async =>
      AgentSessionDetail(summary: sessionId == _active.id ? _active : _other);
}

class _ArtifactScopedClient extends FakeAgentApiClient {
  _ArtifactScopedClient({
    required this.artifactWorkspaceRoot,
    required super.target,
  });

  final String artifactWorkspaceRoot;

  AgentSessionSummary get _sesA => AgentSessionSummary(
    id: 'ses-a',
    title: 'Session A',
    cwd: artifactWorkspaceRoot,
    status: 'idle',
  );

  @override
  Future<AgentSnapshot> fetchSnapshot() async {
    final sesA = _sesA;
    return AgentSnapshot(
      activeSessionId: 'ses-a',
      sessions: [sesA],
      activeSession: AgentSessionDetail(summary: sesA),
      hostInfo: AgentHostInfo(
        workspaceRoot: artifactWorkspaceRoot,
        gitBranch: 'main',
      ),
    );
  }

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async =>
      AgentSessionDetail(summary: _sesA);
}

class _SessionScopedChangesClient extends FakeAgentApiClient {
  _SessionScopedChangesClient({required super.target});

  final AgentSessionSummary _emptySummary = const AgentSessionSummary(
    id: 'ses-empty',
    title: 'Empty',
    cwd: '/repo/agent-demo',
    status: 'idle',
  );
  final AgentSessionSummary _editedSummary = const AgentSessionSummary(
    id: 'ses-edited',
    title: 'Edited',
    cwd: '/repo/agent-demo',
    status: 'idle',
  );

  AgentSessionDetail get _emptyDetail => AgentSessionDetail(
        summary: _emptySummary,
      );

  AgentSessionDetail get _editedDetail => AgentSessionDetail(
        summary: _editedSummary,
        entries: const [
          AgentTranscriptEntry(
            type: 'tool',
            id: 'edit-main',
            turnId: 't1',
            name: 'code-edit_file',
            args: '{"path":"src/main.rs"}',
            status: 'completed',
          ),
        ],
      );

  @override
  Future<AgentSnapshot> fetchSnapshot() async {
    return AgentSnapshot(
      eventId: 1,
      activeSessionId: 'ses-empty',
      sessions: [_emptySummary, _editedSummary],
      activeSession: _emptyDetail,
      fileChanges: List.unmodifiable(fileChanges),
      hostInfo: const AgentHostInfo(
        workspaceRoot: '/repo/agent-demo',
        gitBranch: 'main',
      ),
    );
  }

  @override
  Future<AgentSessionSummary> activateSession(String sessionId) async =>
      sessionId == 'ses-edited' ? _editedSummary : _emptySummary;

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async =>
      sessionId == 'ses-edited' ? _editedDetail : _emptyDetail;
}

class _LargeOverflowAgentApiClient extends FakeAgentApiClient {
  _LargeOverflowAgentApiClient({required super.target});

  static final List<AgentStoredSession> _stored = [
    for (var i = 1; i <= 35; i++)
      AgentStoredSession(
        id: 'alpha-$i',
        title: 'Alpha task $i',
        cwd: '/repo/alpha',
        updatedAtMs: 20000 - i * 100,
      ),
    const AgentStoredSession(
      id: 'spy-1',
      title: 'Spy task',
      cwd: '/repo/spy',
      updatedAtMs: 1000,
    ),
  ];

  @override
  Future<AgentSnapshot> fetchSnapshot() async {
    return const AgentSnapshot(
      hostInfo: AgentHostInfo(workspaceRoot: '/repo/alpha'),
      sessions: [
        AgentSessionSummary(
          id: 'alpha-1',
          title: 'Alpha task 1',
          cwd: '/repo/alpha',
          updatedAtMs: 19900,
        ),
      ],
      activeSessionId: 'alpha-1',
    );
  }

  @override
  Future<List<AgentStoredSession>> listSessionHistory() async => _stored;
}

class _RealHttpOverrides extends HttpOverrides {}

class _OverflowAgentApiClient extends FakeAgentApiClient {
  _OverflowAgentApiClient({required super.target});

  final List<String> selectedIds = [];

  static final List<AgentStoredSession> _stored = [
    for (var i = 1; i <= 7; i++)
      AgentStoredSession(
        id: 'ses-$i',
        title: 'Task $i',
        cwd: '/repo/demo',
        updatedAtMs: 10000 - i * 100,
      ),
  ];

  @override
  Future<AgentSnapshot> fetchSnapshot() async {
    return const AgentSnapshot(
      hostInfo: AgentHostInfo(workspaceRoot: '/repo/demo'),
      sessions: [
        AgentSessionSummary(
          id: 'ses-1',
          title: 'Task 1',
          cwd: '/repo/demo',
          updatedAtMs: 9900,
        ),
      ],
      activeSessionId: 'ses-1',
    );
  }

  @override
  Future<List<AgentStoredSession>> listSessionHistory() async => _stored;

  @override
  Future<AgentSessionSummary> openSession(String sessionId) async {
    final match = _stored.firstWhere((s) => s.id == sessionId);
    return AgentSessionSummary(
      id: match.id,
      title: match.title,
      cwd: match.cwd,
      updatedAtMs: match.updatedAtMs,
    );
  }

  @override
  Future<AgentSessionSummary> activateSession(String sessionId) =>
      openSession(sessionId);

  @override
  Future<AgentSessionDetail> fetchSessionDetail(String sessionId) async {
    selectedIds.add(sessionId);
    final match = _stored.firstWhere((s) => s.id == sessionId);
    return AgentSessionDetail(
      summary: AgentSessionSummary(
        id: match.id,
        title: match.title,
        cwd: match.cwd,
        updatedAtMs: match.updatedAtMs,
      ),
    );
  }
}
