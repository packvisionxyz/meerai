import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../ui/shared/workspace_changes_panel.dart';
import '../../../ui/shared/workspace_checkpoints_panel.dart';
import 'phase9_views.dart';

class StudioChangesView extends StatefulWidget {
  const StudioChangesView({
    super.key,
    required this.client,
    required this.projectId,
    this.onChangeRequestCreated,
  });

  final StudioApiClient? client;
  final String projectId;
  final VoidCallback? onChangeRequestCreated;

  @override
  State<StudioChangesView> createState() => _StudioChangesViewState();
}

class _StudioChangesViewState extends State<StudioChangesView> {
  String _tab = 'git';

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 6,
          children: [
            ChoiceChip(
              label: const Text('Working Changes'),
              selected: _tab == 'git',
              onSelected: (_) => setState(() => _tab = 'git'),
            ),
            ChoiceChip(
              label: const Text('Checkpoints'),
              selected: _tab == 'checkpoints',
              onSelected: (_) => setState(() => _tab = 'checkpoints'),
            ),
            ChoiceChip(
              label: const Text('Review Pins'),
              selected: _tab == 'reviews',
              onSelected: (_) => setState(() => _tab = 'reviews'),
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
                      adapter: WorkspaceCheckpointsAdapter.studio(
                        widget.client!,
                        widget.projectId,
                      ),
                    ),
            'reviews' => SingleChildScrollView(
              child: ReviewDiffView(
                client: widget.client,
                projectId: widget.projectId,
                onChangeRequestCreated: widget.onChangeRequestCreated,
              ),
            ),
            _ =>
              widget.client == null
                  ? const Center(child: Text('Daemon not connected.'))
                  : WorkspaceChangesPanel(
                      adapter: widget.client!.toChangesAdapter(
                        widget.projectId,
                      ),
                      keyPrefix: 'studio',
                    ),
          },
        ),
      ],
    );
  }
}
