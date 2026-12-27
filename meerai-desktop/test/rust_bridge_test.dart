import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/bridge/rust_bridge.dart';

void main() {
  test('loads real native Rust bridge and exercises markdown, highlighting, commands, and protocol validation', () {
    final bridge = MeeraiRustBridge.open();
    expect(
      bridge.isNativeLoaded,
      isTrue,
      reason:
          'MEERAI_BRIDGE_LIB or built libmeerai_desktop_bridge must be present',
    );

    final md = bridge.renderMarkdownTree('# Title\n\n- item one\n');
    expect(md.toString(), contains('Title'));
    expect(md.toString(), contains('item one'));

    final highlighted = bridge.highlightCode('rust', 'fn main() {}\n');
    expect(highlighted.toString(), contains('fn'));

    final commands = bridge.listCommands();
    expect(commands, isNotEmpty);
    expect(commands.any((c) => c['name'] == '/help'), isTrue);

    final parsed = bridge.parseSlashCommand('/help');
    expect(parsed, isNotNull);
    expect(parsed.toString(), contains('help'));

    final completions = bridge.completeCommand('/he');
    expect(completions, isNotEmpty);
    expect(completions.toString(), contains('help'));

    final health = bridge.validateProtocolJson(
      'health',
      '{"status":"ok","exposure":"local_only","port":28860,"hubEnabled":true}',
    );
    expect(health['status'], 'ok');
    expect(health['port'], 28860);

    final workerTypes = bridge.validateProtocolJson(
      'hub_worker_types',
      '{"worker_types":[]}',
    );
    expect(workerTypes['worker_types'], isEmpty);

    expect(
      () => bridge.validateProtocolJson('health', '{"invalid":true}'),
      throwsA(isA<BridgeException>()),
    );
    expect(
      () => bridge.validateProtocolJson('unknown_kind', '{}'),
      throwsA(isA<BridgeException>()),
    );
  });
}
