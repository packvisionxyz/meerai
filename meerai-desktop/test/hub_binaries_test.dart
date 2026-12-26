import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/hub_api_client.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/features/hub/hub_controller.dart';
import 'package:meerai_desktop/features/hub/hub_inline_cards.dart';
import 'package:meerai_desktop/features/hub/hub_settings_sections.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

import 'hub_mode_test.dart';

class _DecidingHubClient extends FakeHubApiClient {
  _DecidingHubClient({required super.target});

  final List<(String id, bool approve)> permissionDecisions = [];

  @override
  Future<void> decidePermissionRequest(
    String requestId, {
    required bool approve,
    String? note,
    bool resumeWorker = true,
  }) async {
    permissionDecisions.add((requestId, approve));
  }
}

void main() {
  Future<(_DecidingHubClient, HubController)> bootController({
    List<HubWorkspaceBinaryStatus> binaries = const [],
  }) async {
    final client = _DecidingHubClient(target: ServerTarget.local(port: 28861));
    client.workspaces.add(
      const HubWorkspace(workspace: '/repo/demo', name: 'demo'),
    );
    client.workspaceBinaries.addAll(binaries);
    final controller = HubController(client: client);
    await controller.refreshWorkspaces();
    await controller.selectWorkspace('/repo/demo');
    return (client, controller);
  }

  testWidgets(
    'HubBinariesSection renders statuses, installs, and confirms remove',
    (tester) async {
      final (client, controller) = await bootController(
        binaries: const [
          HubWorkspaceBinaryStatus(
            id: 'bun',
            label: 'Bun',
            description: 'JS/TS runtime',
            replaces: 'npm, npx, node',
            executable: 'bun',
            preferredRelPath: '.meerai/bin/bun',
            source: 'workspace',
            resolvedPath: '/repo/demo/.meerai/bin/bun',
            workspaceBinPath: '/repo/demo/.meerai/bin/bun',
            cacheBinPath: '/data/hub/bin/bun',
            installable: true,
          ),
          HubWorkspaceBinaryStatus(
            id: 'uv',
            label: 'uv',
            description: 'Python runtime',
            replaces: 'pip, python, venv',
            executable: 'uv',
            preferredRelPath: '.meerai/bin/uv',
            source: 'hub_cache',
            resolvedPath: '/data/hub/bin/uv',
            workspaceBinPath: '/repo/demo/.meerai/bin/uv',
            cacheBinPath: '/data/hub/bin/uv',
            installable: true,
          ),
          HubWorkspaceBinaryStatus(
            id: 'rg',
            label: 'ripgrep',
            description: 'Fast search',
            replaces: 'grep',
            executable: 'rg',
            preferredRelPath: '.meerai/bin/rg',
            source: 'system',
            resolvedPath: '/usr/bin/rg',
            workspaceBinPath: '/repo/demo/.meerai/bin/rg',
            installable: true,
          ),
          HubWorkspaceBinaryStatus(
            id: 'just',
            label: 'just',
            description: 'Command runner',
            replaces: 'make',
            executable: 'just',
            preferredRelPath: '.meerai/bin/just',
            source: 'none',
            workspaceBinPath: '/repo/demo/.meerai/bin/just',
            installable: true,
          ),
        ],
      );
      addTearDown(controller.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ListenableBuilder(
              listenable: controller,
              builder: (_, _) => HubBinariesSection(controller: controller),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.textContaining('Workspace: .meerai/bin/bun'), findsOneWidget);
      expect(find.textContaining('Hub cache: /data/hub/bin/uv'), findsOneWidget);
      expect(find.textContaining('System PATH: /usr/bin/rg'), findsOneWidget);
      expect(
        find.textContaining('Not installed · target .meerai/bin/just'),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('hub-binary-install-uv')));
      await tester.pumpAndSettle();
      expect(client.installedBinaries, [('/repo/demo', 'uv')]);

      await tester.tap(find.byKey(const Key('hub-binary-remove-bun')));
      await tester.pumpAndSettle();
      expect(find.text('Remove Bun?'), findsOneWidget);
      expect(client.removedBinaries, isEmpty);

      await tester.tap(find.text('Remove').last);
      await tester.pumpAndSettle();
      expect(client.removedBinaries, [('/repo/demo', 'bun')]);
    },
  );

  testWidgets(
    'InlinePermissionCard renders binary install request with Install action',
    (tester) async {
      final (client, controller) = await bootController();
      addTearDown(controller.dispose);

      const req = HubPermissionRequest(
        id: 'perm-bin-1',
        workspace: '/repo/demo',
        workerId: 'w-1',
        workerName: 'helper',
        kind: 'binary',
        target: 'uv',
        requestedLevel: 'allow',
        reason: 'Need uv to run Python helper script',
        status: 'escalated',
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: InlinePermissionCard(
              request: req,
              controller: controller,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('Install standalone binary: uv'), findsOneWidget);
      expect(find.text('Install'), findsOneWidget);
      expect(find.text('Deny'), findsOneWidget);

      await tester.tap(find.text('Install'));
      await tester.pumpAndSettle();
      expect(client.permissionDecisions, [('perm-bin-1', true)]);
    },
  );
}
