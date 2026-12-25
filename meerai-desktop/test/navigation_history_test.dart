import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/shell/navigation_history.dart';
import 'package:meerai_desktop/shell/shell_chrome_state.dart';
import 'package:meerai_desktop/shell/shell_shortcuts.dart';

void main() {
  test('ShellNavigationHistory records, deduplicates, and navigates', () {
    final history = ShellNavigationHistory();
    expect(history.canGoBack, isFalse);
    expect(history.canGoForward, isFalse);
    expect(history.current, isNull);

    const a1 = ShellNavEntry(mode: DesktopAppMode.agent, agentSessionId: 's1');
    const a2 = ShellNavEntry(mode: DesktopAppMode.agent, agentSessionId: 's2');
    const h1 = ShellNavEntry(
      mode: DesktopAppMode.hub,
      hubWorkspace: '/repo/a',
      hubAgentId: 'orch',
      hubSessionId: 'hs1',
    );

    history.record(a1);
    history.record(a1);
    expect(history.length, 1);
    expect(history.canGoBack, isFalse);

    history.record(a2);
    history.record(h1);
    expect(history.length, 3);
    expect(history.canGoBack, isTrue);
    expect(history.canGoForward, isFalse);

    expect(history.stepBack(), a2);
    expect(history.canGoBack, isTrue);
    expect(history.canGoForward, isTrue);

    expect(history.stepBack(), a1);
    expect(history.canGoBack, isFalse);
    expect(history.stepForward(), a2);

    const a3 = ShellNavEntry(mode: DesktopAppMode.agent, agentSessionId: 's3');
    history.record(a3);
    expect(history.canGoForward, isFalse);
    expect(history.length, 3);
    expect(history.current, a3);
  });

  test('ShellNavigationHistory coalesces bootstrap states', () {
    final history = ShellNavigationHistory();

    history.record(const ShellNavEntry(mode: DesktopAppMode.agent));
    history.record(
      const ShellNavEntry(mode: DesktopAppMode.agent, agentSessionId: 's1'),
    );
    expect(history.length, 1);
    expect(history.current?.agentSessionId, 's1');

    history.record(const ShellNavEntry(mode: DesktopAppMode.hub));
    history.record(
      const ShellNavEntry(
        mode: DesktopAppMode.hub,
        hubWorkspace: '/repo/a',
      ),
    );
    history.record(
      const ShellNavEntry(
        mode: DesktopAppMode.hub,
        hubWorkspace: '/repo/a',
        hubSessionId: 'hs1',
      ),
    );
    expect(history.length, 2);
    expect(history.current?.hubWorkspace, '/repo/a');
    expect(history.current?.hubSessionId, 'hs1');

    history.record(const ShellNavEntry(mode: DesktopAppMode.studio));
    history.record(
      const ShellNavEntry(
        mode: DesktopAppMode.studio,
        studioProjectId: 'stu_1',
        studioTab: 'overview',
      ),
    );
    expect(history.length, 3);
    expect(history.current?.studioProjectId, 'stu_1');
    expect(history.current?.studioTab, 'overview');
  });

  test('ShellNavigationHistory suppresses record while restoring and caps size',
      () async {
    final history = ShellNavigationHistory();
    history.record(
      const ShellNavEntry(mode: DesktopAppMode.agent, agentSessionId: 's0'),
    );

    await history.runRestoring(() async {
      history.record(
        const ShellNavEntry(mode: DesktopAppMode.agent, agentSessionId: 'tmp'),
      );
    });
    expect(history.length, 1);

    for (var i = 1; i <= 60; i++) {
      history.record(
        ShellNavEntry(mode: DesktopAppMode.agent, agentSessionId: 's$i'),
      );
    }
    expect(history.length, ShellNavigationHistory.maxEntries);
    expect(history.current?.agentSessionId, 's60');
  });

  testWidgets('ShellShortcutsHost handles mouse back and forward clicks', (
    tester,
  ) async {
    final chrome = ShellChromeState();
    addTearDown(chrome.dispose);
    var backCount = 0;
    var forwardCount = 0;
    final focusNode = FocusNode();
    addTearDown(focusNode.dispose);

    await tester.pumpWidget(
      MaterialApp(
        home: ShellShortcutsHost(
          mode: DesktopAppMode.agent,
          ready: true,
          chrome: chrome,
          onSetMode: (_) {},
          onToggleLeftSidebar: (_) {},
          onToggleRightPane: (_) {},
          onGoBack: () => backCount++,
          onGoForward: () => forwardCount++,
          onOpenGlobalSearch: (_) {},
          onOpenSettings: () {},
          onOpenAgentVault: () {},
          onOpenHubProviders: () {},
          onOpenHubEnvVault: () {},
          onOpenHubAttention: () {},
          onOpenStudioProviders: () {},
          onOpenStudioMcpVault: () {},
          onOpenHelp: () {},
          child: Scaffold(
            body: Center(
              child: Focus(
                focusNode: focusNode,
                child: const SizedBox(
                  key: Key('shell-content'),
                  width: 200,
                  height: 200,
                ),
              ),
            ),
          ),
        ),
      ),
    );

    final center = tester.getCenter(find.byKey(const Key('shell-content')));

    final backClick = await tester.startGesture(
      center,
      kind: PointerDeviceKind.mouse,
      buttons: kBackMouseButton,
    );
    await backClick.up();
    await tester.pump();
    expect(backCount, 1);
    expect(forwardCount, 0);

    final forwardClick = await tester.startGesture(
      center,
      kind: PointerDeviceKind.mouse,
      buttons: kForwardMouseButton,
    );
    await forwardClick.up();
    await tester.pump();
    expect(backCount, 1);
    expect(forwardCount, 1);

    for (final button in [
      kPrimaryMouseButton,
      kSecondaryMouseButton,
      kMiddleMouseButton,
    ]) {
      final click = await tester.startGesture(
        center,
        kind: PointerDeviceKind.mouse,
        buttons: button,
      );
      await click.up();
      await tester.pump();
    }
    expect(backCount, 1);
    expect(forwardCount, 1);

    focusNode.requestFocus();
    await tester.pump();
    await tester.sendKeyEvent(
      LogicalKeyboardKey.browserBack,
      platform: 'windows',
    );
    await tester.pump();
    expect(backCount, 2);
    expect(forwardCount, 1);

    await tester.sendKeyEvent(
      LogicalKeyboardKey.browserForward,
      platform: 'windows',
    );
    await tester.pump();
    expect(backCount, 2);
    expect(forwardCount, 2);
  });

  testWidgets(
    'ShellShortcutsHost ignores mouse back click while a modal dialog is open',
    (tester) async {
      final chrome = ShellChromeState();
      addTearDown(chrome.dispose);
      var backCount = 0;

      await tester.pumpWidget(
        MaterialApp(
          home: ShellShortcutsHost(
            mode: DesktopAppMode.agent,
            ready: true,
            chrome: chrome,
            onSetMode: (_) {},
            onToggleLeftSidebar: (_) {},
            onToggleRightPane: (_) {},
            onGoBack: () => backCount++,
            onGoForward: () {},
            onOpenGlobalSearch: (_) {},
            onOpenSettings: () {},
            onOpenAgentVault: () {},
            onOpenHubProviders: () {},
            onOpenHubEnvVault: () {},
            onOpenHubAttention: () {},
            onOpenStudioProviders: () {},
            onOpenStudioMcpVault: () {},
            onOpenHelp: () {},
            child: Scaffold(
              body: Builder(
                builder: (context) => Center(
                  child: TextButton(
                    key: const Key('open-modal'),
                    onPressed: () {
                      showDialog<void>(
                        context: context,
                        builder: (_) => const AlertDialog(
                          title: Text('Modal'),
                        ),
                      );
                    },
                    child: const Text('Open'),
                  ),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.byKey(const Key('open-modal')));
      await tester.pumpAndSettle();

      final backClick = await tester.startGesture(
        const Offset(100, 100),
        kind: PointerDeviceKind.mouse,
        buttons: kBackMouseButton,
      );
      await backClick.up();
      await tester.pump();
      expect(backCount, 0);
    },
  );
}
