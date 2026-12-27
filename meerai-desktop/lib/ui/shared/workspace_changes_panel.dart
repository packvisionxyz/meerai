import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/workspace_vcs_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../shell/ide_launcher.dart';
import 'workspace_diff_view.dart';

class WorkspaceChangesPanel extends StatefulWidget {
  const WorkspaceChangesPanel({
    super.key,
    required this.adapter,
    this.workspaceRoot = '',
    this.initialPath,
    this.bridge,
    this.ideLauncher,
    this.onOpenInFiles,
    this.onCreatePr,
    this.keyPrefix = 'workspace',
    this.embedded = false,
    this.refreshRevision = 0,
  });

  final WorkspaceChangesAdapter adapter;
  final String workspaceRoot;
  final String? initialPath;
  final MeeraiRustBridge? bridge;
  final IdeLauncher? ideLauncher;
  final ValueChanged<String>? onOpenInFiles;
  final VoidCallback? onCreatePr;
  final String keyPrefix;
  final bool embedded;
  final int refreshRevision;

  @override
  State<WorkspaceChangesPanel> createState() => _WorkspaceChangesPanelState();
}

class _WorkspaceChangesPanelState extends State<WorkspaceChangesPanel> {
  WorkspaceGitChangesInfo? _changes;
  final Map<String, WorkspaceGitFileDiffInfo> _diffCache = {};
  WorkspaceGitFileDiffInfo? _activeDiff;
  String? _activePath;
  bool _loading = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void didUpdateWidget(covariant WorkspaceChangesPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.workspaceRoot != widget.workspaceRoot ||
        oldWidget.keyPrefix != widget.keyPrefix) {
      _changes = null;
      _diffCache.clear();
      _activeDiff = null;
      _activePath = null;
      unawaited(_load());
    } else if (oldWidget.refreshRevision != widget.refreshRevision) {
      unawaited(_load());
    } else if (oldWidget.initialPath != widget.initialPath &&
        widget.initialPath != null &&
        widget.initialPath!.isNotEmpty) {
      final entry = _findEntry(widget.initialPath!);
      if (entry != null) {
        unawaited(_openDiff(entry));
      }
    }
  }

  WorkspaceGitChangeEntryInfo? _findEntry(String path) {
    final entries = _changes?.entries ?? const <WorkspaceGitChangeEntryInfo>[];
    for (final entry in entries) {
      if (entry.path == path) return entry;
    }
    return null;
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final changes = await widget.adapter.listChanges();
      if (!mounted) return;
      setState(() {
        _changes = changes;
        _loading = false;
        final validPaths = {for (final e in changes.entries) e.path};
        _diffCache.removeWhere((path, _) => !validPaths.contains(path));
        if (_activePath != null && !validPaths.contains(_activePath)) {
          _activePath = null;
          _activeDiff = null;
        }
      });
      if (changes.entries.isNotEmpty) {
        final desired = widget.initialPath ?? _activePath;
        final target = desired != null ? _findEntry(desired) : null;
        await _openDiff(target ?? changes.entries.first);
      }
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  Future<void> _openDiff(WorkspaceGitChangeEntryInfo entry) async {
    setState(() => _activePath = entry.path);
    try {
      final diff = await widget.adapter.getFileDiff(
        path: entry.path,
        status: entry.status,
      );
      if (!mounted) return;
      setState(() {
        _diffCache[entry.path] = diff;
        if (_activePath == entry.path) {
          _activeDiff = diff;
        }
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _toggleStage(WorkspaceGitChangeEntryInfo entry) async {
    try {
      await widget.adapter.stageFile(path: entry.path, staged: !entry.staged);
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _revertFile(WorkspaceGitChangeEntryInfo entry) async {
    final cb = widget.adapter.revertFile;
    if (cb == null) return;
    try {
      await cb(
        path: entry.path,
        status: entry.status,
        staged: entry.staged,
        unstaged: entry.unstaged,
      );
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _stageAll() async {
    final custom = widget.adapter.stageAll;
    try {
      if (custom != null) {
        await custom();
      } else {
        final entries =
            _changes?.entries ?? const <WorkspaceGitChangeEntryInfo>[];
        for (final entry in entries) {
          if (!entry.staged) {
            await widget.adapter.stageFile(path: entry.path, staged: true);
          }
        }
      }
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final changes = _changes;
    final view = WorkspaceDiffView(
      changes: changes?.entries ?? const [],
      isGitRepo: changes?.isGitRepo ?? true,
      loading: _loading,
      error: _error,
      selectedPath: _activePath,
      selectedDiff: _activeDiff,
      cachedDiffFor: (path) => _diffCache[path],
      workspaceRoot: widget.workspaceRoot,
      bridge: widget.bridge,
      ideLauncher: widget.ideLauncher,
      onSelectFile: (entry) => unawaited(_openDiff(entry)),
      onToggleStage: _toggleStage,
      onRevertFile: widget.adapter.revertFile != null ? _revertFile : null,
      onRefresh: () => unawaited(_load()),
      onStageAll: _stageAll,
      onCreatePr: widget.onCreatePr,
      onOpenInFiles: widget.onOpenInFiles,
      filesPanePersistenceKey: '${widget.keyPrefix}.diff.files',
      splitRatioPersistenceKey: '${widget.keyPrefix}.diff.splitRatio',
    );
    if (widget.embedded) {
      return SizedBox(height: 460, child: view);
    }
    return view;
  }
}
