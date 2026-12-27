import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/ui/widgets/chat_scroll.dart';

void main() {
  testWidgets('selection survives kept-alive scrolling and ticker toggles', (
    tester,
  ) async {
    final controller = ScrollController();
    addTearDown(controller.dispose);
    var tickerEnabled = true;

    Widget buildApp() {
      return MaterialApp(
        home: Scaffold(
          body: Offstage(
            offstage: false,
            child: TickerMode(
              enabled: tickerEnabled,
              child: ChatScrollView(
                scrollController: controller,
                restoreKey: 'selection-repro',
                itemCount: 80,
                itemBuilder: (context, index) => Padding(
                  padding: const EdgeInsets.symmetric(vertical: 12),
                  child: Text(
                    'Message body number $index with selectable text',
                  ),
                ),
              ),
            ),
          ),
        ),
      );
    }

    await tester.pumpWidget(buildApp());
    await tester.pumpAndSettle();

    final lastText = find.text('Message body number 79 with selectable text');
    final gesture = await tester.startGesture(tester.getCenter(lastText.last));
    await tester.pump(const Duration(milliseconds: 50));
    await gesture.moveBy(const Offset(20, -40));
    await tester.pump(const Duration(milliseconds: 50));

    final top = controller.position.maxScrollExtent;
    for (var step = 1; step <= 20; step++) {
      controller.jumpTo(top - step * 150);
      await tester.pump(const Duration(milliseconds: 16));
    }

    for (var i = 0; i < 4; i++) {
      tickerEnabled = false;
      await tester.pumpWidget(buildApp());
      await tester.pump(const Duration(milliseconds: 16));
      tickerEnabled = true;
      await tester.pumpWidget(buildApp());
      await tester.pump(const Duration(milliseconds: 16));
    }

    await gesture.up();
    await tester.pumpAndSettle();

    expect(tester.takeException(), isNull);
  });
}
