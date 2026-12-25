import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/bridge/rust_bridge.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/daemon_lock.dart';
import 'package:meerai_desktop/features/hub/hub_mode_view.dart';
import 'package:meerai_desktop/features/studio/viewports/studio_chat_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/widgets/chat_commands.dart';
import 'package:meerai_desktop/ui/widgets/composer.dart';

import 'daemon_controller_test.dart';
import 'hub_mode_test.dart';

class _SkillRecordingHubClient extends FakeHubApiClient {
  _SkillRecordingHubClient({required super.target});

  final List<HubWorkspaceSkill> skills = [];
  final List<String> files = [];
  final List<(String sessionId, String skillName)> appliedSkills = [];
  final List<(String sessionId, String prompt, String? display)> sentPrompts =
      [];

  @override
  Future<List<HubWorkspaceSkill>> listWorkspaceSkills(String workspace) async =>
      List.unmodifiable(skills);

  @override
  Future<List<String>> listWorkspaceFiles({
    required String workspace,
    String? query,
    int limit = 50,
  }) async => List.unmodifiable(files);

  @override
  Future<void> applySessionSkill(String sessionId, String skillName) async {
    appliedSkills.add((sessionId, skillName));
  }

  @override
  Future<Map<String, dynamic>> submitSessionPrompt(
    String sessionId,
    String prompt, {
    String? display,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    sentPrompts.add((sessionId, prompt, display));
    return {
      'session_id': sessionId,
      'run': {
        'id': 'run-${sentPrompts.length}',
        'agent_id': 'orch-1',
        'session_id': sessionId,
        'prompt': prompt,
        'origin': 'manual',
        'state': 'running',
      },
    };
  }
}

class _SkillRecordingStudioClient extends StudioApiClient {
  _SkillRecordingStudioClient({required super.target});

  final List<String> appliedSkills = [];
  final List<(String threadId, String prompt, String? display)> sentPrompts =
      [];
  String? updatedApprovalMode;
  bool resetCalled = false;

  @override
  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async => const [
    StudioWorkerInfo(
      projectId: 'stu_cmd',
      roleId: 'director',
      label: 'Director',
      disciplineGroup: 'Core',
      summary: 'Leads creative work',
      toolProfile: 'full',
      approvalMode: 'ask',
      mcpServers: [],
      spentUsd: 0,
    ),
  ];

  @override
  Future<List<StudioThreadInfo>> listThreads(String projectId) async => const [
    StudioThreadInfo(
      id: 'thr_1',
      projectId: 'stu_cmd',
      kind: 'director',
      roleId: 'director',
      title: 'Director 1',
      status: 'idle',
      createdAtMs: 1,
      updatedAtMs: 1,
    ),
  ];

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async =>
      const ProvidersCatalog(providers: []);

  @override
  Future<List<StudioSkillInfo>> listProjectSkills(String projectId) async =>
      const [
        StudioSkillInfo(
          id: 'review',
          source: '.meerai',
          description: 'Review code quality',
          relPath: '.meerai/skills/review/SKILL.md',
        ),
        StudioSkillInfo(
          id: 'notes',
          source: '.agents',
          description: 'Summarize release notes',
          relPath: '.agents/skills/notes/SKILL.md',
          modelInvocable: false,
        ),
      ];

  @override
  Future<List<StudioAssetInfo>> listAssets(
    String projectId, {
    String? kind,
    String? q,
  }) async => const [];

  @override
  Future<StudioDirListing> listProjectFiles(
    String projectId, {
    String path = '',
    bool showHidden = false,
  }) async => const StudioDirListing(
    projectId: 'stu_cmd',
    rootPath: '/tmp/stu',
    relPath: '',
    entries: [
      StudioFileEntry(
        name: 'design.md',
        relPath: 'design.md',
        isDir: false,
        sizeBytes: 120,
      ),
    ],
  );

  @override
  Future<StudioChatStateInfo> getThreadState(
    String projectId,
    String threadId,
  ) async => _chatState();

  @override
  Future<StudioChatStateInfo> applyThreadSkill(
    String projectId,
    String threadId,
    String skillName,
  ) async {
    appliedSkills.add(skillName);
    return _chatState(
      entries: [
        StudioChatEntryInfo(
          id: 'sys-1',
          kind: 'system',
          role: 'system',
          text: 'Loaded skill @$skillName',
          atMs: 1,
        ),
      ],
    );
  }

  @override
  Future<StudioChatStateInfo> sendThreadPrompt(
    String projectId,
    String threadId, {
    required String prompt,
    String? display,
    String? roleId,
    String? provider,
    String? model,
    String? effort,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    sentPrompts.add((threadId, prompt, display));
    return _chatState();
  }

  @override
  Future<StudioWorkerInfo> updateWorker(
    String projectId,
    String roleId, {
    String? provider,
    String? model,
    String? effort,
    required List<String> mcpServers,
    required String toolProfile,
    required String approvalMode,
    double? maxCostUsd,
  }) async {
    updatedApprovalMode = approvalMode;
    return StudioWorkerInfo(
      projectId: projectId,
      roleId: roleId,
      label: 'Director',
      disciplineGroup: 'Core',
      summary: 'Leads creative work',
      toolProfile: toolProfile,
      approvalMode: approvalMode,
      mcpServers: mcpServers,
      spentUsd: 0,
    );
  }

  @override
  Future<StudioChatStateInfo> resetChat(
    String projectId, {
    String? roleId,
  }) async {
    resetCalled = true;
    return _chatState();
  }

  StudioChatStateInfo _chatState({
    List<StudioChatEntryInfo> entries = const [],
  }) => StudioChatStateInfo(
    projectId: 'stu_cmd',
    threadId: 'thr_1',
    sessionId: 'sess_1',
    roleId: 'director',
    roleLabel: 'Director',
    provider: 'openai',
    model: 'gpt-4o',
    approvalMode: updatedApprovalMode ?? 'ask',
    status: 'idle',
    entries: entries,
  );
}

void main() {
  const sampleCommands = [
    ChatSlashCommand(
      name: '/mode',
      args: '<ask|auto|plan>',
      description: 'Switch approval mode',
      takesArg: true,
      group: 'Model',
    ),
    ChatSlashCommand(
      name: '/skill',
      args: '<id> [prompt]',
      description: 'Apply a skill',
      takesArg: true,
      group: 'Skills',
    ),
    ChatSlashCommand(
      name: '/help',
      description: 'Show help',
      group: 'Help',
    ),
  ];

  const sampleSkills = [
    ChatSkillItem(
      id: 'review',
      source: '.meerai',
      description: 'Review code quality',
    ),
    ChatSkillItem(
      id: 'notes',
      source: '.agents',
      description: 'Write release notes',
      modelInvocable: false,
    ),
  ];

  test('detectChatAutocompleteTrigger handles slash, arg, and mid-sentence @', () {
    final slash = detectChatAutocompleteTrigger(
      const TextEditingValue(
        text: '/sk',
        selection: TextSelection.collapsed(offset: 3),
      ),
    );
    expect(slash?.kind, ChatAutocompleteKind.slashCommand);
    expect(slash?.query, '/sk');

    final arg = detectChatAutocompleteTrigger(
      const TextEditingValue(
        text: '/skill re',
        selection: TextSelection.collapsed(offset: 9),
      ),
    );
    expect(arg?.kind, ChatAutocompleteKind.slashArg);
    expect(arg?.commandName, '/skill');
    expect(arg?.query, 're');

    const midText = 'Please check @de and continue';
    final mention = detectChatAutocompleteTrigger(
      const TextEditingValue(
        text: midText,
        selection: TextSelection.collapsed(offset: 16),
      ),
    );
    expect(mention?.kind, ChatAutocompleteKind.mention);
    expect(mention?.query, 'de');
    final replaced = applyChatAutocomplete(
      const TextEditingValue(
        text: midText,
        selection: TextSelection.collapsed(offset: 16),
      ),
      mention!,
      const AutocompleteItem(title: 'design.md', insertText: '@design.md '),
    );
    expect(replaced.text, 'Please check @design.md  and continue');
  });

  test('buildChatAutocompleteItems ranks skills and files properly', () {
    final mentionItems = buildChatAutocompleteItems(
      match: const ChatAutocompleteMatch(
        kind: ChatAutocompleteKind.mention,
        replaceStart: 0,
        replaceEnd: 1,
        query: '',
      ),
      commands: sampleCommands,
      skills: sampleSkills,
      files: const ['skills.md', 'README.md'],
    );
    expect(mentionItems.map((e) => e.title), [
      '@skill/review',
      '@skill/notes',
      'skills.md',
      'README.md',
    ]);

    final skillFileAlsoMatches = buildChatAutocompleteItems(
      match: const ChatAutocompleteMatch(
        kind: ChatAutocompleteKind.mention,
        replaceStart: 0,
        replaceEnd: 6,
        query: 'skill',
      ),
      commands: sampleCommands,
      skills: sampleSkills,
      files: const ['skills.md', 'README.md'],
    );
    expect(skillFileAlsoMatches.map((e) => e.title), contains('skills.md'));
    expect(skillFileAlsoMatches.first.title, '@skill/review');
  });

  test('parseSkillMentions deduplicates, ignores unknown, and handles mention-only', () {
    final parsed = parseSkillMentions(
      '@skill/review check @skill/unknown and @skill/review now',
      const ['review', 'notes'],
    );
    expect(parsed.skillIds, ['review']);
    expect(parsed.cleanedPrompt, 'check @skill/unknown and now');
    expect(
      parsed.displayText,
      '@skill/review check @skill/unknown and @skill/review now',
    );

    final mentionOnly = parseSkillMentions('@skill/notes', const ['notes']);
    expect(mentionOnly.skillIds, ['notes']);
    expect(mentionOnly.cleanedPrompt, isEmpty);
  });

  testWidgets('StudioChatView supports slash commands, skill picker, @ mentions, and /reset confirmation', (
    tester,
  ) async {
    final client = _SkillRecordingStudioClient(
      target: ServerTarget.local(port: 28861),
    );
    addTearDown(client.dispose);
    const project = StudioProjectInfo(
      id: 'stu_cmd',
      rootPath: '/tmp/stu',
      name: 'Studio Cmd',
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
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final input = find.byKey(const Key('studio-chat-input'));
    final sendBtn = find.byKey(const Key('studio-chat-send-btn'));

    await tester.enterText(input, '/');
    await tester.pump();
    expect(find.byKey(const Key('slash-autocomplete-popup')), findsOneWidget);
    expect(find.text('/new [prompt]'), findsOneWidget);

    await tester.enterText(input, '/sk');
    await tester.pump();
    expect(find.text('/skill <id> [prompt]'), findsOneWidget);
    expect(find.text('/skills'), findsOneWidget);

    await tester.enterText(input, '/skill ');
    await tester.pump();
    expect(find.byKey(const Key('slash-autocomplete-popup')), findsOneWidget);
    expect(find.text('review'), findsOneWidget);
    expect(find.text('notes'), findsOneWidget);

    await tester.enterText(input, '@');
    await tester.pump();
    expect(find.byKey(const Key('mention-autocomplete-popup')), findsOneWidget);
    expect(find.text('@skill/review'), findsOneWidget);
    expect(find.text('design.md'), findsOneWidget);

    await tester.enterText(input, '/skill review');
    await tester.tap(sendBtn);
    await tester.pumpAndSettle();
    expect(client.appliedSkills, ['review']);
    expect(find.text('Loaded skill @review'), findsWidgets);

    await tester.enterText(input, '@skill/review check this');
    await tester.tap(sendBtn);
    await tester.pumpAndSettle();
    expect(client.appliedSkills, ['review', 'review']);
    expect(client.sentPrompts.single.$2, 'check this');
    expect(client.sentPrompts.single.$3, '@skill/review check this');

    await tester.enterText(input, '/mode plan');
    await tester.tap(sendBtn);
    await tester.pumpAndSettle();
    expect(client.updatedApprovalMode, 'plan');

    await tester.enterText(input, '/skills');
    await tester.tap(sendBtn);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('skills-picker-dialog')), findsOneWidget);
    await tester.tap(find.byKey(const Key('skill-picker-item-notes')));
    await tester.pumpAndSettle();
    expect(client.appliedSkills.last, 'notes');

    await tester.enterText(input, '/help');
    await tester.tap(sendBtn);
    await tester.pumpAndSettle();
    expect(find.text('Commands & Skills'), findsOneWidget);
    expect(find.text('DISCOVERED SKILLS'), findsOneWidget);
    await tester.tap(find.text('Close'));
    await tester.pumpAndSettle();

    await tester.enterText(input, '/reset');
    await tester.tap(sendBtn);
    await tester.pumpAndSettle();
    expect(find.text('Reset session?'), findsOneWidget);
    await tester.tap(find.text('Reset'));
    await tester.pumpAndSettle();
    expect(client.resetCalled, isTrue);
  });

  testWidgets('HubModeView supports /skill, /skills, and @skill/ mentions with display', (
    tester,
  ) async {
    final tempDir = await tester.runAsync(
      () => Directory.systemTemp.createTemp('hub_cmd_skills_'),
    );
    final paths = MeeraiPaths(
      configDir: '${tempDir!.path}/config/meerai',
      dataDir: '${tempDir.path}/data/meerai',
    );
    final api = FakeDaemonApiClient()
      ..health = const HealthInfo(
        status: 'ok',
        port: 28862,
        exposure: 'local_only',
        hubEnabled: true,
      );
    final daemonController = DaemonController(
      paths: paths,
      apiClient: api,
      secretStore: FakeSecretStore(),
      lockReader: FakeDaemonLockReader()
        ..nextLock = const DaemonLockInfo(
          pid: 1,
          port: 28862,
          startedAtMs: 1,
        ),
      processStarter: FakeProcessStarter(),
      binaryResolver: () async => '/usr/local/bin/meerai',
      healthPollInterval: const Duration(milliseconds: 5),
    );
    await tester.runAsync(() => daemonController.initialize());
    final bridge = MeeraiRustBridge.open();
    final fakeHub = _SkillRecordingHubClient(
      target: ServerTarget.local(port: 28862),
    );
    fakeHub.workspaces.add(
      const HubWorkspace(
        workspace: '/tmp/hub-ws',
        name: 'hub-ws',
        discovery: HubWorkspaceDiscovery(skills: ['review']),
      ),
    );
    fakeHub.agents.add(
      const HubAgent(
        id: 'orch-1',
        workspace: '/tmp/hub-ws',
        name: 'Assistant',
        role: 'orchestrator',
        state: 'active',
        approvalMode: 'auto',
      ),
    );
    fakeHub.threads.add(
      const HubThreadSummary(
        sessionId: 'sess-hub-1',
        title: 'Main chat',
        updatedAtMs: 100,
      ),
    );
    fakeHub.sessionEvents['sess-hub-1'] = const HubSessionEvents(
      sessionId: 'sess-hub-1',
      status: 'idle',
      approvalMode: 'auto',
    );
    fakeHub.skills.add(
      const HubWorkspaceSkill(
        id: 'review',
        source: '.meerai',
        description: 'Review hub changes',
        relPath: '.meerai/skills/review/SKILL.md',
      ),
    );
    fakeHub.files.add('docs/notes.md');

    addTearDown(() async {
      await tester.runAsync(() async {
        daemonController.dispose();
        if (await tempDir.exists()) {
          await tempDir.delete(recursive: true);
        }
      });
    });

    tester.view.devicePixelRatio = 1.0;
    tester.view.physicalSize = const Size(1280, 800);
    addTearDown(tester.view.reset);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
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
    await tester.pump(const Duration(milliseconds: 120));

    final input = find.byKey(const Key('hub-composer-input'));
    final sendBtn = find.byKey(const Key('hub-send-button'));

    await tester.enterText(input, '/');
    await tester.pump();
    expect(find.byKey(const Key('slash-autocomplete-popup')), findsOneWidget);
    expect(find.text('/new [first message]'), findsOneWidget);

    await tester.enterText(input, '/sk');
    await tester.pump();
    expect(find.text('/skill <id> [prompt]'), findsOneWidget);
    expect(find.text('/skills'), findsOneWidget);

    await tester.enterText(input, '/skill ');
    await tester.pump();
    expect(find.text('review'), findsOneWidget);

    await tester.enterText(input, '@');
    await tester.pump();
    expect(find.byKey(const Key('mention-autocomplete-popup')), findsOneWidget);
    expect(find.text('@skill/review'), findsOneWidget);
    expect(find.text('docs/notes.md'), findsOneWidget);

    await tester.enterText(input, '@skill/review');
    await tester.tap(sendBtn);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 80));
    expect(fakeHub.appliedSkills, [('sess-hub-1', 'review')]);
    expect(fakeHub.sentPrompts, isEmpty);

    await tester.enterText(input, '@skill/review summarize');
    await tester.tap(sendBtn);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 80));
    expect(fakeHub.appliedSkills, [
      ('sess-hub-1', 'review'),
      ('sess-hub-1', 'review'),
    ]);
    expect(fakeHub.sentPrompts.single.$1, 'sess-hub-1');
    expect(fakeHub.sentPrompts.single.$2, 'summarize');
    expect(fakeHub.sentPrompts.single.$3, '@skill/review summarize');
  });
}
