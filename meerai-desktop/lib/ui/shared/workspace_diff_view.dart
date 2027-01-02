import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/workspace_vcs_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_icons.dart';
import '../widgets/app_spinner.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/drag_auto_scroller.dart';
import '../widgets/empty_state.dart';
import '../widgets/file_language_icon.dart';
import '../widgets/open_ide_button.dart';
import '../widgets/popup_menu.dart';
import '../widgets/resizable_pane.dart';
import '../widgets/search_field.dart';
import '../widgets/segmented_control.dart';
import '../widgets/shells.dart';
import '../widgets/status_badge.dart';
import '../widgets/tap_surface.dart';
import 'syntax_highlight_cache.dart';
import 'workspace_paths.dart';

enum _DiffViewMode { unified, split }

class WorkspaceDiffTotals {
  const WorkspaceDiffTotals({this.additions = 0, this.deletions = 0});

  final int additions;
  final int deletions;

  bool get hasTotals => additions > 0 || deletions > 0;
}

bool _isHunkKind(String kind) => kind == 'hunkHeader' || kind == 'hunk_header';

final RegExp _hunkHeaderPattern = RegExp(
  r'^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@',
);

String _stripPatchPrefix(String raw) {
  final trimmed = raw.trim();
  if (trimmed.startsWith('a/') || trimmed.startsWith('b/')) {
    return trimmed.substring(2);
  }
  return trimmed;
}

({
  List<WorkspaceGitChangeEntryInfo> entries,
  Map<String, WorkspaceGitFileDiffInfo> diffs,
})
parseUnifiedPatch(
  String patch, {
  List<WorkspaceGitChangeEntryInfo> fallbackEntries = const [],
}) {
  final entries = <WorkspaceGitChangeEntryInfo>[];
  final diffs = <String, WorkspaceGitFileDiffInfo>{};
  final fallbackByPath = <String, WorkspaceGitChangeEntryInfo>{
    for (final entry in fallbackEntries) entry.path: entry,
  };
  final seenPaths = <String>{};

  String? currentPath;
  String currentStatus = 'M';
  var currentRows = <WorkspaceGitDiffRowInfo>[];
  var additions = 0;
  var deletions = 0;
  var leftLine = 1;
  var rightLine = 1;
  var inHunk = false;

  void flush() {
    final path = currentPath;
    if (path == null || path.isEmpty) return;
    final existing = fallbackByPath[path];
    if (seenPaths.add(path)) {
      entries.add(
        existing ??
            WorkspaceGitChangeEntryInfo(
              status: currentStatus,
              path: path,
              unstaged: true,
            ),
      );
    }
    diffs[path] = WorkspaceGitFileDiffInfo(
      path: path,
      status: existing?.status ?? currentStatus,
      additions: additions,
      deletions: deletions,
      rows: List<WorkspaceGitDiffRowInfo>.unmodifiable(currentRows),
    );
    currentPath = null;
    currentStatus = 'M';
    currentRows = <WorkspaceGitDiffRowInfo>[];
    additions = 0;
    deletions = 0;
    leftLine = 1;
    rightLine = 1;
    inHunk = false;
  }

  final lines = patch.replaceAll('\r\n', '\n').split('\n');
  for (final line in lines) {
    if (line.startsWith('diff --git ')) {
      flush();
      final rest = line.substring('diff --git '.length);
      final sep = rest.indexOf(' b/');
      if (sep != -1) {
        currentPath = rest.substring(sep + 3).trim();
      } else {
        final parts = rest.split(' ');
        if (parts.length >= 2) {
          currentPath = _stripPatchPrefix(parts.last);
        }
      }
      continue;
    }
    if (line.startsWith('new file mode ')) {
      currentStatus = 'A';
      continue;
    }
    if (line.startsWith('deleted file mode ')) {
      currentStatus = 'D';
      continue;
    }
    if (line.startsWith('--- ')) {
      if (currentPath == null && fallbackEntries.length == 1) {
        currentPath = fallbackEntries.first.path;
      }
      continue;
    }
    if (line.startsWith('+++ ')) {
      final raw = line.substring(4).trim();
      if (raw != '/dev/null') {
        final cleaned = _stripPatchPrefix(raw);
        if (currentPath == null || currentPath!.isEmpty) {
          currentPath = cleaned;
        }
      }
      continue;
    }
    final hunkMatch = _hunkHeaderPattern.firstMatch(line);
    if (hunkMatch != null) {
      if (currentPath == null && fallbackEntries.length == 1) {
        currentPath = fallbackEntries.first.path;
      }
      leftLine = int.tryParse(hunkMatch.group(1) ?? '') ?? 1;
      rightLine = int.tryParse(hunkMatch.group(2) ?? '') ?? 1;
      inHunk = true;
      currentRows.add(
        WorkspaceGitDiffRowInfo(kind: 'hunk_header', hunkHeader: line),
      );
      continue;
    }
    if (!inHunk) continue;
    if (line.startsWith('\\ No newline at end of file')) continue;
    if (line.startsWith('+')) {
      additions++;
      currentRows.add(
        WorkspaceGitDiffRowInfo(
          kind: 'added',
          right: WorkspaceGitDiffCellInfo(
            lineNo: rightLine++,
            text: line.substring(1),
          ),
        ),
      );
    } else if (line.startsWith('-')) {
      deletions++;
      currentRows.add(
        WorkspaceGitDiffRowInfo(
          kind: 'removed',
          left: WorkspaceGitDiffCellInfo(
            lineNo: leftLine++,
            text: line.substring(1),
          ),
        ),
      );
    } else if (line.startsWith(' ')) {
      final text = line.substring(1);
      currentRows.add(
        WorkspaceGitDiffRowInfo(
          kind: 'context',
          left: WorkspaceGitDiffCellInfo(lineNo: leftLine++, text: text),
          right: WorkspaceGitDiffCellInfo(lineNo: rightLine++, text: text),
        ),
      );
    }
  }
  flush();

  for (final fallback in fallbackEntries) {
    if (seenPaths.add(fallback.path)) {
      entries.add(fallback);
      diffs.putIfAbsent(
        fallback.path,
        () => WorkspaceGitFileDiffInfo(
          path: fallback.path,
          status: fallback.status,
          additions: 0,
          deletions: 0,
          rows: const [],
        ),
      );
    }
  }

  return (entries: entries, diffs: diffs);
}

class WorkspaceDiffView extends StatefulWidget {
  const WorkspaceDiffView({
    super.key,
    required this.changes,
    this.isGitRepo = true,
    this.loading = false,
    this.error,
    this.selectedPath,
    this.selectedDiff,
    this.cachedDiffFor,
    this.totals,
    this.workspaceRoot = '',
    this.highlightedLine,
    this.bridge,
    this.ideLauncher,
    this.onSelectFile,
    this.onToggleStage,
    this.onRevertFile,
    this.onRefresh,
    this.onStageAll,
    this.onCreatePr,
    this.onOpenInFiles,
    this.onOpenArtifact,
    this.allowExpand = true,
    this.filesPanePersistenceKey = 'diff.files',
    this.splitRatioPersistenceKey = 'diff.splitRatio',
  });

  final List<WorkspaceGitChangeEntryInfo> changes;
  final bool isGitRepo;
  final bool loading;
  final String? error;
  final String? selectedPath;
  final WorkspaceGitFileDiffInfo? selectedDiff;
  final WorkspaceGitFileDiffInfo? Function(String path)? cachedDiffFor;
  final WorkspaceDiffTotals? totals;
  final String workspaceRoot;
  final int? highlightedLine;
  final MeeraiRustBridge? bridge;
  final IdeLauncher? ideLauncher;
  final ValueChanged<WorkspaceGitChangeEntryInfo>? onSelectFile;
  final Future<void> Function(WorkspaceGitChangeEntryInfo entry)? onToggleStage;
  final Future<void> Function(WorkspaceGitChangeEntryInfo entry)? onRevertFile;
  final VoidCallback? onRefresh;
  final Future<void> Function()? onStageAll;
  final VoidCallback? onCreatePr;
  final ValueChanged<String>? onOpenInFiles;
  final ValueChanged<String>? onOpenArtifact;
  final bool allowExpand;
  final String filesPanePersistenceKey;
  final String splitRatioPersistenceKey;

  @override
  State<WorkspaceDiffView> createState() => _WorkspaceDiffViewState();
}

enum _DropHoverTarget { none, staged, unstaged }

class _WorkspaceDiffViewState extends State<WorkspaceDiffView> {
  static const double _defaultFilesHeight = 220.0;
  static const double _minFilesHeight = 100.0;

  _DiffViewMode _mode = _DiffViewMode.unified;
  bool _filesVisible = true;
  double _splitRatio = 0.5;
  double _filesHeight = _defaultFilesHeight;
  String? _loadedSplitKey;
  String? _loadedFilesHeightKey;
  bool _splitHovered = false;
  bool _splitDragging = false;
  bool _vResizeHovered = false;
  bool _vResizeDragging = false;
  WorkspaceGitChangeEntryInfo? _draggingEntry;
  bool _stagedExpanded = true;
  bool _unstagedExpanded = true;
  _DropHoverTarget _dropHoverTarget = _DropHoverTarget.none;
  final TextEditingController _fileFilterCtrl = TextEditingController();
  final ScrollController _fileListScrollCtrl = ScrollController();
  final DragAutoScrollController _dragAutoScroll = DragAutoScrollController();
  final ScrollController _unifiedVerticalScrollCtrl = ScrollController();
  final ScrollController _unifiedHorizontalScrollCtrl = ScrollController();
  final ScrollController _splitScrollCtrl = ScrollController();
  final GlobalKey _highlightedLineKey = GlobalKey();
  String? _lastScrolledTarget;

  String get _filesHeightPersistenceKey =>
      '${widget.filesPanePersistenceKey}.height';

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final splitKey = widget.splitRatioPersistenceKey;
    if (_loadedSplitKey != splitKey) {
      _loadedSplitKey = splitKey;
      final stored = PaneSizeScope.maybeOf(context)?.read(splitKey, 0.5) ?? 0.5;
      _splitRatio = stored.clamp(0.25, 0.75);
    }
    final heightKey = _filesHeightPersistenceKey;
    if (_loadedFilesHeightKey != heightKey) {
      _loadedFilesHeightKey = heightKey;
      final storedHeight =
          PaneSizeScope.maybeOf(context)
              ?.read(heightKey, _defaultFilesHeight) ??
          _defaultFilesHeight;
      _filesHeight = math.max(_minFilesHeight, storedHeight);
    }
  }

  @override
  void dispose() {
    _fileFilterCtrl.dispose();
    _fileListScrollCtrl.dispose();
    _unifiedVerticalScrollCtrl.dispose();
    _unifiedHorizontalScrollCtrl.dispose();
    _splitScrollCtrl.dispose();
    super.dispose();
  }

  void _setSplitRatio(double next) {
    final clamped = next.clamp(0.25, 0.75);
    if ((clamped - _splitRatio).abs() < 0.001) return;
    setState(() => _splitRatio = clamped);
    PaneSizeScope.maybeOf(
      context,
    )?.write(widget.splitRatioPersistenceKey, clamped);
  }

  void _setFilesHeight(double next, double maxHeight) {
    final clamped = next.clamp(_minFilesHeight, maxHeight);
    if ((clamped - _filesHeight).abs() < 0.5) return;
    setState(() => _filesHeight = clamped);
    PaneSizeScope.maybeOf(context)?.write(_filesHeightPersistenceKey, clamped);
  }

  void _scheduleScrollToHighlightedLine(WorkspaceGitFileDiffInfo diff) {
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

  void _openExpandedDiff(WorkspaceGitFileDiffInfo diff) {
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => _ExpandedDiffDialog(
          title: diff.path,
          changes: widget.changes,
          initialPath: diff.path,
          initialDiff: diff,
          cachedDiffFor: widget.cachedDiffFor,
          workspaceRoot: widget.workspaceRoot,
          bridge: widget.bridge,
          ideLauncher: widget.ideLauncher,
          onSelectFile: widget.onSelectFile,
          onToggleStage: widget.onToggleStage,
          onRevertFile: widget.onRevertFile,
          onRefresh: widget.onRefresh,
          onStageAll: widget.onStageAll,
          onCreatePr: widget.onCreatePr,
          onOpenInFiles: widget.onOpenInFiles,
          onOpenArtifact: widget.onOpenArtifact,
          filesPanePersistenceKey: '${widget.filesPanePersistenceKey}.expanded',
          splitRatioPersistenceKey:
              '${widget.splitRatioPersistenceKey}.expanded',
        ),
      ),
    );
  }

  Future<void> _confirmRevert(
    BuildContext context,
    WorkspaceGitChangeEntryInfo change,
  ) async {
    final onRevert = widget.onRevertFile;
    if (onRevert == null) return;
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
      await onRevert(change);
    }
  }

  List<TextSpan> _highlightLineSpans(
    String line,
    String lang,
    Color baseColor,
    bool isDark,
  ) => highlightCodeLineSpans(
    bridge: widget.bridge ?? MeeraiRustBridge.instance,
    line: line,
    lang: lang,
    baseColor: baseColor,
    isDark: isDark,
  );

  WorkspaceDiffTotals _resolvedTotals() {
    if (widget.totals != null) return widget.totals!;
    final cachedFor = widget.cachedDiffFor;
    if (cachedFor == null) return const WorkspaceDiffTotals();
    var add = 0;
    var del = 0;
    for (final change in widget.changes) {
      final d = cachedFor(change.path);
      if (d != null) {
        add += d.additions;
        del += d.deletions;
      }
    }
    return WorkspaceDiffTotals(additions: add, deletions: del);
  }

  List<Widget> _buildGroupedRows(
    BuildContext context,
    List<WorkspaceGitChangeEntryInfo> items, {
    required bool draggable,
  }) {
    final colors = AppColors.of(context);
    final grouped = <String, List<WorkspaceGitChangeEntryInfo>>{};
    for (final change in items) {
      final dir = p.dirname(change.path);
      final key = dir == '.' ? '' : dir;
      grouped
          .putIfAbsent(key, () => <WorkspaceGitChangeEntryInfo>[])
          .add(change);
    }
    final sortedDirs = grouped.keys.toList()..sort();
    return [
      for (final dir in sortedDirs) ...[
        if (dir.isNotEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(8, 6, 6, 2),
            child: Text(
              '$dir/',
              overflow: TextOverflow.ellipsis,
              style: AppTypography.monoStyle(
                12.0,
                color: colors.mutedForeground.withValues(alpha: 0.78),
              ),
            ),
          ),
        for (final change in grouped[dir]!)
          _buildFileTreeRow(
            context,
            change,
            indented: dir.isNotEmpty,
            draggable: draggable,
          ),
      ],
    ];
  }

  Widget _buildStageDropSection(
    BuildContext context, {
    required Key dropKey,
    required String label,
    required String emptyDropLabel,
    required List<WorkspaceGitChangeEntryInfo> items,
    required bool expanded,
    required VoidCallback onToggleExpanded,
    required bool isStagedSection,
    required bool hovered,
    required ValueChanged<bool> onHoverChanged,
  }) {
    final colors = AppColors.of(context);
    final accent = isStagedSection ? colors.success : colors.warning;
    final draggingIncompatible =
        _draggingEntry != null && _draggingEntry!.staged != isStagedSection;
    final highlight = hovered || draggingIncompatible;

    return DragTarget<WorkspaceGitChangeEntryInfo>(
      key: dropKey,
      onWillAcceptWithDetails: (details) =>
          details.data.staged != isStagedSection,
      onMove: (_) {
        if (!hovered) onHoverChanged(true);
      },
      onLeave: (_) {
        if (hovered) onHoverChanged(false);
      },
      onAcceptWithDetails: (details) {
        onHoverChanged(false);
        setState(() => _draggingEntry = null);
        unawaited(widget.onToggleStage!(details.data));
      },
      builder: (context, candidateData, _) {
        final activeHover = candidateData.isNotEmpty;
        return AnimatedContainer(
          duration: const Duration(milliseconds: 120),
          margin: const EdgeInsets.only(bottom: 6),
          padding: const EdgeInsets.fromLTRB(4, 2, 4, 4),
          decoration: BoxDecoration(
            color: activeHover
                ? colors.tintFill(accent)
                : (highlight
                      ? accent.withValues(alpha: 0.05)
                      : Colors.transparent),
            borderRadius: AppRadii.radiusMd,
            border: activeHover
                ? Border.all(color: accent.withValues(alpha: 0.65))
                : Border.all(color: Colors.transparent),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TapSurface(
                borderRadius: AppRadii.radiusSm,
                onTap: onToggleExpanded,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 4,
                  ),
                  child: Row(
                    children: [
                      ChevronIcon.disclosure(
                        expanded: expanded,
                        size: 13,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 4),
                      Expanded(
                        child: Text(
                          label,
                          style: AppTypography.sectionLabelStyle(
                            activeHover ? accent : colors.mutedForeground,
                          ),
                        ),
                      ),
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 1,
                        ),
                        decoration: BoxDecoration(
                          color: colors.secondary,
                          borderRadius: AppRadii.radiusFull,
                        ),
                        child: Text(
                          '${items.length}',
                          style: AppTypography.monoStyle(
                            12.0,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (expanded) ...[
                if (items.isEmpty)
                  Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 8,
                    ),
                    child: Text(
                      emptyDropLabel,
                      style: AppTypography.caption(
                        activeHover ? accent : colors.mutedForeground,
                      ),
                    ),
                  )
                else
                  ..._buildGroupedRows(context, items, draggable: true),
              ],
            ],
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isDark = colors.brightness == Brightness.dark;
    final changes = widget.changes;
    final diff = widget.selectedDiff;
    final diffTotals = _resolvedTotals();

    if (!widget.isGitRepo) {
      return const SidebarEmptyState(
        icon: Icons.folder_off_outlined,
        title: 'Not a Git repository',
        description: 'This folder is not a Git repository. Use Checkpoints to snapshot and restore.',
      );
    }

    if (changes.isEmpty && !widget.loading && widget.error == null) {
      return const SidebarEmptyState(
        icon: Icons.check_circle_outline,
        title: 'No changes yet',
        description:
            'Modified and untracked files in this workspace will appear here.',
      );
    }

    final filterQuery = _fileFilterCtrl.text.trim().toLowerCase();
    final filteredChanges = filterQuery.isEmpty
        ? changes
        : changes
              .where((c) => c.path.toLowerCase().contains(filterQuery))
              .toList(growable: false);

    final lang = diff != null
        ? p.extension(diff.path).replaceFirst('.', '')
        : '';
    final isMarkdownDiff =
        diff != null && diff.path.toLowerCase().endsWith('.md');
    final hasApplyMenu = widget.onStageAll != null || widget.onCreatePr != null;
    final canDragStage = widget.onToggleStage != null;

    Widget buildFileList() {
      final stagedChanges = filteredChanges
          .where((c) => c.staged)
          .toList(growable: false);
      final unstagedChanges = filteredChanges
          .where((c) => !c.staged)
          .toList(growable: false);
      final showStagedSection =
          stagedChanges.isNotEmpty ||
          (_draggingEntry != null && !_draggingEntry!.staged);
      final showUnstagedSection =
          unstagedChanges.isNotEmpty ||
          (_draggingEntry != null && _draggingEntry!.staged);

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
                  height: AppControlSize.compact,
                  pill: false,
                  controller: _fileFilterCtrl,
                  hintText: 'Filter files…',
                  onChanged: (_) => setState(() {}),
                ),
              ),
            if (widget.error != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(10, 6, 10, 2),
                child: Text(
                  widget.error!,
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 12.0, color: colors.destructive),
                ),
              ),
            Expanded(
              child: widget.loading && changes.isEmpty
                  ? const AppSpinner.centered(size: 18)
                  : filteredChanges.isEmpty
                  ? Center(
                      child: Text(
                        'No matching files',
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    )
                  : DragAutoScrollArea(
                      controller: _dragAutoScroll,
                      verticalController: _fileListScrollCtrl,
                      child: Scrollbar(
                        controller: _fileListScrollCtrl,
                        child: ListView(
                          controller: _fileListScrollCtrl,
                          padding: const EdgeInsets.fromLTRB(6, 6, 6, 10),
                          children: canDragStage
                              ? [
                                  if (showStagedSection)
                                    _buildStageDropSection(
                                      context,
                                      dropKey: const Key(
                                        'diff-staged-drop-zone',
                                      ),
                                      label: 'Staged Changes',
                                      emptyDropLabel: 'Drop here to stage',
                                      items: stagedChanges,
                                      expanded: _stagedExpanded,
                                      onToggleExpanded: () => setState(
                                        () =>
                                            _stagedExpanded = !_stagedExpanded,
                                      ),
                                      isStagedSection: true,
                                      hovered:
                                          _dropHoverTarget ==
                                          _DropHoverTarget.staged,
                                      onHoverChanged: (v) {
                                        if (mounted) {
                                          setState(() {
                                            if (v) {
                                              _dropHoverTarget =
                                                  _DropHoverTarget.staged;
                                            } else if (_dropHoverTarget ==
                                                _DropHoverTarget.staged) {
                                              _dropHoverTarget =
                                                  _DropHoverTarget.none;
                                            }
                                          });
                                        }
                                      },
                                    ),
                                  if (showUnstagedSection)
                                    _buildStageDropSection(
                                      context,
                                      dropKey: const Key(
                                        'diff-unstaged-drop-zone',
                                      ),
                                      label: 'Unstaged Changes',
                                      emptyDropLabel: 'Drop here to unstage',
                                      items: unstagedChanges,
                                      expanded: _unstagedExpanded,
                                      onToggleExpanded: () => setState(
                                        () => _unstagedExpanded =
                                            !_unstagedExpanded,
                                      ),
                                      isStagedSection: false,
                                      hovered:
                                          _dropHoverTarget ==
                                          _DropHoverTarget.unstaged,
                                      onHoverChanged: (v) {
                                        if (mounted) {
                                          setState(() {
                                            if (v) {
                                              _dropHoverTarget =
                                                  _DropHoverTarget.unstaged;
                                            } else if (_dropHoverTarget ==
                                                _DropHoverTarget.unstaged) {
                                              _dropHoverTarget =
                                                  _DropHoverTarget.none;
                                            }
                                          });
                                        }
                                      },
                                    ),
                                ]
                              : _buildGroupedRows(
                                  context,
                                  filteredChanges,
                                  draggable: false,
                                ),
                        ),
                      ),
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
              widget.loading && changes.isEmpty
                  ? 'Loading changes…'
                  : 'Select a file to review its diff.',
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
                                12.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                          Text(
                            fileName,
                            style: AppTypography.monoStyle(
                              13.0,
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
                                12.0,
                                color: colors.successText,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            const SizedBox(width: 4),
                            Text(
                              '-${diff.deletions}',
                              style: AppTypography.monoStyle(
                                12.0,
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
                if (widget.onOpenInFiles != null) ...[
                  const SizedBox(width: 4),
                  IconButton(
                    tooltip: 'Open in Files',
                    onPressed: () => widget.onOpenInFiles!(diff.path),
                    icon: Icon(
                      Icons.folder_open_outlined,
                      size: 14.5,
                      color: colors.mutedForeground,
                    ),
                    constraints: const BoxConstraints.tightFor(
                      width: 26,
                      height: 26,
                    ),
                    padding: EdgeInsets.zero,
                  ),
                ],
                if (isMarkdownDiff && widget.onOpenArtifact != null) ...[
                  const SizedBox(width: 4),
                  TextButton.icon(
                    key: const Key('diff-open-as-artifact-button'),
                    style: AppButtonStyles.compactText(context),
                    onPressed: () => widget.onOpenArtifact!(diff.path),
                    icon: const Icon(Icons.article_outlined, size: 13),
                    label: const Text('Preview'),
                  ),
                ],
                if (widget.allowExpand) ...[
                  const SizedBox(width: 4),
                  IconButton(
                    key: const Key('diff-expand-modal-button'),
                    tooltip: 'Expand diff viewer',
                    onPressed: () => _openExpandedDiff(diff),
                    icon: Icon(
                      Icons.open_in_full,
                      size: 14,
                      color: colors.mutedForeground,
                    ),
                    constraints: const BoxConstraints.tightFor(
                      width: 26,
                      height: 26,
                    ),
                    padding: EdgeInsets.zero,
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
                    SegmentOption(value: _DiffViewMode.split, label: 'Split'),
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
          height: 40,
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
                                fontSize: 13.5,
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
                                12.0,
                                color: colors.successText,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            const SizedBox(width: 4),
                            Text(
                              '-${diffTotals.deletions}',
                              style: AppTypography.monoStyle(
                                12.0,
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
              if (widget.onRefresh != null) ...[
                const SizedBox(width: 4),
                IconButton(
                  tooltip: 'Refresh changes',
                  onPressed: widget.loading ? null : widget.onRefresh,
                  icon: Icon(
                    Icons.refresh,
                    size: 15,
                    color: colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: AppControlSize.compact,
                    height: AppControlSize.compact,
                  ),
                  padding: EdgeInsets.zero,
                ),
              ],
              if (widget.workspaceRoot.isNotEmpty) ...[
                const SizedBox(width: 6),
                OpenIdeButton(
                  buttonKey: const Key('diff-open-ide-button'),
                  targetPath: diff != null
                      ? (resolveSafeWorkspacePath(
                              widget.workspaceRoot,
                              diff.path,
                            ) ??
                            widget.workspaceRoot)
                      : widget.workspaceRoot,
                  line: diff != null ? widget.highlightedLine : null,
                  compact: true,
                  launcher: widget.ideLauncher,
                ),
              ],
              if (hasApplyMenu) ...[
                const SizedBox(width: 6),
                PopupMenu<String>(
                  key: const Key('agent-apply-pr-button'),
                  tooltip: widget.onCreatePr != null
                      ? 'Apply Changes / Create PR'
                      : 'Apply Changes',
                  hoverColor: colors.primaryForeground.withValues(alpha: 0.14),
                  onSelected: (choice) {
                    if (choice == 'apply') {
                      if (widget.onStageAll != null) {
                        unawaited(widget.onStageAll!());
                      }
                    } else if (choice == 'pr') {
                      widget.onCreatePr?.call();
                    }
                  },
                  items: [
                    if (widget.onStageAll != null)
                      MenuItem(
                        value: 'apply',
                        label: 'Stage all changes',
                        enabled: changes.isNotEmpty,
                      ),
                    if (widget.onCreatePr != null)
                      const MenuItem(value: 'pr', label: 'Create PR…'),
                  ],
                  child: Container(
                    height: AppControlSize.compact,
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
                            fontSize: 13.0,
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
                        persistenceKey: widget.filesPanePersistenceKey,
                        handleKey: const Key('diff-files-resize-handle'),
                        minWidth: 160,
                        maxWidth: (constraints.maxWidth - 260).clamp(
                          160.0,
                          520.0,
                        ),
                        defaultWidth: 230,
                        edge: PaneEdge.left,
                        showDivider: true,
                        child: buildFileList(),
                      ),
                    Expanded(child: buildDiffViewer()),
                  ],
                );
              }
              final maxFilesHeight = math.max(
                120.0,
                constraints.maxHeight - 140.0,
              );
              final effectiveFilesHeight = _filesHeight.clamp(
                _minFilesHeight,
                maxFilesHeight,
              );
              final vHandleActive = _vResizeHovered || _vResizeDragging;
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_filesVisible) ...[
                    SizedBox(
                      height: effectiveFilesHeight,
                      child: buildFileList(),
                    ),
                    Semantics(
                      label: 'Resize changed files list',
                      child: MouseRegion(
                        cursor: SystemMouseCursors.resizeRow,
                        onEnter: (_) => setState(() => _vResizeHovered = true),
                        onExit: (_) => setState(() => _vResizeHovered = false),
                        child: GestureDetector(
                          key: const Key('diff-files-vertical-resize-handle'),
                          behavior: HitTestBehavior.opaque,
                          onDoubleTap: () => _setFilesHeight(
                            _defaultFilesHeight,
                            maxFilesHeight,
                          ),
                          onVerticalDragStart: (_) =>
                              setState(() => _vResizeDragging = true),
                          onVerticalDragUpdate: (details) => _setFilesHeight(
                            effectiveFilesHeight + details.delta.dy,
                            maxFilesHeight,
                          ),
                          onVerticalDragEnd: (_) =>
                              setState(() => _vResizeDragging = false),
                          onVerticalDragCancel: () =>
                              setState(() => _vResizeDragging = false),
                          child: SizedBox(
                            height: 10,
                            child: Stack(
                              alignment: Alignment.center,
                              children: [
                                Positioned(
                                  left: 0,
                                  right: 0,
                                  child: ColoredBox(
                                    color: vHandleActive
                                        ? Colors.transparent
                                        : colors.hairline,
                                    child: const SizedBox(height: 1),
                                  ),
                                ),
                                AnimatedContainer(
                                  duration: const Duration(milliseconds: 140),
                                  width: vHandleActive ? 48 : 0,
                                  height: vHandleActive ? 2.5 : 0,
                                  decoration: BoxDecoration(
                                    color: vHandleActive
                                        ? colors.focusRing
                                        : Colors.transparent,
                                    borderRadius: AppRadii.radiusFull,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      ),
                    ),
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
    WorkspaceGitChangeEntryInfo change, {
    required bool indented,
    required bool draggable,
  }) {
    final colors = AppColors.of(context);
    final selected = change.path == widget.selectedPath;
    final cached = widget.cachedDiffFor?.call(change.path);
    final statusColor = switch (change.status.toUpperCase()) {
      'A' || '??' => colors.successText,
      'D' => colors.destructiveText,
      _ => colors.warningText,
    };
    final shortStatus = change.status == '??'
        ? 'U'
        : (change.status.isNotEmpty ? change.status[0] : 'M');

    final row = Padding(
      padding: EdgeInsets.only(left: indented ? 10 : 0, bottom: 1),
      child: KeyedSubtree(
        key: Key('diff-file-${change.path}'),
        child: TapSurface(
          borderRadius: AppRadii.radiusSm,
          selected: selected,
          selectedColor: colors.sidebarAccent,
          tooltip: change.path,
          onTap: widget.onSelectFile == null
              ? null
              : () => widget.onSelectFile!(change),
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
                        12.0,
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
                        fontSize: 13.5,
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
                        12.5,
                        color: colors.successText,
                      ),
                    ),
                    const SizedBox(width: 3),
                    Text(
                      '-${cached.deletions}',
                      style: AppTypography.monoStyle(
                        12.5,
                        color: colors.destructiveText,
                      ),
                    ),
                    const SizedBox(width: 2),
                  ],
                  if (widget.onToggleStage != null)
                    IconButton(
                      key: Key('stage-file-${change.path}'),
                      tooltip: change.staged
                          ? 'Unstage change'
                          : 'Accept (stage) change',
                      onPressed: () => unawaited(widget.onToggleStage!(change)),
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
                  if (widget.onRevertFile != null)
                    IconButton(
                      key: Key('revert-file-${change.path}'),
                      tooltip: 'Revert file',
                      onPressed: () =>
                          unawaited(_confirmRevert(context, change)),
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

    if (!draggable) return row;
    void endEntryDrag() {
      _dragAutoScroll.stopDrag();
      if (mounted) {
        setState(() {
          _draggingEntry = null;
          _dropHoverTarget = _DropHoverTarget.none;
        });
      }
    }

    return Draggable<WorkspaceGitChangeEntryInfo>(
      data: change,
      maxSimultaneousDrags: 1,
      onDragStarted: () {
        setState(() => _draggingEntry = change);
        _dragAutoScroll.startDrag();
      },
      onDragCompleted: endEntryDrag,
      onDragEnd: (_) => endEntryDrag(),
      onDraggableCanceled: (_, _) => endEntryDrag(),
      feedback: Material(
        color: Colors.transparent,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          decoration: BoxDecoration(
            color: colors.popover,
            borderRadius: AppRadii.radiusMd,
            boxShadow: [
              BoxShadow(
                color: colors.ambientShadow,
                blurRadius: 10,
                offset: const Offset(0, 4),
              ),
            ],
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              FileLanguageIcon(path: change.path, size: 13),
              const SizedBox(width: 6),
              Text(
                p.basename(change.path),
                style: AppTypography.monoStyle(
                  12.5,
                  color: colors.foreground,
                  fontWeight: FontWeight.w500,
                ),
              ),
            ],
          ),
        ),
      ),
      childWhenDragging: Opacity(opacity: 0.4, child: row),
      child: row,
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
    final isHunk = _isHunkKind(kind);
    final bg = isHighlighted
        ? colors.tintFill(colors.activeAccent)
        : switch (kind) {
            'added' => colors.tintFill(colors.success),
            'removed' => colors.tintFill(colors.destructive),
            _ => isHunk ? colors.bandFooter : Colors.transparent,
          };
    final gutter = switch (kind) {
      'added' => '+',
      'removed' => '-',
      _ => isHunk ? '@@' : ' ',
    };
    final fg = switch (kind) {
      'added' => colors.successText,
      'removed' => colors.destructiveText,
      _ => isHunk ? colors.mutedForeground : colors.foreground,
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
            12.5,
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
      decoration: BoxDecoration(color: bg),
      foregroundDecoration: isHighlighted
          ? BoxDecoration(
              border: Border(
                left: BorderSide(color: colors.activeAccent, width: 3),
              ),
            )
          : null,
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1.5),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          SelectionContainer.disabled(
            child: SizedBox(
              width: 36,
              child: Text(
                '${lineNo ?? fallbackLineNo}',
                textAlign: TextAlign.right,
                style: AppTypography.monoStyle(
                  12.5,
                  color: colors.mutedForeground.withValues(alpha: 0.72),
                ),
              ),
            ),
          ),
          const SizedBox(width: 8),
          SelectionContainer.disabled(
            child: SizedBox(
              width: 14,
              child: Text(
                gutter,
                style: AppTypography.monoStyle(13.0, color: fg),
              ),
            ),
          ),
          SelectableText.rich(
            TextSpan(
              style: AppTypography.monoStyle(13.5, color: fg),
              children: _highlightLineSpans(text, lang, fg, isDark),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildUnifiedDiff(
    BuildContext context,
    WorkspaceGitFileDiffInfo diff,
    String lang,
    bool isDark,
  ) {
    return Scrollbar(
      controller: _unifiedVerticalScrollCtrl,
      child: SingleChildScrollView(
        controller: _unifiedVerticalScrollCtrl,
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: SingleChildScrollView(
          controller: _unifiedHorizontalScrollCtrl,
          scrollDirection: Axis.horizontal,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (var i = 0; i < diff.rows.length; i++)
                if (diff.rows[i].kind == 'modified') ...[
                  _buildUnifiedLine(
                    context: context,
                    kind: 'removed',
                    lineNo: diff.rows[i].left?.lineNo,
                    fallbackLineNo: i + 1,
                    text: diff.rows[i].left?.text ?? '',
                    lang: lang,
                    isDark: isDark,
                  ),
                  _buildUnifiedLine(
                    context: context,
                    kind: 'added',
                    lineNo: diff.rows[i].right?.lineNo,
                    fallbackLineNo: i + 1,
                    text: diff.rows[i].right?.text ?? '',
                    lang: lang,
                    isDark: isDark,
                  ),
                ] else
                  _buildUnifiedLine(
                    context: context,
                    kind: diff.rows[i].kind,
                    lineNo:
                        diff.rows[i].right?.lineNo ?? diff.rows[i].left?.lineNo,
                    fallbackLineNo: i + 1,
                    text:
                        diff.rows[i].hunkHeader ??
                        (diff.rows[i].right?.text ??
                            diff.rows[i].left?.text ??
                            ''),
                    lang: lang,
                    isDark: isDark,
                  ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildSplitDiff(
    BuildContext context,
    WorkspaceGitFileDiffInfo diff,
    String lang,
    bool isDark,
  ) {
    final colors = AppColors.of(context);
    final active = _splitHovered || _splitDragging;

    return LayoutBuilder(
      builder: (context, constraints) {
        final totalWidth = constraints.maxWidth;
        final dividerLeft = (totalWidth * _splitRatio) - 5;
        return Stack(
          children: [
            Scrollbar(
              controller: _splitScrollCtrl,
              child: ListView.builder(
                controller: _splitScrollCtrl,
                padding: const EdgeInsets.symmetric(vertical: 6),
                itemCount: diff.rows.length,
                itemBuilder: (context, index) {
                  final row = diff.rows[index];
                  if (_isHunkKind(row.kind)) {
                    return Container(
                      margin: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 4,
                      ),
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 4,
                      ),
                      decoration: BoxDecoration(
                        color: colors.tintFill(colors.info),
                        borderRadius: AppRadii.radiusSm,
                      ),
                      child: SelectableText(
                        row.hunkHeader ?? '',
                        style: AppTypography.monoStyle(
                          12.5,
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
                      (row.right?.lineNo == widget.highlightedLine ||
                          row.left?.lineNo == widget.highlightedLine);
                  final leftFlex = (_splitRatio * 1000).round();
                  final rightFlex = ((1.0 - _splitRatio) * 1000).round();
                  return IntrinsicHeight(
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        Expanded(
                          flex: leftFlex,
                          child: Container(
                            decoration: BoxDecoration(
                              color: isHighlighted
                                  ? colors.tintFill(colors.activeAccent)
                                  : leftBg,
                            ),
                            foregroundDecoration: isHighlighted
                                ? BoxDecoration(
                                    border: Border(
                                      left: BorderSide(
                                        color: colors.activeAccent,
                                        width: 3,
                                      ),
                                    ),
                                  )
                                : null,
                            padding: const EdgeInsets.symmetric(
                              horizontal: 6,
                              vertical: 1.5,
                            ),
                            child: Row(
                              children: [
                                SelectionContainer.disabled(
                                  child: SizedBox(
                                    width: 26,
                                    child: Text(
                                      row.left?.lineNo != null
                                          ? '${row.left!.lineNo}'
                                          : '',
                                      textAlign: TextAlign.right,
                                      style: AppTypography.monoStyle(
                                        12.0,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 6),
                                Expanded(
                                  child: SelectableText.rich(
                                    TextSpan(
                                      style: AppTypography.monoStyle(
                                        13.0,
                                        color: leftFg,
                                      ),
                                      children: _highlightLineSpans(
                                        row.left?.text ?? '',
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
                          flex: rightFlex,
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
                                SelectionContainer.disabled(
                                  child: SizedBox(
                                    width: 26,
                                    child: Text(
                                      row.right?.lineNo != null
                                          ? '${row.right!.lineNo}'
                                          : '',
                                      textAlign: TextAlign.right,
                                      style: AppTypography.monoStyle(
                                        12.0,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 6),
                                Expanded(
                                  child: SelectableText.rich(
                                    TextSpan(
                                      style: AppTypography.monoStyle(
                                        13.0,
                                        color: rightFg,
                                      ),
                                      children: _highlightLineSpans(
                                        row.right?.text ?? '',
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
              ),
            ),
            if (totalWidth > 120)
              Positioned(
                left: dividerLeft.clamp(0.0, totalWidth - 10),
                top: 0,
                bottom: 0,
                width: 10,
                child: Semantics(
                  label: 'Resize diff split',
                  child: MouseRegion(
                    cursor: SystemMouseCursors.resizeColumn,
                    onEnter: (_) => setState(() => _splitHovered = true),
                    onExit: (_) => setState(() => _splitHovered = false),
                    child: GestureDetector(
                      key: const Key('diff-split-resize-handle'),
                      behavior: HitTestBehavior.opaque,
                      onDoubleTap: () => _setSplitRatio(0.5),
                      onHorizontalDragStart: (_) =>
                          setState(() => _splitDragging = true),
                      onHorizontalDragUpdate: (details) => _setSplitRatio(
                        _splitRatio + (details.delta.dx / totalWidth),
                      ),
                      onHorizontalDragEnd: (_) =>
                          setState(() => _splitDragging = false),
                      onHorizontalDragCancel: () =>
                          setState(() => _splitDragging = false),
                      child: Stack(
                        alignment: Alignment.center,
                        children: [
                          ColoredBox(
                            color: active
                                ? Colors.transparent
                                : colors.hairline,
                            child: const SizedBox(
                              width: 1,
                              height: double.infinity,
                            ),
                          ),
                          AnimatedContainer(
                            duration: const Duration(milliseconds: 140),
                            width: active ? 2.5 : 0,
                            height: active ? 48 : 0,
                            decoration: BoxDecoration(
                              color: active
                                  ? colors.focusRing
                                  : Colors.transparent,
                              borderRadius: AppRadii.radiusFull,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
          ],
        );
      },
    );
  }
}

class _ExpandedDiffDialog extends StatefulWidget {
  const _ExpandedDiffDialog({
    required this.title,
    required this.changes,
    required this.initialPath,
    required this.initialDiff,
    this.cachedDiffFor,
    required this.workspaceRoot,
    this.bridge,
    this.ideLauncher,
    this.onSelectFile,
    this.onToggleStage,
    this.onRevertFile,
    this.onRefresh,
    this.onStageAll,
    this.onCreatePr,
    this.onOpenInFiles,
    this.onOpenArtifact,
    required this.filesPanePersistenceKey,
    required this.splitRatioPersistenceKey,
  });

  final String title;
  final List<WorkspaceGitChangeEntryInfo> changes;
  final String initialPath;
  final WorkspaceGitFileDiffInfo initialDiff;
  final WorkspaceGitFileDiffInfo? Function(String path)? cachedDiffFor;
  final String workspaceRoot;
  final MeeraiRustBridge? bridge;
  final IdeLauncher? ideLauncher;
  final ValueChanged<WorkspaceGitChangeEntryInfo>? onSelectFile;
  final Future<void> Function(WorkspaceGitChangeEntryInfo entry)? onToggleStage;
  final Future<void> Function(WorkspaceGitChangeEntryInfo entry)? onRevertFile;
  final VoidCallback? onRefresh;
  final Future<void> Function()? onStageAll;
  final VoidCallback? onCreatePr;
  final ValueChanged<String>? onOpenInFiles;
  final ValueChanged<String>? onOpenArtifact;
  final String filesPanePersistenceKey;
  final String splitRatioPersistenceKey;

  @override
  State<_ExpandedDiffDialog> createState() => _ExpandedDiffDialogState();
}

class _ExpandedDiffDialogState extends State<_ExpandedDiffDialog> {
  late String _activePath = widget.initialPath;

  WorkspaceGitFileDiffInfo? get _activeDiff {
    if (_activePath == widget.initialPath) {
      return widget.cachedDiffFor?.call(_activePath) ?? widget.initialDiff;
    }
    return widget.cachedDiffFor?.call(_activePath);
  }

  @override
  Widget build(BuildContext context) {
    return DialogShell(
      title: _activePath,
      subtitle:
          '${widget.changes.length} ${widget.changes.length == 1 ? 'file' : 'files'} changed',
      icon: Icons.difference_outlined,
      maxWidth: 1180,
      maxHeight: 820,
      child: WorkspaceDiffView(
        changes: widget.changes,
        selectedPath: _activePath,
        selectedDiff: _activeDiff,
        cachedDiffFor: widget.cachedDiffFor,
        workspaceRoot: widget.workspaceRoot,
        bridge: widget.bridge,
        ideLauncher: widget.ideLauncher,
        onSelectFile: (entry) {
          setState(() => _activePath = entry.path);
          widget.onSelectFile?.call(entry);
        },
        onToggleStage: widget.onToggleStage,
        onRevertFile: widget.onRevertFile,
        onRefresh: widget.onRefresh,
        onStageAll: widget.onStageAll,
        onCreatePr: widget.onCreatePr,
        onOpenInFiles: widget.onOpenInFiles,
        onOpenArtifact: widget.onOpenArtifact,
        allowExpand: false,
        filesPanePersistenceKey: widget.filesPanePersistenceKey,
        splitRatioPersistenceKey: widget.splitRatioPersistenceKey,
      ),
    );
  }
}
