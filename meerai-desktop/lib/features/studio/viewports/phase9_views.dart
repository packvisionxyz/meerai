import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/app_divider.dart';
import '../../../ui/widgets/app_toast.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/settings_group.dart';
import '../../../ui/widgets/status_badge.dart';

const List<SelectOption<String>> _kAnchorKindOptions = [
  SelectOption(value: 'image_2d', label: '2D Image'),
  SelectOption(value: 'sprite_frame', label: 'Sprite Frame'),
  SelectOption(value: 'spine_pose', label: 'Spine Pose'),
  SelectOption(value: 'screen_node', label: 'Screen Node'),
  SelectOption(value: 'camera_3d', label: '3D Camera'),
  SelectOption(value: 'map_coord', label: 'Map Coord'),
  SelectOption(value: 'physics_body', label: 'Physics Body'),
  SelectOption(value: 'video_frame', label: 'Video Frame'),
  SelectOption(value: 'audio_region', label: 'Audio Region'),
  SelectOption(value: 'design_node', label: 'Design Node'),
  SelectOption(value: 'eval_case', label: 'Eval Case'),
];

const List<SelectOption<String>> _kSeverityOptions = [
  SelectOption(value: 'note', label: 'Note'),
  SelectOption(value: 'minor', label: 'Minor'),
  SelectOption(value: 'major', label: 'Major'),
  SelectOption(value: 'blocker', label: 'Blocker'),
];

class ReviewDiffView extends StatefulWidget {
  const ReviewDiffView({
    super.key,
    required this.client,
    required this.projectId,
    this.assets = const [],
    this.refreshRevision = 0,
    this.onChangeRequestCreated,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioAssetInfo> assets;
  final int refreshRevision;
  final VoidCallback? onChangeRequestCreated;

  @override
  State<ReviewDiffView> createState() => _ReviewDiffViewState();
}

class _ReviewDiffViewState extends State<ReviewDiffView> {
  final _titleController = TextEditingController();
  final _assetController = TextEditingController(text: 'asset-main');
  final _commentController = TextEditingController();
  String? _selectedAssetId;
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
  void didUpdateWidget(covariant ReviewDiffView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId) {
      _reviews = const [];
      _selectedReviewId = null;
      _comments = const [];
      _diff = null;
      unawaited(_loadReviews());
    } else if (oldWidget.refreshRevision != widget.refreshRevision ||
        !identical(oldWidget.client, widget.client)) {
      unawaited(_loadReviews());
    }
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
      final assetId = widget.assets.isNotEmpty
          ? (_selectedAssetId != null &&
                    widget.assets.any((a) => a.id == _selectedAssetId)
                ? _selectedAssetId!
                : widget.assets.first.id)
          : (_assetController.text.trim().isEmpty
                ? 'asset-main'
                : _assetController.text.trim());
      await client.createReview(
        widget.projectId,
        assetId: assetId,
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
      await client.updateReviewStatus(
        widget.projectId,
        reviewId,
        status: status,
      );
      await _loadReviews();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _pinToCr(String reviewId) async {
    final client = widget.client;
    if (client == null) return;
    try {
      final cr = await client.createChangeRequestFromReview(
        widget.projectId,
        reviewId,
      );
      if (!mounted) return;
      setState(() => _error = null);
      AppToast.success(context, 'Created change request: ${cr.title}');
      widget.onChangeRequestCreated?.call();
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
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_runSampleDiff()),
              child: const Text('Run Pixel-Diff Heatmap'),
            ),
            IconButton(
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_loadReviews()),
              icon: const Icon(Icons.refresh, size: 18),
              tooltip: 'Refresh reviews',
            ),
          ],
        ),
        if (_diff != null) ...[
          const SizedBox(height: 8),
          Text(
            'Diff: ${_diff!.changedPixels}/${_diff!.totalPixels} pixels (${_diff!.changedPixelPct.toStringAsFixed(2)}%)',
            style: TextStyle(color: colors.mutedForeground, fontSize: 13.0),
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
                decoration: const InputDecoration(hintText: 'Pin title'),
              ),
            ),
            if (widget.assets.isNotEmpty)
              SizedBox(
                width: 220,
                child: Select<String>(
                  dropdownKey: const Key('review-asset-select'),
                  value:
                      _selectedAssetId != null &&
                          widget.assets.any((a) => a.id == _selectedAssetId)
                      ? _selectedAssetId!
                      : widget.assets.first.id,
                  options: [
                    for (final a in widget.assets)
                      SelectOption(value: a.id, label: a.relPath),
                  ],
                  onChanged: (v) {
                    if (v != null) setState(() => _selectedAssetId = v);
                  },
                ),
              )
            else
              SizedBox(
                width: 130,
                child: TextField(
                  controller: _assetController,
                  decoration: const InputDecoration(hintText: 'Asset ID'),
                ),
              ),
            SizedBox(
              width: 155,
              child: Select<String>(
                value: _anchorKind,
                options: _kAnchorKindOptions,
                onChanged: (v) {
                  if (v != null) setState(() => _anchorKind = v);
                },
              ),
            ),
            SizedBox(
              width: 110,
              child: Select<String>(
                value: _severity,
                options: _kSeverityOptions,
                onChanged: (v) {
                  if (v != null) setState(() => _severity = v);
                },
              ),
            ),
            FilledButton(
              key: const Key('studio-create-review-btn'),
              style: AppButtonStyles.fieldFilled(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_createReview()),
              child: const Text('Add Pin'),
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 8),
          Text(
            _error!,
            style: TextStyle(color: colors.destructive, fontSize: 13.0),
          ),
        ],
        const SizedBox(height: 12),
        if (_reviews.isEmpty)
          Text(
            'No review pins yet.',
            style: TextStyle(color: colors.mutedForeground, fontSize: 13.0),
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
                      key: Key('studio-review-pin-to-cr-${r.id}'),
                      onPressed: () => unawaited(_pinToCr(r.id)),
                      child: const Text('Create CR'),
                    ),
                    TextButton(
                      onPressed: () => unawaited(_setStatus(r.id, 'approved')),
                      child: const Text('Approve'),
                    ),
                    TextButton(
                      onPressed: () =>
                          unawaited(_setStatus(r.id, 'changes_requested')),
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
          Text(
            'Comments',
            style: TextStyle(
              color: colors.foregroundStrong,
              fontWeight: FontWeight.w600,
            ),
          ),
          for (final c in _comments)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 2),
              child: Text(
                '${c.authorKind}: ${c.body}',
                style: TextStyle(color: colors.mutedForeground, fontSize: 13.0),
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
                onPressed: widget.client == null
                    ? null
                    : () => unawaited(_postComment()),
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
    this.refreshRevision = 0,
  });

  final StudioApiClient? client;
  final String projectId;
  final int refreshRevision;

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
  void didUpdateWidget(covariant ProjectLinksView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId) {
      _links = const [];
      unawaited(_loadLinks());
    } else if (oldWidget.refreshRevision != widget.refreshRevision ||
        !identical(oldWidget.client, widget.client)) {
      unawaited(_loadLinks());
    }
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
        pinnedSha256: _shaController.text.trim().isEmpty
            ? null
            : _shaController.text.trim(),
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
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove project link?',
      message: 'Unlink "$alias" from this project?',
      confirmLabel: 'Unlink',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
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
                  hintText: 'Linked project ID',
                ),
              ),
            ),
            SizedBox(
              width: 120,
              child: TextField(
                controller: _aliasController,
                decoration: const InputDecoration(hintText: 'Alias'),
              ),
            ),
            SizedBox(
              width: 150,
              child: TextField(
                controller: _rootsController,
                decoration: const InputDecoration(hintText: 'Allowed roots'),
              ),
            ),
            SizedBox(
              width: 180,
              child: TextField(
                controller: _shaController,
                decoration: const InputDecoration(
                  hintText: 'Pinned SHA-256 (optional)',
                ),
              ),
            ),
            FilledButton(
              key: const Key('studio-add-link-btn'),
              style: AppButtonStyles.fieldFilled(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_addLink()),
              child: const Text('Link Project'),
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 8),
          Text(
            _error!,
            style: TextStyle(color: colors.destructive, fontSize: 13.0),
          ),
        ],
        const SizedBox(height: 12),
        if (_links.isEmpty)
          Text(
            'No linked projects configured.',
            style: TextStyle(color: colors.mutedForeground, fontSize: 13.0),
          )
        else
          for (var i = 0; i < _links.length; i++) ...[
            if (i > 0) const AppDivider(),
            SettingsRow(
              padding: const EdgeInsets.symmetric(vertical: 10),
              title: '${_links[i].alias} → ${_links[i].linkedProjectId}',
              subtitle:
                  'Roots: ${_links[i].allowedRoots.join(', ')}${_links[i].pinnedSha256 != null ? ' · SHA pinned' : ''}',
              trailing: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const StatusBadge(label: 'Read-Only'),
                  const SizedBox(width: 4),
                  IconButton(
                    tooltip: 'Unlink project',
                    onPressed: () => unawaited(_deleteLink(_links[i].alias)),
                    icon: const Icon(Icons.delete_outline, size: 15),
                  ),
                ],
              ),
            ),
          ],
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
              style: TextStyle(color: colors.mutedForeground, fontSize: 13.0),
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
              style: TextStyle(color: colors.mutedForeground, fontSize: 13.0),
            ),
          ],
        ),
      ),
    );
  }
}
