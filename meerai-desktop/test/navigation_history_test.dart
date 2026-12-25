import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/shell/navigation_history.dart';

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
}
