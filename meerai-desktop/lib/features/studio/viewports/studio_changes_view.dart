import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../bridge/rust_bridge.dart';
import '../../../shell/ide_launcher.dart';
import '../../../ui/shared/workspace_changes_panel.dart';
import '../../../ui/shared/workspace_checkpoints_panel.dart';
import '../../../ui/widgets/segmented_control.dart';
import '../../../ui/widgets/select.dart';
import 'phase9_views.dart';

class StudioChangesView extends StatefulWidget {
  const StudioChangesView({
    super.key,
    required this.client,
    required this.projectId,
    this.workspaceRoot = '',
    this.projectRepos = const [],
    this.refreshRevision = 0,
    this.checkpointsRevision = 0,
    this.reviewsRevision = 0,
    this.initialPath,
    this.bridge,
    this.ideLauncher,
    this.onOpenInFiles,
    this.onChangeRequestCreated,
  });

  final StudioApiClient? client;
  final String projectId;
  final String workspaceRoot;
  final List<StudioProjectRepoInfo> projectRepos;
  final int refreshRevision;
  final int checkpointsRevision;
  final int reviewsRevision;
  final String? initialPath;
  final MeeraiRustBridge? bridge;
  final IdeLauncher? ideLauncher;
  final ValueChanged<String>? onOpenInFiles;
  final VoidCallback? onChangeRequestCreated;

  @override
  State<StudioChangesView> createState() => _StudioChangesViewState();
}

class _StudioChangesViewState extends State<StudioChangesView> {
  String _tab = 'git';
  String _selectedRepo = 'primary';

  List<StudioProjectRepoInfo> get _accessibleRepos => widget.projectRepos
      .where((r) => r.bound && r.existsOnDisk && r.accessMode != 'none')
      .toList(growable: false);

  String? get _activeRepoQuery =>
      _selectedRepo == 'primary' ? null : _selectedRepo;

  String get _activeRootPath {
    if (_selectedRepo == 'primary') return widget.workspaceRoot;
    for (final repo in _accessibleRepos) {
      if (repo.alias == _selectedRepo && repo.rootPath != null) {
        return repo.rootPath!;
      }
    }
    return widget.workspaceRoot;
  }

  @override
  void didUpdateWidget(covariant StudioChangesView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_selectedRepo != 'primary' &&
        !_accessibleRepos.any((r) => r.alias == _selectedRepo)) {
      _selectedRepo = 'primary';
    }
  }

  @override
  Widget build(BuildContext context) {
    final accessible = _accessibleRepos;
    final activeRepo = _activeRepoQuery;
    final activeRoot = _activeRootPath;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 10,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            SegmentedControl<String>(
              key: const Key('studio-changes-mode-toggle'),
              value: _tab,
              onChanged: (next) => setState(() => _tab = next),
              options: const [
                SegmentOption(value: 'git', label: 'Working Changes'),
                SegmentOption(value: 'checkpoints', label: 'Checkpoints'),
                SegmentOption(value: 'reviews', label: 'Review Pins'),
              ],
            ),
            if (accessible.isNotEmpty)
              SizedBox(
                width: 190,
                child: Select<String>(
                  dropdownKey: const Key('studio-changes-repo-select'),
                  dense: true,
                  value: _selectedRepo,
                  options: [
                    const SelectOption<String>(
                      value: 'primary',
                      label: 'Repo: primary',
                    ),
                    for (final repo in accessible)
                      SelectOption<String>(
                        value: repo.alias,
                        label: 'Repo: ${repo.alias}',
                      ),
                  ],
                  onChanged: (next) {
                    if (next != null) setState(() => _selectedRepo = next);
                  },
                ),
              ),
          ],
        ),
        const SizedBox(height: 12),
        Expanded(
          child: switch (_tab) {
            'checkpoints' =>
              widget.client == null
                  ? const Center(child: Text('Daemon not connected.'))
                  : WorkspaceCheckpointsPanel(
                      key: ValueKey('checkpoints-$_selectedRepo'),
                      adapter: WorkspaceCheckpointsAdapter.studio(
                        widget.client!,
                        widget.projectId,
                        repo: activeRepo,
                      ),
                      refreshRevision: widget.checkpointsRevision,
                    ),
            'reviews' => SingleChildScrollView(
              child: ReviewDiffView(
                client: widget.client,
                projectId: widget.projectId,
                refreshRevision: widget.reviewsRevision,
                onChangeRequestCreated: widget.onChangeRequestCreated,
              ),
            ),
            _ =>
              widget.client == null
                  ? const Center(child: Text('Daemon not connected.'))
                  : WorkspaceChangesPanel(
                      key: ValueKey('changes-$_selectedRepo'),
                      adapter: widget.client!.toChangesAdapter(
                        widget.projectId,
                        repo: activeRepo,
                      ),
                      workspaceRoot: activeRoot,
                      refreshRevision: widget.refreshRevision,
                      initialPath: _selectedRepo == 'primary'
                          ? widget.initialPath
                          : null,
                      bridge: widget.bridge,
                      ideLauncher: widget.ideLauncher,
                      onOpenInFiles: _selectedRepo == 'primary'
                          ? widget.onOpenInFiles
                          : null,
                      keyPrefix: 'studio-$_selectedRepo',
                    ),
          },
        ),
      ],
    );
  }
}
