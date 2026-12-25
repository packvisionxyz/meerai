import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/api/workspace_vcs_models.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/prompt_diff_apply_dialog.dart';
import 'package:meerai_desktop/ui/shared/workspace_changes_panel.dart';
import 'package:meerai_desktop/ui/shared/workspace_checkpoints_panel.dart';

void main() {
  Widget wrap(Widget child) {
    return MaterialApp(
      theme: buildAppTheme(Brightness.dark),
      home: Scaffold(body: Padding(padding: const EdgeInsets.all(16), child: child)),
    );
  }

  testWidgets('lists checkpoints, creates new one, toggles diff, and restores', (
    tester,
  ) async {
    final checkpoints = <WorkspaceCheckpointSummary>[
      const WorkspaceCheckpointSummary(
        id: 'chk-1',
        label: 'Initial baseline',
        commitOid: 'aaa111',
        treeOid: 'bbb222',
        createdAtMs: 1700000000000,
        createdBy: 'operator',
        reason: 'Before refactor',
        snapshotId: 'ssnap_9',
        tags: ['milestone'],
        filesTracked: 4,
        filesChanged: 4,
      ),
    ];
    String? restoredId;
    bool? restoredForce;

    final adapter = WorkspaceCheckpointsAdapter(
      scopeKey: 'studio:proj-1',
      scopeLabel: 'Project Checkpoints',
      description: 'Shared shadow-git history.',
      loadCheckpoints: ({int limit = 50}) async => List.of(checkpoints),
      createCheckpoint: ({
        required String label,
        String? reason,
        String? snapshotId,
        List<String> tags = const [],
      }) async {
        final created = WorkspaceCheckpointSummary(
          id: 'chk-2',
          label: label,
          commitOid: 'ccc333',
          treeOid: 'ddd444',
          createdAtMs: 1700000005000,
          createdBy: 'operator',
          reason: reason,
          filesTracked: 5,
          filesChanged: 1,
        );
        checkpoints.insert(0, created);
        return created;
      },
      diffCheckpoint: (
        String fromRef, {
        String? toRef,
        bool includePatch = true,
      }) async =>
          WorkspaceCheckpointDiff(
            fromRef: fromRef,
            toRef: 'working_tree',
            filesChanged: 1,
            files: const [
              WorkspaceCheckpointDiffEntry(
                path: 'README.md',
                kind: 'modified',
                addedLines: 2,
                deletedLines: 1,
              ),
            ],
            patch: '@@ -1 +1,2 @@\n-old\n+new\n',
          ),
      restoreCheckpoint: (
        String checkpointId, {
        List<String>? paths,
        String? reason,
        bool force = false,
      }) async {
        restoredId = checkpointId;
        restoredForce = force;
        return WorkspaceCheckpointRestoreReport(
          restoredTo: checkpoints.last,
          safetyCheckpoint: const WorkspaceCheckpointSummary(
            id: 'chk-safety',
            label: 'auto-pre-restore (chk-1)',
            commitOid: 'eee555',
            treeOid: 'fff666',
            createdAtMs: 1700000010000,
            createdBy: 'operator',
            filesTracked: 5,
            filesChanged: 1,
          ),
          filesRestored: 1,
          filesDeleted: 0,
        );
      },
    );

    await tester.pumpWidget(wrap(WorkspaceCheckpointsPanel(adapter: adapter)));
    await tester.pumpAndSettle();

    expect(find.text('Initial baseline'), findsOneWidget);
    expect(find.text('Snap ssnap_9'), findsOneWidget);
    expect(find.text('milestone'), findsOneWidget);

    await tester.tap(find.byKey(const Key('checkpoint-diff-chk-1')));
    await tester.pumpAndSettle();
    expect(find.text('README.md'), findsOneWidget);
    expect(find.textContaining('+new'), findsOneWidget);

    await tester.tap(find.byKey(const Key('checkpoints-new-btn')));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const Key('checkpoint-label-input')),
      'After polish',
    );
    await tester.tap(find.byKey(const Key('checkpoint-create-submit')));
    await tester.pumpAndSettle();
    expect(find.text('After polish'), findsOneWidget);

    await tester.tap(find.byKey(const Key('checkpoint-restore-chk-1')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Restore').last);
    await tester.pumpAndSettle();
    expect(restoredId, 'chk-1');
    expect(restoredForce, isFalse);
    expect(find.textContaining('chk-safety'), findsOneWidget);
  });

  testWidgets('displays worktrees with diff, apply, and discard flows', (
    tester,
  ) async {
    var applied = false;
    var discarded = false;
    final worktrees = <WorkspaceWorktreeItem>[
      const WorkspaceWorktreeItem(
        id: 'agent-1',
        label: 'Dev Worker',
        role: 'developer',
        path: '/tmp/wt/agent-1',
        exists: true,
        dirty: true,
        changedFiles: ['src/app.rs'],
      ),
    ];

    final adapter = WorkspaceCheckpointsAdapter(
      scopeKey: 'hub:/tmp/ws',
      scopeLabel: 'Workspace Checkpoints',
      description: 'Hub checkpoints & worktrees.',
      loadCheckpoints: ({int limit = 50}) async => const [],
      createCheckpoint: ({
        required String label,
        String? reason,
        String? snapshotId,
        List<String> tags = const [],
      }) async =>
          throw UnimplementedError(),
      diffCheckpoint: (fromRef, {toRef, includePatch = true}) async =>
          throw UnimplementedError(),
      restoreCheckpoint: (checkpointId, {paths, reason, force = false}) async =>
          throw UnimplementedError(),
      loadWorktrees: () async => List.of(worktrees),
      diffWorktree: (id, {includePatch = true}) async => WorkspaceWorktreeDiff(
        id: id,
        path: '/tmp/wt/agent-1',
        filesChanged: 1,
        files: const [
          WorkspaceCheckpointDiffEntry(
            path: 'src/app.rs',
            kind: 'modified',
            addedLines: 1,
            deletedLines: 0,
          ),
        ],
        patch: '+fn ok() {}\n',
      ),
      applyWorktree: (id, {removeAfter = true}) async {
        applied = true;
        return const WorkspaceWorktreeApplyReport(
          id: 'agent-1',
          safetyCheckpoint: WorkspaceCheckpointSummary(
            id: 'chk-s',
            label: 'auto-pre-apply',
            commitOid: '1',
            treeOid: '2',
            createdAtMs: 1,
            createdBy: 'operator',
            filesTracked: 1,
            filesChanged: 0,
          ),
          appliedCheckpoint: WorkspaceCheckpointSummary(
            id: 'chk-a',
            label: 'applied worktree',
            commitOid: '3',
            treeOid: '4',
            createdAtMs: 2,
            createdBy: 'operator',
            filesTracked: 1,
            filesChanged: 1,
          ),
          filesApplied: 1,
          filesDeleted: 0,
          worktreeRemoved: true,
        );
      },
      discardWorktree: (id) async {
        discarded = true;
        worktrees.clear();
      },
    );

    await tester.pumpWidget(wrap(WorkspaceCheckpointsPanel(adapter: adapter)));
    await tester.pumpAndSettle();

    expect(find.text('Dev Worker'), findsOneWidget);
    await tester.tap(find.byKey(const Key('worktree-diff-agent-1')));
    await tester.pumpAndSettle();
    expect(find.text('src/app.rs'), findsOneWidget);

    await tester.tap(find.byKey(const Key('worktree-apply-agent-1')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Apply Changes'));
    await tester.pumpAndSettle();
    expect(applied, isTrue);

    await tester.tap(find.byKey(const Key('worktree-discard-agent-1')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Discard').last);
    await tester.pumpAndSettle();
    expect(discarded, isTrue);
  });

  testWidgets('lists git changes, opens diff, and toggles staging', (
    tester,
  ) async {
    String? stagedPath;
    bool? stagedValue;
    var isStaged = false;

    final adapter = WorkspaceChangesAdapter(
      listChanges: () async => WorkspaceGitChangesInfo(
        scopeId: 'ws-1',
        isGitRepo: true,
        entries: [
          WorkspaceGitChangeEntryInfo(
            status: 'M',
            path: 'lib/main.dart',
            staged: isStaged,
            unstaged: !isStaged,
          ),
        ],
      ),
      getFileDiff: ({required path, status = 'M'}) async =>
          WorkspaceGitFileDiffInfo(
            path: path,
            status: status,
            additions: 1,
            deletions: 1,
            rows: const [
              WorkspaceGitDiffRowInfo(
                kind: 'removed',
                left: WorkspaceGitDiffCellInfo(lineNo: 1, text: 'old line'),
              ),
              WorkspaceGitDiffRowInfo(
                kind: 'added',
                right: WorkspaceGitDiffCellInfo(lineNo: 1, text: 'new line'),
              ),
            ],
          ),
      stageFile: ({required path, required staged}) async {
        stagedPath = path;
        stagedValue = staged;
        isStaged = staged;
      },
    );

    await tester.pumpWidget(
      wrap(
        WorkspaceChangesPanel(
          adapter: adapter,
          keyPrefix: 'hub',
          embedded: true,
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('lib/main.dart'), findsOneWidget);
    await tester.tap(find.text('lib/main.dart'));
    await tester.pumpAndSettle();
    expect(find.text('new line'), findsOneWidget);

    await tester.tap(find.byKey(const Key('hub-git-stage-lib/main.dart')));
    await tester.pumpAndSettle();
    expect(stagedPath, 'lib/main.dart');
    expect(stagedValue, isTrue);
    expect(find.text('Unstage'), findsOneWidget);
  });

  testWidgets('previews prompt diff and applies with baseSha256', (
    tester,
  ) async {
    String? receivedPrompt;
    String? appliedContent;
    String? appliedBaseSha;
    WorkspaceDocApplyResultInfo? result;

    final adapter = WorkspaceDocProposalAdapter(
      propose: (prompt) async {
        receivedPrompt = prompt;
        return const WorkspaceDocProposalInfo(
          relPath: 'AGENTS.md',
          baseSha256: 'sha-base-123',
          proposedContent: '# Rules\n- Keep responses concise.\n',
          diffLines: [
            WorkspaceDocDiffLineInfo(kind: 'context', text: '# Rules'),
            WorkspaceDocDiffLineInfo(
              kind: 'added',
              text: '- Keep responses concise.',
            ),
          ],
          generatedBy: 'structured',
        );
      },
      apply: ({required content, baseSha256}) async {
        appliedContent = content;
        appliedBaseSha = baseSha256;
        return WorkspaceDocApplyResultInfo(
          content: content,
          sha256: 'sha-next-456',
          checkpointId: 'chk-99',
        );
      },
    );

    await tester.pumpWidget(
      wrap(
        Builder(
          builder: (context) => FilledButton(
            onPressed: () async {
              result = await PromptDiffApplyDialog.show(
                context,
                adapter: adapter,
                title: 'Update Workspace Instructions',
                keyPrefix: 'hub-instructions',
              );
            },
            child: const Text('Open'),
          ),
        ),
      ),
    );

    await tester.tap(find.text('Open'));
    await tester.pumpAndSettle();

    await tester.enterText(
      find.byKey(const Key('hub-instructions-prompt-input')),
      'Keep responses concise.',
    );
    await tester.tap(find.byKey(const Key('hub-instructions-preview-btn')));
    await tester.pumpAndSettle();

    expect(receivedPrompt, 'Keep responses concise.');
    expect(find.text('+- Keep responses concise.'), findsOneWidget);

    await tester.tap(find.byKey(const Key('hub-instructions-apply-btn')));
    await tester.pumpAndSettle();

    expect(appliedContent, '# Rules\n- Keep responses concise.\n');
    expect(appliedBaseSha, 'sha-base-123');
    expect(result?.checkpointId, 'chk-99');
  });
}
