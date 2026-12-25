import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/widgets/approval_card.dart';
import 'package:meerai_desktop/ui/widgets/chat_commands.dart';
import 'package:meerai_desktop/ui/widgets/chat_section.dart';
import 'package:meerai_desktop/ui/widgets/composer_draft_store.dart';
import 'package:meerai_desktop/ui/widgets/composer_model_indicator.dart';
import 'package:meerai_desktop/ui/widgets/timeline_list.dart';

Widget _wrap(Widget child, {Size size = const Size(960, 680)}) {
  return MaterialApp(
    theme: buildAppTheme(Brightness.dark),
    home: Scaffold(
      body: SizedBox(width: size.width, height: size.height, child: child),
    ),
  );
}

void main() {
  group('ChatSection & ChatTranscriptView', () {
    testWidgets('renders loading spinner, empty state, and isEmpty override', (
      tester,
    ) async {
      final scrollCtrl = ScrollController();
      final cache = TimelineFoldCache();
      addTearDown(scrollCtrl.dispose);

      await tester.pumpWidget(
        _wrap(
          ChatSection(
            transcript: ChatTranscriptView(
              restoreKey: 'test:loading',
              scrollController: scrollCtrl,
              foldCache: cache,
              source: ChatTimelineSource.fromAgent(
                scopeKey: 's1',
                entries: const [],
              ),
              loading: true,
              emptyState: const Text('EMPTY'),
            ),
            composer: const Text('COMPOSER'),
          ),
        ),
      );
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      expect(find.text('EMPTY'), findsNothing);

      await tester.pumpWidget(
        _wrap(
          ChatSection(
            transcript: ChatTranscriptView(
              restoreKey: 'test:empty',
              scrollController: scrollCtrl,
              foldCache: cache,
              source: ChatTimelineSource.fromAgent(
                scopeKey: 's1',
                entries: const [],
              ),
              isEmpty: true,
              trailingItems: const [Text('TRAILING_HIDDEN')],
              emptyState: const Text('EMPTY'),
            ),
            composer: const Text('COMPOSER'),
          ),
        ),
      );
      expect(find.text('EMPTY'), findsOneWidget);
      expect(find.text('TRAILING_HIDDEN'), findsNothing);
    });

    testWidgets(
      'renders topBanners before header, banners after, folded items, streaming, and aboveComposer',
      (tester) async {
        final scrollCtrl = ScrollController();
        final cache = TimelineFoldCache();
        addTearDown(scrollCtrl.dispose);
        var keyHandled = false;

        await tester.pumpWidget(
          _wrap(
            ChatSection(
              onKeyEvent: (_, _) {
                keyHandled = true;
                return KeyEventResult.handled;
              },
              topBanners: const [Text('TOP_BANNER')],
              header: const Text('HEADER'),
              bannerMaxWidth: 760,
              banners: const [Text('LOWER_BANNER')],
              aboveComposer: const Text('ABOVE_COMPOSER'),
              transcript: ChatTranscriptView(
                restoreKey: 'test:populated',
                scrollController: scrollCtrl,
                foldCache: cache,
                source: ChatTimelineSource.fromStudio(
                  scopeKey: 'p1:chat:t1',
                  entries: const [
                    StudioChatEntryInfo(
                      id: 'e1',
                      kind: 'user',
                      role: 'user',
                      text: 'Hello Studio',
                      atMs: 1,
                    ),
                    StudioChatEntryInfo(
                      id: 'e2',
                      kind: 'assistant',
                      role: 'assistant',
                      text: 'Hi there',
                      atMs: 2,
                    ),
                  ],
                ),
                leadingItems: const [Text('LOAD_EARLIER')],
                streaming: const ChatStreamingState(
                  active: true,
                  text: 'Drafting…',
                ),
                trailingItems: const [Text('APPROVAL_SLOT')],
                emptyState: const Text('EMPTY'),
              ),
              composer: const Focus(autofocus: true, child: Text('COMPOSER')),
            ),
          ),
        );
        await tester.pump();

        expect(find.text('TOP_BANNER'), findsOneWidget);
        expect(find.text('HEADER'), findsOneWidget);
        expect(find.text('LOWER_BANNER'), findsOneWidget);
        expect(find.text('LOAD_EARLIER'), findsOneWidget);
        expect(find.text('Hello Studio'), findsOneWidget);
        expect(find.text('Hi there'), findsOneWidget);
        expect(find.text('Drafting…'), findsOneWidget);
        expect(find.text('APPROVAL_SLOT'), findsOneWidget);
        expect(find.text('ABOVE_COMPOSER'), findsOneWidget);

        final topY = tester.getTopLeft(find.text('TOP_BANNER')).dy;
        final headerY = tester.getTopLeft(find.text('HEADER')).dy;
        final lowerY = tester.getTopLeft(find.text('LOWER_BANNER')).dy;
        expect(topY, lessThan(headerY));
        expect(headerY, lessThan(lowerY));

        final focus = tester.widget<Focus>(
          find
              .descendant(
                of: find.byType(ChatSection),
                matching: find.byType(Focus),
              )
              .first,
        );
        expect(focus.onKeyEvent, isNotNull);
        expect(keyHandled, isFalse);
      },
    );

    test('ChatTimelineSource cacheKey changes when last entry changes', () {
      final a = ChatTimelineSource.fromHub(
        scopeKey: 'ws:s1',
        entries: const [
          HubTranscriptEntry(type: 'assistant', id: '1', text: 'hi', atMs: 1),
        ],
      );
      final b = ChatTimelineSource.fromHub(
        scopeKey: 'ws:s1',
        entries: const [
          HubTranscriptEntry(
            type: 'assistant',
            id: '1',
            text: 'hi there',
            atMs: 1,
          ),
        ],
      );
      expect(a.cacheKey, isNot(equals(b.cacheKey)));
    });
  });

  group('ComposerModelChip', () {
    testWidgets(
      'shows monogram and status dot without custom pill, and triggers tap',
      (tester) async {
        var tapped = false;
        const catalog = ProvidersCatalog(
          defaultProvider: 'open-proxy',
          defaultModel: 'deepseek-v4',
          providers: [
            ProviderSummary(
              id: 'open-proxy',
              displayName: 'Open Proxy',
              adapter: 'openai',
              configured: true,
              isCustom: true,
            ),
          ],
          models: [
            ModelItem(
              id: 'deepseek-v4',
              provider: 'open-proxy',
              isCustom: true,
            ),
          ],
        );

        await tester.pumpWidget(
          _wrap(
            Center(
              child: ComposerModelChip(
                key: const Key('test-model-chip'),
                label: 'deepseek-v4',
                catalog: catalog,
                providerId: 'open-proxy',
                modelId: 'deepseek-v4',
                onTap: () => tapped = true,
              ),
            ),
          ),
        );

        expect(find.text('OP'), findsOneWidget);
        expect(find.byKey(const Key('composer-model-status-dot')), findsOneWidget);
        expect(find.byKey(const Key('composer-model-status-pill')), findsNothing);
        expect(find.text('custom'), findsNothing);

        await tester.tap(find.byKey(const Key('test-model-chip')));
        expect(tapped, isTrue);
      },
    );

    testWidgets('shows status pill for ACP preset', (tester) async {
      await tester.pumpWidget(
        _wrap(
          const Center(
            child: ComposerModelChip(
              label: 'claude-code',
              backendType: 'acp',
              acpPreset: 'claude',
            ),
          ),
        ),
      );
      expect(find.byKey(const Key('composer-model-acp-badge')), findsOneWidget);
      expect(find.text('ACP'), findsOneWidget);
    });
  });

  group('ComposerDraftBinding', () {
    test(
      'saves, restores, switches keys, migrates bootstrap draft only when empty',
      () {
        final store = ComposerDraftStore();
        final ctrl = TextEditingController();
        var switches = 0;
        final binding = ComposerDraftBinding(
          controller: ctrl,
          store: store,
          bootstrapKey: 'agent::new',
          trackAttachments: true,
          onKeySwitched: () => switches++,
        );
        addTearDown(() {
          binding.detach();
          ctrl.dispose();
        });

        binding.attach('agent::new');
        ctrl.text = 'offline draft';
        binding.addAttachments(['/tmp/a.png']);

        final switchedBootstrap = binding.syncKey('agent:/repo:s1');
        expect(switchedBootstrap, isFalse);
        expect(binding.activeKey, 'agent:/repo:s1');
        expect(ctrl.text, 'offline draft');
        expect(binding.attachments, ['/tmp/a.png']);
        expect(store.valueFor('agent::new').text, isEmpty);

        store.saveValue(
          'agent:/repo:s2',
          const TextEditingValue(text: 'existing s2'),
        );
        final switchedS2 = binding.syncKey('agent:/repo:s2');
        expect(switchedS2, isTrue);
        expect(switches, 1);
        expect(ctrl.text, 'existing s2');
        expect(binding.attachments, isEmpty);

        binding.syncKey('agent:/repo:s1');
        expect(ctrl.text, 'offline draft');
        expect(binding.attachments, ['/tmp/a.png']);

        binding.clearIfUnchanged(
          'offline draft',
          draftKey: 'agent:/repo:s1',
          removeAttachments: const ['/tmp/a.png'],
        );
        expect(ctrl.text, isEmpty);
        expect(binding.attachments, isEmpty);

        binding.replaceText('line 1');
        binding.replaceText('line 2', mode: DraftTextInsertMode.appendLine);
        expect(ctrl.text, 'line 1\nline 2');
        binding.replaceText('replaced');
        expect(ctrl.text, 'replaced');

        binding.enqueue('q1');
        binding.enqueue('q2');
        expect(binding.queuedPrompts, ['q1', 'q2']);
        expect(binding.popNextQueued(), 'q1');
        expect(binding.removeQueuedAt(0), 'q2');
        expect(binding.queuedPrompts, isEmpty);
      },
    );

    test(
      'shouldMigrateDraft migrates only matching empty-destination keys',
      () {
        final store = ComposerDraftStore();
        final ctrl = TextEditingController();
        final binding = ComposerDraftBinding(
          controller: ctrl,
          store: store,
          trackAttachments: true,
          shouldMigrateDraft: (prevKey, nextKey) =>
              prevKey.startsWith('agent:new:') &&
              nextKey.startsWith('agent:session:'),
        );
        addTearDown(() {
          binding.detach();
          ctrl.dispose();
        });

        binding.attach('agent:new:/repo/a');
        ctrl.text = 'unsent prompt';
        binding.addAttachments(['/repo/a/spec.md']);

        store.saveValue(
          'agent:session:existing',
          const TextEditingValue(text: 'keep existing'),
        );
        expect(binding.syncKey('agent:session:existing'), isTrue);
        expect(ctrl.text, 'keep existing');
        expect(store.valueFor('agent:new:/repo/a').text, 'unsent prompt');

        binding.syncKey('agent:new:/repo/a');
        expect(ctrl.text, 'unsent prompt');
        expect(binding.attachments, ['/repo/a/spec.md']);

        expect(binding.syncKey('agent:session:created'), isFalse);
        expect(ctrl.text, 'unsent prompt');
        expect(binding.attachments, ['/repo/a/spec.md']);
        expect(store.valueFor('agent:new:/repo/a').text, isEmpty);
        expect(store.attachmentsFor('agent:new:/repo/a'), isEmpty);

        binding.syncKey('agent:new:/repo/b');
        ctrl.text = 'other workspace draft';
        expect(binding.syncKey('hub:session:/repo/b:t1'), isTrue);
        expect(ctrl.text, isEmpty);
        expect(store.valueFor('agent:new:/repo/b').text, 'other workspace draft');
      },
    );
  });

  group('ChatAutocompleteController', () {
    test('updates slash commands, skill args, mentions, and applies edits', () {
      final ac = ChatAutocompleteController();
      final ctrl = TextEditingController(text: '/mo');
      ctrl.selection = const TextSelection.collapsed(offset: 3);
      addTearDown(() {
        ac.dispose();
        ctrl.dispose();
      });

      const commands = [
        ChatSlashCommand(name: '/mode', args: '<ask|auto>', description: 'Mode', takesArg: true),
        ChatSlashCommand(name: '/help', description: 'Help'),
      ];
      const skills = [
        ChatSkillItem(id: 'review', description: 'Review changes'),
      ];

      ac.updateFromText(
        ctrl.value,
        commands: commands,
        skills: skills,
        files: const ['lib/main.dart'],
      );
      expect(ac.value.items.map((i) => i.title).first, '/mode <ask|auto>');
      expect(ac.value.popupKey, const Key('slash-autocomplete-popup'));

      ac.applySelection(ctrl, ac.value.items.first);
      expect(ctrl.text, '/mode ');
      expect(ac.value.isEmpty, isTrue);

      ctrl.value = const TextEditingValue(
        text: 'check @ma',
        selection: TextSelection.collapsed(offset: 9),
      );
      ac.updateFromText(
        ctrl.value,
        commands: commands,
        skills: skills,
        files: const ['lib/main.dart'],
      );
      expect(ac.value.popupKey, const Key('mention-autocomplete-popup'));
      ac.applySelection(ctrl, ac.value.items.first);
      expect(ctrl.text, 'check @lib/main.dart ');
      expect(ac.value.isEmpty, isTrue);
    });
  });

  group('SessionToolApprovalCard', () {
    testWidgets(
      'supports shortcuts, plain labels, busy locking, and deny with reason',
      (tester) async {
        final calls = <String>[];
        final pending = Completer<void>();

        await tester.pumpWidget(
          _wrap(
            SessionToolApprovalCard(
              keys: const SessionApprovalKeys(
                cardKey: Key('card-1'),
                onceKey: Key('once-1'),
                turnKey: Key('turn-1'),
                sessionKey: Key('session-1'),
                denyKey: Key('deny-1'),
                reasonKey: Key('reason-1'),
                cancelKey: Key('cancel-1'),
                denyInputKey: Key('deny-in'),
                denySubmitKey: Key('deny-sub'),
              ),
              title: 'Run shell',
              detail: 'echo hi',
              effect: 'execute',
              shortcuts: ApprovalActionShortcuts.keyboard,
              onAllowOnce: () {
                calls.add('once');
                return pending.future;
              },
              onAllowTurn: () async => calls.add('turn'),
              onAllowSession: () async => calls.add('session'),
              onDecline: () async => calls.add('decline'),
              onDeclineWithReason: (r) async => calls.add('reason:$r'),
              onCancelTurn: () async => calls.add('cancel'),
            ),
          ),
        );

        expect(find.text('Allow once (y)'), findsOneWidget);
        expect(find.text('Allow turn (t)'), findsOneWidget);
        expect(find.text('Allow session (a)'), findsOneWidget);
        expect(find.text('Decline (n)'), findsOneWidget);

        await tester.tap(find.byKey(const Key('once-1')));
        await tester.pump();
        expect(
          tester.widget<FilledButton>(find.byKey(const Key('once-1'))).onPressed,
          isNull,
        );
        pending.complete();
        await tester.pump();
        expect(
          tester.widget<FilledButton>(find.byKey(const Key('once-1'))).onPressed,
          isNotNull,
        );

        await tester.tap(find.byKey(const Key('turn-1')));
        await tester.tap(find.byKey(const Key('session-1')));
        await tester.tap(find.byKey(const Key('deny-1')));
        await tester.tap(find.byKey(const Key('cancel-1')));
        await tester.pump();

        await tester.tap(find.byKey(const Key('reason-1')));
        await tester.pumpAndSettle();
        await tester.enterText(find.byKey(const Key('deny-in')), 'Unsafe');
        await tester.tap(find.byKey(const Key('deny-sub')));
        await tester.pumpAndSettle();

        expect(calls, [
          'once',
          'turn',
          'session',
          'decline',
          'cancel',
          'reason:Unsafe',
        ]);

        await tester.pumpWidget(
          _wrap(
            SessionToolApprovalCard(
              title: 'Plain labels',
              onAllowOnce: () async {},
              onAllowTurn: () async {},
              onAllowSession: () async {},
              onDecline: () async {},
              onDeclineWithReason: (_) async {},
              onCancelTurn: () async {},
            ),
          ),
        );
        expect(find.text('Allow once'), findsOneWidget);
        expect(find.text('Decline'), findsOneWidget);
      },
    );
  });

  test('feature isolation: lib/ui never imports features and features never cross-import', () {
    final importPattern = RegExp(
      r'''^\s*import\s+['"]([^'"]+)['"]''',
      multiLine: true,
    );

    List<File> dartFiles(String dirPath) {
      final dir = Directory(dirPath);
      if (!dir.existsSync()) return const [];
      return dir
          .listSync(recursive: true)
          .whereType<File>()
          .where((f) => f.path.endsWith('.dart'))
          .toList(growable: false);
    }

    for (final file in dartFiles('lib/ui')) {
      final content = file.readAsStringSync();
      for (final match in importPattern.allMatches(content)) {
        final target = match.group(1)!;
        expect(
          target.contains('features/'),
          isFalse,
          reason: '${file.path} must not import feature code ($target)',
        );
      }
    }

    const features = ['agent', 'hub', 'studio'];
    for (final feature in features) {
      for (final file in dartFiles('lib/features/$feature')) {
        final content = file.readAsStringSync();
        for (final match in importPattern.allMatches(content)) {
          final target = match.group(1)!;
          for (final other in features) {
            if (other == feature) continue;
            expect(
              target.contains('features/$other/') ||
                  target.startsWith('../$other/') ||
                  target.startsWith('../../$other/'),
              isFalse,
              reason:
                  '${file.path} must not cross-import $other ($target)',
            );
          }
        }
      }
    }
  });
}
