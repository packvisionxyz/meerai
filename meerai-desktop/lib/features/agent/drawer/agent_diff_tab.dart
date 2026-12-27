import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../api/workspace_vcs_models.dart';
import '../../../bridge/rust_bridge.dart';
import '../../../shell/ide_launcher.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/workspace_diff_view.dart';
import '../../../ui/widgets/form_dialog.dart';
import '../agent_controller.dart';

class CreatePrDialog extends StatefulWidget {
  const CreatePrDialog({
    super.key,
    required this.initialTitle,
    required this.initialBase,
  });

  final String initialTitle;
  final String initialBase;

  @override
  State<CreatePrDialog> createState() => _CreatePrDialogState();
}

class _CreatePrDialogState extends State<CreatePrDialog> {
  late final TextEditingController _titleCtrl = TextEditingController(
    text: widget.initialTitle,
  );
  final TextEditingController _bodyCtrl = TextEditingController();
  late final TextEditingController _baseCtrl = TextEditingController(
    text: widget.initialBase,
  );

  @override
  void dispose() {
    _titleCtrl.dispose();
    _bodyCtrl.dispose();
    _baseCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return FormDialog(
      title: 'Create Pull Request',
      icon: Icons.merge_type_outlined,
      maxWidth: 440,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            'Title (leave blank to use --fill)',
            style: AppTypography.fieldLabel(colors.mutedForeground),
          ),
          const SizedBox(height: 6),
          TextField(
            controller: _titleCtrl,
            decoration: const InputDecoration(
              hintText: 'Summarize your changes…',
            ),
          ),
          const SizedBox(height: AppSpacing.md),
          Text(
            'Body (optional)',
            style: AppTypography.fieldLabel(colors.mutedForeground),
          ),
          const SizedBox(height: 6),
          TextField(
            controller: _bodyCtrl,
            maxLines: 3,
            minLines: 1,
            decoration: const InputDecoration(
              hintText: 'Describe the changes…',
            ),
          ),
          const SizedBox(height: AppSpacing.md),
          Text(
            'Base branch',
            style: AppTypography.fieldLabel(colors.mutedForeground),
          ),
          const SizedBox(height: 6),
          TextField(
            controller: _baseCtrl,
            style: AppTypography.monoStyle(13.5),
            decoration: const InputDecoration(hintText: 'main'),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop((
            title: _titleCtrl.text,
            body: _bodyCtrl.text,
            base: _baseCtrl.text,
          )),
          child: const Text('Create PR'),
        ),
      ],
    );
  }
}

WorkspaceGitFileDiffInfo _mapAgentDiff(AgentFileDiff diff) {
  return WorkspaceGitFileDiffInfo(
    path: diff.path,
    status: diff.status,
    additions: diff.additions,
    deletions: diff.deletions,
    rows: [
      for (final row in diff.rows)
        WorkspaceGitDiffRowInfo(
          kind: row.kind,
          hunkHeader: row.hunkText,
          left: row.leftLineNo != null || row.leftText != null
              ? WorkspaceGitDiffCellInfo(
                  lineNo: row.leftLineNo,
                  text: row.leftText ?? '',
                )
              : null,
          right: row.rightLineNo != null || row.rightText != null
              ? WorkspaceGitDiffCellInfo(
                  lineNo: row.rightLineNo,
                  text: row.rightText ?? '',
                )
              : null,
        ),
    ],
  );
}

class AgentDiffTab extends StatelessWidget {
  const AgentDiffTab({
    super.key,
    required this.controller,
    this.highlightedLine,
    this.bridge,
    this.onCreatePr,
    this.onOpenArtifact,
    this.onOpenInFiles,
    this.ideLauncher,
  });

  final AgentController controller;
  final int? highlightedLine;
  final MeeraiRustBridge? bridge;
  final VoidCallback? onCreatePr;
  final ValueChanged<String>? onOpenArtifact;
  final ValueChanged<String>? onOpenInFiles;
  final IdeLauncher? ideLauncher;

  @override
  Widget build(BuildContext context) {
    final changes = [
      for (final change in controller.fileChanges)
        WorkspaceGitChangeEntryInfo(
          status: change.status,
          path: change.path,
          staged: change.staged,
          unstaged: change.unstaged,
        ),
    ];
    final selectedDiff = controller.selectedDiff;
    final totals = controller.diffTotals;

    return WorkspaceDiffView(
      changes: changes,
      selectedPath: controller.selectedDiffPath,
      selectedDiff: selectedDiff != null ? _mapAgentDiff(selectedDiff) : null,
      cachedDiffFor: (path) {
        final cached = controller.cachedDiff(path);
        return cached != null ? _mapAgentDiff(cached) : null;
      },
      totals: WorkspaceDiffTotals(
        additions: totals.additions,
        deletions: totals.deletions,
      ),
      workspaceRoot: controller.workspaceRoot,
      highlightedLine: highlightedLine,
      bridge: bridge,
      ideLauncher: ideLauncher,
      onSelectFile: (entry) =>
          unawaited(controller.loadDiff(entry.path, status: entry.status)),
      onToggleStage: (entry) =>
          controller.stageFile(entry.path, stage: !entry.staged),
      onRevertFile: (entry) => controller.revertFile(
        entry.path,
        status: entry.status,
        staged: entry.staged,
        unstaged: entry.unstaged,
      ),
      onRefresh: () => unawaited(controller.refresh()),
      onStageAll: () => controller.applyAllChanges(),
      onCreatePr: onCreatePr,
      onOpenArtifact: onOpenArtifact,
      onOpenInFiles: onOpenInFiles,
      filesPanePersistenceKey: 'agent.diff.files',
      splitRatioPersistenceKey: 'agent.diff.splitRatio',
    );
  }
}
