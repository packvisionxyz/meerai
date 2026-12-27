import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/api/sse_client.dart';
import 'package:meerai_desktop/features/hub/hub_controller.dart';
import 'package:meerai_desktop/features/hub/hub_dialogs.dart';
import 'package:meerai_desktop/features/hub/hub_inline_cards.dart';
import 'package:meerai_desktop/features/hub/hub_settings_sections.dart';
import 'package:meerai_desktop/features/hub/hub_workspace_settings_dialog.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

import 'hub_mode_test.dart';

class _McpTrustRecordingHubClient extends FakeHubApiClient {
  _McpTrustRecordingHubClient({required super.target});

  final List<(String ws, String kind)> trusted = [];
  final List<(String ws, String kind)> untrusted = [];
  final List<(String ws, String? name)> reconnected = [];
  final List<(String ws, String name)> clearedAuth = [];
  final List<(String ws, String name)> startedOAuth = [];
  final List<(String ws, String name, String input)> completedOAuth = [];
  final List<
    (String sessionId, String requestId, String decision, String? reason)
  >
  recordedDecisions = [];
  final List<List<Map<String, dynamic>>?> recordedAnswers = [];
  Future<void> Function()? onDecideApproval;
  int listInboxCalls = 0;

  @override
  Future<List<HubInboxItem>> listInbox({String? workspace}) async {
    listInboxCalls += 1;
    return super.listInbox(workspace: workspace);
  }

  @override
  Future<HubWorkspace> trustWorkspace(String workspace, String kind) async {
    trusted.add((workspace, kind));
    return workspaces.first;
  }

  @override
  Future<HubWorkspace> untrustWorkspace(String workspace, String kind) async {
    untrusted.add((workspace, kind));
    return workspaces.first;
  }

  @override
  Future<HubWorkspaceCatalog> reconnectMcp({
    required String workspace,
    String? name,
  }) async {
    reconnected.add((workspace, name));
    return catalog ?? HubWorkspaceCatalog(workspace: workspace);
  }

  @override
  Future<HubWorkspaceCatalog> clearMcpAuth({
    required String workspace,
    required String name,
  }) async {
    clearedAuth.add((workspace, name));
    return catalog ?? HubWorkspaceCatalog(workspace: workspace);
  }

  @override
  Future<Map<String, dynamic>> startMcpOAuth({
    required String workspace,
    required String name,
  }) async {
    startedOAuth.add((workspace, name));
    return {
      'authorize_url': 'https://auth.example.com/authorize?state=abc',
      'callback_url': 'http://127.0.0.1:4321/callback',
      'state': 'abc',
    };
  }

  @override
  Future<Map<String, dynamic>> completeMcpOAuth({
    required String workspace,
    required String name,
    required String input,
  }) async {
    completedOAuth.add((workspace, name, input));
    return {'status': 'completed'};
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
    recordedDecisions.add((sessionId, requestId, decisionType, reason));
    final hook = onDecideApproval;
    if (hook != null) {
      await hook();
    }
  }

  @override
  Future<void> answerQuestion(
    String sessionId,
    String requestId,
    List<Map<String, dynamic>>? answers, {
    bool rerun = false,
    String? prompt,
  }) async {
    recordedAnswers.add(answers);
  }
}

void main() {
  Future<(_McpTrustRecordingHubClient, HubController)> bootController({
    String mcpTrust = 'trusted',
    String hubYmlTrust = 'needs_trust',
    List<Map<String, dynamic>> rawMcps = const [],
  }) async {
    final client = _McpTrustRecordingHubClient(
      target: ServerTarget.local(port: 28860),
    );
    client.workspaces.add(
      HubWorkspace(
        workspace: '/repo/demo',
        name: 'demo',
        discovery: HubWorkspaceDiscovery(
          mcpTrust: mcpTrust,
          hubYmlTrust: hubYmlTrust,
        ),
      ),
    );
    client.catalog = HubWorkspaceCatalog(
      workspace: '/repo/demo',
      rawMcpServers: rawMcps,
    );
    final controller = HubController(client: client);
    await controller.refreshWorkspaces();
    await controller.loadWorkspaceSettings();
    return (client, controller);
  }

  testWidgets('HubMcpSection renders untrusted banner and approves trust', (
    tester,
  ) async {
    final (client, controller) = await bootController(
      mcpTrust: 'needs_trust',
      rawMcps: const [
        {
          'name': 'docs',
          'transport': 'http',
          'url': 'https://mcp.example.com',
          'auth_kind': 'oauth',
          'auth_status': 'needs_auth',
          'enabled': true,
          'tools': ['docs-search'],
        },
      ],
    );
    addTearDown(controller.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(body: HubMcpSection(controller: controller)),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('hub-mcp-approve-trust')), findsOneWidget);
    await tester.tap(find.byKey(const Key('hub-mcp-approve-trust')));
    await tester.pumpAndSettle();

    expect(client.trusted, contains(('/repo/demo', 'mcp')));
  });

  testWidgets(
    'HubMcpSection shows auth status, tools list, reconnect, clear auth, and OAuth flow',
    (tester) async {
      final (client, controller) = await bootController(
        mcpTrust: 'trusted',
        rawMcps: const [
          {
            'name': 'linear',
            'transport': 'http',
            'url': 'https://mcp.linear.app/mcp',
            'auth_kind': 'oauth',
            'auth_status': 'needs_auth',
            'auth_detail': 'Token expired',
            'enabled': true,
            'tools': ['linear-list_issues', 'linear-get_issue'],
          },
        ],
      );
      addTearDown(controller.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SingleChildScrollView(
              child: HubMcpSection(controller: controller),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Needs auth'), findsOneWidget);
      expect(find.text('oauth'), findsOneWidget);
      expect(find.text('Token expired'), findsOneWidget);
      expect(find.text('2 tools'), findsOneWidget);

      await tester.tap(find.byTooltip('Show tools'));
      await tester.pumpAndSettle();
      expect(find.text('linear-list_issues'), findsOneWidget);
      expect(find.text('linear-get_issue'), findsOneWidget);

      await tester.tap(find.byKey(const Key('hub-mcp-reconnect-linear')));
      await tester.pumpAndSettle();
      expect(client.reconnected, [('/repo/demo', 'linear')]);

      await tester.tap(find.byKey(const Key('hub-mcp-oauth-linear')));
      await tester.pumpAndSettle();
      expect(client.startedOAuth, [('/repo/demo', 'linear')]);
      expect(
        find.byKey(const Key('hub-mcp-oauth-input-linear')),
        findsOneWidget,
      );
      await tester.enterText(
        find.byKey(const Key('hub-mcp-oauth-input-linear')),
        'http://127.0.0.1:4321/callback?code=xyz&state=abc',
      );
      await tester.tap(find.byKey(const Key('hub-mcp-oauth-complete-linear')));
      await tester.pumpAndSettle();
      expect(client.completedOAuth, [
        (
          '/repo/demo',
          'linear',
          'http://127.0.0.1:4321/callback?code=xyz&state=abc',
        ),
      ]);

      await tester.tap(find.byKey(const Key('hub-mcp-clear-auth-linear')));
      await tester.pumpAndSettle();
      await tester.tap(find.widgetWithText(FilledButton, 'Clear'));
      await tester.pumpAndSettle();
      expect(client.clearedAuth, [('/repo/demo', 'linear')]);
    },
  );

  testWidgets('HubTrustSection approves hub_yml and revokes trusted mcp', (
    tester,
  ) async {
    final (client, controller) = await bootController(
      mcpTrust: 'trusted',
      hubYmlTrust: 'needs_trust',
    );
    addTearDown(controller.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: SingleChildScrollView(
            child: HubTrustSection(controller: controller),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('hub-trust-approve-hub_yml')));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, 'Approve').last);
    await tester.pumpAndSettle();
    expect(client.trusted, [('/repo/demo', 'hub_yml')]);

    await tester.tap(find.byKey(const Key('hub-trust-revoke-mcp')));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, 'Revoke'));
    await tester.pumpAndSettle();
    expect(client.untrusted, [('/repo/demo', 'mcp')]);
  });

  testWidgets(
    'InlineInboxCard sends decline_with_reason and null on question cancel',
    (tester) async {
      final (client, controller) = await bootController();
      addTearDown(controller.dispose);

      const approvalItem = HubInboxItem(
        kind: 'approval',
        workspace: '/repo/demo',
        sessionId: 's1',
        agentId: 'a1',
        agentName: 'secretary',
        requestId: 'req-app',
        title: 'Run shell',
      );
      const questionItem = HubInboxItem(
        kind: 'question',
        workspace: '/repo/demo',
        sessionId: 's1',
        agentId: 'a1',
        agentName: 'secretary',
        requestId: 'req-q',
        title: 'Pick target',
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Column(
              children: [
                InlineApprovalCard(controller: controller, item: approvalItem),
                InlineApprovalCard(controller: controller, item: questionItem),
              ],
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('Decline with reason…'));
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField).last, 'Unsafe command');
      await tester.tap(find.widgetWithText(FilledButton, 'Decline'));
      await tester.pumpAndSettle();
      expect(client.recordedDecisions, [
        ('s1', 'req-app', 'decline_with_reason', 'Unsafe command'),
      ]);

      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      expect(client.recordedAnswers, [null]);
    },
  );

  testWidgets(
    'HubMcpSection auto-closes OAuth sign-in panel and updates status on callback SSE',
    (tester) async {
      final (client, controller) = await bootController(
        mcpTrust: 'trusted',
        rawMcps: const [
          {
            'name': 'linear',
            'transport': 'http',
            'url': 'https://mcp.linear.app/mcp',
            'auth_kind': 'oauth',
            'auth_status': 'needs_auth',
            'enabled': true,
            'tools': [],
          },
        ],
      );
      await controller.initialize();
      addTearDown(controller.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SingleChildScrollView(
              child: HubMcpSection(controller: controller),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('hub-mcp-oauth-linear')));
      await tester.pumpAndSettle();
      expect(find.text('Complete OAuth sign-in'), findsOneWidget);

      client.catalog = const HubWorkspaceCatalog(
        workspace: '/repo/demo',
        rawMcpServers: [
          {
            'name': 'linear',
            'transport': 'http',
            'url': 'https://mcp.linear.app/mcp',
            'auth_kind': 'oauth',
            'auth_status': 'authenticated',
            'enabled': true,
            'tools': ['linear-list_issues', 'linear-create_issue'],
          },
        ],
      );
      client.sseController.add(
        const SseEvent(
          id: '10',
          data: '{"type":"mcp_oauth_resolved","data":{"workspace":"/repo/demo","server":"linear","status":"completed"}}',
        ),
      );
      client.sseController.add(
        const SseEvent(
          id: '11',
          data:
              '{"type":"workspace_updated","data":{"workspace":"/repo/demo"}}',
        ),
      );
      await tester.pump(const Duration(milliseconds: 250));
      await tester.pumpAndSettle();

      expect(find.text('Complete OAuth sign-in'), findsNothing);
      expect(find.text('Authenticated'), findsOneWidget);
      expect(find.text('2 tools'), findsOneWidget);
    },
  );

  testWidgets(
    'HubMcpSection keeps re-authorize panel open until mcp_oauth_resolved arrives',
    (tester) async {
      final (client, controller) = await bootController(
        mcpTrust: 'trusted',
        rawMcps: const [
          {
            'name': 'linear',
            'transport': 'http',
            'url': 'https://mcp.linear.app/mcp',
            'auth_kind': 'oauth',
            'auth_status': 'authenticated',
            'enabled': true,
            'tools': ['linear-list_issues'],
          },
        ],
      );
      await controller.initialize();
      addTearDown(controller.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SingleChildScrollView(
              child: HubMcpSection(controller: controller),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('hub-mcp-oauth-linear')));
      await tester.pumpAndSettle();
      expect(find.text('Complete OAuth sign-in'), findsOneWidget);

      await controller.refreshCatalog();
      await tester.pumpAndSettle();
      expect(find.text('Complete OAuth sign-in'), findsOneWidget);

      client.sseController.add(
        const SseEvent(
          id: '20',
          data: '{"type":"mcp_oauth_resolved","data":{"workspace":"/repo/demo","server":"linear","status":"completed"}}',
        ),
      );
      await tester.pump(const Duration(milliseconds: 250));
      await tester.pumpAndSettle();
      expect(find.text('Complete OAuth sign-in'), findsNothing);
    },
  );

  testWidgets(
    'CreateWorkspaceWizardDialog always shows Browse and auto-fills name from picked folder',
    (tester) async {
      final (_, controller) = await bootController();
      addTearDown(controller.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: CreateWorkspaceWizardDialog(
              controller: controller,
              pickDirectory: ({initialDirectory}) async => '/tmp/my-team',
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('create-workspace-browse')), findsOneWidget);
      await tester.tap(find.byKey(const Key('create-workspace-browse')));
      await tester.pumpAndSettle();

      final nameField = tester.widget<TextField>(
        find.byKey(const Key('create-workspace-name')),
      );
      final pathField = tester.widget<TextField>(
        find.byKey(const Key('create-workspace-path')),
      );
      expect(pathField.controller?.text, '/tmp/my-team');
      expect(nameField.controller?.text, 'my-team');
      expect(
        find.byKey(const Key('create-workspace-git-name')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('create-workspace-git-email')),
        findsOneWidget,
      );
    },
  );

  test(
    'decideApproval deduplicates concurrent calls and evicts stale item on 404',
    () async {
      final (client, controller) = await bootController();
      addTearDown(controller.dispose);

      const item = HubInboxItem(
        kind: 'approval',
        workspace: '/repo/demo',
        sessionId: 'ses-1',
        agentId: 'a1',
        agentName: 'PackVision-support',
        requestId: 'req-1',
        title: 'edit: reports/support/2026-12-28.md',
      );
      client.inboxItems.add(item);
      await controller.refreshCurrentWorkspace();
      expect(controller.allInboxItems, hasLength(1));

      final gate = Completer<void>();
      final beforeCalls = client.listInboxCalls;
      client.onDecideApproval = () async {
        await gate.future;
        client.inboxItems.clear();
        throw const HttpException(
          'Hub API POST /api/hub/inbox/ses-1/approvals/req-1 failed (404): '
          '{"code":"notFound","message":"not found: approval req-1 is not pending"}',
        );
      };

      final first = controller.decideApproval(item, 'accept');
      final second = controller.decideApproval(item, 'accept');
      expect(controller.isInboxItemBusy(item), isTrue);
      expect(client.recordedDecisions, hasLength(1));

      gate.complete();
      await Future.wait([first, second]);

      expect(controller.isInboxItemBusy(item), isFalse);
      expect(controller.allInboxItems, isEmpty);
      expect(controller.error, isNull);
      expect(controller.notice, isNotNull);
      expect(client.listInboxCalls, greaterThan(beforeCalls));
    },
  );
}
