import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/shell/shell_chrome_state.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('ShellChromeState skips notifications for identical agent snapshots', () {
    final chrome = ShellChromeState();
    addTearDown(chrome.dispose);
    var notifyCount = 0;
    chrome.addListener(() => notifyCount++);

    const session = AgentSessionSummary(
      id: 'ses-1',
      title: 'Fix bug',
      cwd: '/tmp/repo',
      status: 'running',
    );

    chrome.updateAgent(
      sessions: const [session],
      activeSession: session,
      metrics: const AgentTurnMetrics(),
      context: null,
      hostInfo: null,
      queuedCount: 0,
      workspaceRoot: '/tmp/repo',
    );
    expect(notifyCount, 1);

    chrome.updateAgent(
      sessions: const [session],
      activeSession: session,
      metrics: const AgentTurnMetrics(),
      context: null,
      hostInfo: null,
      queuedCount: 0,
      workspaceRoot: '/tmp/repo',
    );
    expect(notifyCount, 1);

    chrome.updateAgent(
      sessions: const [session],
      activeSession: session,
      metrics: const AgentTurnMetrics(),
      context: null,
      hostInfo: null,
      queuedCount: 1,
      workspaceRoot: '/tmp/repo',
    );
    expect(notifyCount, 2);
  });

  test('ShellChromeState rail layout clamps and toggles consistently across modes', () {
    final chrome = ShellChromeState();
    addTearDown(chrome.dispose);

    for (final mode in DesktopAppMode.values) {
      expect(chrome.railLayoutFor(mode).leftOpen, isTrue);
      expect(chrome.railLayoutFor(mode).rightOpen, isFalse);

      chrome.toggleLeftRailFor(mode);
      chrome.toggleRightRailFor(mode, open: true);
      chrome.setLeftWidthFor(mode, 10);
      chrome.setRightWidthFor(mode, 9999);

      final layout = chrome.railLayoutFor(mode);
      expect(layout.leftOpen, isFalse);
      expect(layout.rightOpen, isTrue);
      expect(layout.leftWidth, 200.0);
      expect(layout.rightWidth, 1400.0);
    }
  });
}
