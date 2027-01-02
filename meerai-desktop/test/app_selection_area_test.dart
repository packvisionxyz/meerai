import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/ui/widgets/app_selection_area.dart';
import 'package:meerai_desktop/ui/widgets/app_toast.dart';
import 'package:meerai_desktop/ui/widgets/chat_scroll.dart';

void main() {
  testWidgets(
    'AppSelectionArea handles context menu, kept-alive scrolling, and offscreen WidgetSpan rebuilds',
    (tester) async {
      final toasts = AppToastController();
      addTearDown(toasts.dispose);
      await tester.pumpWidget(
        MaterialApp(
          builder: (context, child) => AppToastHost(
            controller: toasts,
            child: child ?? const SizedBox.shrink(),
          ),
          home: const Scaffold(
            body: AppSelectionArea(child: Text('Selectable line')),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        tester
            .widget<SelectionArea>(find.byType(SelectionArea))
            .contextMenuBuilder,
        isNotNull,
      );
      await tester.tap(
        find.text('Selectable line'),
        buttons: kSecondaryMouseButton,
      );
      await tester.pump();
      expect(tester.takeException(), isNull);

      final scrollCtrl = ScrollController();
      addTearDown(scrollCtrl.dispose);
      var tickerEnabled = true;
      Widget buildScrollApp() {
        return MaterialApp(
          home: Scaffold(
            body: Offstage(
              offstage: false,
              child: TickerMode(
                enabled: tickerEnabled,
                child: ChatScrollView(
                  scrollController: scrollCtrl,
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

      await tester.pumpWidget(buildScrollApp());
      await tester.pumpAndSettle();
      final lastText = find.text('Message body number 79 with selectable text');
      final gesture = await tester.startGesture(
        tester.getCenter(lastText.last),
      );
      await tester.pump(const Duration(milliseconds: 50));
      await gesture.moveBy(const Offset(20, -40));
      await tester.pump(const Duration(milliseconds: 50));
      final top = scrollCtrl.position.maxScrollExtent;
      for (var step = 1; step <= 20; step++) {
        scrollCtrl.jumpTo(top - step * 150);
        await tester.pump(const Duration(milliseconds: 16));
      }
      for (var i = 0; i < 4; i++) {
        tickerEnabled = false;
        await tester.pumpWidget(buildScrollApp());
        await tester.pump(const Duration(milliseconds: 16));
        tickerEnabled = true;
        await tester.pumpWidget(buildScrollApp());
        await tester.pump(const Duration(milliseconds: 16));
      }
      await gesture.up();
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      final spanCtrl = ScrollController();
      addTearDown(spanCtrl.dispose);
      final revision = ValueNotifier<int>(0);
      addTearDown(revision.dispose);
      var spanTicker = true;
      var textScale = 1.0;
      Widget buildSpanApp() {
        return MaterialApp(
          home: Scaffold(
            body: MediaQuery(
              data: MediaQueryData(textScaler: TextScaler.linear(textScale)),
              child: TickerMode(
                enabled: spanTicker,
                child: ChatScrollView(
                  scrollController: spanCtrl,
                  restoreKey: 'widgetspan-keepalive-repro',
                  itemCount: 80,
                  itemBuilder: (context, index) => ValueListenableBuilder<int>(
                    valueListenable: revision,
                    builder: (context, rev, _) => Padding(
                      padding: const EdgeInsets.symmetric(vertical: 20),
                      child: AppSelectionArea(
                        child: Text.rich(
                          TextSpan(
                            children: [
                              TextSpan(text: 'Row $index rev $rev '),
                              WidgetSpan(
                                alignment: PlaceholderAlignment.baseline,
                                baseline: TextBaseline.alphabetic,
                                child: Text('pill_${index}_$rev'),
                              ),
                              TextSpan(text: ' trailing $rev'),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
      }

      await tester.pumpWidget(buildSpanApp());
      await tester.pumpAndSettle();
      spanCtrl.jumpTo(spanCtrl.position.maxScrollExtent);
      await tester.pumpAndSettle();
      revision.value = 1;
      textScale = 1.25;
      spanTicker = false;
      await tester.pumpWidget(buildSpanApp());
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 16));
      revision.value = 2;
      spanTicker = true;
      await tester.pumpWidget(buildSpanApp());
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 16));
      spanCtrl.jumpTo(0);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      revision.value = 3;
      spanCtrl.jumpTo(spanCtrl.position.maxScrollExtent);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      revision.value = 4;
      spanCtrl.jumpTo(0);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      final firstText = find.textContaining('Row 0 rev 4');
      expect(firstText, findsOneWidget);
      final spanGesture = await tester.startGesture(
        tester.getCenter(firstText),
      );
      await tester.pump(const Duration(milliseconds: 50));
      await spanGesture.moveBy(const Offset(40, 0));
      await tester.pump(const Duration(milliseconds: 50));
      await spanGesture.up();
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
    },
  );
}
