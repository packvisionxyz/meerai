import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/workspace_vcs_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/resizable_pane.dart';

class WorkspaceChangesPanel extends StatefulWidget {
  const WorkspaceChangesPanel({
    super.key,
    required this.adapter,
    this.keyPrefix = 'workspace',
    this.embedded = false,
  });

  final WorkspaceChangesAdapter adapter;
  final String keyPrefix;
  final bool embedded;

  @override
  State<WorkspaceChangesPanel> createState() => _WorkspaceChangesPanelState();
}

class _WorkspaceChangesPanelState extends State<WorkspaceChangesPanel> {
  WorkspaceGitChangesInfo? _changes;
  WorkspaceGitFileDiffInfo? _activeDiff;
  String? _activePath;
  bool _loading = false;
  String? _error;
  double _listWidth = 280;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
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
      });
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
        _activeDiff = diff;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _toggleStage(WorkspaceGitChangeEntryInfo entry) async {
    try {
      await widget.adapter.stageFile(
        path: entry.path,
        staged: !entry.staged,
      );
      await _load();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final changes = _changes;
    if (changes != null && !changes.isGitRepo) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Text(
            'This folder is not a Git repository. Use Checkpoints to snapshot and restore.',
            textAlign: TextAlign.center,
            style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
          ),
        ),
      );
    }

    final entries = changes?.entries ?? const <WorkspaceGitChangeEntryInfo>[];
    final diff = _activeDiff;
    final body = LayoutBuilder(
      builder: (context, constraints) => Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ResizablePane(
            handleKey: const Key('changes-list-resize-handle'),
            width: _listWidth,
            minWidth: 180,
            maxWidth: (constraints.maxWidth - 260).clamp(180.0, 560.0),
            defaultWidth: 280,
            edge: PaneEdge.left,
            showDivider: true,
            onWidthChanged: (w) => setState(() => _listWidth = w),
            child: Padding(
              padding: const EdgeInsets.only(right: 10),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    children: [
                      Text(
                        'Changed Files (${entries.length})',
                        style: TextStyle(
                          fontSize: 13.0,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                      const Spacer(),
                      IconButton(
                        tooltip: 'Refresh changes',
                        iconSize: 16,
                        onPressed: _loading ? null : () => unawaited(_load()),
                        icon: const Icon(Icons.refresh),
                      ),
                    ],
                  ),
                  if (_error != null)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 6),
                      child: Text(
                        _error!,
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.destructive,
                        ),
                      ),
                    ),
                  Expanded(
                    child: entries.isEmpty
                        ? Center(
                            child: Text(
                              _loading ? 'Loading…' : 'Working tree is clean.',
                              style: TextStyle(
                                fontSize: 13.0,
                                color: colors.mutedForeground,
                              ),
                            ),
                          )
                        : Material(
                            color: Colors.transparent,
                            child: ListView.builder(
                              itemCount: entries.length,
                              itemBuilder: (context, idx) {
                                final entry = entries[idx];
                                final selected = _activePath == entry.path;
                                return ListTile(
                                  dense: true,
                                  selected: selected,
                                  onTap: () => unawaited(_openDiff(entry)),
                                  leading: Text(
                                    entry.status,
                                    style: TextStyle(
                                      fontFamily: 'monospace',
                                      fontSize: 12.0,
                                      fontWeight: FontWeight.w700,
                                      color: entry.staged
                                          ? colors.success
                                          : colors.warning,
                                    ),
                                  ),
                                  title: Text(
                                    entry.path,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: const TextStyle(fontSize: 13.0),
                                  ),
                                  trailing: TextButton(
                                    key: Key(
                                      '${widget.keyPrefix}-git-stage-${entry.path}',
                                    ),
                                    onPressed: () =>
                                        unawaited(_toggleStage(entry)),
                                    child: Text(
                                      entry.staged ? 'Unstage' : 'Stage',
                                    ),
                                  ),
                                );
                              },
                            ),
                          ),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
          child: diff == null
              ? Center(
                  child: Text(
                    'Select a file to inspect its diff.',
                    style: TextStyle(
                      fontSize: 13.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                )
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(
                      '${diff.path}  (+${diff.additions} / -${diff.deletions})',
                      style: TextStyle(
                        fontFamily: 'monospace',
                        fontSize: 13.0,
                        fontWeight: FontWeight.w600,
                        color: colors.foregroundStrong,
                      ),
                    ),
                    const SizedBox(height: 8),
                    Expanded(
                      child: ListView.builder(
                        itemCount: diff.rows.length,
                        itemBuilder: (context, idx) {
                          final row = diff.rows[idx];
                          final bg = switch (row.kind) {
                            'added' => colors.success.withValues(alpha: 0.14),
                            'removed' =>
                              colors.destructive.withValues(alpha: 0.14),
                            'modified' =>
                              colors.warning.withValues(alpha: 0.10),
                            _ => Colors.transparent,
                          };
                          final text =
                              row.hunkHeader ??
                              row.right?.text ??
                              row.left?.text ??
                              '';
                          return Container(
                            color: bg,
                            padding: const EdgeInsets.symmetric(
                              horizontal: 6,
                              vertical: 1,
                            ),
                            child: Text(
                              text,
                              style: TextStyle(
                                fontFamily: 'monospace',
                                fontSize: 12.5,
                                color: row.kind == 'hunk_header'
                                    ? colors.mutedForeground
                                    : colors.foreground,
                              ),
                            ),
                          );
                        },
                      ),
                    ),
                  ],
                ),
        ),
      ],
    ),
    );

    if (widget.embedded) {
      return SizedBox(height: 360, child: body);
    }
    return body;
  }
}
