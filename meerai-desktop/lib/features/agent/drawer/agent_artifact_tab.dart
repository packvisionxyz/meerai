import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../../api/protocol_models.dart';
import '../../../bridge/rust_bridge.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/copy_button.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/markdown_view.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import '../agent_controller.dart';
import 'agent_drawer_paths.dart';

class AgentArtifactTab extends StatefulWidget {
  const AgentArtifactTab({
    super.key,
    required this.controller,
    this.initialPath,
    this.fallbackContent,
    this.bridge,
  });

  final AgentController controller;
  final String? initialPath;
  final String? fallbackContent;
  final MeeraiRustBridge? bridge;

  @override
  State<AgentArtifactTab> createState() => _ArtifactTabState();
}

class _ArtifactTabState extends State<AgentArtifactTab> {
  final TextEditingController _commentCtrl = TextEditingController();
  final FocusNode _commentFocusNode = FocusNode();
  final TextEditingController _editCtrl = TextEditingController();

  List<String> _artifacts = const [];
  String? _selectedPath;
  String _content = '';
  String? _loadError;
  List<String> _headings = const [];
  String _selectedSection = '';
  String _selectedText = '';
  String _pendingQuote = '';
  String? _editingCommentId;
  bool _commentsExpanded = false;
  bool _busy = false;
  bool _lastRunning = false;
  String _lastWorkspaceRoot = '';
  String? _lastSessionId;
  int _lastFileChangesLen = -1;
  int _refreshSeq = 0;

  @override
  void initState() {
    super.initState();
    _lastWorkspaceRoot = widget.controller.workspaceRoot;
    _lastSessionId = widget.controller.activeSessionId;
    _lastRunning = widget.controller.isRunning;
    _lastFileChangesLen = widget.controller.fileChanges.length;
    widget.controller.addListener(_onControllerUpdated);
    _refreshArtifacts(preferredPath: widget.initialPath);
  }

  @override
  void didUpdateWidget(covariant AgentArtifactTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.removeListener(_onControllerUpdated);
      widget.controller.addListener(_onControllerUpdated);
    }
    final rootChanged = widget.controller.workspaceRoot != _lastWorkspaceRoot;
    final sessionChanged = widget.controller.activeSessionId != _lastSessionId;
    if (widget.initialPath != oldWidget.initialPath ||
        rootChanged ||
        sessionChanged) {
      _lastWorkspaceRoot = widget.controller.workspaceRoot;
      _lastSessionId = widget.controller.activeSessionId;
      _selectedText = '';
      _pendingQuote = '';
      _refreshArtifacts(
        preferredPath: sessionChanged
            ? widget.initialPath
            : (widget.initialPath ?? _selectedPath),
      );
    } else if (widget.fallbackContent != oldWidget.fallbackContent &&
        _selectedPath == widget.initialPath) {
      _loadSelectedContent();
    }
  }

  void _onControllerUpdated() {
    if (!mounted) return;
    final running = widget.controller.isRunning;
    final sessionId = widget.controller.activeSessionId;
    final changesLen = widget.controller.fileChanges.length;
    final root = widget.controller.workspaceRoot;
    final turnFinished = _lastRunning && !running;
    final sessionChanged = sessionId != _lastSessionId;
    final rootChanged = root != _lastWorkspaceRoot;
    final changesChanged = changesLen != _lastFileChangesLen;
    _lastRunning = running;
    _lastSessionId = sessionId;
    _lastWorkspaceRoot = root;
    _lastFileChangesLen = changesLen;
    if (sessionChanged || rootChanged) {
      setState(() {
        _selectedText = '';
        _pendingQuote = '';
        _editingCommentId = null;
      });
      _refreshArtifacts(preferredPath: null);
    } else if (turnFinished || changesChanged) {
      _refreshArtifacts(preferredPath: _selectedPath);
    }
  }

  @override
  void dispose() {
    widget.controller.removeListener(_onControllerUpdated);
    _commentCtrl.dispose();
    _commentFocusNode.dispose();
    _editCtrl.dispose();
    super.dispose();
  }

  void _refreshArtifacts({String? preferredPath}) {
    final seq = ++_refreshSeq;
    final root = widget.controller.workspaceRoot;
    final sessionId = widget.controller.activeSessionId;
    final changes = List<AgentFileChange>.of(widget.controller.fileChanges);
    final preferred = preferredPath?.trim().replaceAll('\\', '/');
    if (preferred != null && preferred.isNotEmpty) {
      _selectedPath = preferred;
      _editingCommentId = null;
      _loadSelectedContent();
    }
    unawaited(
      discoverWorkspaceArtifactsAsync(root, changes, sessionId: sessionId).then(
        (discovered) {
          if (!mounted || seq != _refreshSeq) return;
          if (preferred != null &&
              preferred.isNotEmpty &&
              !belongsToOtherSessionArtifact(preferred, sessionId) &&
              !discovered.contains(preferred)) {
            discovered.insert(0, preferred);
          }
          String? nextSelected;
          if (preferred != null && discovered.contains(preferred)) {
            nextSelected = preferred;
          } else if (_selectedPath != null &&
              discovered.contains(_selectedPath)) {
            nextSelected = _selectedPath;
          } else if (discovered.isNotEmpty) {
            nextSelected = discovered.first;
          }
          setState(() {
            _artifacts = discovered;
            _selectedPath = nextSelected;
            _editingCommentId = null;
            _loadSelectedContent();
          });
        },
      ),
    );
  }

  int _loadSeq = 0;

  void _loadSelectedContent() {
    final path = _selectedPath;
    if (path == null || path.isEmpty) {
      _loadSeq++;
      _content = '';
      _loadError = null;
      _headings = const [];
      _selectedSection = '';
      return;
    }
    final seq = ++_loadSeq;
    final root = widget.controller.workspaceRoot;
    final safePath = resolveSafeWorkspacePath(root, path);
    if (safePath == null) {
      if (widget.fallbackContent != null && path == widget.initialPath) {
        _content = widget.fallbackContent!;
        _loadError = null;
      } else {
        _content = '';
        _loadError = 'Artifact path is outside the workspace root or invalid.';
      }
      _headings = _extractHeadings(_content);
      if (_selectedSection.isNotEmpty &&
          !_headings.contains(_selectedSection)) {
        _selectedSection = '';
      }
      return;
    }
    unawaited(_readArtifactAsync(seq, path, safePath));
  }

  Future<void> _readArtifactAsync(int seq, String path, String safePath) async {
    String loaded = '';
    String? err;
    try {
      final file = File(safePath);
      if (await file.exists()) {
        loaded = await file.readAsString();
      } else if (widget.fallbackContent != null && path == widget.initialPath) {
        loaded = widget.fallbackContent!;
      } else {
        err = 'Artifact file not found on disk: $path';
      }
    } catch (e) {
      if (widget.fallbackContent != null && path == widget.initialPath) {
        loaded = widget.fallbackContent!;
      } else {
        err = 'Could not read artifact: $e';
      }
    }
    if (!mounted || seq != _loadSeq || _selectedPath != path) return;
    setState(() {
      _content = loaded;
      _loadError = err;
      _headings = _extractHeadings(loaded);
      if (_selectedSection.isNotEmpty &&
          !_headings.contains(_selectedSection)) {
        _selectedSection = '';
      }
    });
  }

  List<String> _extractHeadings(String markdown) {
    final headings = <String>[];
    var inFence = false;
    final fenceRe = RegExp(r'^\s*(`{3,}|~{3,})');
    final headingRe = RegExp(r'^(#{1,3})\s+(.+?)\s*#*\s*$');
    for (final line in markdown.split('\n')) {
      if (fenceRe.hasMatch(line)) {
        inFence = !inFence;
        continue;
      }
      if (inFence) continue;
      final match = headingRe.firstMatch(line);
      if (match != null) {
        final text = match.group(2)!.trim();
        if (text.isNotEmpty && !headings.contains(text)) {
          headings.add(text);
        }
      }
    }
    return headings;
  }

  String _contentSummary(String markdown) {
    if (_headings.isNotEmpty) return _headings.first;
    for (final line in markdown.split('\n')) {
      final trimmed = line.trim();
      if (trimmed.isNotEmpty) {
        return trimmed.length > 120 ? '${trimmed.substring(0, 120)}…' : trimmed;
      }
    }
    return '';
  }

  String _formatTimestamp(int ms) {
    final dt = DateTime.fromMillisecondsSinceEpoch(ms);
    final hh = dt.hour.toString().padLeft(2, '0');
    final mm = dt.minute.toString().padLeft(2, '0');
    return '$hh:$mm';
  }

  String _detectSectionForExcerpt(String markdown, String excerpt) {
    final needle = excerpt
        .split('\n')
        .map((line) => line.trim())
        .firstWhere((line) => line.isNotEmpty, orElse: () => '');
    if (needle.isEmpty) return '';
    final probe = needle.length > 48 ? needle.substring(0, 48) : needle;
    final headingRe = RegExp(r'^(#{1,3})\s+(.+?)\s*#*\s*$');
    final fenceRe = RegExp(r'^\s*(`{3,}|~{3,})');
    var inFence = false;
    var currentHeading = '';
    for (final line in markdown.split('\n')) {
      if (fenceRe.hasMatch(line)) {
        inFence = !inFence;
        continue;
      }
      if (!inFence) {
        final match = headingRe.firstMatch(line);
        if (match != null) {
          currentHeading = match.group(2)!.trim();
        }
      }
      if (line.contains(probe)) {
        return currentHeading;
      }
    }
    return '';
  }

  void _startSelectionComment(String quote) {
    final trimmed = quote.trim();
    if (trimmed.isEmpty) return;
    final detected = _detectSectionForExcerpt(_content, trimmed);
    setState(() {
      _pendingQuote = trimmed;
      _selectedSection = detected;
      _commentsExpanded = true;
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _commentFocusNode.requestFocus();
      }
    });
  }

  void _addComment() {
    final path = _selectedPath;
    final text = _commentCtrl.text.trim();
    if (path == null || path.isEmpty || text.isEmpty) return;
    widget.controller.addArtifactComment(
      path,
      text: text,
      section: _selectedSection,
      quote: _pendingQuote,
    );
    setState(() {
      _commentCtrl.clear();
      _pendingQuote = '';
      _selectedText = '';
    });
  }

  void _beginEditComment(ArtifactComment comment) {
    setState(() {
      _editingCommentId = comment.id;
      _editCtrl.text = comment.text;
    });
  }

  void _saveEditedComment(String path, String commentId) {
    final text = _editCtrl.text.trim();
    if (text.isEmpty) return;
    widget.controller.updateArtifactComment(path, commentId, text);
    setState(() {
      _editingCommentId = null;
    });
  }

  Future<void> _confirmDeleteComment(
    BuildContext context,
    String path,
    ArtifactComment comment,
  ) async {
    final ok = await showConfirmDialog(
      context,
      title: 'Delete comment?',
      message: 'Remove this comment from "${p.basename(path)}"?',
      confirmLabel: 'Delete',
      confirmKey: Key('confirm-delete-artifact-comment-${comment.id}'),
    );
    if (ok && mounted) {
      widget.controller.deleteArtifactComment(path, comment.id);
      if (_editingCommentId == comment.id) {
        setState(() => _editingCommentId = null);
      }
    }
  }

  Future<void> _sendComments(String path) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      final summary = _contentSummary(_content);
      await widget.controller.sendArtifactComments(
        path,
        contentSummary: summary.isEmpty ? null : summary,
      );
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _requestChanges(
    String path,
    List<ArtifactComment> comments,
  ) async {
    final unresolvedCount = comments.where((c) => !c.resolved).length;
    if (unresolvedCount > 0) {
      await _sendComments(path);
      return;
    }
    widget.controller.setArtifactStatus(
      path,
      ArtifactReviewStatus.changesRequested,
    );
    setState(() => _commentsExpanded = true);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _commentFocusNode.requestFocus();
      }
    });
  }

  Future<void> _approve(String path) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await widget.controller.approveArtifact(path);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Widget _buildStatusBadge(ArtifactReviewStatus status) {
    return switch (status) {
      ArtifactReviewStatus.draft => const StatusBadge(
        label: 'Draft',
        tone: AppTone.neutral,
      ),
      ArtifactReviewStatus.changesRequested => const StatusBadge(
        label: 'Changes requested',
        tone: AppTone.warning,
      ),
      ArtifactReviewStatus.approved => const StatusBadge(
        label: 'Approved',
        tone: AppTone.success,
      ),
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ListenableBuilder(
      listenable: widget.controller,
      builder: (context, _) {
        final selected = _selectedPath;
        final comments = selected != null
            ? widget.controller.artifactComments(selected)
            : const <ArtifactComment>[];
        final unresolvedCount = comments.where((c) => !c.resolved).length;
        final status = selected != null
            ? widget.controller.artifactStatus(selected)
            : ArtifactReviewStatus.draft;

        return ColoredBox(
          color: Colors.transparent,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: Colors.transparent,
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.article_outlined,
                      size: 15,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: _artifacts.length > 1
                          ? Select<String>(
                              dropdownKey: const Key(
                                'artifact-selector-dropdown',
                              ),
                              dense: true,
                              value: selected,
                              options: [
                                for (final item in _artifacts)
                                  SelectOption<String>(
                                    value: item,
                                    label: p.basename(item),
                                    tooltip: item,
                                  ),
                              ],
                              onChanged: (next) {
                                if (next == null) return;
                                setState(() {
                                  _selectedPath = next;
                                  _editingCommentId = null;
                                  _loadSelectedContent();
                                });
                              },
                            )
                          : Tooltip(
                              message: selected ?? 'Artifacts',
                              waitDuration: const Duration(milliseconds: 400),
                              child: Text(
                                selected != null
                                    ? p.basename(selected)
                                    : 'Artifacts',
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 13.5,
                                  fontWeight: FontWeight.w600,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                    ),
                    if (selected != null) ...[
                      const SizedBox(width: 8),
                      _buildStatusBadge(status),
                      const SizedBox(width: 6),
                      OutlinedButton.icon(
                        key: const Key('artifact-toggle-comments-button'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () => setState(
                          () => _commentsExpanded = !_commentsExpanded,
                        ),
                        icon: const Icon(Icons.comment_outlined, size: 13),
                        label: Text(
                          unresolvedCount > 0
                              ? 'Comments ($unresolvedCount)'
                              : 'Comments',
                        ),
                      ),
                      const SizedBox(width: 6),
                      CopyButton(
                        buttonKey: const Key('artifact-copy-path-button'),
                        text: selected,
                        tooltip: 'Copy path',
                        iconSize: 14,
                      ),
                    ],
                    const SizedBox(width: 2),
                    IconButton(
                      key: const Key('artifact-refresh-button'),
                      tooltip: 'Refresh artifacts',
                      onPressed: () => setState(
                        () => _refreshArtifacts(preferredPath: selected),
                      ),
                      icon: Icon(
                        Icons.refresh,
                        size: 15,
                        color: colors.mutedForeground,
                      ),
                      constraints: const BoxConstraints.tightFor(
                        width: 26,
                        height: 26,
                      ),
                      padding: EdgeInsets.zero,
                    ),
                    if (selected != null)
                      SizedBox(
                        width: 26,
                        height: 26,
                        child: PopupMenu<String>(
                          tooltip: 'More actions',
                          onSelected: (choice) {
                            if (choice == 'comments') {
                              setState(
                                () => _commentsExpanded = !_commentsExpanded,
                              );
                            } else if (choice == 'refresh') {
                              setState(
                                () =>
                                    _refreshArtifacts(preferredPath: selected),
                              );
                            }
                          },
                          items: [
                            MenuItem<String>(
                              value: 'comments',
                              label: _commentsExpanded
                                  ? 'Hide comments'
                                  : 'Show comments (${comments.length})',
                            ),
                            const MenuItem<String>(
                              value: 'refresh',
                              label: 'Reload from disk',
                            ),
                          ],
                          child: SizedBox(
                            width: 26,
                            height: 26,
                            child: Icon(
                              Icons.more_horiz,
                              size: 15,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
              Expanded(
                child: selected == null
                    ? const SidebarEmptyState(
                        icon: Icons.article_outlined,
                        title: 'No artifacts found',
                        description: 'Session artifacts live in .meerai/artifacts/<session-id>/. Open a changed .md file from Changes to review it here.',
                      )
                    : ListView(
                        padding: const EdgeInsets.fromLTRB(24, 20, 24, 20),
                        children: [
                          Container(
                            key: const Key('artifact-markdown-card'),
                            color: Colors.transparent,
                            child: _loadError != null
                                ? Row(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: [
                                      Icon(
                                        Icons.error_outline,
                                        size: 16,
                                        color: colors.destructive,
                                      ),
                                      const SizedBox(width: 8),
                                      Expanded(
                                        child: Text(
                                          _loadError!,
                                          style: TextStyle(
                                            fontSize: 13.5,
                                            color: colors.destructiveText,
                                          ),
                                        ),
                                      ),
                                    ],
                                  )
                                : _content.trim().isEmpty
                                ? Text(
                                    'This artifact is empty.',
                                    style: Theme.of(context)
                                        .textTheme
                                        .bodySmall,
                                  )
                                : MarkdownView(
                                    source: _content,
                                    bridge: widget.bridge,
                                    textStyle: AppTypography.proseStyle(
                                      colors.foreground,
                                    ),
                                    onSelectionChanged: (text) {
                                      if (text == _selectedText) return;
                                      setState(() => _selectedText = text);
                                    },
                                    onCommentSelection: _startSelectionComment,
                                  ),
                          ),
                        ],
                      ),
              ),
              if (selected != null &&
                  _selectedText.isNotEmpty &&
                  _pendingQuote.isEmpty)
                Container(
                  margin: const EdgeInsets.fromLTRB(16, 4, 16, 4),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 7,
                  ),
                  decoration: BoxDecoration(
                    color: colors.card,
                    borderRadius: AppRadii.radiusMd,
                    border: Border.all(color: colors.border),
                  ),
                  child: Row(
                    children: [
                      Icon(
                        Icons.format_quote,
                        size: 14,
                        color: colors.infoText,
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(
                          _selectedText.replaceAll(RegExp(r'\s+'), ' '),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13.0,
                            color: colors.secondaryForeground,
                            fontStyle: FontStyle.italic,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      FilledButton.icon(
                        key: const Key('artifact-comment-selection-button'),
                        style: AppButtonStyles.compactFilled(context),
                        onPressed: () => _startSelectionComment(_selectedText),
                        icon: const Icon(Icons.add_comment_outlined, size: 13),
                        label: const Text('Comment on selection'),
                      ),
                      const SizedBox(width: 4),
                      IconButton(
                        tooltip: 'Dismiss selection',
                        onPressed: () => setState(() => _selectedText = ''),
                        icon: Icon(
                          Icons.close,
                          size: 14,
                          color: colors.mutedForeground,
                        ),
                        constraints: const BoxConstraints.tightFor(
                          width: 24,
                          height: 24,
                        ),
                        padding: EdgeInsets.zero,
                      ),
                    ],
                  ),
                ),
              if (selected != null &&
                  (_commentsExpanded || _pendingQuote.isNotEmpty))
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 4, 16, 4),
                  child: _buildCommentsPanel(context, selected, comments),
                ),
              if (selected != null)
                Container(
                  key: const Key('artifact-approval-bar'),
                  margin: const EdgeInsets.fromLTRB(16, 4, 16, 14),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 12,
                    vertical: 9,
                  ),
                  decoration: BoxDecoration(
                    color: colors.surfaceElevated,
                    borderRadius: AppRadii.radiusLg,
                    border: Border.all(color: colors.border),
                    boxShadow: [
                      BoxShadow(
                        color: colors.ambientShadow,
                        blurRadius: 12,
                        offset: const Offset(0, 4),
                      ),
                    ],
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: OutlinedButton.icon(
                          key: const Key('artifact-request-changes-button'),
                          style: AppButtonStyles.fieldOutlined(context),
                          onPressed: _busy
                              ? null
                              : () => unawaited(
                                  _requestChanges(selected, comments),
                                ),
                          icon: const Icon(
                            Icons.rate_review_outlined,
                            size: 14.5,
                          ),
                          label: Text(
                            unresolvedCount > 0
                                ? 'Request changes ($unresolvedCount)'
                                : 'Request changes',
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: FilledButton.icon(
                          key: const Key('artifact-approve-button'),
                          style: AppButtonStyles.fieldFilled(context),
                          onPressed: _busy
                              ? null
                              : () => unawaited(_approve(selected)),
                          icon: Icon(
                            status == ArtifactReviewStatus.approved
                                ? Icons.check_circle_outline
                                : Icons.play_arrow_rounded,
                            size: 16,
                          ),
                          label: const Text(
                            'Approve & implement',
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildCommentsPanel(
    BuildContext context,
    String path,
    List<ArtifactComment> comments,
  ) {
    final colors = AppColors.of(context);
    final sectionValue = _headings.contains(_selectedSection)
        ? _selectedSection
        : '';
    final unresolvedCount = comments.where((c) => !c.resolved).length;

    return Container(
      key: const Key('artifact-comments-panel'),
      constraints: const BoxConstraints(maxHeight: 280),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.hairline),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: AppSpacing.md,
              vertical: 8,
            ),
            child: Row(
              children: [
                Icon(
                  Icons.comment_outlined,
                  size: 14,
                  color: colors.mutedForeground,
                ),
                const SizedBox(width: 6),
                Text(
                  'Review comments',
                  style: TextStyle(
                    fontSize: 13.5,
                    fontWeight: FontWeight.w600,
                    color: colors.foreground,
                  ),
                ),
                const SizedBox(width: 6),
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
                    '$unresolvedCount/${comments.length}',
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.mutedForeground,
                      height: 1.2,
                    ),
                  ),
                ),
                const Spacer(),
                if (unresolvedCount > 0)
                  OutlinedButton.icon(
                    key: const Key('artifact-send-comments-button'),
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: _busy
                        ? null
                        : () => unawaited(_sendComments(path)),
                    icon: const Icon(Icons.send_outlined, size: 12.5),
                    label: Text('Send ($unresolvedCount)'),
                  ),
                const SizedBox(width: 4),
                IconButton(
                  tooltip: 'Hide comments',
                  onPressed: () => setState(() {
                    _commentsExpanded = false;
                    _pendingQuote = '';
                  }),
                  icon: Icon(
                    Icons.close,
                    size: 14,
                    color: colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                ),
              ],
            ),
          ),
          Flexible(
            child: SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(
                AppSpacing.md,
                0,
                AppSpacing.md,
                AppSpacing.md,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_pendingQuote.isNotEmpty) ...[
                    Container(
                      padding: const EdgeInsets.fromLTRB(10, 6, 6, 6),
                      decoration: BoxDecoration(
                        color: colors.tintFill(colors.info),
                        borderRadius: AppRadii.radiusMd,
                        border: Border(
                          left: BorderSide(color: colors.info, width: 3),
                        ),
                      ),
                      child: Row(
                        children: [
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  _selectedSection.isNotEmpty
                                      ? 'Commenting on selection · $_selectedSection'
                                      : 'Commenting on selection',
                                  style: TextStyle(
                                    fontSize: 12.0,
                                    fontWeight: FontWeight.w600,
                                    color: colors.infoText,
                                  ),
                                ),
                                const SizedBox(height: 2),
                                Text(
                                  _pendingQuote.replaceAll(RegExp(r'\s+'), ' '),
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    fontStyle: FontStyle.italic,
                                    color: colors.foreground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                          IconButton(
                            tooltip: 'Switch to whole document comment',
                            onPressed: () => setState(() => _pendingQuote = ''),
                            icon: Icon(
                              Icons.close,
                              size: 13.5,
                              color: colors.mutedForeground,
                            ),
                            constraints: const BoxConstraints.tightFor(
                              width: 24,
                              height: 24,
                            ),
                            padding: EdgeInsets.zero,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: AppSpacing.sm),
                  ] else if (_headings.isNotEmpty) ...[
                    Select<String>(
                      dropdownKey: const Key(
                        'artifact-comment-section-dropdown',
                      ),
                      dense: true,
                      value: sectionValue,
                      options: [
                        const SelectOption<String>(
                          value: '',
                          label: 'Whole document',
                        ),
                        for (final heading in _headings)
                          SelectOption<String>(value: heading, label: heading),
                      ],
                      onChanged: (next) {
                        if (next != null) {
                          setState(() => _selectedSection = next);
                        }
                      },
                    ),
                    const SizedBox(height: AppSpacing.sm),
                  ],
                  CallbackShortcuts(
                    bindings: <ShortcutActivator, VoidCallback>{
                      const SingleActivator(
                        LogicalKeyboardKey.enter,
                        meta: true,
                      ): _addComment,
                      const SingleActivator(
                        LogicalKeyboardKey.enter,
                        control: true,
                      ): _addComment,
                    },
                    child: TextField(
                      key: const Key('artifact-comment-input'),
                      controller: _commentCtrl,
                      focusNode: _commentFocusNode,
                      minLines: 2,
                      maxLines: 4,
                      style: TextStyle(
                        fontSize: 13.5,
                        color: colors.foreground,
                      ),
                      decoration: InputDecoration(
                        hintText: _pendingQuote.isNotEmpty
                            ? 'Comment on selected text… (⌘/Ctrl+Enter)'
                            : 'Add a comment on this artifact… (⌘/Ctrl+Enter)',
                        filled: true,
                        fillColor: colors.surfaceInput,
                        contentPadding: const EdgeInsets.symmetric(
                          horizontal: 12,
                          vertical: 10,
                        ),
                        border: OutlineInputBorder(
                          borderRadius: AppRadii.radiusMd,
                          borderSide: BorderSide(color: colors.border),
                        ),
                        enabledBorder: OutlineInputBorder(
                          borderRadius: AppRadii.radiusMd,
                          borderSide: BorderSide(color: colors.border),
                        ),
                        focusedBorder: OutlineInputBorder(
                          borderRadius: AppRadii.radiusMd,
                          borderSide: BorderSide(
                            color: colors.focusRing,
                            width: 1.25,
                          ),
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(height: 8),
                  Align(
                    alignment: Alignment.centerRight,
                    child: FilledButton.icon(
                      key: const Key('artifact-add-comment-button'),
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: _addComment,
                      icon: const Icon(Icons.add_comment_outlined, size: 13.5),
                      label: const Text('Add comment'),
                    ),
                  ),
                  if (comments.isNotEmpty) ...[
                    const SizedBox(height: AppSpacing.md),
                    for (var i = 0; i < comments.length; i++) ...[
                      if (i > 0) const SizedBox(height: 8),
                      _buildCommentCard(context, path, comments[i]),
                    ],
                  ],
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildCommentCard(
    BuildContext context,
    String path,
    ArtifactComment comment,
  ) {
    final colors = AppColors.of(context);
    final isEditing = _editingCommentId == comment.id;
    final scopeLabel = comment.section.isNotEmpty
        ? comment.section
        : 'Whole document';

    return Opacity(
      opacity: comment.resolved ? 0.62 : 1.0,
      child: Container(
        key: Key('artifact-comment-${comment.id}'),
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(
          color: colors.surfaceElevated,
          borderRadius: AppRadii.radiusMd,
          border: Border.all(color: colors.border),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Flexible(
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 7,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: comment.section.isNotEmpty
                          ? colors.tintFill(colors.info)
                          : colors.secondary,
                      borderRadius: AppRadii.radiusSm,
                    ),
                    child: Text(
                      scopeLabel,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12.0,
                        fontWeight: FontWeight.w600,
                        color: comment.section.isNotEmpty
                            ? colors.infoText
                            : colors.mutedForeground,
                      ),
                    ),
                  ),
                ),
                const SizedBox(width: 6),
                Text(
                  _formatTimestamp(comment.createdAtMs),
                  style: AppTypography.monoStyle(
                    12.5,
                    color: colors.mutedForeground,
                  ),
                ),
                const Spacer(),
                IconButton(
                  key: Key('resolve-artifact-comment-${comment.id}'),
                  tooltip: comment.resolved
                      ? 'Reopen comment'
                      : 'Resolve comment',
                  onPressed: () => widget.controller
                      .toggleArtifactCommentResolved(path, comment.id),
                  icon: Icon(
                    comment.resolved
                        ? Icons.replay_outlined
                        : Icons.check_circle_outline,
                    size: 14,
                    color: comment.resolved
                        ? colors.successText
                        : colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                ),
                IconButton(
                  tooltip: 'Edit comment',
                  onPressed: () => _beginEditComment(comment),
                  icon: Icon(
                    Icons.edit_outlined,
                    size: 13.5,
                    color: colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                ),
                IconButton(
                  tooltip: 'Delete comment',
                  onPressed: () =>
                      unawaited(_confirmDeleteComment(context, path, comment)),
                  icon: Icon(
                    Icons.delete_outline,
                    size: 13.5,
                    color: colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                ),
              ],
            ),
            if (comment.quote.isNotEmpty) ...[
              const SizedBox(height: 6),
              Container(
                padding: const EdgeInsets.fromLTRB(8, 4, 8, 4),
                decoration: BoxDecoration(
                  color: colors.surfaceInput,
                  borderRadius: AppRadii.radiusSm,
                  border: Border(
                    left: BorderSide(color: colors.info, width: 2.5),
                  ),
                ),
                child: Text(
                  comment.quote.replaceAll(RegExp(r'\s+'), ' '),
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12.5,
                    fontStyle: FontStyle.italic,
                    color: colors.secondaryForeground,
                  ),
                ),
              ),
            ],
            const SizedBox(height: 6),
            if (isEditing) ...[
              TextField(
                controller: _editCtrl,
                minLines: 2,
                maxLines: 5,
                autofocus: true,
                style: TextStyle(fontSize: 13.5, color: colors.foreground),
                decoration: InputDecoration(
                  filled: true,
                  fillColor: colors.surfaceInput,
                  contentPadding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 8,
                  ),
                  border: OutlineInputBorder(
                    borderRadius: AppRadii.radiusMd,
                    borderSide: BorderSide(color: colors.border),
                  ),
                ),
              ),
              const SizedBox(height: 6),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  TextButton(
                    style: AppButtonStyles.compactText(context),
                    onPressed: () => setState(() => _editingCommentId = null),
                    child: const Text('Cancel'),
                  ),
                  const SizedBox(width: 6),
                  FilledButton(
                    style: AppButtonStyles.compactFilled(context),
                    onPressed: () => _saveEditedComment(path, comment.id),
                    child: const Text('Save'),
                  ),
                ],
              ),
            ] else
              SelectableText(
                comment.text,
                style: TextStyle(
                  fontSize: 13.5,
                  height: 1.45,
                  decoration: comment.resolved
                      ? TextDecoration.lineThrough
                      : null,
                  color: colors.foreground,
                ),
              ),
          ],
        ),
      ),
    );
  }
}
