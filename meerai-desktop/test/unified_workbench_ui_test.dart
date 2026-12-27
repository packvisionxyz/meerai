import 'dart:async';
import 'dart:ui' show PointerDeviceKind;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/bridge/rust_bridge.dart';
import 'package:meerai_desktop/features/hub/hub_agent_inspector.dart';
import 'package:meerai_desktop/features/hub/hub_controller.dart';
import 'package:meerai_desktop/shell/shell_chrome_state.dart';
import 'package:meerai_desktop/shell/shell_notifications_dialog.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/widgets/approval_card.dart';
import 'package:meerai_desktop/ui/widgets/approval_mode_menu.dart';
import 'package:meerai_desktop/ui/widgets/composer.dart';
import 'package:meerai_desktop/ui/widgets/copy_button.dart';
import 'package:meerai_desktop/ui/widgets/drawer_tab_controller.dart';
import 'package:meerai_desktop/ui/widgets/drawer_terminal_pane.dart';
import 'package:meerai_desktop/ui/widgets/popup_menu.dart';
import 'package:meerai_desktop/ui/widgets/question_prompt_card.dart';
import 'package:meerai_desktop/ui/widgets/rail_chrome.dart';
import 'package:meerai_desktop/ui/widgets/rail_session_summary.dart';
import 'package:meerai_desktop/ui/widgets/review_card.dart';
import 'package:meerai_desktop/ui/widgets/split_desk.dart';
import 'package:meerai_desktop/ui/widgets/status_badge.dart';
import 'package:meerai_desktop/ui/widgets/tabbed_drawer_shell.dart';
import 'package:meerai_desktop/ui/widgets/workbench_header.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';

import 'package:meerai_desktop/api/hub_api_client.dart';
import 'package:meerai_desktop/api/server_target.dart';

enum _TestDrawerKind { files, terminal }

class _StubHubApiClient extends HubApiClient {
  _StubHubApiClient()
    : super(target: ServerTarget(baseUri: Uri.parse('http://127.0.0.1:28899')));
}

Widget _wrap(Widget child, {Size size = const Size(1100, 720)}) {
  return MaterialApp(
    theme: buildAppTheme(Brightness.dark),
    home: Scaffold(
      body: SizedBox(width: size.width, height: size.height, child: child),
    ),
  );
}

void main() {
  testWidgets('ToolApprovalCard renders selectable detail and fires actions', (
    tester,
  ) async {
    var allowed = false;
    String? capturedReason;
    await tester.pumpWidget(
      _wrap(
        Builder(
          builder: (context) => ToolApprovalCard(
            cardKey: const Key('test-approval-card'),
            title: 'Run shell command',
            detail: 'rm -rf build/',
            effect: 'execute',
            actions: [
              ApprovalCardAction(
                key: const Key('test-allow'),
                label: 'Allow once',
                style: ApprovalActionStyle.primary,
                onPressed: () => allowed = true,
              ),
              ApprovalCardAction(
                key: const Key('test-deny-reason'),
                label: 'Deny with reason…',
                style: ApprovalActionStyle.secondary,
                onPressed: () async {
                  capturedReason = await showDenyReasonDialog(
                    context,
                    inputKey: const Key('deny-input'),
                    submitKey: const Key('deny-submit'),
                  );
                },
              ),
            ],
          ),
        ),
      ),
    );

    expect(find.byType(SelectableText), findsOneWidget);
    expect(find.text('rm -rf build/'), findsOneWidget);
    expect(find.text('execute'), findsOneWidget);

    await tester.tap(find.byKey(const Key('test-allow')));
    await tester.pump();
    expect(allowed, isTrue);

    await tester.tap(find.byKey(const Key('test-deny-reason')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('deny-input')), 'Too risky');
    await tester.tap(find.byKey(const Key('deny-submit')));
    await tester.pumpAndSettle();
    expect(capturedReason, 'Too risky');
  });

  testWidgets('InteractiveQuestionCard preserves headers and requireAllAnswers', (
    tester,
  ) async {
    List<Map<String, dynamic>>? submitted;
    await tester.pumpWidget(
      _wrap(
        InteractiveQuestionCard(
          cardKey: const Key('test-q-card'),
          requireAllAnswers: true,
          submitLabel: 'Reply',
          questions: const [
            QuestionPromptSpec(
              header: 'Target',
              question: 'Which platform?',
              options: [QuestionOptionSpec(label: 'macOS')],
            ),
            QuestionPromptSpec(
              header: 'Mode',
              question: 'Which mode?',
              options: [QuestionOptionSpec(label: 'Release')],
            ),
          ],
          onSubmit: (answers) async => submitted = answers,
          onCancel: () async {},
        ),
      ),
    );

    expect(find.text('Target'), findsOneWidget);
    expect(find.text('Mode'), findsOneWidget);
    expect(
      tester
          .widget<FilledButton>(find.widgetWithText(FilledButton, 'Reply'))
          .onPressed,
      isNull,
    );

    await tester.tap(find.text('macOS'));
    await tester.pump();
    expect(
      tester
          .widget<FilledButton>(find.widgetWithText(FilledButton, 'Reply'))
          .onPressed,
      isNull,
    );

    await tester.tap(find.text('Release'));
    await tester.pump();
    await tester.tap(find.text('Reply'));
    await tester.pumpAndSettle();
    expect(submitted?.length, 2);
  });

  testWidgets('ReviewCard renders metadata, detail, and busy action gating', (
    tester,
  ) async {
    var primaryCalls = 0;
    var inspectCalls = 0;
    await tester.pumpWidget(
      _wrap(
        ReviewCard(
          cardKey: const Key('rc-1'),
          tone: AppTone.info,
          icon: Icons.difference_outlined,
          busy: true,
          title: 'Add shader',
          subtitle: '2 files changed',
          headerTrailing: const StatusBadge(
            label: 'AI Reviewing',
            tone: AppTone.info,
          ),
          metaBadges: const [
            StatusBadge(label: 'Round 1/3', tone: AppTone.neutral),
          ],
          detail: 'src/hero.wgsl',
          actions: [
            ReviewCardAction(
              key: const Key('rc-primary'),
              label: 'Apply & Commit',
              style: ReviewCardActionStyle.primary,
              onPressed: () => primaryCalls++,
            ),
            ReviewCardAction(
              key: const Key('rc-inspect'),
              label: 'Inspect Diff',
              style: ReviewCardActionStyle.secondary,
              allowWhileBusy: true,
              onPressed: () => inspectCalls++,
            ),
          ],
        ),
      ),
    );

    expect(find.text('Add shader'), findsOneWidget);
    expect(find.text('2 files changed'), findsOneWidget);
    expect(find.text('AI Reviewing'), findsOneWidget);
    expect(find.text('Round 1/3'), findsOneWidget);
    expect(find.text('src/hero.wgsl'), findsOneWidget);

    expect(
      tester.widget<FilledButton>(find.byKey(const Key('rc-primary'))).onPressed,
      isNull,
    );
    await tester.tap(find.byKey(const Key('rc-inspect')));
    await tester.pump();
    expect(primaryCalls, 0);
    expect(inspectCalls, 1);
  });

  testWidgets(
    'PermissionReviewCard shows badges, busyApproveLabel, and prevents double-tap',
    (tester) async {
      final pending = Completer<void>();
      var approveCalls = 0;
      var denyCalls = 0;

      await tester.pumpWidget(
        _wrap(
          PermissionReviewCard(
            cardKey: const Key('prc-1'),
            approveKey: const Key('prc-approve'),
            denyKey: const Key('prc-deny'),
            kind: 'binary',
            title: 'Install uv',
            reason: 'Required for script',
            actorLabel: 'helper',
            kindBadge: 'BINARY',
            approveLabel: 'Install',
            busyApproveLabel: 'Installing…',
            onApprove: () {
              approveCalls++;
              return pending.future;
            },
            onDeny: () async => denyCalls++,
          ),
        ),
      );

      expect(find.text('helper'), findsOneWidget);
      expect(find.text('BINARY'), findsOneWidget);
      expect(find.text('Install'), findsOneWidget);

      await tester.tap(find.byKey(const Key('prc-approve')));
      await tester.pump();
      expect(find.text('Installing…'), findsOneWidget);
      expect(
        tester
            .widget<FilledButton>(find.byKey(const Key('prc-approve')))
            .onPressed,
        isNull,
      );
      expect(
        tester
            .widget<OutlinedButton>(find.byKey(const Key('prc-deny')))
            .onPressed,
        isNull,
      );

      pending.complete();
      await tester.pump();
      expect(find.text('Install'), findsOneWidget);
      expect(approveCalls, 1);

      await tester.tap(find.byKey(const Key('prc-deny')));
      await tester.pump();
      expect(denyCalls, 1);
    },
  );

  testWidgets(
    'SessionToolApprovalCard supports omitted Cancel turn, custom labels, headerTrailing, and extraBody',
    (tester) async {
      await tester.pumpWidget(
        _wrap(
          SessionToolApprovalCard(
            title: 'Write file',
            detail: 'README.md',
            effect: 'write',
            headerTrailing: const StatusBadge(
              label: 'coder',
              tone: AppTone.neutral,
            ),
            extraBody: const StatusBadge(
              label: 'Interrupted',
              tone: AppTone.warning,
            ),
            allowOnceLabel: 'Approve',
            allowTurnLabel: 'Allow for turn',
            allowSessionLabel: 'Allow for this chat',
            declineLabel: 'Reject',
            declineWithReasonLabel: 'Reject with reason…',
            onAllowOnce: () async {},
            onAllowTurn: () async {},
            onAllowSession: () async {},
            onDecline: () async {},
            onDeclineWithReason: (_) async {},
            onCancelTurn: null,
          ),
        ),
      );

      expect(find.text('coder'), findsOneWidget);
      expect(find.text('write'), findsOneWidget);
      expect(find.text('Interrupted'), findsOneWidget);
      expect(find.text('Approve'), findsOneWidget);
      expect(find.text('Allow for turn'), findsOneWidget);
      expect(find.text('Allow for this chat'), findsOneWidget);
      expect(find.text('Reject'), findsOneWidget);
      expect(find.text('Reject with reason…'), findsOneWidget);
      expect(find.text('Cancel turn'), findsNothing);
    },
  );

  testWidgets('ApprovalModeMenu hides chevron and cycles ask -> auto -> plan -> ask on tap', (
    tester,
  ) async {
    var mode = 'ask';
    await tester.pumpWidget(
      StatefulBuilder(
        builder: (context, setState) => _wrap(
          Align(
            alignment: Alignment.topLeft,
            child: ApprovalModeMenu(
              menuKey: const Key('mode-menu'),
              currentMode: mode,
              onSelected: (next) => setState(() => mode = next),
            ),
          ),
        ),
      ),
    );

    final chip = tester.widget<ComposerChip>(find.byType(ComposerChip));
    expect(chip.showChevron, isFalse);
    expect(find.text('Ask'), findsOneWidget);

    await tester.tap(find.byKey(const Key('mode-menu')));
    await tester.pump();
    expect(mode, 'auto');
    expect(find.text('Auto'), findsOneWidget);

    await tester.tap(find.byKey(const Key('mode-menu')));
    await tester.pump();
    expect(mode, 'plan');
    expect(find.text('Plan'), findsOneWidget);

    await tester.tap(find.byKey(const Key('mode-menu')));
    await tester.pump();
    expect(mode, 'ask');
    expect(find.text('Ask'), findsOneWidget);
  });

  test('DrawerTabController opens, deduplicates, tracks files, and closes', () {
    final ctrl = DrawerTabController<_TestDrawerKind>(idPrefix: 't');
    final first = ctrl.openKind(
      _TestDrawerKind.files,
      titleBuilder: (_, _) => 'Files',
    );
    final dup = ctrl.openKind(
      _TestDrawerKind.files,
      titleBuilder: (_, _) => 'Files',
    );
    expect(dup.id, first.id);
    expect(ctrl.tabs.length, 1);

    ctrl.openFileAtLine(
      'lib/main.dart',
      12,
      filesKind: _TestDrawerKind.files,
      filesTitle: 'Files',
    );
    expect(ctrl.fileOpenRequest?.path, 'lib/main.dart');
    expect(ctrl.fileOpenRequest?.line, 12);

    final term = ctrl.openKind(
      _TestDrawerKind.terminal,
      titleBuilder: (_, c) => 'Terminal ${c + 1}',
      allowDuplicate: true,
    );
    expect(ctrl.tabs.length, 2);
    expect(ctrl.activeTabId, term.id);

    expect(ctrl.closeTab(term.id), isFalse);
    expect(ctrl.closeTab(first.id), isTrue);
    ctrl.dispose();
  });

  testWidgets('DrawerTerminalPane displays non-sandbox warning banner', (
    tester,
  ) async {
    await tester.pumpWidget(
      _wrap(
        const DrawerTerminalPane(workingDirectory: '/tmp'),
      ),
    );
    expect(
      find.text(
        'Local terminal runs under your OS user account. This is NOT a sandbox.',
      ),
      findsOneWidget,
    );
  });

  testWidgets('SplitDesk switches between split and single pane by width', (
    tester,
  ) async {
    addTearDown(tester.view.reset);
    tester.view.devicePixelRatio = 1.0;
    tester.view.physicalSize = const Size(1100, 600);

    var showSecondary = false;
    Widget buildDesk() {
      return _wrap(
        StatefulBuilder(
          builder: (context, setState) => SplitDesk(
            splitKey: const Key('split-view'),
            singlePaneKey: const Key('single-view'),
            primaryLabel: 'Stage',
            secondaryLabel: 'Chat',
            secondaryWidth: 380,
            onSecondaryWidthChanged: (_) {},
            narrowShowSecondary: showSecondary,
            onNarrowShowSecondaryChanged: (v) =>
                setState(() => showSecondary = v),
            primary: const Text('PRIMARY'),
            secondary: const Text('SECONDARY'),
          ),
        ),
        size: const Size(1100, 600),
      );
    }

    await tester.pumpWidget(buildDesk());
    expect(find.byKey(const Key('split-view')), findsOneWidget);
    expect(find.text('PRIMARY'), findsOneWidget);
    expect(find.text('SECONDARY'), findsOneWidget);

    tester.view.physicalSize = const Size(700, 600);
    await tester.pumpWidget(
      _wrap(
        StatefulBuilder(
          builder: (context, setState) => SplitDesk(
            splitKey: const Key('split-view'),
            singlePaneKey: const Key('single-view'),
            primaryLabel: 'Stage',
            secondaryLabel: 'Chat',
            secondaryWidth: 380,
            onSecondaryWidthChanged: (_) {},
            narrowShowSecondary: showSecondary,
            onNarrowShowSecondaryChanged: (v) =>
                setState(() => showSecondary = v),
            primary: const Text('PRIMARY'),
            secondary: const Text('SECONDARY'),
          ),
        ),
        size: const Size(700, 600),
      ),
    );
    expect(find.byKey(const Key('single-view')), findsOneWidget);
    expect(find.text('PRIMARY'), findsOneWidget);
    expect(find.text('SECONDARY'), findsNothing);
    await tester.tap(find.text('Chat'));
    await tester.pump();
    expect(find.text('SECONDARY'), findsOneWidget);
  });

  testWidgets('WorkbenchHeader and RailSettingsFooter render cleanly', (
    tester,
  ) async {
    var settingsTapped = false;
    await tester.pumpWidget(
      _wrap(
        Column(
          children: [
            const WorkbenchHeader(
              height: 40,
              showBottomBorder: true,
              leading: Icon(Icons.folder_outlined, size: 15),
              center: Text('Workspace'),
            ),
            RailSettingsFooter(onTap: () => settingsTapped = true),
          ],
        ),
      ),
    );
    expect(find.text('Workspace'), findsOneWidget);
    await tester.tap(find.byKey(const Key('open-settings-button')));
    expect(settingsTapped, isTrue);
  });

  testWidgets(
    'Hub Behaviors inspector renders Delete helper button exactly once',
    (tester) async {
      final hub = HubController(client: _StubHubApiClient());
      addTearDown(hub.dispose);
      final stoppedHelper = HubAgent(
        id: 'w-1',
        workspace: '/tmp/ws',
        name: 'Researcher',
        role: 'worker',
        workerType: 'research',
        state: 'terminated',
        approvalMode: 'ask',
      );

      await tester.pumpWidget(
        _wrap(
          HubAgentInspectorPanel(
            controller: hub,
            agent: stoppedHelper,
            tab: HubInspectorTab.behaviors,
            onTabChanged: (_) {},
            onClose: () {},
          ),
        ),
      );

      expect(find.text('Delete helper'), findsOneWidget);
    },
  );

  testWidgets(
    'NotificationsCenterDialog surfaces Studio review items and invokes callback',
    (tester) async {
      final chrome = ShellChromeState();
      chrome.updateStudioRuntimeState(needsReviewCount: 2);
      final daemon = DaemonController();
      addTearDown(chrome.dispose);
      addTearDown(daemon.dispose);
      var openedStudio = false;

      await tester.pumpWidget(
        _wrap(
          NotificationsCenterDialog(
            chrome: chrome,
            daemonController: daemon,
            onOpenAgent: () {},
            onOpenStudioReview: () => openedStudio = true,
            onOpenHubAttention: () {},
            onOpenHubNotification: (_) {},
          ),
        ),
      );

      expect(find.text('2 Studio items need review'), findsOneWidget);
      await tester.tap(find.byKey(const Key('notifications-studio-review-row')));
      await tester.pumpAndSettle();
      expect(openedStudio, isTrue);
    },
  );

  test('formatRailSessionTitle normalizes empty and raw session IDs', () {
    expect(formatRailSessionTitle(null, fallback: 'New chat'), 'New chat');
    expect(formatRailSessionTitle('   ', fallback: 'New chat'), 'New chat');
    expect(
      formatRailSessionTitle('ses-1234abcd-ef56', fallback: 'New task'),
      'New task',
    );
    expect(
      formatRailSessionTitle('thr_deadbeef-01', fallback: 'New session'),
      'New session',
    );
    expect(
      formatRailSessionTitle('  Ship release  ', fallback: 'New chat'),
      'Ship release',
    );
  });

  testWidgets(
    'RailSessionRow handles loading, attention, hover replacement, hover summary, and summary modal',
    (tester) async {
      final twoHoursAgo = DateTime.now()
          .subtract(const Duration(hours: 2))
          .millisecondsSinceEpoch;
      var opened = false;
      await tester.pumpWidget(
        _wrap(
          SizedBox(
            width: 260,
            child: Column(
              children: [
                RailSessionRow(
                  rowKey: const Key('r-selected'),
                  title: 'Selected row',
                  selected: true,
                  updatedAtMs: twoHoursAgo,
                  summary: RailSessionSummary(
                    id: 'ses-selected',
                    title: 'Selected row full title',
                    modeLabel: 'Agent',
                    status: RailSessionStatus.idle,
                    workspaceLabel: 'meerai',
                    workspacePath: '/tmp/meerai',
                    updatedAtMs: twoHoursAgo,
                  ),
                  menuKey: const Key('m-selected'),
                  menuTooltip: 'Actions',
                  menuItems: const [MenuItem(value: 'open', label: 'Open')],
                  onMenuSelected: (_) {},
                  deleteKey: const Key('d-selected'),
                  deleteTooltip: 'Delete',
                  onDelete: () {},
                ),
                RailSessionRow(
                  rowKey: const Key('r-idle'),
                  title: 'Idle row',
                  selected: false,
                  updatedAtMs: twoHoursAgo,
                  onTap: () => opened = true,
                  summary: RailSessionSummary(
                    id: 'ses-idle',
                    title: 'Idle row full title',
                    modeLabel: 'Studio',
                    status: RailSessionStatus.working,
                    workspaceLabel: 'meerai',
                    contextLabel: 'Chat',
                    roleLabel: 'Director',
                    updatedAtMs: twoHoursAgo,
                  ),
                  menuKey: const Key('m-idle'),
                  menuTooltip: 'Actions',
                  menuItems: const [MenuItem(value: 'open', label: 'Open')],
                  onMenuSelected: (_) {},
                  deleteKey: const Key('d-idle'),
                  deleteTooltip: 'Delete',
                  onDelete: () {},
                ),
                RailSessionRow(
                  rowKey: const Key('r-working'),
                  title: 'Working row',
                  selected: false,
                  isWorking: true,
                  workingIndicatorKey: const Key('w-working'),
                  hasPendingAttention: true,
                  menuKey: const Key('m-working'),
                  menuTooltip: 'Actions',
                  menuItems: const [MenuItem(value: 'open', label: 'Open')],
                  onMenuSelected: (_) {},
                  deleteKey: const Key('d-working'),
                  deleteTooltip: 'Delete',
                  onDelete: () {},
                ),
                RailSessionRow(
                  rowKey: const Key('r-attention'),
                  title: 'Attention row',
                  selected: false,
                  hasPendingAttention: true,
                  updatedAtMs: twoHoursAgo,
                  menuKey: const Key('m-attention'),
                  menuTooltip: 'Actions',
                  menuItems: const [MenuItem(value: 'open', label: 'Open')],
                  onMenuSelected: (_) {},
                  deleteKey: const Key('d-attention'),
                  deleteTooltip: 'Delete',
                  onDelete: () {},
                ),
              ],
            ),
          ),
        ),
      );

      final selectedTimeOpacity = tester.widget<AnimatedOpacity>(
        find
            .ancestor(
              of: find.descendant(
                of: find.byKey(const Key('r-selected')),
                matching: find.text('2h'),
              ),
              matching: find.byType(AnimatedOpacity),
            )
            .first,
      );
      final selectedDeleteOpacity = tester.widget<AnimatedOpacity>(
        find
            .ancestor(
              of: find.byKey(const Key('d-selected')),
              matching: find.byType(AnimatedOpacity),
            )
            .first,
      );
      expect(selectedTimeOpacity.opacity, 1.0);
      expect(selectedDeleteOpacity.opacity, 0.0);

      final idleTimeOpacity = tester.widget<AnimatedOpacity>(
        find
            .ancestor(
              of: find.descendant(
                of: find.byKey(const Key('r-idle')),
                matching: find.text('2h'),
              ),
              matching: find.byType(AnimatedOpacity),
            )
            .first,
      );
      expect(idleTimeOpacity.opacity, 1.0);

      final idleDeleteOpacity = tester.widget<AnimatedOpacity>(
        find
            .ancestor(
              of: find.byKey(const Key('d-idle')),
              matching: find.byType(AnimatedOpacity),
            )
            .first,
      );
      expect(idleDeleteOpacity.opacity, 0.0);

      final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
      addTearDown(gesture.removePointer);
      await gesture.addPointer(location: Offset.zero);
      await gesture.moveTo(tester.getCenter(find.byKey(const Key('r-idle'))));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      final hoveredTimeOpacity = tester.widget<AnimatedOpacity>(
        find
            .ancestor(
              of: find.descendant(
                of: find.byKey(const Key('r-idle')),
                matching: find.text('2h'),
              ),
              matching: find.byType(AnimatedOpacity),
            )
            .first,
      );
      final hoveredDeleteOpacity = tester.widget<AnimatedOpacity>(
        find
            .ancestor(
              of: find.byKey(const Key('d-idle')),
              matching: find.byType(AnimatedOpacity),
            )
            .first,
      );
      expect(hoveredTimeOpacity.opacity, 0.0);
      expect(hoveredDeleteOpacity.opacity, 1.0);

      await tester.pump(const Duration(milliseconds: 250));
      expect(
        find.byKey(const Key('session-hover-summary-ses-idle')),
        findsOneWidget,
      );
      expect(find.text('Idle row full title'), findsOneWidget);
      expect(find.text('meerai · Chat'), findsOneWidget);
      expect(find.text('Working'), findsOneWidget);

      await gesture.moveTo(const Offset(500, 500));
      await tester.pump();
      expect(
        find.byKey(const Key('session-hover-summary-ses-idle')),
        findsNothing,
      );

      await tester.tap(find.byKey(const Key('m-idle')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      await tester.tap(find.byKey(const Key('session-summary-menu-ses-idle')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));

      expect(find.byKey(const Key('session-summary-dialog')), findsOneWidget);
      expect(find.text('Idle row full title'), findsOneWidget);
      expect(find.text('Studio session'), findsOneWidget);
      expect(find.text('Director'), findsOneWidget);
      expect(find.byKey(const Key('session-summary-open-btn')), findsOneWidget);
      await tester.tap(find.byKey(const Key('session-summary-open-btn')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 200));
      expect(opened, isTrue);
      expect(find.byKey(const Key('session-summary-dialog')), findsNothing);

      expect(
        find.descendant(
          of: find.byKey(const Key('r-working')),
          matching: find.byType(WorkingDotsIndicator),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('r-working')),
          matching: find.byType(PulsingDot),
        ),
        findsNothing,
      );

      expect(
        find.descendant(
          of: find.byKey(const Key('r-attention')),
          matching: find.byType(PulsingDot),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: find.byKey(const Key('r-attention')),
          matching: find.byType(SessionStatusDot),
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'TabbedDrawerShell confirms closing terminal only when foreground runs',
    (tester) async {
      final foregroundById = <String, PtyForegroundProcess>{
        'term-idle': PtyForegroundProcess.idle,
        'term-busy': const PtyForegroundProcess(
          pid: 4242,
          running: true,
          command: 'npm',
        ),
      };
      final tabs = <DrawerTabInstance<_TestDrawerKind>>[
        const DrawerTabInstance(
          id: 'files-1',
          kind: _TestDrawerKind.files,
          title: 'Files',
        ),
        const DrawerTabInstance(
          id: 'term-idle',
          kind: _TestDrawerKind.terminal,
          title: 'Terminal',
        ),
        const DrawerTabInstance(
          id: 'term-busy',
          kind: _TestDrawerKind.terminal,
          title: 'Terminal 2',
        ),
      ];
      final closed = <String>[];

      Widget buildShell(StateSetter setState) {
        return TabbedDrawerShell<_TestDrawerKind>(
          tabs: List<DrawerTabInstance<_TestDrawerKind>>.from(tabs),
          activeTabId: tabs.isNotEmpty ? tabs.first.id : null,
          onSelectTab: (_) {},
          onCloseTab: (id) {
            closed.add(id);
            setState(() {
              tabs.removeWhere((t) => t.id == id);
            });
          },
          onNewLauncherTab: () {},
          onClosePane: () {},
          iconForKind: (kind) => kind == _TestDrawerKind.terminal
              ? Icons.terminal
              : Icons.folder_outlined,
          terminalKind: _TestDrawerKind.terminal,
          workingDirectory: '/tmp',
          launcherBuilder: (_) => const Text('LAUNCHER'),
          tabContentBuilder: (_, tab, _) => Text(tab.title),
          closeKeyBuilder: (tab) => Key('close-${tab.id}'),
          terminalFallbackBuilder: (_) => const Text('TERMINAL'),
          extraTerminalCheck: () => true,
          inspectTerminalForeground: (id) =>
              foregroundById[id] ?? PtyForegroundProcess.idle,
        );
      }

      await tester.pumpWidget(
        _wrap(
          StatefulBuilder(
            builder: (_, setState) => buildShell(setState),
          ),
        ),
      );

      await tester.tap(find.byKey(const Key('close-files-1')));
      await tester.pumpAndSettle();
      expect(find.text('Close terminal?'), findsNothing);
      expect(closed, ['files-1']);

      await tester.tap(find.byKey(const Key('close-term-idle')));
      await tester.pumpAndSettle();
      expect(find.text('Close terminal?'), findsNothing);
      expect(closed, ['files-1', 'term-idle']);

      await tester.tap(find.byKey(const Key('close-term-busy')));
      await tester.pumpAndSettle();
      expect(find.text('Close terminal?'), findsOneWidget);
      expect(find.textContaining('"npm"'), findsOneWidget);
      expect(closed, ['files-1', 'term-idle']);

      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      expect(find.text('Close terminal?'), findsNothing);
      expect(closed, ['files-1', 'term-idle']);

      await tester.tap(find.byKey(const Key('close-term-busy')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('confirm-close-terminal-button')));
      await tester.pumpAndSettle();
      expect(closed, ['files-1', 'term-idle', 'term-busy']);
    },
  );
}
