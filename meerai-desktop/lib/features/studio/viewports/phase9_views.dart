import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

const List<String> _kAnchorKinds = [
  'image_2d',
  'sprite_frame',
  'spine_pose',
  'screen_node',
  'camera_3d',
  'map_coord',
  'physics_body',
  'video_frame',
  'audio_region',
  'design_node',
  'eval_case',
];

class ReviewDiffView extends StatefulWidget {
  const ReviewDiffView({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient? client;
  final String projectId;

  @override
  State<ReviewDiffView> createState() => _ReviewDiffViewState();
}

class _ReviewDiffViewState extends State<ReviewDiffView> {
  final _titleController = TextEditingController();
  final _assetController = TextEditingController(text: 'asset-main');
  final _commentController = TextEditingController();
  String _anchorKind = 'image_2d';
  String _severity = 'minor';
  List<StudioReviewInfo> _reviews = const [];
  String? _selectedReviewId;
  List<StudioReviewCommentInfo> _comments = const [];
  SnapshotDiffInfo? _diff;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_loadReviews());
  }

  @override
  void dispose() {
    _titleController.dispose();
    _assetController.dispose();
    _commentController.dispose();
    super.dispose();
  }

  Future<void> _loadReviews() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final items = await client.listReviews(widget.projectId);
      if (!mounted) return;
      setState(() {
        _reviews = items;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _createReview() async {
    final client = widget.client;
    if (client == null) return;
    final title = _titleController.text.trim();
    if (title.isEmpty) return;
    try {
      await client.createReview(
        widget.projectId,
        assetId: _assetController.text.trim().isEmpty
            ? 'asset-main'
            : _assetController.text.trim(),
        title: title,
        severity: _severity,
        anchorKind: _anchorKind,
      );
      _titleController.clear();
      await _loadReviews();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _setStatus(String reviewId, String status) async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.updateReviewStatus(widget.projectId, reviewId, status: status);
      await _loadReviews();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _selectReview(String reviewId) async {
    final client = widget.client;
    setState(() => _selectedReviewId = reviewId);
    if (client == null) return;
    try {
      final items = await client.listReviewComments(widget.projectId, reviewId);
      if (mounted) setState(() => _comments = items);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _postComment() async {
    final client = widget.client;
    final reviewId = _selectedReviewId;
    final body = _commentController.text.trim();
    if (client == null || reviewId == null || body.isEmpty) return;
    try {
      await client.addReviewComment(
        widget.projectId,
        reviewId,
        authorKind: 'operator',
        body: body,
      );
      _commentController.clear();
      await _selectReview(reviewId);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _runSampleDiff() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final base = List.filled(16, '00').join();
      final cand = List.filled(16, 'ff').join();
      final report = await client.diffSnapshots(
        widget.projectId,
        width: 2,
        height: 2,
        baselineRgbaHex: base,
        candidateRgbaHex: cand,
      );
      if (mounted) {
        setState(() {
          _diff = report;
          _error = null;
        });
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Multimodal Review Pins (11 Anchors)'),
            FilledButton.tonal(
              key: const Key('studio-pixel-diff-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_runSampleDiff()),
              child: const Text('Run Pixel-Diff Heatmap'),
            ),
            IconButton(
              onPressed: widget.client == null ? null : () => unawaited(_loadReviews()),
              icon: const Icon(Icons.refresh, size: 18),
              tooltip: 'Refresh reviews',
            ),
          ],
        ),
        if (_diff != null) ...[
          const SizedBox(height: 8),
          Text(
            'Diff: ${_diff!.changedPixels}/${_diff!.totalPixels} pixels (${_diff!.changedPixelPct.toStringAsFixed(2)}%)',
            style: TextStyle(color: colors.mutedForeground, fontSize: 12),
          ),
        ],
        const SizedBox(height: 12),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            SizedBox(
              width: 200,
              child: TextField(
                controller: _titleController,
                decoration: const InputDecoration(
                  labelText: 'Pin title',
                  isDense: true,
                ),
              ),
            ),
            SizedBox(
              width: 130,
              child: TextField(
                controller: _assetController,
                decoration: const InputDecoration(
                  labelText: 'Asset ID',
                  isDense: true,
                ),
              ),
            ),
            DropdownButton<String>(
              value: _anchorKind,
              items: _kAnchorKinds
                  .map((k) => DropdownMenuItem(value: k, child: Text(k)))
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _anchorKind = v);
              },
            ),
            DropdownButton<String>(
              value: _severity,
              items: const ['note', 'minor', 'major', 'blocker']
                  .map((s) => DropdownMenuItem(value: s, child: Text(s)))
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _severity = v);
              },
            ),
            FilledButton(
              key: const Key('studio-create-review-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_createReview()),
              child: const Text('Add Pin'),
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 8),
          Text(_error!, style: TextStyle(color: colors.destructive, fontSize: 12)),
        ],
        const SizedBox(height: 12),
        if (_reviews.isEmpty)
          Text(
            'No review pins yet.',
            style: TextStyle(color: colors.mutedForeground, fontSize: 12),
          )
        else
          ..._reviews.map(
            (r) => Card(
              child: ListTile(
                dense: true,
                title: Text(r.title),
                subtitle: Text('${r.anchorKind} · ${r.severity} · ${r.status}'),
                onTap: () => unawaited(_selectReview(r.id)),
                trailing: Wrap(
                  spacing: 4,
                  children: [
                    TextButton(
                      onPressed: () => unawaited(_setStatus(r.id, 'approved')),
                      child: const Text('Approve'),
                    ),
                    TextButton(
                      onPressed: () => unawaited(_setStatus(r.id, 'changes_requested')),
                      child: const Text('Changes'),
                    ),
                    TextButton(
                      onPressed: () => unawaited(_setStatus(r.id, 'resolved')),
                      child: const Text('Resolve'),
                    ),
                  ],
                ),
              ),
            ),
          ),
        if (_selectedReviewId != null) ...[
          const SizedBox(height: 12),
          Text('Comments', style: TextStyle(color: colors.foregroundStrong, fontWeight: FontWeight.w600)),
          for (final c in _comments)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 2),
              child: Text(
                '${c.authorKind}: ${c.body}',
                style: TextStyle(color: colors.mutedForeground, fontSize: 12),
              ),
            ),
          const SizedBox(height: 6),
          Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _commentController,
                  decoration: const InputDecoration(
                    labelText: 'Add comment',
                    isDense: true,
                  ),
                ),
              ),
              const SizedBox(width: 8),
              FilledButton.tonal(
                onPressed: widget.client == null ? null : () => unawaited(_postComment()),
                child: const Text('Post'),
              ),
            ],
          ),
        ],
      ],
    );
  }
}

class ProjectLinksView extends StatefulWidget {
  const ProjectLinksView({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient? client;
  final String projectId;

  @override
  State<ProjectLinksView> createState() => _ProjectLinksViewState();
}

class _ProjectLinksViewState extends State<ProjectLinksView> {
  final _linkedIdController = TextEditingController();
  final _aliasController = TextEditingController();
  final _rootsController = TextEditingController(text: 'assets');
  final _shaController = TextEditingController();
  List<StudioProjectLinkInfo> _links = const [];
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_loadLinks());
  }

  @override
  void dispose() {
    _linkedIdController.dispose();
    _aliasController.dispose();
    _rootsController.dispose();
    _shaController.dispose();
    super.dispose();
  }

  Future<void> _loadLinks() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final items = await client.listProjectLinks(widget.projectId);
      if (mounted) {
        setState(() {
          _links = items;
          _error = null;
        });
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _addLink() async {
    final client = widget.client;
    if (client == null) return;
    final linkedId = _linkedIdController.text.trim();
    final alias = _aliasController.text.trim();
    final roots = _rootsController.text
        .split(',')
        .map((e) => e.trim())
        .where((e) => e.isNotEmpty)
        .toList(growable: false);
    if (linkedId.isEmpty || alias.isEmpty || roots.isEmpty) return;
    try {
      await client.createProjectLink(
        widget.projectId,
        linkedProjectId: linkedId,
        alias: alias,
        allowedRoots: roots,
        pinnedSha256: _shaController.text.trim().isEmpty ? null : _shaController.text.trim(),
      );
      _aliasController.clear();
      _shaController.clear();
      await _loadLinks();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _deleteLink(String alias) async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.deleteProjectLink(widget.projectId, alias);
      await _loadLinks();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            StatusBadge(label: 'Read-Only'),
            StatusBadge(label: 'Cross-Project Asset Links'),
          ],
        ),
        const SizedBox(height: 12),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            SizedBox(
              width: 170,
              child: TextField(
                controller: _linkedIdController,
                decoration: const InputDecoration(
                  labelText: 'Linked project ID',
                  isDense: true,
                ),
              ),
            ),
            SizedBox(
              width: 120,
              child: TextField(
                controller: _aliasController,
                decoration: const InputDecoration(
                  labelText: 'Alias',
                  isDense: true,
                ),
              ),
            ),
            SizedBox(
              width: 150,
              child: TextField(
                controller: _rootsController,
                decoration: const InputDecoration(
                  labelText: 'Allowed roots',
                  isDense: true,
                ),
              ),
            ),
            SizedBox(
              width: 180,
              child: TextField(
                controller: _shaController,
                decoration: const InputDecoration(
                  labelText: 'Pinned SHA-256 (optional)',
                  isDense: true,
                ),
              ),
            ),
            FilledButton(
              key: const Key('studio-add-link-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_addLink()),
              child: const Text('Link Project'),
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 8),
          Text(_error!, style: TextStyle(color: colors.destructive, fontSize: 12)),
        ],
        const SizedBox(height: 12),
        if (_links.isEmpty)
          Text(
            'No linked projects configured.',
            style: TextStyle(color: colors.mutedForeground, fontSize: 12),
          )
        else
          ..._links.map(
            (link) => Card(
              child: ListTile(
                dense: true,
                title: Text('${link.alias} -> ${link.linkedProjectId}'),
                subtitle: Text(
                  'Roots: ${link.allowedRoots.join(', ')}${link.pinnedSha256 != null ? ' · SHA pinned' : ''}',
                ),
                trailing: Wrap(
                  spacing: 6,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    const StatusBadge(label: 'Read-Only'),
                    TextButton(
                      onPressed: () => unawaited(_deleteLink(link.alias)),
                      child: const Text('Unlink'),
                    ),
                  ],
                ),
              ),
            ),
          ),
      ],
    );
  }
}

class ComicLayoutView extends StatelessWidget {
  const ComicLayoutView({super.key, required this.projectId});

  final String projectId;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            const StatusBadge(label: 'Comic & Manga Studio'),
            const SizedBox(height: 8),
            Text(
              'Page Grid & Character Consistency Registry',
              style: TextStyle(
                color: colors.foregroundStrong,
                fontSize: 15,
                fontWeight: FontWeight.w600,
              ),
            ),
            const SizedBox(height: 4),
            Text(
              'Project $projectId validates .comic.json panels against registered character IDs and seeds.',
              style: TextStyle(color: colors.mutedForeground, fontSize: 12),
            ),
          ],
        ),
      ),
    );
  }
}

class CourseStudioView extends StatelessWidget {
  const CourseStudioView({super.key, required this.projectId});

  final String projectId;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            const StatusBadge(label: 'Interactive Course Studio'),
            const SizedBox(height: 8),
            Text(
              'Lessons & Quiz Builder',
              style: TextStyle(
                color: colors.foregroundStrong,
                fontSize: 15,
                fontWeight: FontWeight.w600,
              ),
            ),
            const SizedBox(height: 4),
            Text(
              'Project $projectId validates .course.json lesson uniqueness and quiz answer indexes.',
              style: TextStyle(color: colors.mutedForeground, fontSize: 12),
            ),
          ],
        ),
      ),
    );
  }
}
