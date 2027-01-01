import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/gestures.dart';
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
import 'package:meerai_desktop/features/agent/agent_mode_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/widgets/composer_draft_store.dart';
import 'package:meerai_desktop/ui/widgets/drawer_tab_bar.dart';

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
  Future<HfLibrarySnapshot> fetchHfModels() async => const HfLibrarySnapshot();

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

      final fakeAgent = FakeAgentApiClient(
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
      expect(
        find.byKey(const Key('mention-autocomplete-popup')),
        findsOneWidget,
      );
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
      expect(fakeAgent.approvalDecisions, [
        ('apr-1', 'acceptForSession', 'session'),
      ]);
      expect(find.byKey(const Key('agent-approval-apr-1')), findsNothing);

      await tester.tap(find.byKey(const Key('agent-open-files-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.byKey(const Key('agent-drawer-panel')), findsOneWidget);
      final filesTabChip = find.byWidgetPredicate(
        (w) =>
            w.key is ValueKey<String> &&
            (w.key as ValueKey<String>).value.startsWith(
              'agent-drawer-tab-files-',
            ),
      );
      expect(filesTabChip, findsOneWidget);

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
      expect(find.byKey(const Key('drawer-quick-actions-row')), findsNothing);
      expect(find.byKey(const Key('drawer-tab-strip-row')), findsOneWidget);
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

      await tester.tap(find.byKey(const Key('agent-drawer-new-tab')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      await tester.tap(find.byKey(const Key('launcher-open-artifact')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      final artifactTabChip = find.byWidgetPredicate(
        (w) =>
            w.key is ValueKey<String> &&
            (w.key as ValueKey<String>).value.startsWith(
              'agent-drawer-tab-artifact-',
            ),
      );
      expect(artifactTabChip, findsOneWidget);

      await tester.tap(find.byKey(const Key('agent-drawer-new-tab')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(
        find.byKey(const Key('agent-drawer-launcher-search')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('launcher-open-context')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.text('Context window'), findsOneWidget);

      await tester.tap(find.byKey(const Key('agent-drawer-new-tab')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      await tester.tap(find.byKey(const Key('launcher-open-terminal')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.text('Terminal'), findsAtLeastNWidgets(1));
      expect(find.byKey(const Key('agent-terminal-input')), findsNothing);
      expect(tester.takeException(), isNull);

      final terminalTabChip = find.byWidgetPredicate(
        (w) =>
            w.key is ValueKey<String> &&
            (w.key as ValueKey<String>).value.startsWith(
              'agent-drawer-tab-terminal-',
            ),
      );
      expect(terminalTabChip, findsOneWidget);
      final terminalKey =
          tester.widget(terminalTabChip).key as ValueKey<String>;
      final terminalTabId = terminalKey.value.replaceFirst(
        'agent-drawer-tab-terminal-',
        '',
      );

      await tester.ensureVisible(artifactTabChip);
      await tester.pump();
      await tester.tap(artifactTabChip);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      await tester.ensureVisible(terminalTabChip);
      await tester.pump();
      await tester.tap(terminalTabChip);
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
      expect(filesTabChip, findsOneWidget);

      await tester.tap(find.byKey(const Key('agent-open-diff-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byKey(terminalKey), findsOneWidget);

      final closeFinder = find.byKey(Key('close-drawer-tab-$terminalTabId'));
      final opacityBefore = tester
          .widget<AnimatedOpacity>(
            find
                .ancestor(
                  of: closeFinder,
                  matching: find.byType(AnimatedOpacity),
                )
                .first,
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
            find
                .ancestor(
                  of: closeFinder,
                  matching: find.byType(AnimatedOpacity),
                )
                .first,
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
    },
  );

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

  testWidgets('AgentSessionRail groups sessions by working directory', (
    tester,
  ) async {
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

  testWidgets(
    'DrawerTabBar and DrawerLauncher omit quick actions and reveal hover add actions',
    (tester) async {
      var tabAddCalls = 0;
      var tileTapCalls = 0;
      var tileAddCalls = 0;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Column(
              children: [
                DrawerTabBar(
                  tabs: [
                    DrawerTabSpec(
                      id: 'chat-1',
                      title: 'Chat',
                      icon: Icons.chat_bubble_outline,
                      chipKey: const Key('test-chat-chip'),
                      addKey: const Key('test-chat-chip-add'),
                      addTooltip: 'New chat',
                      onAdd: () => tabAddCalls++,
                      closeKey: const Key('test-chat-chip-close'),
                    ),
                  ],
                  activeTabId: 'chat-1',
                  onSelectTab: (_) {},
                  onCloseTab: (_) {},
                  onClosePane: () {},
                ),
                Expanded(
                  child: DrawerLauncher(
                    searchHint: 'Search…',
                    actions: [
                      DrawerLauncherAction(
                        tileKey: const Key('test-chat-tile'),
                        icon: Icons.chat_bubble_outline,
                        title: 'Chat',
                        subtitle: 'Start or open a chat.',
                        trailingActionKey: const Key('test-chat-tile-add'),
                        trailingActionIcon: Icons.add,
                        trailingActionTooltip: 'New chat',
                        onTrailingAction: () => tileAddCalls++,
                        onTap: () => tileTapCalls++,
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      );
      await tester.pump();

      expect(find.byKey(const Key('drawer-quick-actions-row')), findsNothing);
      expect(find.byKey(const Key('drawer-tab-strip-row')), findsOneWidget);

      double opacityOf(Key key) => tester
          .widget<AnimatedOpacity>(
            find
                .ancestor(
                  of: find.byKey(key),
                  matching: find.byType(AnimatedOpacity),
                )
                .first,
          )
          .opacity;

      expect(opacityOf(const Key('test-chat-chip-add')), 0.0);
      expect(opacityOf(const Key('test-chat-tile-add')), 0.0);

      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: Offset.zero);
      addTearDown(mouse.removePointer);

      await mouse.moveTo(
        tester.getCenter(find.byKey(const Key('test-chat-chip'))),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(opacityOf(const Key('test-chat-chip-add')), 1.0);

      await tester.tap(find.byKey(const Key('test-chat-chip-add')));
      await tester.pump();
      expect(tabAddCalls, 1);

      await mouse.moveTo(
        tester.getCenter(find.byKey(const Key('test-chat-tile'))),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(opacityOf(const Key('test-chat-tile-add')), 1.0);

      await tester.tap(find.byKey(const Key('test-chat-tile-add')));
      await tester.pump();
      expect(tileAddCalls, 1);
      expect(tileTapCalls, 0);
    },
  );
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
