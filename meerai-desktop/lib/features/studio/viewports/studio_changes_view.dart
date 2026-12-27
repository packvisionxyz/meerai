import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../bridge/rust_bridge.dart';
import '../../../shell/ide_launcher.dart';
import '../../../ui/shared/workspace_changes_panel.dart';
import '../../../ui/shared/workspace_checkpoints_panel.dart';
import '../../../ui/widgets/segmented_control.dart';
import 'phase9_views.dart';

class StudioChangesView extends StatefulWidget {
  const StudioChangesView({
    super.key,
    required this.client,
    required this.projectId,
    this.workspaceRoot = '',
    this.initialPath,
    this.bridge,
    this.ideLauncher,
    this.onOpenInFiles,
    this.onChangeRequestCreated,
  });

  final StudioApiClient? client;
  final String projectId;
  final String workspaceRoot;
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

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Align(
          alignment: Alignment.centerLeft,
          child: SegmentedControl<String>(
            key: const Key('studio-changes-mode-toggle'),
            value: _tab,
            onChanged: (next) => setState(() => _tab = next),
            options: const [
              SegmentOption(value: 'git', label: 'Working Changes'),
              SegmentOption(value: 'checkpoints', label: 'Checkpoints'),
              SegmentOption(value: 'reviews', label: 'Review Pins'),
            ],
          ),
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
                      workspaceRoot: widget.workspaceRoot,
                      initialPath: widget.initialPath,
                      bridge: widget.bridge,
                      ideLauncher: widget.ideLauncher,
                      onOpenInFiles: widget.onOpenInFiles,
                      keyPrefix: 'studio',
                    ),
          },
        ),
      ],
    );
  }
}
