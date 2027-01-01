import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_client.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/daemon/daemon_lock.dart';
import 'package:meerai_desktop/shell/ide_launcher.dart';
import 'package:meerai_desktop/shell/meerai_shell.dart';
import 'package:meerai_desktop/shell/notification_service.dart';
import 'package:meerai_desktop/shell/shell_chrome_state.dart';
import 'package:meerai_desktop/shell/shell_notifications_dialog.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/settings_window.dart';
import 'package:meerai_desktop/ui/widgets/app_divider.dart';
import 'package:meerai_desktop/ui/widgets/app_icons.dart';
import 'package:meerai_desktop/ui/widgets/composer_draft_store.dart';

import 'agent_mode_test.dart';
import 'daemon_controller_test.dart';
import 'hub_mode_test.dart';

class _FakeNotificationService implements DesktopNotificationService {
  final List<(String title, String body)> shown = [];
  final List<void Function()?> taps = [];

  @override
  Future<void> show({
    required String title,
    required String body,
    void Function()? onTap,
  }) async {
    shown.add((title, body));
    taps.add(onTap);
  }
}

void main() {
  testWidgets(
    'launches visibly into Agent | Hub shell, switches modes, opens settings modal, and fires OS notification when unfocused',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 780));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory tempDir;
      late DaemonController controller;
      late FakeDaemonApiClient api;

      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_shell_test_');
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config/meerai',
          dataDir: '${tempDir.path}/data/meerai',
        );
        api = FakeDaemonApiClient()
          ..health = const HealthInfo(
            status: 'ok',
            port: 28860,
            exposure: 'local_only',
            hubEnabled: true,
          )
          ..pendingCount = 0;

        controller = DaemonController(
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
        await controller.initialize();
      });

      final requestedTab = ValueNotifier<int>(0);
      final activeMode = ValueNotifier<DesktopAppMode>(DesktopAppMode.agent);
      final fakeNotifications = _FakeNotificationService();
      final attentionNotifier = AttentionNotifier(
        service: fakeNotifications,
        initiallyFocused: false,
      );

      addTearDown(() async {
        requestedTab.dispose();
        activeMode.dispose();
        await tester.runAsync(() async {
          controller.dispose();
          if (await tempDir.exists()) {
            await tempDir.delete(recursive: true);
          }
        });
      });

      await tester.pumpWidget(
        MeeraiDesktopApp(
          controller: controller,
          requestedTabIndex: requestedTab,
          activeMode: activeMode,
          attentionNotifier: attentionNotifier,
          agentClientFactory: (target) => FakeAgentApiClient(target: target),
          hubClientFactory: (target) => FakeHubApiClient(target: target),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(activeMode.value, DesktopAppMode.agent);
      expect(find.byKey(const Key('mode-switcher')), findsOneWidget);
      expect(find.byKey(const Key('shell-review-button')), findsNothing);
      expect(
        find.byKey(const Key('shell-overview-menu-button')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('shell-top-bar')), findsOneWidget);
      expect(find.byKey(const Key('workbench-chat-surface')), findsOneWidget);
      final topBarBox = tester.widget<Container>(
        find.byKey(const Key('shell-top-bar')),
      );
      final chatBox = tester.widget<Container>(
        find.byKey(const Key('workbench-chat-surface')),
      );
      final topBarDec = topBarBox.decoration! as BoxDecoration;
      final chatDec = chatBox.decoration! as BoxDecoration;
      final shellColors = AppColors.of(
        tester.element(find.byKey(const Key('shell-top-bar'))),
      );
      expect(topBarDec.color, shellColors.sidebar);
      expect(topBarDec.border, isNull);
      expect(chatDec.color, isNot(shellColors.sidebar));
      expect(
        chatDec.color!.computeLuminance(),
        lessThan(shellColors.sidebar.computeLuminance()),
      );
      expect(chatDec.border, isNull);
      expect(chatBox.margin, const EdgeInsets.only(bottom: 6));
      expect(chatDec.borderRadius, AppRadii.radiusLg);
      expect(find.byType(AppVerticalDivider), findsNothing);
      expect(find.byKey(const Key('shell-open-ide-button')), findsOneWidget);

      final modeLabel = tester.widget<Text>(
        find.descendant(
          of: find.byKey(const Key('mode-switcher')),
          matching: find.text('Agent'),
        ),
      );
      expect(modeLabel.style?.fontSize, greaterThanOrEqualTo(17.0));
      final modeContainer = tester.widget<Container>(
        find
            .descendant(
              of: find.byKey(const Key('mode-switcher')),
              matching: find.byType(Container),
            )
            .first,
      );
      final modeDec = modeContainer.decoration! as BoxDecoration;
      expect(modeDec.color, Colors.transparent);
      expect(modeDec.border, isNull);
      expect(find.byKey(const Key('shell-nav-back')), findsOneWidget);
      expect(find.byKey(const Key('shell-nav-forward')), findsOneWidget);
      expect(
        find.byKey(const Key('shell-notifications-button')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('shell-search-button')), findsOneWidget);
      expect(find.byKey(const Key('agent-composer-input')), findsOneWidget);
      expect(find.byKey(const Key('shell-status-bar')), findsNothing);

      final toggleBefore = tester.getTopLeft(
        find.byKey(const Key('shell-toggle-left-rail')),
      );
      expect(find.byKey(const Key('agent-new-session-button')), findsOneWidget);
      await tester.tap(find.byKey(const Key('shell-toggle-left-rail')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byKey(const Key('agent-new-session-button')), findsNothing);
      expect(
        tester.getTopLeft(find.byKey(const Key('shell-toggle-left-rail'))),
        toggleBefore,
      );
      expect(find.byKey(const Key('mode-switcher')), findsOneWidget);
      expect(
        find.byKey(const Key('shell-notifications-button')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('shell-search-button')), findsOneWidget);
      await tester.tap(find.byKey(const Key('shell-toggle-left-rail')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byKey(const Key('agent-new-session-button')), findsOneWidget);

      await tester.tap(find.byKey(const Key('shell-search-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(
        find.byKey(const Key('agent-command-palette-dialog')),
        findsOneWidget,
      );
      await tester.tap(find.byIcon(Icons.close).first);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      await tester.tap(find.byKey(const Key('shell-overview-menu-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(find.text('Overview'), findsOneWidget);
      expect(find.byKey(const Key('overview-menu-review')), findsOneWidget);
      expect(find.byKey(const Key('overview-menu-terminal')), findsOneWidget);
      expect(find.byKey(const Key('overview-menu-mcp')), findsOneWidget);
      expect(find.byKey(const Key('overview-menu-runs')), findsOneWidget);
      await tester.tap(find.byKey(const Key('overview-menu-terminal')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      final rightToggleIcon = tester.widget<InspectorIcon>(
        find.descendant(
          of: find.byKey(const Key('shell-toggle-right-rail')),
          matching: find.byType(InspectorIcon),
        ),
      );
      expect(rightToggleIcon.active, isTrue);
      await tester.tap(find.byKey(const Key('shell-toggle-right-rail')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      await tester.tap(find.byKey(const Key('mode-switcher')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      final menuWidth = tester
          .getSize(find.byKey(const Key('mode-switcher-hub')))
          .width;
      expect(menuWidth, lessThanOrEqualTo(260.0));
      await tester.tap(find.byKey(const Key('mode-switcher-hub')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(activeMode.value, DesktopAppMode.hub);
      expect(find.byKey(const Key('hub-composer-input')), findsOneWidget);
      expect(find.byKey(const Key('hub-tab-team')), findsNothing);
      expect(find.byKey(const Key('hub-new-chat-button')), findsOneWidget);

      await tester.tap(find.byKey(const Key('shell-search-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.byKey(const Key('hub-search-dialog')), findsOneWidget);
      await tester.tap(find.byIcon(Icons.close).first);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      await tester.tap(find.byKey(const Key('shell-nav-back')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(activeMode.value, DesktopAppMode.agent);

      await tester.tap(find.byKey(const Key('shell-nav-forward')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(activeMode.value, DesktopAppMode.hub);

      final topBarCenter = tester.getCenter(
        find.byKey(const Key('shell-top-bar')),
      );
      final mouseBack = await tester.startGesture(
        topBarCenter,
        kind: PointerDeviceKind.mouse,
        buttons: kBackMouseButton,
      );
      await mouseBack.up();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(activeMode.value, DesktopAppMode.agent);

      final mouseForward = await tester.startGesture(
        topBarCenter,
        kind: PointerDeviceKind.mouse,
        buttons: kForwardMouseButton,
      );
      await mouseForward.up();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(activeMode.value, DesktopAppMode.hub);

      expect(find.byKey(const Key('open-settings-button')), findsOneWidget);
      await tester.tap(find.byKey(const Key('shell-toggle-left-rail')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byKey(const Key('hub-new-chat-button')), findsNothing);
      expect(find.byKey(const Key('open-settings-button')), findsOneWidget);
      await tester.tap(find.byKey(const Key('shell-toggle-left-rail')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byKey(const Key('hub-new-chat-button')), findsOneWidget);
      expect(find.byKey(const Key('open-settings-button')), findsOneWidget);

      await tester.tap(find.byKey(const Key('open-settings-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      expect(find.byKey(const Key('settings-nav-general')), findsOneWidget);
      expect(find.byKey(const Key('settings-nav-shortcuts')), findsOneWidget);
      final settingsScrollWidget = tester.widget<Scrollable>(
        find
            .ancestor(
              of: find.byKey(const Key('settings-nav-general')),
              matching: find.byType(Scrollable),
            )
            .first,
      );
      final settingsScrollable = find.byWidget(settingsScrollWidget);
      expect(
        find.byKey(const Key('settings-nav-agent-preferences')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('settings-nav-agent-defaults')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('settings-nav-agent-providers')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('settings-nav-hub-defaults')),
        findsOneWidget,
      );
      expect(
        find.byKey(const Key('settings-nav-hub-providers')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('settings-nav-hub-vault')), findsOneWidget);
      expect(
        find.byKey(const Key('settings-nav-studio-defaults')),
        findsOneWidget,
      );
      await tester.scrollUntilVisible(
        find.byKey(const Key('settings-nav-studio-providers')),
        120,
        scrollable: settingsScrollable,
      );
      expect(
        find.byKey(const Key('settings-nav-studio-providers')),
        findsOneWidget,
      );
      await tester.scrollUntilVisible(
        find.byKey(const Key('settings-nav-studio-mcp-vault')),
        120,
        scrollable: settingsScrollable,
      );
      expect(
        find.byKey(const Key('settings-nav-studio-mcp-vault')),
        findsOneWidget,
      );
      await tester.scrollUntilVisible(
        find.byKey(const Key('settings-nav-hf-models')),
        120,
        scrollable: settingsScrollable,
      );
      expect(find.byKey(const Key('settings-nav-hf-models')), findsOneWidget);
      expect(
        find.byKey(const Key('settings-nav-agent-hf-models')),
        findsNothing,
      );
      expect(find.byKey(const Key('settings-nav-hub-hf-models')), findsNothing);
      await tester.scrollUntilVisible(
        find.byKey(const Key('settings-nav-access')),
        120,
        scrollable: settingsScrollable,
      );
      expect(find.byKey(const Key('settings-nav-access')), findsOneWidget);
      await tester.scrollUntilVisible(
        find.byKey(const Key('settings-nav-plugins')),
        120,
        scrollable: settingsScrollable,
      );
      expect(find.byKey(const Key('settings-nav-plugins')), findsOneWidget);
      await tester.scrollUntilVisible(
        find.byKey(const Key('settings-nav-logs')),
        120,
        scrollable: settingsScrollable,
      );
      expect(find.byKey(const Key('settings-nav-logs')), findsOneWidget);
      expect(find.byKey(const Key('settings-theme-light')), findsOneWidget);
      expect(find.byKey(const Key('settings-theme-dark')), findsOneWidget);

      await tester.scrollUntilVisible(
        find.byKey(const Key('settings-nav-shortcuts')),
        -120,
        scrollable: settingsScrollable,
      );
      await tester.tap(find.byKey(const Key('settings-nav-shortcuts')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(find.byKey(const Key('shortcuts-search-input')), findsOneWidget);
      expect(find.text('Go Back'), findsOneWidget);
      expect(find.text('Go Forward'), findsOneWidget);
      await tester.enterText(
        find.byKey(const Key('shortcuts-search-input')),
        'palette',
      );
      await tester.pump();
      expect(
        find.text('Switch task / Command Palette / Search'),
        findsOneWidget,
      );
      expect(find.text('Insert new line'), findsNothing);

      await tester.tap(find.byKey(const Key('close-settings-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));

      api.pendingCount = 2;
      await tester.runAsync(() async {
        await controller.refreshStatus();
      });
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(find.text('2 Attention'), findsOneWidget);
      expect(fakeNotifications.shown, hasLength(1));
      expect(fakeNotifications.shown.first.$1, 'Meerai Hub');
      expect(fakeNotifications.shown.first.$2, contains('2 Hub items'));

      await tester.tap(find.byKey(const Key('shell-notifications-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(
        find.byKey(const Key('shell-notifications-dialog')),
        findsOneWidget,
      );
      expect(find.text('2 Hub items need review'), findsOneWidget);
      await tester.tap(find.byIcon(Icons.close).first);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      attentionNotifier.setWindowFocused(true);
      api.pendingCount = 3;
      await tester.runAsync(() async {
        await controller.refreshStatus();
      });
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(fakeNotifications.shown, hasLength(1));

      await tester.binding.setSurfaceSize(const Size(860, 600));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(tester.takeException(), isNull);

      await tester.tap(find.byKey(const Key('mode-switcher')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      await tester.tap(find.byKey(const Key('mode-switcher-studio')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(activeMode.value, DesktopAppMode.studio);
      expect(find.byKey(const Key('studio-empty-new-project')), findsOneWidget);
      expect(find.byKey(const Key('studio-crosslink-hub')), findsOneWidget);

      await tester.tap(find.byKey(const Key('mode-switcher')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      await tester.tap(find.byKey(const Key('mode-switcher-agent')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'renders workspace immediately while backend is offline and enables send once running',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 780));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory tempDir;
      late DaemonController controller;
      late FakeDaemonApiClient api;
      late FakeDaemonLockReader lockReader;
      final createdAgents = <FakeAgentApiClient>[];

      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_instant_test_');
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config/meerai',
          dataDir: '${tempDir.path}/data/meerai',
        );
        api = FakeDaemonApiClient()..health = null;
        lockReader = FakeDaemonLockReader()..nextLock = null;

        controller = DaemonController(
          paths: paths,
          apiClient: api,
          secretStore: FakeSecretStore(),
          lockReader: lockReader,
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await controller.initialize();
      });

      final requestedTab = ValueNotifier<int>(0);
      final activeMode = ValueNotifier<DesktopAppMode>(DesktopAppMode.agent);

      addTearDown(() async {
        requestedTab.dispose();
        activeMode.dispose();
        await tester.runAsync(() async {
          controller.dispose();
          if (await tempDir.exists()) {
            await tempDir.delete(recursive: true);
          }
        });
      });

      await tester.pumpWidget(
        MeeraiDesktopApp(
          controller: controller,
          requestedTabIndex: requestedTab,
          activeMode: activeMode,
          agentClientFactory: (target) {
            final client = FakeAgentApiClient(target: target);
            createdAgents.add(client);
            return client;
          },
          hubClientFactory: (target) => FakeHubApiClient(target: target),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(find.byKey(const Key('agent-composer-input')), findsOneWidget);
      expect(find.byKey(const Key('agent-new-session-button')), findsOneWidget);
      expect(find.byKey(const Key('mode-switcher')), findsOneWidget);
      expect(find.text('Starting Meerai…'), findsNothing);
      expect(find.text('Starting…'), findsNothing);
      expect(find.text('Connecting…'), findsNothing);
      expect(find.byType(CircularProgressIndicator), findsNothing);
      expect(find.text('Meerai is stopped'), findsNothing);
      expect(find.textContaining('SocketException'), findsNothing);

      expect(controller.isRunning, isFalse);
      final rightToggleOffline = tester.widget<IconButton>(
        find.byKey(const Key('shell-toggle-right-rail')),
      );
      expect(rightToggleOffline.onPressed, isNull);
      expect(find.byKey(const Key('shell-reconnect-button')), findsOneWidget);
      await tester.enterText(
        find.byKey(const Key('agent-composer-input')),
        'Draft while connecting',
      );
      await tester.tap(find.byKey(const Key('agent-send-button')));
      await tester.pump();
      expect(createdAgents.expand((c) => c.promptsSent).toList(), isEmpty);

      api.health = const HealthInfo(
        status: 'ok',
        port: 29910,
        exposure: 'local_only',
        hubEnabled: true,
      );
      lockReader.nextLock = const DaemonLockInfo(
        pid: 4321,
        port: 29910,
        startedAtMs: 1000,
      );
      await tester.runAsync(() async {
        await controller.refreshStatus();
        await Future<void>.delayed(const Duration(milliseconds: 20));
      });
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      expect(controller.isRunning, isTrue);
      final rightToggleOnline = tester.widget<IconButton>(
        find.byKey(const Key('shell-toggle-right-rail')),
      );
      expect(rightToggleOnline.onPressed, isNotNull);
      expect(createdAgents.any((c) => c.target.baseUri.port == 29910), isTrue);
      expect(find.byKey(const Key('shell-reconnect-button')), findsNothing);
      await tester.tap(find.byKey(const Key('agent-send-button')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(createdAgents.expand((c) => c.promptsSent).toList(), [
        'Draft while connecting',
      ]);
      expect(find.textContaining('failed (400)'), findsNothing);
    },
  );

  testWidgets(
    'Open IDE button in top bar disables when none detected and opens when installed',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 780));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory tempDir;
      late DaemonController controller;
      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_shell_ide_');
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config/meerai',
          dataDir: '${tempDir.path}/data/meerai',
        );
        final api = FakeDaemonApiClient()
          ..health = const HealthInfo(
            status: 'ok',
            port: 29911,
            exposure: 'local_only',
            hubEnabled: true,
          )
          ..pendingCount = 0;
        controller = DaemonController(
          paths: paths,
          apiClient: api,
          secretStore: FakeSecretStore(),
          lockReader: FakeDaemonLockReader()
            ..nextLock = const DaemonLockInfo(
              pid: 99,
              port: 29911,
              startedAtMs: 1,
            ),
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await controller.initialize();
      });
      final requestedTab = ValueNotifier<int>(0);
      addTearDown(() async {
        requestedTab.dispose();
        await tester.runAsync(() async {
          controller.dispose();
          if (await tempDir.exists()) {
            await tempDir.delete(recursive: true);
          }
        });
      });

      final emptyLauncher = IdeLauncher(
        initialInstalled: const <InstalledIde>[],
      );
      addTearDown(emptyLauncher.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: MeeraiShell(
            controller: controller,
            requestedTabIndex: requestedTab,
            ideLauncher: emptyLauncher,
            agentClientFactory: (t) => FakeAgentApiClient(target: t),
            hubClientFactory: (t) => FakeHubApiClient(target: t),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      expect(find.byKey(const Key('shell-open-ide-button')), findsOneWidget);
      final disabledSemantics = tester.widget<Semantics>(
        find
            .ancestor(
              of: find.byKey(const Key('shell-open-ide-button')),
              matching: find.byType(Semantics),
            )
            .first,
      );
      expect(disabledSemantics.properties.enabled, isFalse);

      final launched = <(String, List<String>)>[];
      final singleLauncher = IdeLauncher(
        initialInstalled: const <InstalledIde>[
          InstalledIde(
            kind: IdeKind.vscode,
            label: 'VS Code',
            executable: '/usr/bin/code',
            supportsGotoLine: true,
          ),
        ],
        runner: (exe, args) async {
          launched.add((exe, args));
          return true;
        },
      );
      addTearDown(singleLauncher.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: MeeraiShell(
            controller: controller,
            requestedTabIndex: requestedTab,
            ideLauncher: singleLauncher,
            agentClientFactory: (t) => FakeAgentApiClient(target: t),
            hubClientFactory: (t) => FakeHubApiClient(target: t),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));

      await tester.tap(find.byKey(const Key('shell-open-ide-button')));
      await tester.pump();
      expect(launched, hasLength(1));
      expect(launched.first.$1, '/usr/bin/code');
    },
  );

  testWidgets(
    'MeeraiShell preserves independent drafts across Agent, Hub, and Studio modes',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1200, 780));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final draftStore = ComposerDraftStore();
      late Directory tempDir;
      late DaemonController controller;
      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_shell_draft_');
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config/meerai',
          dataDir: '${tempDir.path}/data/meerai',
        );
        final api = FakeDaemonApiClient()
          ..health = const HealthInfo(
            status: 'ok',
            port: 29912,
            exposure: 'local_only',
            hubEnabled: true,
          )
          ..pendingCount = 0;
        controller = DaemonController(
          paths: paths,
          apiClient: api,
          secretStore: FakeSecretStore(),
          lockReader: FakeDaemonLockReader()
            ..nextLock = const DaemonLockInfo(
              pid: 100,
              port: 29912,
              startedAtMs: 1,
            ),
          processStarter: FakeProcessStarter(),
          binaryResolver: () async => '/usr/local/bin/meerai',
          healthPollInterval: const Duration(milliseconds: 5),
        );
        await controller.initialize();
      });
      final requestedTab = ValueNotifier<int>(0);
      final activeMode = ValueNotifier<DesktopAppMode>(DesktopAppMode.agent);
      addTearDown(() async {
        requestedTab.dispose();
        activeMode.dispose();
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
          home: MeeraiShell(
            controller: controller,
            requestedTabIndex: requestedTab,
            activeMode: activeMode,
            draftStore: draftStore,
            agentClientFactory: (t) => FakeAgentApiClient(target: t),
            hubClientFactory: (t) => FakeHubApiClient(target: t)
              ..workspaces.add(
                const HubWorkspace(
                  workspace: '/repo/hub-demo',
                  name: 'Hub Demo',
                  state: 'active',
                ),
              )
              ..agents.add(
                const HubAgent(
                  id: 'orch-shell',
                  name: 'Assistant',
                  workspace: '/repo/hub-demo',
                  role: 'orchestrator',
                  state: 'active',
                  lifecycle: 'persistent',
                ),
              )
              ..threads.add(
                const HubThreadSummary(
                  sessionId: 'hub-shell-t1',
                  agentId: 'orch-shell',
                  title: 'Shell Thread',
                  updatedAtMs: 100,
                ),
              ),
          ),
        ),
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      await tester.enterText(
        find.byKey(const Key('agent-composer-input')),
        'agent mode draft',
      );
      await tester.pump();

      activeMode.value = DesktopAppMode.hub;
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      await tester.enterText(
        find.byKey(const Key('hub-composer-input')),
        'hub mode draft',
      );
      await tester.pump();

      activeMode.value = DesktopAppMode.studio;
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));

      activeMode.value = DesktopAppMode.agent;
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('agent-composer-input')))
            .controller
            ?.text,
        'agent mode draft',
      );

      activeMode.value = DesktopAppMode.hub;
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 150));
      expect(
        tester
            .widget<TextField>(find.byKey(const Key('hub-composer-input')))
            .controller
            ?.text,
        'hub mode draft',
      );
    },
  );

  testWidgets(
    'notifications dialog updates live and shows concrete review item summaries',
    (tester) async {
      late Directory tempDir;
      late DaemonController controller;
      late FakeDaemonApiClient api;

      await tester.runAsync(() async {
        tempDir = await Directory.systemTemp.createTemp('meerai_notif_test_');
        final paths = MeeraiPaths(
          configDir: '${tempDir.path}/config/meerai',
          dataDir: '${tempDir.path}/data/meerai',
        );
        api = FakeDaemonApiClient()
          ..health = const HealthInfo(
            status: 'ok',
            port: 28860,
            exposure: 'local_only',
            hubEnabled: true,
          )
          ..pendingCount = 1;

        controller = DaemonController(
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
        await controller.initialize();
      });

      final chrome = ShellChromeState();
      chrome.updateStudioRuntimeState(
        needsReviewCount: 1,
        needsReview: const StudioNeedsReviewInfo(
          changeRequests: [
            StudioNeedsReviewChangeRequestInfo(
              id: 'cr-1',
              issueKey: 'PRJ-7',
              title: 'Fix lighting pass',
            ),
          ],
        ),
      );
      chrome.updateHub(
        workspacePath: '/tmp/ws',
        activeAgentName: 'Helper',
        activeRunState: 'parked',
        attentionCount: 1,
        inboxItems: const [
          HubInboxItem(
            kind: 'approval',
            sessionId: 'ses-1',
            requestId: 'req-1',
            agentId: 'agent-1',
            agentName: 'Helper',
            workspace: '/tmp/ws',
            title: 'Run tests',
          ),
        ],
        metrics: const AgentTurnMetrics(),
        context: null,
        isRunning: false,
      );

      addTearDown(() async {
        chrome.dispose();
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
            body: NotificationsCenterDialog(
              chrome: chrome,
              daemonController: controller,
              onOpenAgent: () {},
              onOpenStudioReview: () {},
              onOpenHubAttention: () {},
              onOpenHubNotification: (_) {},
            ),
          ),
        ),
      );
      await tester.pump();

      expect(find.text('PRJ-7 · Fix lighting pass'), findsOneWidget);
      expect(find.text('Helper · Run tests'), findsOneWidget);

      final stalePoll = controller.refreshStatus();
      controller.syncHubPendingCount(0);
      await tester.runAsync(() => stalePoll);
      chrome.updateStudioRuntimeState(
        needsReviewCount: 0,
        clearNeedsReview: true,
      );
      await tester.pump();

      expect(controller.pendingHubCount, 0);
      expect(find.text('All caught up'), findsOneWidget);
      expect(find.text('PRJ-7 · Fix lighting pass'), findsNothing);
      expect(find.text('Helper · Run tests'), findsNothing);
    },
  );

  test(
    'AttentionNotifier notifies Agent, Hub, and Studio independently when unfocused',
    () {
      final service = _FakeNotificationService();
      final opened = <DesktopAppMode>[];
      final notifier = AttentionNotifier(
        service: service,
        onOpenMode: opened.add,
        initiallyFocused: false,
      );

      notifier.updateModePending(
        DesktopAppMode.agent,
        1,
        detail: 'Approve: shell-run',
      );
      notifier.updateModePending(
        DesktopAppMode.studio,
        1,
        detail: 'PRJ-7 · Fix lighting pass',
      );
      notifier.updatePendingCount(2);
      notifier.updateModePending(DesktopAppMode.studio, 1);

      expect(service.shown, [
        ('Meerai Agent', 'Approve: shell-run'),
        ('Meerai Studio', 'PRJ-7 · Fix lighting pass'),
        ('Meerai Hub', '2 Hub items need your attention.'),
      ]);

      for (final tap in service.taps) {
        tap?.call();
      }
      expect(opened, [
        DesktopAppMode.agent,
        DesktopAppMode.studio,
        DesktopAppMode.hub,
      ]);

      notifier.setWindowFocused(true);
      notifier.updateModePending(DesktopAppMode.studio, 2);
      expect(service.shown, hasLength(3));
    },
  );
}
