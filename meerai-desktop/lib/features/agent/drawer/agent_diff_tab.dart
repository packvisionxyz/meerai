import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../../api/protocol_models.dart';
import '../../../bridge/rust_bridge.dart';
import '../../../shell/ide_launcher.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/app_divider.dart';
import '../../../ui/widgets/app_icons.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/file_language_icon.dart';
import '../../../ui/widgets/form_dialog.dart';
import '../../../ui/widgets/open_ide_button.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../ui/widgets/resizable_pane.dart';
import '../../../ui/widgets/search_field.dart';
import '../../../ui/widgets/segmented_control.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../agent_controller.dart';
import 'agent_drawer_paths.dart';

enum _DiffViewMode { unified, split }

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
            style: AppTypography.monoStyle(12.5),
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


class AgentDiffTab extends StatefulWidget {
  const AgentDiffTab({
    super.key,
    required this.controller,
    this.highlightedLine,
    this.bridge,
    this.onCreatePr,
    this.onOpenArtifact,
    this.ideLauncher,
  });

  final AgentController controller;
  final int? highlightedLine;
  final MeeraiRustBridge? bridge;
  final VoidCallback? onCreatePr;
  final ValueChanged<String>? onOpenArtifact;
  final IdeLauncher? ideLauncher;

  @override
  State<AgentDiffTab> createState() => _DiffTabState();
}

class _DiffTabState extends State<AgentDiffTab> {
  _DiffViewMode _mode = _DiffViewMode.unified;
  bool _filesVisible = true;
  double _filesPaneWidth = 230;
  final TextEditingController _fileFilterCtrl = TextEditingController();
  final GlobalKey _highlightedLineKey = GlobalKey();
  String? _lastScrolledTarget;

  @override
  void dispose() {
    _fileFilterCtrl.dispose();
    super.dispose();
  }

  void _scheduleScrollToHighlightedLine(AgentFileDiff diff) {
    final targetLine = widget.highlightedLine;
    if (targetLine == null) {
      _lastScrolledTarget = null;
      return;
    }
    final signature = '${diff.path}:$targetLine';
    if (_lastScrolledTarget == signature) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final ctx = _highlightedLineKey.currentContext;
      if (ctx == null || !ctx.mounted) return;
      _lastScrolledTarget = signature;
      unawaited(
        Scrollable.ensureVisible(
          ctx,
          alignment: 0.25,
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOutCubic,
        ),
      );
    });
  }

  Future<void> _confirmRevert(
    BuildContext context,
    AgentFileChange change,
  ) async {
    final path = change.path;
    final statusUpper = change.status.toUpperCase();
    final isUntracked = change.status == '??';
    final isAdded = statusUpper.startsWith('A');
    final title = isUntracked
        ? 'Delete untracked file?'
        : isAdded
        ? 'Unstage new file?'
        : change.staged
        ? 'Unstage and revert file?'
        : 'Revert file?';
    final message = isUntracked
        ? 'Delete untracked file "$path"? This cannot be undone.'
        : isAdded
        ? 'Unstage "$path"? The file will remain on disk as untracked.'
        : change.staged
        ? 'Unstage and discard all changes to "$path"?'
        : 'Discard unstaged changes to "$path"?';
    final confirmLabel = isUntracked
        ? 'Delete'
        : isAdded
        ? 'Unstage'
        : 'Revert';
    final ok = await showConfirmDialog(
      context,
      title: title,
      message: message,
      confirmLabel: confirmLabel,
      confirmKey: Key('confirm-revert-$path'),
    );
    if (ok) {
      await widget.controller.revertFile(
        path,
        status: change.status,
        staged: change.staged,
        unstaged: change.unstaged,
      );
    }
  }

  List<TextSpan> _highlightLineSpans(
    String line,
    String lang,
    Color baseColor,
    bool isDark,
  ) {
    final activeBridge = widget.bridge ?? MeeraiRustBridge.instance;
    if (!activeBridge.isNativeLoaded || line.isEmpty || lang.isEmpty) {
      return [TextSpan(text: line, style: TextStyle(color: baseColor))];
    }
    try {
      final raw = activeBridge.highlightCode(lang, line);
      final tokens = raw is List && raw.isNotEmpty
          ? (raw.first is List ? raw.first as List : raw)
          : const [];
      if (tokens.isEmpty) {
        return [TextSpan(text: line, style: TextStyle(color: baseColor))];
      }
      final spans = <TextSpan>[];
      for (final token in tokens) {
        if (token is! Map) continue;
        final kind = token['kind']?.toString() ?? 'plain';
        final text = token['text']?.toString() ?? '';
        spans.add(
          TextSpan(
            text: text,
            style: TextStyle(
              color: kind == 'plain'
                  ? baseColor
                  : AppSyntaxColors.forKind(kind, dark: isDark),
            ),
          ),
        );
      }
      return spans.isEmpty
          ? [TextSpan(text: line, style: TextStyle(color: baseColor))]
          : spans;
    } catch (_) {
      return [TextSpan(text: line, style: TextStyle(color: baseColor))];
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isDark = colors.brightness == Brightness.dark;
    final changes = widget.controller.fileChanges;
    final diff = widget.controller.selectedDiff;
    final diffTotals = widget.controller.diffTotals;

    if (changes.isEmpty) {
      return const SidebarEmptyState(
        icon: Icons.check_circle_outline,
        title: 'No changes yet',
        description: 'Modified and untracked files in this workspace will appear here.',
      );
    }

    final filterQuery = _fileFilterCtrl.text.trim().toLowerCase();
    final filteredChanges = filterQuery.isEmpty
        ? changes
        : changes
              .where((c) => c.path.toLowerCase().contains(filterQuery))
              .toList(growable: false);

    final grouped = <String, List<AgentFileChange>>{};
    for (final change in filteredChanges) {
      final dir = p.dirname(change.path);
      final key = dir == '.' ? '' : dir;
      grouped.putIfAbsent(key, () => <AgentFileChange>[]).add(change);
    }
    final sortedDirs = grouped.keys.toList()..sort();
    final lang = diff != null
        ? p.extension(diff.path).replaceFirst('.', '')
        : '';
    final isMarkdownDiff =
        diff != null && diff.path.toLowerCase().endsWith('.md');

    Widget buildFileList({required bool sideBySide}) {
      return ColoredBox(
        color: Colors.transparent,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (changes.length > 6)
              Padding(
                padding: const EdgeInsets.fromLTRB(8, 8, 8, 4),
                child: SearchField(
                  compact: true,
                  controller: _fileFilterCtrl,
                  hintText: 'Filter files…',
                  onChanged: (_) => setState(() {}),
                ),
              ),
            Expanded(
              child: filteredChanges.isEmpty
                  ? Center(
                      child: Text(
                        'No matching files',
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    )
                  : ListView(
                      padding: const EdgeInsets.fromLTRB(6, 6, 6, 10),
                      children: [
                        for (final dir in sortedDirs) ...[
                          if (dir.isNotEmpty)
                            Padding(
                              padding: const EdgeInsets.fromLTRB(8, 6, 6, 2),
                              child: Text(
                                '$dir/',
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  11,
                                  color: colors.mutedForeground.withValues(
                                    alpha: 0.78,
                                  ),
                                ),
                              ),
                            ),
                          for (final change in grouped[dir]!)
                            _buildFileTreeRow(
                              context,
                              change,
                              indented: dir.isNotEmpty,
                            ),
                        ],
                      ],
                    ),
            ),
          ],
        ),
      );
    }

    Widget buildDiffViewer() {
      if (diff == null) {
        return Center(
          child: Padding(
            padding: const EdgeInsets.all(AppSpacing.lg),
            child: Text(
              'Select a file to review its diff.',
              style: Theme.of(context).textTheme.bodySmall,
            ),
          ),
        );
      }
      final parentDir = p.dirname(diff.path);
      final fileName = p.basename(diff.path);
      _scheduleScrollToHighlightedLine(diff);
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 36,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: BoxDecoration(
              color: Colors.transparent,
              border: Border(bottom: BorderSide(color: colors.hairline)),
            ),
            child: Row(
              children: [
                Expanded(
                  child: Tooltip(
                    message: diff.path,
                    waitDuration: const Duration(milliseconds: 400),
                    child: SingleChildScrollView(
                      scrollDirection: Axis.horizontal,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          FileLanguageIcon(path: diff.path, size: 13.5),
                          const SizedBox(width: 6),
                          if (parentDir != '.' && parentDir.isNotEmpty)
                            Text(
                              '$parentDir/',
                              style: AppTypography.monoStyle(
                                11.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                          Text(
                            fileName,
                            style: AppTypography.monoStyle(
                              12,
                              color: colors.foreground,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          const SizedBox(width: 8),
                          if (diff.additions == 0 && diff.deletions == 0)
                            const StatusBadge(
                              label: 'File',
                              tone: AppTone.neutral,
                            )
                          else ...[
                            Text(
                              '+${diff.additions}',
                              style: AppTypography.monoStyle(
                                11,
                                color: colors.successText,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            const SizedBox(width: 4),
                            Text(
                              '-${diff.deletions}',
                              style: AppTypography.monoStyle(
                                11,
                                color: colors.destructiveText,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                  ),
                ),
                if (isMarkdownDiff && widget.onOpenArtifact != null) ...[
                  const SizedBox(width: 6),
                  TextButton.icon(
                    key: const Key('diff-open-as-artifact-button'),
                    style: AppButtonStyles.compactText(context),
                    onPressed: () => widget.onOpenArtifact!(diff.path),
                    icon: const Icon(Icons.article_outlined, size: 13),
                    label: const Text('Preview'),
                  ),
                ],
                const SizedBox(width: 6),
                SegmentedControl<_DiffViewMode>(
                  key: const Key('diff-mode-toggle'),
                  value: _mode,
                  onChanged: (next) => setState(() => _mode = next),
                  options: const [
                    SegmentOption(
                      value: _DiffViewMode.unified,
                      label: 'Unified',
                    ),
                    SegmentOption(
                      value: _DiffViewMode.split,
                      label: 'Split',
                    ),
                  ],
                ),
              ],
            ),
          ),
          Expanded(
            child: _mode == _DiffViewMode.unified
                ? _buildUnifiedDiff(context, diff, lang, isDark)
                : _buildSplitDiff(context, diff, lang, isDark),
          ),
        ],
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          height: 38,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          decoration: BoxDecoration(
            color: Colors.transparent,
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Row(
            children: [
              Expanded(
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: TapSurface(
                    borderRadius: AppRadii.radiusSm,
                    tooltip: _filesVisible
                        ? 'Hide changed files'
                        : 'Show changed files',
                    onTap: () => setState(() => _filesVisible = !_filesVisible),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6,
                        vertical: 4,
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          ChevronIcon.disclosure(
                            expanded: _filesVisible,
                            size: 14,
                            color: colors.mutedForeground,
                          ),
                          const SizedBox(width: 4),
                          Flexible(
                            child: Text(
                              '${changes.length} ${changes.length == 1 ? "file" : "files"} changed',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 12.5,
                                fontWeight: FontWeight.w500,
                                color: colors.foreground,
                              ),
                            ),
                          ),
                          if (diffTotals.hasTotals) ...[
                            const SizedBox(width: 8),
                            Text(
                              '+${diffTotals.additions}',
                              style: AppTypography.monoStyle(
                                11,
                                color: colors.successText,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            const SizedBox(width: 4),
                            Text(
                              '-${diffTotals.deletions}',
                              style: AppTypography.monoStyle(
                                11,
                                color: colors.destructiveText,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 6),
              OpenIdeButton(
                buttonKey: const Key('diff-open-ide-button'),
                targetPath: diff != null
                    ? (resolveSafeWorkspacePath(
                            widget.controller.workspaceRoot,
                            diff.path,
                          ) ??
                          widget.controller.workspaceRoot)
                    : widget.controller.workspaceRoot,
                line: diff != null ? widget.highlightedLine : null,
                compact: true,
                launcher: widget.ideLauncher,
              ),
              const SizedBox(width: 6),
              PopupMenu<String>(
                key: const Key('agent-apply-pr-button'),
                tooltip: 'Apply Changes / Create PR',
                hoverColor: colors.primaryForeground.withValues(alpha: 0.14),
                onSelected: (choice) {
                  if (choice == 'apply') {
                    unawaited(widget.controller.applyAllChanges());
                  } else if (choice == 'pr') {
                    widget.onCreatePr?.call();
                  }
                },
                items: [
                  MenuItem(
                    value: 'apply',
                    label: 'Stage all changes',
                    enabled: widget.controller.fileChanges.isNotEmpty,
                  ),
                  const MenuItem(value: 'pr', label: 'Create PR…'),
                ],
                child: Container(
                  height: 26,
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  decoration: BoxDecoration(
                    color: colors.primary,
                    borderRadius: AppRadii.radiusMd,
                  ),
                  alignment: Alignment.center,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        'Apply',
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w600,
                          color: colors.primaryForeground,
                        ),
                      ),
                      const SizedBox(width: 2),
                      ChevronIcon(
                        direction: ChevronDirection.down,
                        size: 14,
                        color: colors.primaryForeground,
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
        Expanded(
          child: LayoutBuilder(
            builder: (context, constraints) {
              final sideBySide = constraints.maxWidth >= 640;
              if (sideBySide) {
                return Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (_filesVisible)
                      ResizablePane(
                        handleKey: const Key('diff-files-resize-handle'),
                        width: _filesPaneWidth,
                        minWidth: 160,
                        maxWidth: (constraints.maxWidth - 260).clamp(
                          160.0,
                          520.0,
                        ),
                        defaultWidth: 230,
                        edge: PaneEdge.left,
                        showDivider: true,
                        onWidthChanged: (w) =>
                            setState(() => _filesPaneWidth = w),
                        child: buildFileList(sideBySide: true),
                      ),
                    Expanded(child: buildDiffViewer()),
                  ],
                );
              }
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_filesVisible) ...[
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxHeight: 170),
                      child: buildFileList(sideBySide: false),
                    ),
                    const AppDivider(),
                  ],
                  Expanded(child: buildDiffViewer()),
                ],
              );
            },
          ),
        ),
      ],
    );
  }

  Widget _buildFileTreeRow(
    BuildContext context,
    AgentFileChange change, {
    required bool indented,
  }) {
    final colors = AppColors.of(context);
    final selected = change.path == widget.controller.selectedDiffPath;
    final cached = widget.controller.cachedDiff(change.path);
    final statusColor = switch (change.status.toUpperCase()) {
      'A' || '??' => colors.successText,
      'D' => colors.destructiveText,
      _ => colors.warningText,
    };
    final shortStatus = change.status == '??' ? 'U' : change.status[0];

    return Padding(
      padding: EdgeInsets.only(left: indented ? 10 : 0, bottom: 1),
      child: KeyedSubtree(
        key: Key('diff-file-${change.path}'),
        child: TapSurface(
          borderRadius: AppRadii.radiusSm,
          selected: selected,
          selectedColor: colors.surfaceElevated,
          tooltip: change.path,
          onTap: () => widget.controller.loadDiff(
            change.path,
            status: change.status,
          ),
          child: SizedBox(
            height: 30,
            child: Padding(
              padding: const EdgeInsets.only(left: 6, right: 2),
              child: Row(
                children: [
                  SizedBox(
                    width: 14,
                    child: Text(
                      shortStatus,
                      style: AppTypography.monoStyle(
                        11,
                        color: statusColor,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                  const SizedBox(width: 4),
                  FileLanguageIcon(path: change.path, size: 13),
                  const SizedBox(width: 5),
                  Expanded(
                    child: Text(
                      p.basename(change.path),
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: selected
                            ? FontWeight.w600
                            : FontWeight.w400,
                        color: selected
                            ? colors.foreground
                            : colors.foreground.withValues(alpha: 0.9),
                      ),
                    ),
                  ),
                  if (cached != null &&
                      (cached.additions > 0 || cached.deletions > 0)) ...[
                    Text(
                      '+${cached.additions}',
                      style: AppTypography.monoStyle(
                        10.5,
                        color: colors.successText,
                      ),
                    ),
                    const SizedBox(width: 3),
                    Text(
                      '-${cached.deletions}',
                      style: AppTypography.monoStyle(
                        10.5,
                        color: colors.destructiveText,
                      ),
                    ),
                    const SizedBox(width: 2),
                  ],
                  IconButton(
                    key: Key('stage-file-${change.path}'),
                    tooltip: change.staged
                        ? 'Unstage change'
                        : 'Accept (stage) change',
                    onPressed: () => widget.controller.stageFile(
                      change.path,
                      stage: !change.staged,
                    ),
                    icon: Icon(
                      change.staged
                          ? Icons.check_circle
                          : Icons.check_circle_outline,
                      size: 14,
                      color: change.staged
                          ? colors.successText
                          : colors.mutedForeground,
                    ),
                    constraints: const BoxConstraints.tightFor(
                      width: 22,
                      height: 22,
                    ),
                    padding: EdgeInsets.zero,
                  ),
                  IconButton(
                    key: Key('revert-file-${change.path}'),
                    tooltip: 'Revert file',
                    onPressed: () => _confirmRevert(context, change),
                    icon: Icon(
                      Icons.undo,
                      size: 13.5,
                      color: colors.mutedForeground,
                    ),
                    constraints: const BoxConstraints.tightFor(
                      width: 22,
                      height: 22,
                    ),
                    padding: EdgeInsets.zero,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildUnifiedLine({
    required BuildContext context,
    required String kind,
    required int? lineNo,
    required int fallbackLineNo,
    required String text,
    required String lang,
    required bool isDark,
  }) {
    final colors = AppColors.of(context);
    final isHighlighted =
        widget.highlightedLine != null && lineNo == widget.highlightedLine;
    final isHunk = kind == 'hunkHeader';
    final bg = isHighlighted
        ? colors.tintFill(colors.activeAccent)
        : switch (kind) {
            'added' => colors.tintFill(colors.success),
            'removed' => colors.tintFill(colors.destructive),
            'hunkHeader' => colors.bandFooter,
            _ => Colors.transparent,
          };
    final gutter = switch (kind) {
      'added' => '+',
      'removed' => '-',
      'hunkHeader' => '@@',
      _ => ' ',
    };
    final fg = switch (kind) {
      'added' => colors.successText,
      'removed' => colors.destructiveText,
      'hunkHeader' => colors.mutedForeground,
      _ => colors.foreground,
    };

    if (isHunk) {
      return Container(
        key: lineNo != null ? Key('diff-line-$kind-$lineNo') : null,
        margin: const EdgeInsets.symmetric(vertical: 2),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
        decoration: BoxDecoration(
          color: bg,
          border: Border.symmetric(
            horizontal: BorderSide(color: colors.hairline),
          ),
        ),
        child: SelectableText(
          text,
          style: AppTypography.monoStyle(
            11.5,
            color: fg,
            fontWeight: FontWeight.w500,
          ),
        ),
      );
    }

    return Container(
      key: isHighlighted
          ? _highlightedLineKey
          : (lineNo != null ? Key('diff-line-$kind-$lineNo') : null),
      decoration: BoxDecoration(
        color: bg,
        border: isHighlighted
            ? Border(
                left: BorderSide(color: colors.activeAccent, width: 3),
              )
            : null,
      ),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1.5),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          SizedBox(
            width: 36,
            child: Text(
              '${lineNo ?? fallbackLineNo}',
              textAlign: TextAlign.right,
              style: AppTypography.monoStyle(
                11.5,
                color: colors.mutedForeground.withValues(alpha: 0.72),
              ),
            ),
          ),
          const SizedBox(width: 8),
          SizedBox(
            width: 14,
            child: Text(
              gutter,
              style: AppTypography.monoStyle(12, color: fg),
            ),
          ),
          SelectableText.rich(
            TextSpan(
              style: AppTypography.monoStyle(12.5, color: fg),
              children: _highlightLineSpans(text, lang, fg, isDark),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildUnifiedDiff(
    BuildContext context,
    AgentFileDiff diff,
    String lang,
    bool isDark,
  ) {
    return SingleChildScrollView(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            for (var i = 0; i < diff.rows.length; i++)
              if (diff.rows[i].kind == 'modified') ...[
                _buildUnifiedLine(
                  context: context,
                  kind: 'removed',
                  lineNo: diff.rows[i].leftLineNo,
                  fallbackLineNo: i + 1,
                  text: diff.rows[i].leftText ?? '',
                  lang: lang,
                  isDark: isDark,
                ),
                _buildUnifiedLine(
                  context: context,
                  kind: 'added',
                  lineNo: diff.rows[i].rightLineNo,
                  fallbackLineNo: i + 1,
                  text: diff.rows[i].rightText ?? '',
                  lang: lang,
                  isDark: isDark,
                ),
              ] else
                _buildUnifiedLine(
                  context: context,
                  kind: diff.rows[i].kind,
                  lineNo: diff.rows[i].rightLineNo ?? diff.rows[i].leftLineNo,
                  fallbackLineNo: i + 1,
                  text: diff.rows[i].hunkText ??
                      (diff.rows[i].rightText ?? diff.rows[i].leftText ?? ''),
                  lang: lang,
                  isDark: isDark,
                ),
          ],
        ),
      ),
    );
  }

  Widget _buildSplitDiff(
    BuildContext context,
    AgentFileDiff diff,
    String lang,
    bool isDark,
  ) {
    final colors = AppColors.of(context);
    return ListView.builder(
      padding: const EdgeInsets.symmetric(vertical: 6),
      itemCount: diff.rows.length,
      itemBuilder: (context, index) {
        final row = diff.rows[index];
        if (row.kind == 'hunkHeader') {
          return Container(
            margin: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
            decoration: BoxDecoration(
              color: colors.tintFill(colors.info),
              borderRadius: AppRadii.radiusSm,
              border: Border.all(color: colors.tintBorder(colors.info)),
            ),
            child: SelectableText(
              row.hunkText ?? '',
              style: AppTypography.monoStyle(
                11.5,
                color: colors.infoText,
                fontWeight: FontWeight.w500,
              ),
            ),
          );
        }
        final leftBg = row.kind == 'removed' || row.kind == 'modified'
            ? colors.tintFill(colors.destructive)
            : Colors.transparent;
        final rightBg = row.kind == 'added' || row.kind == 'modified'
            ? colors.tintFill(colors.success)
            : Colors.transparent;
        final leftFg = row.kind == 'removed' || row.kind == 'modified'
            ? colors.destructiveText
            : colors.foreground;
        final rightFg = row.kind == 'added' || row.kind == 'modified'
            ? colors.successText
            : colors.foreground;
        final isHighlighted =
            widget.highlightedLine != null &&
            (row.rightLineNo == widget.highlightedLine ||
                row.leftLineNo == widget.highlightedLine);
        return IntrinsicHeight(
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(
                child: Container(
                  decoration: BoxDecoration(
                    color: isHighlighted
                        ? colors.tintFill(colors.activeAccent)
                        : leftBg,
                    border: isHighlighted
                        ? Border(
                            left: BorderSide(
                              color: colors.activeAccent,
                              width: 3,
                            ),
                          )
                        : null,
                  ),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 1.5,
                  ),
                  child: Row(
                    children: [
                      SizedBox(
                        width: 26,
                        child: Text(
                          row.leftLineNo != null ? '${row.leftLineNo}' : '',
                          textAlign: TextAlign.right,
                          style: AppTypography.monoStyle(
                            11,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: SelectableText.rich(
                          TextSpan(
                            style: AppTypography.monoStyle(
                              12,
                              color: leftFg,
                            ),
                            children: _highlightLineSpans(
                              row.leftText ?? '',
                              lang,
                              leftFg,
                              isDark,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              Container(width: 1, color: colors.hairline),
              Expanded(
                child: Container(
                  color: isHighlighted
                      ? colors.tintFill(colors.activeAccent)
                      : rightBg,
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 1.5,
                  ),
                  child: Row(
                    children: [
                      SizedBox(
                        width: 26,
                        child: Text(
                          row.rightLineNo != null ? '${row.rightLineNo}' : '',
                          textAlign: TextAlign.right,
                          style: AppTypography.monoStyle(
                            11,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: SelectableText.rich(
                          TextSpan(
                            style: AppTypography.monoStyle(
                              12,
                              color: rightFg,
                            ),
                            children: _highlightLineSpans(
                              row.rightText ?? '',
                              lang,
                              rightFg,
                              isDark,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

