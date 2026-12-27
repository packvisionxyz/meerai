import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/studio_api_client.dart';
import '../../bridge/rust_bridge.dart';
import '../../daemon/daemon_controller.dart';
import '../../shell/shell_chrome_state.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/shared/workspace_checkpoints_panel.dart';
import '../../ui/widgets/composer_draft_store.dart';
import '../../ui/widgets/markdown_view.dart';
import '../../ui/widgets/split_desk.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/workbench_header.dart';
import 'idea_onboarding_view.dart';
import 'studio_controller.dart';
import 'studio_project_files_fallback.dart';
import 'viewports/aec_workbench_view.dart';
import 'viewports/agent_flow_view.dart';
import 'viewports/domain_inspect_workbench_view.dart';
import 'viewports/agent_trace_view.dart';
import 'viewports/asset_preview_tabs.dart';
import 'viewports/studio_preview_launcher.dart';
import 'viewports/audio_daw_view.dart';
import 'viewports/audio_preview_view.dart';
import 'viewports/constitution_view.dart';
import 'viewports/design_canvas_view.dart';
import 'viewports/design_tokens_view.dart';
import 'viewports/eval_matrix_view.dart';
import 'viewports/game_workbench_views.dart';
import 'viewports/mcp_lab_view.dart';
import 'viewports/model_3d_viewport.dart';
import 'viewports/motion_editor_view.dart';
import 'viewports/phase9_views.dart';
import 'viewports/physics_sandbox_view.dart';
import 'viewports/prompt_arena_view.dart';
import 'viewports/screen_designer_view.dart';
import 'viewports/spine_editor_view.dart';
import 'viewports/sprite_workshop_view.dart';
import 'viewports/studio_board_view.dart';
import 'viewports/studio_changes_view.dart';
import 'viewports/studio_chat_view.dart';
import 'viewports/video_nle_view.dart';
import 'viewports/worker_jobs_view.dart';

class StudioDaemonStatus {
  const StudioDaemonStatus({
    required this.status,
    required this.running,
    this.error,
    this.studioEnabled,
  });

  final DaemonStatus status;
  final bool running;
  final String? error;
  final bool? studioEnabled;
}

class StudioSplitDeskState {
  const StudioSplitDeskState({
    this.enabled = false,
    this.chatOnLeft = false,
    this.chatWidth = 420,
    this.narrowShowChat = false,
    this.workersOpen = false,
    this.activeThreadByScope = const {},
  });

  final bool enabled;
  final bool chatOnLeft;
  final double chatWidth;
  final bool narrowShowChat;
  final bool workersOpen;
  final Map<String, String?> activeThreadByScope;
}

class StudioChatContextBridge {
  const StudioChatContextBridge({
    this.pendingPrompt,
    this.pendingRoleId,
    this.overrideLabel,
    this.onAskDirectorWithContext,
    this.onClearPendingPrompt,
    this.onDismissContext,
  });

  final String? pendingPrompt;
  final String? pendingRoleId;
  final String? overrideLabel;
  final void Function(String contextLabel, {String? prompt, String? roleId})?
  onAskDirectorWithContext;
  final VoidCallback? onClearPendingPrompt;
  final VoidCallback? onDismissContext;
}

class StudioNavigationCallbacks {
  const StudioNavigationCallbacks({
    this.onOpenProviders,
    this.onOpenStudioDefaults,
    this.onOpenStudioMcpVault,
    this.onOpenHfModels,
    this.onOpenHub,
  });

  final VoidCallback? onOpenProviders;
  final VoidCallback? onOpenStudioDefaults;
  final VoidCallback? onOpenStudioMcpVault;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onOpenHub;
}

class StudioStageActions {
  const StudioStageActions({
    required this.onStartDaemon,
    required this.onOpenProject,
    required this.onNewProject,
    required this.onOpenFolder,
    this.onThreadCreated,
    this.onThreadsChanged,
    this.onToggleSplitDesk,
    this.onToggleChatSide,
    this.onSplitChatWidthChanged,
    this.onToggleWorkers,
    this.onSetNarrowShowChat,
    this.onOpenFile,
  });

  final VoidCallback onStartDaemon;
  final VoidCallback onOpenProject;
  final VoidCallback onNewProject;
  final ValueChanged<String> onOpenFolder;
  final void Function(String scope, StudioThreadInfo thread)? onThreadCreated;
  final VoidCallback? onThreadsChanged;
  final VoidCallback? onToggleSplitDesk;
  final VoidCallback? onToggleChatSide;
  final ValueChanged<double>? onSplitChatWidthChanged;
  final VoidCallback? onToggleWorkers;
  final ValueChanged<bool>? onSetNarrowShowChat;
  final FileLinkCallback? onOpenFile;
}

class StudioStage extends StatelessWidget {
  const StudioStage({
    super.key,
    required this.controller,
    required this.project,
    required this.daemon,
    required this.actions,
    this.bridge,
    this.chrome,
    this.pickDirectory,
    this.pickFile,
    this.draftStore,
    this.splitDesk = const StudioSplitDeskState(),
    this.chatContext = const StudioChatContextBridge(),
    this.navigation = const StudioNavigationCallbacks(),
    this.topBanner,
  });

  final StudioController controller;
  final StudioProjectInfo? project;
  final StudioDaemonStatus daemon;
  final StudioStageActions actions;
  final MeeraiRustBridge? bridge;
  final ShellChromeState? chrome;
  final PickDirectoryCallback? pickDirectory;
  final Future<String?> Function()? pickFile;
  final ComposerDraftStore? draftStore;
  final StudioSplitDeskState splitDesk;
  final StudioChatContextBridge chatContext;
  final StudioNavigationCallbacks navigation;
  final Widget? topBanner;

  Widget _buildViewport(
    BuildContext context,
    StudioProjectInfo current,
    StudioNavCategory activeCategory,
  ) {
    final colors = AppColors.of(context);
    final askWithContext = chatContext.onAskDirectorWithContext;
    return switch (activeCategory.id) {
      'board' => StudioBoardView(
        client: controller.client,
        projectId: current.id,
        refreshRevision: controller.boardRevision,
        detailRefreshRevision: controller.crDetailRevision,
        onRequestAiEdit: askWithContext == null
            ? null
            : (prompt, {roleId, contextLabel}) => askWithContext(
                contextLabel ?? 'Board',
                prompt: prompt,
                roleId: roleId,
              ),
      ),
      'changes' => StudioChangesView(
        client: controller.client,
        projectId: current.id,
        onChangeRequestCreated: () => controller.selectTab('board'),
      ),
      'overview' => WorkerJobsView(
        client: controller.client,
        project: current,
        manifest: controller.activeManifest,
        onOpenFiles: () => controller.selectTab('files'),
        onOpenConstitution: () => controller.selectTab('constitution'),
        onOpenFolder: () => actions.onOpenFolder(current.rootPath),
        onNavigateTab: controller.selectTab,
        onOpenStudioDefaults: navigation.onOpenStudioDefaults,
        onOpenProviders: navigation.onOpenProviders,
        onOpenMcpVault: navigation.onOpenStudioMcpVault,
      ),
      'files' => StudioProjectFilesView(
        controller: controller,
        project: current,
        bridge: bridge,
        onOpenFolder: actions.onOpenFolder,
      ),
      'constitution' => ConstitutionView(
        client: controller.client,
        projectId: current.id,
        manifest: controller.activeManifest,
      ),
      'asset_preview' => AssetPreviewTabs(
        client: controller.client,
        projectId: current.id,
        projectRootPath: current.rootPath,
        tabs: controller.openTabs,
        activeAssetId: controller.activeAssetId,
        onSelect: (assetId) {
          for (final t in controller.openTabs) {
            if (t.asset.id == assetId) {
              controller.openAsset(t.asset);
              break;
            }
          }
        },
        onPin: controller.pinTab,
        onClose: controller.closeTab,
        onAskDirector: askWithContext == null
            ? null
            : (asset) => askWithContext('Asset Preview · ${asset.relPath}'),
      ),
      'game_2d' => SpriteWorkshopView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
        projectRootPath: current.rootPath,
      ),
      'ai_prompt_arena' => PromptArenaView(
        client: controller.client,
        projectId: current.id,
      ),
      'ai_eval_matrix' => EvalMatrixView(
        client: controller.client,
        projectId: current.id,
      ),
      'ai_agent_flows' => AgentFlowView(
        client: controller.client,
        projectId: current.id,
      ),
      'ai_traces' => AgentTraceView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
      ),
      'ai_mcp_lab' => McpLabView(
        client: controller.client,
        projectId: current.id,
      ),
      'design_canvas' => DesignCanvasView(
        client: controller.client,
        projectId: current.id,
        onRequestAiEdit: askWithContext == null
            ? null
            : (prompt, {roleId, contextLabel}) => askWithContext(
                contextLabel ?? 'Design Canvas',
                prompt: prompt,
                roleId: roleId,
              ),
      ),
      'design_tokens' => DesignTokensView(
        client: controller.client,
        projectId: current.id,
        onRequestAiEdit: askWithContext == null
            ? null
            : (prompt, {roleId, contextLabel}) => askWithContext(
                contextLabel ?? 'Design Tokens',
                prompt: prompt,
                roleId: roleId,
              ),
      ),
      'game_screens' => ScreenDesignerView(
        client: controller.client,
        projectId: current.id,
        onRequestAiEdit: askWithContext == null
            ? null
            : (prompt, {roleId, contextLabel}) => askWithContext(
                contextLabel ?? 'Screen Designer',
                prompt: prompt,
                roleId: roleId,
              ),
      ),
      'audio_daw' => AudioDawView(
        client: controller.client,
        projectId: current.id,
      ),
      'audio_sfx' => AudioPreviewView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
      ),
      'video_timeline' || 'video_captions' => VideoNleView(
        client: controller.client,
        projectId: current.id,
      ),
      'motion_graphics' => MotionEditorView(
        client: controller.client,
        projectId: current.id,
        onRequestAiEdit: askWithContext == null
            ? null
            : (prompt, {roleId, contextLabel}) => askWithContext(
                contextLabel ?? 'Motion Graphics',
                prompt: prompt,
                roleId: roleId,
              ),
      ),
      'game_3d' => Model3DViewport(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
        projectRootPath: current.rootPath,
        onAskDirector: askWithContext == null
            ? null
            : (target) => askWithContext('3D Viewport · $target'),
      ),
      'spatial_staging' => Model3DViewport(
        client: controller.client,
        projectId: current.id,
        spatialMode: true,
        assets: controller.assets,
        projectRootPath: current.rootPath,
        onAskDirector: askWithContext == null
            ? null
            : (target) => askWithContext('Spatial 3D Staging · $target'),
      ),
      'game_spine' => SpineEditorView(
        client: controller.client,
        projectId: current.id,
      ),
      'game_physics' => PhysicsSandboxView(
        client: controller.client,
        projectId: current.id,
      ),
      'game_vfx' => SimpleGameToolView(
        title: 'GFX / VFX & Shaders',
        subtitle:
            'Validates .vfx.json emitters, .wgsl/.glsl shaders, and *.tsl.ts schemas.',
        badge: 'VFX / TSL',
        onOpenPreview: controller.client == null
            ? null
            : () => unawaited(
                launchStudioPreview(
                  controller.client!,
                  current.id,
                  kind: 'vfx',
                ),
              ),
      ),
      'game_maps' => SimpleGameToolView(
        title: 'Maps & Levels',
        subtitle:
            'Inspects .map3d.json modular placements, Gaussian splats, and .map2d.json/.tmj/.ldtk tilemaps.',
        badge: 'Maps 2D/3D',
        onOpenPreview: controller.client == null
            ? null
            : () => unawaited(
                launchStudioPreview(
                  controller.client!,
                  current.id,
                  kind: 'tilemap',
                ),
              ),
      ),
      'game_narrative' => const SimpleGameToolView(
        title: 'Narrative & Dialogue Graph',
        subtitle:
            'Simulates branching choices and audits dead-end nodes and missing locale keys.',
        badge: 'Narrative',
      ),
      'review' => ReviewDiffView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
        onChangeRequestCreated: () => controller.selectTab('board'),
      ),
      'checkpoints' => controller.client == null
          ? const Center(child: Text('Daemon not connected.'))
          : WorkspaceCheckpointsPanel(
              adapter: WorkspaceCheckpointsAdapter.studio(
                controller.client!,
                current.id,
              ),
            ),
      'links' => ProjectLinksView(
        client: controller.client,
        projectId: current.id,
      ),
      'comic_pages' => ComicLayoutView(projectId: current.id),
      'course_builder' => CourseStudioView(projectId: current.id),
      'aec_bim' => AecWorkbenchView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
        title: 'BIM & CAD Inspector',
      ),
      'aec_civil' => AecWorkbenchView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
        title: 'Site GIS, Calculations & BOQ',
      ),
      'eda_workbench' => DomainInspectWorkbenchView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
        title: 'PCB & Electronics Inspector',
        inspectEndpoint: 'eda/inspect',
        assetKinds: const {
          'schematic',
          'pcb_layout',
          'gerber',
          'spice_netlist',
          'bom_schedule',
        },
        disclaimer:
            'Preliminary automated EDA check only. Full ERC, DRC, DFM, and qualified electrical engineer review are required before fabrication.',
      ),
      'hdl_workbench' => DomainInspectWorkbenchView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
        title: 'IC, RTL & Waveform Inspector',
        inspectEndpoint: 'hdl/inspect',
        assetKinds: const {
          'rtl_source',
          'timing_constraint',
          'waveform_vcd',
          'ic_layout',
          'calc_sheet',
        },
        disclaimer:
            'Preliminary automated HDL check only. Full simulation, formal verification, STA, DRC, and LVS signoff are required before tapeout or deployment.',
      ),
      'exports' => CodeWiringView(
        client: controller.client,
        projectId: current.id,
        studioKind: current.studioKind,
      ),
      _ => Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            activeCategory.label,
            style: TextStyle(
              fontSize: 15,
              fontWeight: FontWeight.w600,
              color: colors.foregroundStrong,
            ),
          ),
          const SizedBox(height: 8),
          Text(
            activeCategory.phaseLabel == null
                ? 'Active modules: ${current.modules.map(studioModuleLabel).join(', ')}.'
                : 'Scheduled for ${activeCategory.phaseLabel}. Project manifest and isolated Studio profile are ready.',
            style: TextStyle(
              fontSize: 12.5,
              color: colors.mutedForeground,
            ),
          ),
        ],
      ),
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final studioDisabled = daemon.running && daemon.studioEnabled == false;
    final daemonStarting = daemon.status == DaemonStatus.starting;
    final daemonStoppedOrError =
        !daemon.running && daemon.status != DaemonStatus.starting;
    if (project == null) {
      if (daemon.running && !studioDisabled && controller.error == null) {
        return IdeaOnboardingView(
          client: controller.client,
          onProjectCreated: (created) async {
            await controller.refresh();
            await controller.selectProject(created.id, tab: 'chat');
          },
          onOpenExistingFolder: actions.onOpenProject,
          onBrowseTemplates: actions.onNewProject,
        );
      }
      return Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 460),
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(
                  Icons.auto_awesome_mosaic_outlined,
                  size: 36,
                  color: colors.mutedForeground,
                ),
                const SizedBox(height: 12),
                Text(
                  'Orchestrate games, video, audio, design & dev',
                  textAlign: TextAlign.center,
                  style: TextStyle(
                    fontSize: 17,
                    fontWeight: FontWeight.w600,
                    color: colors.foregroundStrong,
                  ),
                ),
                const SizedBox(height: 8),
                Text(
                  'Start a single-discipline project or combine modules in one isolated Studio workspace.',
                  textAlign: TextAlign.center,
                  style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
                ),
                if (daemonStarting) ...[
                  const SizedBox(height: 14),
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const SizedBox(
                        width: 14,
                        height: 14,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      ),
                      const SizedBox(width: 8),
                      Text(
                        'Starting local daemon…',
                        style: TextStyle(
                          fontSize: 12,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                ] else if (daemonStoppedOrError) ...[
                  const SizedBox(height: 12),
                  Text(
                    daemon.error ?? 'Local daemon is not running.',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontSize: 12,
                      color: daemon.status == DaemonStatus.error
                          ? colors.destructive
                          : colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 10),
                  OutlinedButton.icon(
                    key: const Key('studio-start-daemon-btn'),
                    onPressed: actions.onStartDaemon,
                    icon: const Icon(Icons.play_arrow, size: 15),
                    label: const Text('Start Daemon'),
                  ),
                ] else if (studioDisabled) ...[
                  const SizedBox(height: 12),
                  Text(
                    'Studio mode is disabled on this daemon.',
                    textAlign: TextAlign.center,
                    style: TextStyle(fontSize: 12, color: colors.warning),
                  ),
                ] else if (controller.error != null) ...[
                  const SizedBox(height: 10),
                  Text(
                    controller.error!,
                    textAlign: TextAlign.center,
                    style: TextStyle(fontSize: 11.5, color: colors.destructive),
                  ),
                  const SizedBox(height: 8),
                  OutlinedButton.icon(
                    key: const Key('studio-retry-btn'),
                    onPressed: controller.client == null
                        ? null
                        : () => unawaited(controller.refresh()),
                    icon: const Icon(Icons.refresh, size: 14),
                    label: const Text('Retry'),
                  ),
                ],
                const SizedBox(height: 16),
                Wrap(
                  spacing: 10,
                  runSpacing: 8,
                  alignment: WrapAlignment.center,
                  children: [
                    OutlinedButton.icon(
                      key: const Key('studio-empty-open-project'),
                      onPressed:
                          controller.client == null ||
                              !daemon.running ||
                              studioDisabled
                          ? null
                          : actions.onOpenProject,
                      icon: const Icon(Icons.folder_open_outlined, size: 15),
                      label: const Text('Open Project'),
                    ),
                    FilledButton.icon(
                      key: const Key('studio-empty-new-project'),
                      onPressed:
                          controller.client == null ||
                              !daemon.running ||
                              studioDisabled
                          ? null
                          : actions.onNewProject,
                      icon: const Icon(Icons.add, size: 15),
                      label: const Text('New Studio Project'),
                    ),
                  ],
                ),
                if (navigation.onOpenHub != null) ...[
                  const SizedBox(height: 12),
                  TextButton(
                    key: const Key('studio-crosslink-hub'),
                    onPressed: navigation.onOpenHub,
                    child: const Text(
                      'Need recurring background runs? Open Hub.',
                    ),
                  ),
                ],
              ],
            ),
          ),
        ),
      );
    }

    final current = project!;
    final activeCategory = controller.activeTab == 'asset_preview'
        ? const StudioNavCategory(
            id: 'asset_preview',
            label: 'Asset Preview',
            section: 'Assets',
          )
        : controller.activeCategories.firstWhere(
            (c) => c.id == controller.activeTab,
            orElse: () => controller.activeCategories.first,
          );
    final isChat = activeCategory.id == 'chat';
    final chatScope = activeCategory.id;
    String? activeContextLabel;
    if (!isChat) {
      if (chatContext.overrideLabel != null &&
          chatContext.overrideLabel!.isNotEmpty) {
        activeContextLabel = chatContext.overrideLabel;
      } else if (activeCategory.id == 'asset_preview' &&
          controller.activeAssetId != null) {
        StudioAssetInfo? activeAsset;
        for (final t in controller.openTabs) {
          if (t.asset.id == controller.activeAssetId) {
            activeAsset = t.asset;
            break;
          }
        }
        activeContextLabel = activeAsset != null
            ? '${activeCategory.label} · ${activeAsset.relPath}'
            : activeCategory.label;
      } else {
        activeContextLabel = activeCategory.label;
      }
    }

    final chatPane = StudioChatView(
      key: ValueKey('studio-chat-${current.id}-$chatScope'),
      client: controller.client,
      project: current,
      surfaceScope: chatScope,
      showThreadBar: false,
      activeThreadId: splitDesk.activeThreadByScope[chatScope],
      workersOpen: splitDesk.workersOpen,
      onThreadCreated: (t) => actions.onThreadCreated?.call(chatScope, t),
      onThreadsChanged: actions.onThreadsChanged,
      manifest: controller.activeManifest,
      bridge: bridge,
      onOpenWorkers: actions.onToggleWorkers,
      onOpenStudioDefaults: navigation.onOpenStudioDefaults,
      onOpenProviders: navigation.onOpenProviders,
      onOpenHfModels: navigation.onOpenHfModels,
      pickDirectory: pickDirectory,
      pickFile: pickFile,
      chrome: chrome,
      onOpenFile: actions.onOpenFile,
      activeContextLabel: activeContextLabel,
      pendingContextPrompt: chatContext.pendingPrompt,
      pendingContextRoleId: chatContext.pendingRoleId,
      onClearPendingContextPrompt: chatContext.onClearPendingPrompt,
      onDismissContext: chatContext.onDismissContext,
      draftStore: draftStore,
    );

    final header = WorkbenchHeader(
      height: 40,
      showBottomBorder: true,
      leading: const SizedBox.shrink(),
      center: Tooltip(
        message: current.rootPath,
        child: Row(
          children: [
            Flexible(
              child: Text(
                isChat
                    ? current.name
                    : '${current.name} · ${activeCategory.label}',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            const SizedBox(width: 8),
            StatusBadge(label: studioModuleLabel(current.studioKind)),
          ],
        ),
      ),
      trailing: [
        if (!isChat && splitDesk.enabled && actions.onToggleChatSide != null)
          HeaderIconButton(
            key: const Key('studio-chat-side-toggle'),
            tooltip: splitDesk.chatOnLeft
                ? 'Dock chat on right'
                : 'Dock chat on left',
            icon: Icons.swap_horiz,
            onPressed: actions.onToggleChatSide,
          ),
        if (!isChat && actions.onToggleSplitDesk != null)
          HeaderIconButton(
            key: const Key('studio-split-desk-toggle'),
            tooltip: splitDesk.enabled ? 'Hide chat' : 'Open chat',
            icon: splitDesk.enabled
                ? Icons.chat_bubble
                : Icons.chat_bubble_outline,
            onPressed: actions.onToggleSplitDesk,
          ),
      ],
    );

    if (isChat) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          header,
          if (topBanner != null) topBanner!,
          Expanded(child: chatPane),
        ],
      );
    }

    final stageViewport = Padding(
      padding: const EdgeInsets.all(16),
      child: _buildViewport(context, current, activeCategory),
    );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        header,
        if (topBanner != null) topBanner!,
        Expanded(
          child: !splitDesk.enabled
              ? stageViewport
              : SplitDesk(
                  splitKey: const Key('studio-split-desk'),
                  singlePaneKey: const Key('studio-single-pane-stage'),
                  secondaryResizableKey: const Key(
                    'studio-split-chat-resizable',
                  ),
                  secondaryResizeHandleKey: const Key(
                    'studio-split-chat-resize-handle',
                  ),
                  primaryLabel: 'Stage',
                  secondaryLabel: 'Chat',
                  secondaryWidth: splitDesk.chatWidth,
                  onSecondaryWidthChanged:
                      actions.onSplitChatWidthChanged ?? (_) {},
                  narrowShowSecondary: splitDesk.narrowShowChat,
                  onNarrowShowSecondaryChanged:
                      actions.onSetNarrowShowChat ?? (_) {},
                  secondaryOnLeft: splitDesk.chatOnLeft,
                  primary: stageViewport,
                  secondary: chatPane,
                ),
        ),
      ],
    );
  }
}
