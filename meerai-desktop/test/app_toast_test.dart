import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/widgets/app_toast.dart';

void main() {
  testWidgets(
    'AppToastHost stacks, caps, dedupes, pauses on hover, invokes actions, and leaves background clickable',
    (tester) async {
      final controller = AppToastController();
      addTearDown(controller.dispose);

      var backgroundTaps = 0;
      var actionCalls = 0;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          builder: (context, child) => AppToastHost(
            controller: controller,
            child: child ?? const SizedBox.shrink(),
          ),
          home: Scaffold(
            body: Align(
              alignment: Alignment.topLeft,
              child: TextButton(
                key: const Key('bg-button'),
                onPressed: () => backgroundTaps += 1,
                child: const Text('Background'),
              ),
            ),
          ),
        ),
      );

      for (var i = 1; i <= 6; i++) {
        controller.show(
          message: 'Toast $i',
          tone: AppTone.info,
          duration: const Duration(seconds: 10),
        );
      }
      await tester.pump();

      expect(controller.items.length, AppToastController.maxVisible);
      expect(find.text('Toast 1'), findsNothing);
      for (var i = 2; i <= 6; i++) {
        expect(find.text('Toast $i'), findsOneWidget);
      }

      await tester.tap(find.byKey(const Key('bg-button')));
      await tester.pump();
      expect(backgroundTaps, 1);

      controller.clear();
      await tester.pump();

      controller.show(
        message: 'Initial warning',
        tone: AppTone.warning,
        dedupeKey: 'mcp:docs',
        duration: const Duration(seconds: 4),
      );
      controller.show(
        message: 'Updated warning',
        tone: AppTone.warning,
        dedupeKey: 'mcp:docs',
        duration: const Duration(seconds: 4),
        actionLabel: 'Reauthorize',
        onAction: () => actionCalls += 1,
      );
      await tester.pump();

      expect(controller.items.length, 1);
      expect(find.text('Initial warning'), findsNothing);
      expect(find.text('Updated warning'), findsOneWidget);

      final gesture = await tester.createGesture(
        kind: PointerDeviceKind.mouse,
      );
      await gesture.addPointer(location: Offset.zero);
      addTearDown(gesture.removePointer);

      await gesture.moveTo(tester.getCenter(find.text('Updated warning')));
      await tester.pump(const Duration(seconds: 5));
      expect(find.text('Updated warning'), findsOneWidget);

      await gesture.moveTo(tester.getCenter(find.byTooltip('Dismiss')));
      await tester.pump(const Duration(seconds: 1));
      expect(tester.takeException(), isNull);
      expect(find.text('Updated warning'), findsOneWidget);

      await gesture.moveTo(Offset.zero);
      await tester.pump(const Duration(seconds: 5));
      expect(find.text('Updated warning'), findsNothing);

      controller.show(
        message: 'Needs auth',
        tone: AppTone.warning,
        duration: const Duration(seconds: 10),
        actionLabel: 'Reauthorize',
        onAction: () => actionCalls += 1,
      );
      await tester.pump();

      await tester.tap(find.text('Reauthorize'));
      await tester.pump();
      expect(actionCalls, 1);
      expect(find.text('Needs auth'), findsNothing);
    },
  );
}
