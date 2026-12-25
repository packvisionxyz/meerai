import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/format/relative_time.dart';
import 'package:meerai_desktop/ui/widgets/app_divider.dart';
import 'package:meerai_desktop/ui/widgets/merge_context_dialog.dart';
import 'package:meerai_desktop/ui/widgets/path_picker_dialog.dart';
import 'package:meerai_desktop/ui/widgets/starter_prompts.dart';
import 'package:meerai_desktop/ui/widgets/tap_surface.dart';

Widget _host(Widget child) {
  return MaterialApp(
    theme: buildAppTheme(Brightness.dark),
    home: Scaffold(body: child),
  );
}

void main() {
  test('formatRelativeTime buckets durations', () {
    final now = DateTime(2026, 6, 15, 12, 0);
    int ago(Duration d) => now.subtract(d).millisecondsSinceEpoch;

    expect(formatRelativeTime(0, now: now), '');
    expect(
      formatRelativeTime(ago(const Duration(seconds: 30)), now: now),
      'now',
    );
    expect(
      formatRelativeTime(ago(const Duration(minutes: 5)), now: now),
      '5m',
    );
    expect(
      formatRelativeTime(ago(const Duration(hours: 3)), now: now),
      '3h',
    );
    expect(
      formatRelativeTime(ago(const Duration(days: 4)), now: now),
      '4d',
    );
    expect(
      formatRelativeTime(ago(const Duration(days: 65)), now: now),
      '2mo',
    );
  });

  testWidgets(
    'AppDivider and AppVerticalDivider use the hairline token',
    (tester) async {
      await tester.pumpWidget(
        _host(
          const Column(
            children: [
              AppDivider(),
              SizedBox(height: 100, child: AppVerticalDivider()),
            ],
          ),
        ),
      );
      await tester.pump();

      final hairline = AppColors.dark.hairline;
      final divider = tester.widget<Divider>(find.byType(Divider));
      final vertical = tester.widget<VerticalDivider>(
        find.byType(VerticalDivider),
      );
      expect(divider.color, hairline);
      expect(divider.height, 1.0);
      expect(vertical.color, hairline);
      expect(vertical.width, 1.0);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('TapSurface fires on tap and on Enter key', (tester) async {
    var taps = 0;
    await tester.pumpWidget(
      _host(
        Center(
          child: TapSurface(
            tooltip: 'Act',
            semanticLabel: 'Act',
            onTap: () => taps++,
            child: const SizedBox(width: 80, height: 30, child: Text('Act')),
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.tap(find.text('Act'));
    await tester.pump();
    expect(taps, 1);

    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(taps, 2);
    expect(tester.takeException(), isNull);
  });

  testWidgets('TapSurface ignores taps when disabled', (tester) async {
    var taps = 0;
    await tester.pumpWidget(
      _host(
        Center(
          child: TapSurface(
            onTap: null,
            child: const SizedBox(width: 80, height: 30, child: Text('Idle')),
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.tap(find.text('Idle'));
    await tester.pump();
    expect(taps, 0);
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'StarterPromptList shows every prompt and reports the choice',
    (tester) async {
      StarterPrompt? picked;
      await tester.pumpWidget(
        _host(
          Center(
            child: StarterPromptList(
              prompts: const [
                StarterPrompt(
                  icon: Icons.search,
                  title: 'Explore this repository',
                  prompt: 'Summarize the architecture.',
                ),
                StarterPrompt(
                  icon: Icons.rate_review_outlined,
                  title: 'Review recent changes',
                  prompt: 'Inspect git status and diff.',
                ),
              ],
              onSelected: (prompt) => picked = prompt,
            ),
          ),
        ),
      );
      await tester.pump();

      expect(find.text('Explore this repository'), findsOneWidget);
      expect(find.text('Review recent changes'), findsOneWidget);

      await tester.tap(find.text('Review recent changes'));
      await tester.pump();
      expect(picked?.prompt, 'Inspect git status and diff.');
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('StarterPromptList fits a narrow phone-width pane', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(320, 420));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    await tester.pumpWidget(
      _host(
        StarterPromptList(
          prompts: const [
            StarterPrompt(
              icon: Icons.map_outlined,
              title: 'A very long starter prompt title that must ellipsize',
              prompt: 'Do the thing.',
            ),
          ],
          onSelected: (_) {},
        ),
      ),
    );
    await tester.pump();

    expect(find.byIcon(Icons.north_east), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('showPathPickerDialog returns the typed path', (
    tester,
  ) async {
    String? result;
    await tester.pumpWidget(
      _host(
        Builder(
          builder: (context) => Center(
            child: TextButton(
              onPressed: () async {
                result = await showPathPickerDialog(
                  context,
                  title: 'Open Workspace Folder',
                  confirmLabel: 'Open',
                  hintText: '/path/to/repository',
                  inputKey: const Key('test-path-input'),
                  confirmKey: const Key('test-path-confirm'),
                );
              },
              child: const Text('Open dialog'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('Open dialog'));
    await tester.pumpAndSettle();

    await tester.enterText(
      find.byKey(const Key('test-path-input')),
      '  /tmp/repo  ',
    );
    await tester.tap(find.byKey(const Key('test-path-confirm')));
    await tester.pumpAndSettle();

    expect(result, '/tmp/repo');
    expect(tester.takeException(), isNull);
  });

  testWidgets('showPathPickerDialog ignores an empty path', (
    tester,
  ) async {
    String? result;
    await tester.pumpWidget(
      _host(
        Builder(
          builder: (context) => Center(
            child: TextButton(
              onPressed: () async {
                result = await showPathPickerDialog(
                  context,
                  title: 'Add Existing Folder',
                  confirmLabel: 'Add',
                  hintText: '/path/to/folder',
                  inputKey: const Key('test-path-input'),
                  confirmKey: const Key('test-path-confirm'),
                );
              },
              child: const Text('Open dialog'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('Open dialog'));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('path-picker-browse')), findsOneWidget);
    await tester.tap(find.byKey(const Key('test-path-confirm')));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('test-path-confirm')), findsOneWidget);
    expect(result, isNull);
  });

  testWidgets('showPathPickerDialog populates path when browse returns folder', (
    tester,
  ) async {
    String? result;
    await tester.pumpWidget(
      _host(
        Builder(
          builder: (context) => Center(
            child: TextButton(
              onPressed: () async {
                result = await showPathPickerDialog(
                  context,
                  title: 'Add Existing Folder',
                  confirmLabel: 'Add',
                  hintText: '/path/to/folder',
                  inputKey: const Key('test-path-input-2'),
                  confirmKey: const Key('test-path-confirm-2'),
                  pickDirectory: ({initialDirectory}) async => '/tmp/demo-dir',
                );
              },
              child: const Text('Open picker'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('Open picker'));
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('path-picker-browse')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('test-path-confirm-2')));
    await tester.pumpAndSettle();

    expect(result, '/tmp/demo-dir');
  });

  testWidgets('showMergeContextDialog returns the chosen target', (
    tester,
  ) async {
    MergeContextChoice? choice;
    await tester.pumpWidget(
      _host(
        Builder(
          builder: (context) => Center(
            child: TextButton(
              onPressed: () async {
                choice = await showMergeContextDialog(
                  context,
                  targets: const [
                    MergeContextTarget(id: 'a', label: 'First task'),
                    MergeContextTarget(id: 'b', label: 'Second task'),
                  ],
                  targetLabel: 'Target task',
                  description: 'Send a concise handoff summary.',
                  confirmKey: const Key('test-merge-confirm'),
                );
              },
              child: const Text('Open merge'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('Open merge'));
    await tester.pumpAndSettle();

    expect(find.text('Merge context into…'), findsOneWidget);
    await tester.tap(find.text('Compact target first'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('test-merge-confirm')));
    await tester.pumpAndSettle();

    expect(choice?.targetId, 'a');
    expect(choice?.compactFirst, isTrue);
    expect(tester.takeException(), isNull);
  });

  testWidgets('showMergeContextDialog stays closed without targets', (
    tester,
  ) async {
    MergeContextChoice? choice;
    await tester.pumpWidget(
      _host(
        Builder(
          builder: (context) => Center(
            child: TextButton(
              onPressed: () async {
                choice = await showMergeContextDialog(
                  context,
                  targets: const [],
                  targetLabel: 'Target task',
                  description: 'No target',
                  confirmKey: const Key('test-merge-confirm'),
                );
              },
              child: const Text('Open merge'),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('Open merge'));
    await tester.pumpAndSettle();

    expect(find.text('Merge context into…'), findsNothing);
    expect(choice, isNull);
  });
}
