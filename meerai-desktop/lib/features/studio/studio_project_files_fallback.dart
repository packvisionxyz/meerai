import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../bridge/rust_bridge.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/workspace_files_panel.dart';
import '../../ui/widgets/resizable_pane.dart';
import 'studio_controller.dart';
import 'studio_left_rail.dart';

class StudioProjectFilesView extends StatelessWidget {
  const StudioProjectFilesView({
    super.key,
    required this.controller,
    required this.project,
    this.bridge,
    this.gitChanges = const [],
    this.onRefreshGit,
    this.ideLauncher,
    required this.onOpenFolder,
  });

  final StudioController controller;
  final StudioProjectInfo project;
  final MeeraiRustBridge? bridge;
  final List<AgentFileChange> gitChanges;
  final VoidCallback? onRefreshGit;
  final IdeLauncher? ideLauncher;
  final ValueChanged<String> onOpenFolder;

  @override
  Widget build(BuildContext context) {
    if (project.rootPath.trim().isNotEmpty &&
        Directory(project.rootPath).existsSync()) {
      final selected = controller.selectedFilePath;
      return WorkspaceFilesPanel(
        workspaceRoot: project.rootPath,
        gitChanges: gitChanges,
        onRefreshGit: onRefreshGit,
        ideLauncher: ideLauncher,
        openRequest: selected != null && selected.isNotEmpty
            ? WorkspaceFileOpenRequest(
                requestId: selected.hashCode,
                path: selected,
              )
            : null,
        onOpenInDiff: (_) => controller.selectTab('changes'),
        bridge: bridge,
      );
    }
    final colors = AppColors.of(context);
    final segments = controller.currentDir.isEmpty
        ? const <String>[]
        : controller.currentDir.split('/');

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 4,
          runSpacing: 4,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            TextButton(
              style: AppButtonStyles.compactText(context),
              onPressed: () => unawaited(controller.navigateDir('')),
              child: Text(project.name),
            ),
            for (var i = 0; i < segments.length; i++) ...[
              Text('/', style: TextStyle(color: colors.mutedForeground)),
              TextButton(
                style: AppButtonStyles.compactText(context),
                onPressed: () {
                  final target = segments.sublist(0, i + 1).join('/');
                  unawaited(controller.navigateDir(target));
                },
                child: Text(segments[i]),
              ),
            ],
            const SizedBox(width: 8),
            OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => onOpenFolder(
                controller.currentDir.isEmpty
                    ? project.rootPath
                    : '${project.rootPath}/${controller.currentDir}',
              ),
              icon: const Icon(Icons.folder_open_outlined, size: 13),
              label: const Text('Open in Finder / Files'),
            ),
          ],
        ),
        const SizedBox(height: 8),
        Expanded(
          child: LayoutBuilder(
            builder: (context, constraints) {
              final listPane = Container(
                decoration: BoxDecoration(
                  color: colors.card,
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(color: colors.hairline),
                ),
                child: StudioFileTreeSection(controller: controller),
              );
              final previewPane = Container(
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: colors.card,
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(color: colors.hairline),
                ),
                child: controller.selectedFilePath == null
                    ? Center(
                        child: Text(
                          'Select a file to preview.',
                          style: TextStyle(
                            fontSize: 13.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      )
                    : controller.fileReadError != null
                    ? Text(
                        controller.fileReadError!,
                        style: TextStyle(
                          fontSize: 13.0,
                          color: colors.destructive,
                        ),
                      )
                    : controller.selectedFile == null
                    ? const Center(child: CircularProgressIndicator())
                    : Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Row(
                            children: [
                              Expanded(
                                child: Text(
                                  controller.selectedFile!.relPath,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    fontWeight: FontWeight.w600,
                                    color: colors.foregroundStrong,
                                  ),
                                ),
                              ),
                              IconButton(
                                tooltip: 'Copy file path',
                                iconSize: 15,
                                onPressed: () {
                                  final full =
                                      '${project.rootPath}/${controller.selectedFile!.relPath}';
                                  Clipboard.setData(ClipboardData(text: full));
                                },
                                icon: const Icon(Icons.copy_outlined),
                              ),
                            ],
                          ),
                          if (controller.selectedFile!.truncated)
                            Text(
                              'Preview truncated at 256 KiB.',
                              style: TextStyle(
                                fontSize: 12.0,
                                color: colors.warning,
                              ),
                            ),
                          const SizedBox(height: 8),
                          Expanded(
                            child: SingleChildScrollView(
                              child: SelectableText(
                                controller.selectedFile!.content,
                                style: AppTypography.monoStyle(12.5),
                              ),
                            ),
                          ),
                        ],
                      ),
              );
              if (constraints.maxWidth < 520) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Expanded(flex: 2, child: listPane),
                    const SizedBox(height: 8),
                    Expanded(flex: 3, child: previewPane),
                  ],
                );
              }
              return Row(
                children: [
                  ResizablePane(
                    persistenceKey: 'studio.files_fallback.list',
                    handleKey: const Key('studio-files-fallback-resize-handle'),
                    minWidth: 180,
                    maxWidth: (constraints.maxWidth - 240).clamp(180.0, 520.0),
                    defaultWidth: 280,
                    edge: PaneEdge.left,
                    child: listPane,
                  ),
                  const SizedBox(width: 12),
                  Expanded(child: previewPane),
                ],
              );
            },
          ),
        ),
      ],
    );
  }
}
