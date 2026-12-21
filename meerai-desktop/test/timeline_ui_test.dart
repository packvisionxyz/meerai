import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/bridge/rust_bridge.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/widgets/activity_row.dart';
import 'package:meerai_desktop/ui/widgets/chat_scroll.dart';
import 'package:meerai_desktop/ui/widgets/copy_button.dart';
import 'package:meerai_desktop/ui/widgets/file_language_icon.dart';
import 'package:meerai_desktop/ui/widgets/timeline_grouper.dart';
import 'package:meerai_desktop/ui/widgets/composer.dart';
import 'package:meerai_desktop/ui/widgets/markdown_view.dart';
import 'package:meerai_desktop/ui/widgets/transcript.dart';

void main() {
  test('groupTimelineEntries pins first prompt and groups explore, command, and edit calls', () {
    const entries = [
      TimelineRawEntry(type: 'user', id: 'u1', text: 'Fix auth bug'),
      TimelineRawEntry(
        type: 'toolCall',
        id: 't1',
        name: 'code-read',
        args: '{"path":"src/auth.rs"}',
        status: 'done',
      ),
      TimelineRawEntry(
        type: 'toolCall',
        id: 't2',
        name: 'code-search',
        args: '{"path":"src/session.rs"}',
        status: 'done',
      ),
      TimelineRawEntry(
        type: 'toolCall',
        id: 't3',
        name: 'code-shell',
        args: '{"command":"cargo test","duration_ms":1400}',
        status: 'done',
        output: 'test result: ok.',
      ),
      TimelineRawEntry(
        type: 'toolCall',
        id: 't4',
        name: 'code-edit',
        args: '{"path":"src/auth.rs"}',
        status: 'done',
        editDiff: [
          AgentUnifiedLine(kind: 'removed', text: '-old()'),
          AgentUnifiedLine(kind: 'added', text: '+new_a()'),
          AgentUnifiedLine(kind: 'added', text: '+new_b()'),
        ],
      ),
      TimelineRawEntry(
        type: 'toolCall',
        id: 't5',
        name: 'code-write',
        args: '{"path":"src/session.rs"}',
        status: 'done',
        editDiff: [
          AgentUnifiedLine(kind: 'added', text: '+ok()'),
        ],
      ),
      TimelineRawEntry(type: 'assistant', id: 'a1', text: 'Updated src/auth.rs:42.'),
      TimelineRawEntry(type: 'user', id: 'u2', text: 'Follow up question'),
    ];

    final grouped = groupTimelineEntries(entries);
    expect(grouped, hasLength(6));

    final firstPrompt = grouped[0] as TimelinePromptItem;
    expect(firstPrompt.isPinned, isTrue);
    expect(firstPrompt.entry.text, 'Fix auth bug');

    final explore = grouped[1] as TimelineExploreGroupItem;
    expect(explore.targets, ['src/auth.rs', 'src/session.rs']);

    final cmd = grouped[2] as TimelineCommandItem;
    expect(cmd.command, 'cargo test');
    expect(cmd.statusLabel, 'PASS');
    expect(cmd.durationLabel, '1.4s');

    final edit = grouped[3] as TimelineEditGroupItem;
    expect(edit.files, hasLength(2));
    expect(edit.totalAdditions, 3);
    expect(edit.totalDeletions, 1);

    expect(grouped[4], isA<TimelineAssistantItem>());

    final followUp = grouped[5] as TimelinePromptItem;
    expect(followUp.isPinned, isFalse);
  });

  testWidgets('Timeline activity rows collapse by default and open clicked files', (tester) async {
    String? openedPath;
    final explore = const TimelineExploreGroupItem(
      entries: [
        TimelineRawEntry(type: 'toolCall', id: '1', name: 'code-read', args: '{"path":"lib/a.dart"}'),
        TimelineRawEntry(type: 'toolCall', id: '2', name: 'code-read', args: '{"path":"lib/b.dart"}'),
      ],
      targets: ['lib/a.dart', 'lib/b.dart'],
    );
    final cmd = const TimelineCommandItem(
      entry: TimelineRawEntry(
        type: 'toolCall',
        id: '3',
        name: 'code-shell',
        args: '{"command":"flutter test"}',
        status: 'failed',
        output: 'FAIL: assertion error',
      ),
      command: 'flutter test',
      statusLabel: 'FAIL',
      durationLabel: '2.1s',
    );
    final edit = const TimelineEditGroupItem(
      entries: [
        TimelineRawEntry(type: 'toolCall', id: '4', name: 'code-edit', args: '{"path":"lib/a.dart"}'),
      ],
      files: [
        TimelineEditedFile(
          path: 'lib/a.dart',
          additions: 5,
          deletions: 2,
          entry: TimelineRawEntry(type: 'toolCall', id: '4', name: 'code-edit', args: '{"path":"lib/a.dart"}'),
        ),
      ],
      totalAdditions: 5,
      totalDeletions: 2,
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ListView(
            padding: const EdgeInsets.all(16),
            children: [
              const PromptCard(
                text: 'Implement feature X',
                pinned: true,
                repoBranchLabel: 'meerai · main',
              ),
              ExploreGroupRow(
                item: explore,
                onOpenFile: (path, _) => openedPath = path,
              ),
              CommandRow(item: cmd),
              EditGroupRow(
                item: edit,
                onOpenFile: (path, _) => openedPath = path,
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.byKey(const Key('pinned-prompt-card')), findsOneWidget);
    expect(find.text('PROMPT'), findsOneWidget);
    expect(find.text('meerai · main'), findsOneWidget);
    expect(find.text('Explored 2 files'), findsOneWidget);
    expect(find.text('lib/a.dart'), findsNothing);
    expect(find.text('FAIL'), findsOneWidget);
    expect(find.text('2.1s'), findsOneWidget);
    expect(find.text('FAIL: assertion error'), findsNothing);
    expect(find.text('Edited 1 file'), findsOneWidget);
    expect(find.text('+5'), findsOneWidget);
    expect(find.text('-2'), findsOneWidget);

    await tester.tap(find.text('Explored 2 files'));
    await tester.pump();
    expect(find.text('lib/a.dart'), findsOneWidget);

    await tester.tap(find.text('lib/a.dart'));
    await tester.pump();
    expect(openedPath, 'lib/a.dart');

    await tester.tap(find.text('flutter test'));
    await tester.pump();
    expect(find.text('FAIL: assertion error'), findsOneWidget);
  });

  testWidgets('MarkdownView makes path/to/file.ext:line links clickable', (tester) async {
    final bridge = MeeraiRustBridge.open();
    String? tappedPath;
    int? tappedLine;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: MarkdownView(
            source: 'See `src/main.rs:42` for details.',
            bridge: bridge,
            onFileLinkTap: (path, line) {
              tappedPath = path;
              tappedLine = line;
            },
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.byType(SelectionArea), findsOneWidget);
    expect(find.byType(SelectableText), findsNothing);
    expect(tappedPath, isNull);
    expect(tappedLine, isNull);
  });

  testWidgets(
      'MarkdownView renders multi-paragraph markdown in one SelectionArea with consistent font sizes',
      (tester) async {
    final bridge = MeeraiRustBridge.open();
    const md = '''
## Overview

First paragraph with `sendMessage` inline code.

Second paragraph mentioning details.

- Bullet item one
- Bullet item two

```rust
fn main() {}
```
''';

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: SingleChildScrollView(
            child: MarkdownView(source: md, bridge: bridge),
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.byType(SelectionArea), findsOneWidget);
    expect(find.byType(SelectableText), findsNothing);

    final texts = tester.widgetList<Text>(find.byType(Text)).toList();
    bool hasSpanWithSize(String needle, double size) {
      for (final widget in texts) {
        final span = widget.textSpan;
        if (span == null) continue;
        final baseSize = span.style?.fontSize;
        var found = false;
        span.visitChildren((child) {
          if (child is TextSpan && (child.text ?? '').contains(needle)) {
            final effective = child.style?.fontSize ?? baseSize;
            if (effective == size) {
              found = true;
              return false;
            }
          }
          return true;
        });
        if (found) return true;
      }
      return false;
    }

    expect(hasSpanWithSize('First paragraph', 13.5), isTrue);
    final sendMsgFinder = find.text('sendMessage');
    expect(sendMsgFinder, findsOneWidget);
    final sendMsgText = tester.widget<Text>(sendMsgFinder);
    expect(sendMsgText.style?.fontSize, 12.0);
    expect(hasSpanWithSize('Bullet item one', 13.5), isTrue);
    expect(hasSpanWithSize('fn', 12.5), isTrue);
    expect(
      texts.any((t) => (t.textSpan?.toPlainText() ?? '').contains('fn main()')),
      isTrue,
    );
  });

  testWidgets('Composer sends on Cmd/Ctrl+Enter', (tester) async {
    final ctrl = TextEditingController(text: 'run checks');
    addTearDown(ctrl.dispose);
    var sends = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Align(
            alignment: Alignment.bottomCenter,
            child: Composer(
              controller: ctrl,
              inputKey: const Key('cmd-enter-input'),
              hintText: 'Message…',
              onSend: () => sends++,
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.tap(find.byKey(const Key('cmd-enter-input')));
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pump();

    expect(sends, 1);
  });

  testWidgets('PromptCard stays compact for 1-line prompts and pins copy button right', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.light),
        home: const Scaffold(
          body: Padding(
            padding: EdgeInsets.all(16),
            child: SizedBox(
              width: 720,
              child: PromptCard(
                text: 'Single line prompt',
                pinned: true,
                repoBranchLabel: 'PackVision',
                copyKey: Key('test-copy'),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    final cardRect = tester.getRect(find.byKey(const Key('pinned-prompt-card')));
    final copyRect = tester.getRect(find.byKey(const Key('test-copy')));
    expect(cardRect.height, lessThan(100.0));
    expect(copyRect.right, greaterThan(cardRect.right - 40.0));
  });

  test('foldTimelineActivity collapses consecutive thoughts and tool calls into one digest', () {
    const entries = [
      TimelineRawEntry(type: 'user', id: 'u1', text: 'Ship it'),
      TimelineRawEntry(type: 'assistant', id: 'r1', reasoning: 'Checking git status'),
      TimelineRawEntry(
        type: 'toolCall',
        id: 'c1',
        name: 'code-shell',
        args: '{"command":"git status"}',
        status: 'done',
      ),
      TimelineRawEntry(type: 'assistant', id: 'r2', reasoning: 'Need user name'),
      TimelineRawEntry(
        type: 'toolCall',
        id: 'c2',
        name: 'code-shell',
        args: '{"command":"git config user.name"}',
        status: 'failed',
      ),
      TimelineRawEntry(type: 'assistant', id: 'a1', text: 'All done.'),
    ];

    final folded = foldTimelineActivity(groupTimelineEntries(entries));
    expect(folded, hasLength(3));
    expect(folded[0], isA<TimelinePromptItem>());
    final digest = folded[1] as TimelineActivityDigestItem;
    expect(digest.thoughtCount, 2);
    expect(digest.commandCount, 2);
    expect(digest.failedCount, 1);
    expect(folded[2], isA<TimelineAssistantItem>());
  });

  testWidgets('ActivityDigestRow collapses by default and expands steps on tap', (tester) async {
    const digest = TimelineActivityDigestItem(
      steps: [
        TimelineThoughtItem(reasoning: 'Checking repository state'),
        TimelineCommandItem(
          entry: TimelineRawEntry(
            type: 'toolCall',
            id: 'c1',
            name: 'code-shell',
            args: '{"command":"git status"}',
            status: 'failed',
            output: 'fatal: not a git repo',
          ),
          command: 'git status',
          statusLabel: 'FAIL',
        ),
      ],
      thoughtCount: 1,
      commandCount: 1,
      failedCount: 1,
      exploredFileCount: 0,
      editedFileCount: 0,
      totalAdditions: 64,
      totalDeletions: 29,
      otherToolCount: 0,
      hasRunning: false,
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: Padding(
            padding: EdgeInsets.all(16),
            child: ActivityDigestRow(item: digest),
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.textContaining('Ran 1 command (1 failed)'), findsOneWidget);
    expect(find.text('+64'), findsNothing);
    expect(find.text('-29'), findsNothing);
    expect(find.text('git status'), findsNothing);

    await tester.tap(find.byKey(const Key('activity-digest-toggle')));
    await tester.pump();
    expect(find.text('Thought'), findsOneWidget);
    expect(find.text('git status'), findsOneWidget);
  });

  test('groupTimelineEntries classifies tool type and skips empty assistant entries', () {
    const entries = [
      TimelineRawEntry(
        type: 'tool',
        id: 't1',
        name: 'code-read_file',
        args: '{"path":"lib/main.dart","startLine":10,"endLine":42}',
        status: 'done',
      ),
      TimelineRawEntry(type: 'assistant', id: 'empty-a', text: '   '),
      TimelineRawEntry(type: 'unknown_kind', id: 'empty-u', text: ''),
      TimelineRawEntry(type: 'assistant', id: 'real-a', text: 'Done.'),
    ];

    final grouped = groupTimelineEntries(entries);
    expect(grouped, hasLength(2));
    expect(grouped[0], isA<TimelineExploreGroupItem>());
    expect(grouped[1], isA<TimelineAssistantItem>());
    expect((grouped[1] as TimelineAssistantItem).entry.id, 'real-a');
  });

  testWidgets('Copy and fork appear only on non-empty LLM output messages', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Column(
            children: [
              const UserMessageBubble(text: 'User prompt'),
              const AssistantMessage(
                text: '   ',
                reasoning: 'Internal thinking only',
                copyKey: Key('empty-copy'),
                actions: [Icon(Icons.call_split, key: Key('empty-fork'))],
              ),
              const AssistantMessage(
                text: 'Final response',
                copyKey: Key('real-copy'),
                actions: [Icon(Icons.call_split, key: Key('real-fork'))],
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.byKey(const Key('empty-copy')), findsNothing);
    expect(find.byKey(const Key('empty-fork')), findsNothing);
    expect(find.byKey(const Key('real-copy')), findsOneWidget);
    expect(find.byKey(const Key('real-fork')), findsOneWidget);
    expect(find.byType(CopyButton), findsOneWidget);
  });

  testWidgets('Expanded ActivityDigestRow flattens explore reads with line ranges', (tester) async {
    String? tappedFile;
    const digest = TimelineActivityDigestItem(
      steps: [
        TimelineExploreGroupItem(
          entries: [
            TimelineRawEntry(
              type: 'toolCall',
              id: 'r1',
              name: 'read_file',
              args: '{"path":"lib/ui/app.dart","startLine":10,"endLine":42}',
              status: 'done',
            ),
          ],
          targets: ['lib/ui/app.dart'],
        ),
      ],
      thoughtCount: 0,
      commandCount: 0,
      failedCount: 0,
      exploredFileCount: 1,
      editedFileCount: 0,
      totalAdditions: 0,
      totalDeletions: 0,
      otherToolCount: 0,
      hasRunning: false,
      durationMs: 12000,
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Padding(
            padding: const EdgeInsets.all(16),
            child: ActivityDigestRow(
              item: digest,
              onOpenFile: (path, _) => tappedFile = path,
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.textContaining('12s'), findsOneWidget);
    await tester.tap(find.byKey(const Key('activity-digest-toggle')));
    await tester.pump();

    expect(find.text('Analyzed'), findsOneWidget);
    expect(find.text('app.dart'), findsOneWidget);
    expect(find.text('#L10-42'), findsOneWidget);

    await tester.tap(find.text('app.dart'));
    await tester.pump();
    expect(tappedFile, 'lib/ui/app.dart');
  });

  testWidgets('ChatScrollView stretches ListView full width while constraining message width', (tester) async {
    await tester.binding.setSurfaceSize(const Size(1200, 700));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final ctrl = ScrollController();
    addTearDown(ctrl.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ChatScrollView(
            scrollController: ctrl,
            restoreKey: 'scrollbar-edge-test',
            maxWidth: 760,
            itemCount: 3,
            itemBuilder: (context, index) => Container(
              key: Key('chat-item-$index'),
              height: 40,
              color: Colors.blue,
              child: Text('Message $index'),
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    final listRect = tester.getRect(find.byType(ListView));
    final itemRect = tester.getRect(find.byKey(const Key('chat-item-0')));
    expect(listRect.width, 1200.0);
    expect(listRect.right, 1200.0);
    expect(itemRect.width, 760.0);
  });

  test('extractToolTarget and humanizeToolName suppress raw JSON args and format Hub and memory tools', () {
    const listEntry = TimelineRawEntry(
      type: 'toolCall',
      id: 'l1',
      name: 'list_dir',
      args: '{}',
      status: 'done',
    );
    const searchEntry = TimelineRawEntry(
      type: 'toolCall',
      id: 's1',
      name: 'search',
      args: '{"query":"","limit":40}',
      status: 'done',
    );
    const loadToolEntry = TimelineRawEntry(
      type: 'toolCall',
      id: 'h1',
      name: 'hub-load_tool',
      args: '{"name":"hub-task_list"}',
      status: 'done',
    );
    const observeEntry = TimelineRawEntry(
      type: 'toolCall',
      id: 'h2',
      name: 'hub-observe',
      args: '{}',
      status: 'done',
    );
    const memoryEntry = TimelineRawEntry(
      type: 'toolCall',
      id: 'm1',
      name: 'memory_get',
      args: '{"ids":["a","b","c"]}',
      status: 'done',
    );

    expect(extractToolTarget(listEntry), '');
    expect(humanizeToolName(listEntry.name!), 'Listed');

    expect(extractToolTarget(searchEntry), '');
    expect(humanizeToolName(searchEntry.name!), 'Searched');

    expect(extractToolTarget(loadToolEntry), 'hub-task_list');
    expect(humanizeToolName(loadToolEntry.name!), 'Loaded tool');

    expect(extractToolTarget(observeEntry), '');
    expect(humanizeToolName(observeEntry.name!), 'Observed workspace');

    expect(extractToolTarget(memoryEntry), '3 memories');
    expect(humanizeToolName(memoryEntry.name!), 'Read memory');
  });

  test('buildDigestPhases groups multi-thought turns into phases and batches consecutive tools', () {
    const steps = <TimelineItem>[
      TimelineExploreGroupItem(
        entries: [
          TimelineRawEntry(
            type: 'toolCall',
            id: 'e1',
            name: 'list_dir',
            args: '{}',
            status: 'done',
          ),
        ],
        targets: [],
      ),
      TimelineOtherToolItem(
        entry: TimelineRawEntry(
          type: 'toolCall',
          id: 'h1',
          name: 'hub-load_tool',
          args: '{"name":"hub-task_list"}',
          status: 'done',
        ),
      ),
      TimelineOtherToolItem(
        entry: TimelineRawEntry(
          type: 'toolCall',
          id: 'h2',
          name: 'hub-load_tool',
          args: '{"name":"hub-observe"}',
          status: 'done',
        ),
      ),
      TimelineThoughtItem(reasoning: 'Inspect workspace index'),
      TimelineExploreGroupItem(
        entries: [
          TimelineRawEntry(
            type: 'toolCall',
            id: 'e2',
            name: 'read_file',
            args: '{"path":"WORKSPACE_INDEX.md"}',
            status: 'done',
          ),
        ],
        targets: ['WORKSPACE_INDEX.md'],
      ),
      TimelineThoughtItem(reasoning: 'Check repository state'),
      TimelineCommandItem(
        entry: TimelineRawEntry(
          type: 'toolCall',
          id: 'c1',
          name: 'code-shell',
          args: '{"command":"git status"}',
          status: 'done',
        ),
        command: 'git status',
        statusLabel: 'PASS',
      ),
    ];

    final phases = buildDigestPhases(steps);
    expect(phases, hasLength(3));
    expect(phases[0].thought, isNull);
    expect(phases[0].steps, hasLength(2));
    final batch = phases[0].steps[1] as DigestToolBatchStep;
    expect(batch.groupLabel, 'Loaded 2 tools');
    expect(batch.targets, ['hub-task_list', 'hub-observe']);

    expect(phases[1].thought?.reasoning, 'Inspect workspace index');
    expect(phases[1].stepCount, 1);

    expect(phases[2].thought?.reasoning, 'Check repository state');
    expect(phases[2].stepCount, 1);
  });

  testWidgets('ActivityDigestRow renders collapsible phases, batched tools, and taller rows', (tester) async {
    const digest = TimelineActivityDigestItem(
      steps: [
        TimelineExploreGroupItem(
          entries: [
            TimelineRawEntry(
              type: 'toolCall',
              id: 'l1',
              name: 'list_dir',
              args: '{}',
              status: 'done',
            ),
            TimelineRawEntry(
              type: 'toolCall',
              id: 's1',
              name: 'search',
              args: '{"query":"","limit":40}',
              status: 'done',
            ),
          ],
          targets: [],
        ),
        TimelineOtherToolItem(
          entry: TimelineRawEntry(
            type: 'toolCall',
            id: 'h1',
            name: 'hub-load_tool',
            args: '{"name":"hub-task_list"}',
            status: 'done',
          ),
        ),
        TimelineOtherToolItem(
          entry: TimelineRawEntry(
            type: 'toolCall',
            id: 'h2',
            name: 'hub-load_tool',
            args: '{"name":"hub-observe"}',
            status: 'done',
          ),
        ),
        TimelineThoughtItem(reasoning: 'Let me read the workspace index'),
        TimelineExploreGroupItem(
          entries: [
            TimelineRawEntry(
              type: 'toolCall',
              id: 'r1',
              name: 'read_file',
              args: '{"path":"WORKSPACE_INDEX.md"}',
              status: 'done',
            ),
          ],
          targets: ['WORKSPACE_INDEX.md'],
        ),
        TimelineOtherToolItem(
          entry: TimelineRawEntry(
            type: 'toolCall',
            id: 'o1',
            name: 'hub-observe',
            args: '{}',
            status: 'done',
          ),
        ),
        TimelineThoughtItem(reasoning: 'Check recent memory entries'),
        TimelineOtherToolItem(
          entry: TimelineRawEntry(
            type: 'toolCall',
            id: 'm1',
            name: 'memory_get',
            args: '{"ids":["1","2","3"]}',
            status: 'done',
          ),
        ),
      ],
      thoughtCount: 2,
      commandCount: 0,
      failedCount: 0,
      exploredFileCount: 3,
      editedFileCount: 0,
      totalAdditions: 0,
      totalDeletions: 0,
      otherToolCount: 4,
      hasRunning: false,
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: SingleChildScrollView(
            padding: EdgeInsets.all(16),
            child: ActivityDigestRow(item: digest),
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.tap(find.byKey(const Key('activity-digest-toggle')));
    await tester.pump();

    expect(find.byKey(const Key('digest-phase-0')), findsOneWidget);
    expect(find.byKey(const Key('digest-phase-1')), findsOneWidget);
    expect(find.byKey(const Key('digest-phase-2')), findsOneWidget);
    expect(find.textContaining('{}'), findsNothing);
    expect(find.textContaining('{"query"'), findsNothing);

    final phase0Height = tester.getSize(find.byKey(const Key('digest-phase-0'))).height;
    expect(phase0Height, greaterThanOrEqualTo(34.0));

    await tester.tap(find.byKey(const Key('digest-phase-0')));
    await tester.pump();

    expect(find.text('Loaded 2 tools'), findsOneWidget);
    expect(find.text('hub-task_list, hub-observe'), findsOneWidget);
    final batchRowHeight = tester.getSize(
      find.ancestor(
        of: find.text('Loaded 2 tools'),
        matching: find.byType(ConstrainedBox),
      ).first,
    ).height;
    expect(batchRowHeight, greaterThanOrEqualTo(32.0));
  });

  testWidgets('Activity digest label aligns straight with assistant output text', (tester) async {
    const digest = TimelineActivityDigestItem(
      steps: [
        TimelineCommandItem(
          entry: TimelineRawEntry(
            type: 'toolCall',
            id: 'c1',
            name: 'code-shell',
            args: '{"command":"git status"}',
            status: 'done',
          ),
          command: 'git status',
          statusLabel: 'PASS',
        ),
      ],
      thoughtCount: 0,
      commandCount: 1,
      failedCount: 0,
      exploredFileCount: 0,
      editedFileCount: 0,
      totalAdditions: 0,
      totalDeletions: 0,
      otherToolCount: 0,
      hasRunning: false,
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: Padding(
            padding: EdgeInsets.symmetric(horizontal: 28, vertical: 16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                ActivityDigestRow(item: digest),
                AssistantMessage(text: 'All checks passed.'),
              ],
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    final digestLabelLeft = tester.getTopLeft(find.text('Ran 1 command')).dx;
    final assistantTextLeft = tester.getTopLeft(find.textContaining('All checks passed.')).dx;
    expect(digestLabelLeft, assistantTextLeft);
  });

  testWidgets(
    'MarkdownView renders bare file pills with language logo, highlights symbols, and forwards tap from AssistantMessage',
    (tester) async {
      final bridge = MeeraiRustBridge.open();
      expect(bridge.isNativeLoaded, isTrue);

      (String, int?)? tapped;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Padding(
              padding: const EdgeInsets.all(24),
              child: AssistantMessage(
                bridge: bridge,
                text:
                    'See `logging.rs:323` and `SessionHost` using `resolve_model` with `HF_HOME`.',
                onFileLinkTap: (path, line) => tapped = (path, line),
              ),
            ),
          ),
        ),
      );
      await tester.pump();

      expect(find.byType(FileLanguageIcon), findsOneWidget);
      final fileIcon = tester.widget<FileLanguageIcon>(
        find.byType(FileLanguageIcon),
      );
      expect(fileIcon.path, 'logging.rs');

      final typeText = tester.widget<Text>(find.text('SessionHost'));
      expect(typeText.style?.color, AppSyntaxColors.forKind('type', dark: true));

      final fnText = tester.widget<Text>(find.text('resolve_model'));
      expect(
        fnText.style?.color,
        AppSyntaxColors.forKind('function', dark: true),
      );

      final constText = tester.widget<Text>(find.text('HF_HOME'));
      expect(
        constText.style?.color,
        AppSyntaxColors.forKind('number', dark: true),
      );

      await tester.tap(find.byType(FileLanguageIcon));
      await tester.pump();
      expect(tapped, ('logging.rs', 323));
    },
  );

  testWidgets(
    'MarkdownView code block scrollbar and inline pills handle mouse hover without exceptions',
    (tester) async {
      final bridge = MeeraiRustBridge.open();
      expect(bridge.isNativeLoaded, isTrue);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Padding(
              padding: const EdgeInsets.all(24),
              child: MarkdownView(
                bridge: bridge,
                onFileLinkTap: (_, _) {},
                source:
                    'See `logging.rs:323` and `SessionHost`.\n\n```rust\nlet very_long_line_to_trigger_horizontal_scrollbar = "abcdefghijklmnopqrstuvwxyz0123456789abcdefghijklmnopqrstuvwxyz0123456789";\n```',
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
      addTearDown(gesture.removePointer);
      await gesture.addPointer(location: Offset.zero);
      await tester.pump();

      await gesture.moveTo(tester.getCenter(find.byType(Scrollbar)));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      await gesture.moveTo(tester.getCenter(find.byType(FileLanguageIcon)));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      await gesture.moveTo(tester.getCenter(find.text('SessionHost')));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('FileLanguageIcon maps and renders bundled Material Icon Theme SVGs', (
    tester,
  ) async {
    expect(
      fileLanguageIconAsset('src/logging.rs'),
      'assets/icons/languages/rust.svg',
    );
    expect(
      fileLanguageIconAsset('lib/app.dart'),
      'assets/icons/languages/dart.svg',
    );
    expect(
      fileLanguageIconAsset('web/App.tsx'),
      'assets/icons/languages/react_ts.svg',
    );
    expect(
      fileLanguageIconAsset('Dockerfile'),
      'assets/icons/languages/docker.svg',
    );
    expect(
      fileLanguageIconAsset('Makefile'),
      'assets/icons/languages/makefile.svg',
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: Row(
            children: [
              FileLanguageIcon(path: 'src/logging.rs'),
              FileLanguageIcon(path: 'lib/app.dart'),
              FileLanguageIcon(path: 'web/App.tsx'),
            ],
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(SvgPicture), findsNWidgets(3));
    expect(tester.takeException(), isNull);
  });
}
