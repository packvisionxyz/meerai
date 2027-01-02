import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../bridge/rust_bridge.dart';
import '../../daemon/daemon_controller.dart';
import '../../shell/ide_launcher.dart';
import '../../shell/shell_chrome_state.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/shared/workspace_checkpoints_panel.dart';
import '../../ui/widgets/app_toast.dart';
import '../../ui/widgets/composer_draft_store.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/markdown_view.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';
import '../../ui/widgets/workbench_header.dart';
import 'studio_idea_onboarding_view.dart';
import 'studio_controller.dart';
import 'studio_environment_dialog.dart';
import 'viewports/aec_workbench_view.dart';
import 'viewports/agent_flow_view.dart';
import 'viewports/domain_inspect_workbench_view.dart';
import 'viewports/agent_trace_view.dart';
import 'viewports/studio_file_workspace_view.dart';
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
    this.onToggleChatSidebar,
    this.onOpenFile,
    this.onCreateStudioFile,
    this.onToggleWorkspaceLock,
    this.onStartDirectorChat,
  });

  final VoidCallback onStartDaemon;
  final VoidCallback onOpenProject;
  final VoidCallback onNewProject;
  final ValueChanged<String> onOpenFolder;
  final VoidCallback? onToggleChatSidebar;
  final FileLinkCallback? onOpenFile;
  final VoidCallback? onCreateStudioFile;
  final VoidCallback? onToggleWorkspaceLock;
  final ValueChanged<String>? onStartDirectorChat;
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
    this.ideLauncher,
    this.gitChanges = const <AgentFileChange>[],
    this.pickDirectory,
    this.pickFile,
    this.draftStore,
    this.chatPane,
    this.chatSidebarOpen = false,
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
  final IdeLauncher? ideLauncher;
  final List<AgentFileChange> gitChanges;
  final PickDirectoryCallback? pickDirectory;
  final Future<String?> Function()? pickFile;
  final ComposerDraftStore? draftStore;
  final Widget? chatPane;
  final bool chatSidebarOpen;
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
        projectRepos: controller.projectRepos,
        refreshRevision: controller.boardRevision,
        detailRefreshRevision: controller.crDetailRevision,
        runsRevision: controller.runsRevision,
        workersRevision: controller.workersRevision,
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
        workspaceRoot: current.rootPath,
        projectRepos: controller.projectRepos,
        refreshRevision: controller.workspaceRevision,
        checkpointsRevision: controller.checkpointsRevision,
        reviewsRevision: controller.reviewsRevision,
        bridge: bridge,
        ideLauncher: ideLauncher,
        onOpenInFiles: (path) => unawaited(controller.openFilePreview(path)),
        onChangeRequestCreated: () => controller.selectTab('board'),
      ),
      'overview' => WorkerJobsView(
        client: controller.client,
        project: current,
        manifest: controller.activeManifest,
        runsRevision: controller.runsRevision,
        workersRevision: controller.workersRevision,
        mcpRevision: controller.mcpRevision,
        providersRevision: controller.providersRevision.value,
        onOpenFiles: () => controller.selectTab('files'),
        onOpenConstitution: () => controller.selectTab('constitution'),
        onOpenFolder: () => actions.onOpenFolder(current.rootPath),
        onNavigateTab: controller.selectTab,
        onStartDirectorChat: actions.onStartDirectorChat,
        onOpenStudioDefaults: navigation.onOpenStudioDefaults,
        onOpenProviders: navigation.onOpenProviders,
        onOpenMcpVault: navigation.onOpenStudioMcpVault,
      ),
      'files' || 'asset_preview' => StudioFileWorkspaceView(
        controller: controller,
        project: current,
        bridge: bridge,
        ideLauncher: ideLauncher,
        gitChanges: gitChanges,
        onOpenFolder: actions.onOpenFolder,
        onCreateStudioFile: actions.onCreateStudioFile,
        onAskAiWithContext: askWithContext,
        onOpenChanges: () => controller.selectTab('changes'),
        onToggleWorkspaceLock: actions.onToggleWorkspaceLock,
      ),
      'constitution' => ConstitutionView(
        client: controller.client,
        projectId: current.id,
        manifest: controller.activeManifest,
        refreshRevision: controller.constitutionRevision,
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
        refreshRevision: controller.evalRunsRevision,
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
        refreshRevision: controller.mcpRevision,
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
        subtitle: 'Validates .vfx.json emitters, .wgsl/.glsl shaders, and *.tsl.ts schemas.',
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
        subtitle: 'Inspects .map3d.json modular placements, Gaussian splats, and .map2d.json/.tmj/.ldtk tilemaps.',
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
        subtitle: 'Simulates branching choices and audits dead-end nodes and missing locale keys.',
        badge: 'Narrative',
      ),
      'review' => ReviewDiffView(
        client: controller.client,
        projectId: current.id,
        assets: controller.assets,
        refreshRevision: controller.reviewsRevision,
        onChangeRequestCreated: () => controller.selectTab('board'),
      ),
      'checkpoints' =>
        controller.client == null
            ? const Center(child: Text('Daemon not connected.'))
            : WorkspaceCheckpointsPanel(
                adapter: WorkspaceCheckpointsAdapter.studio(
                  controller.client!,
                  current.id,
                ),
                refreshRevision: controller.checkpointsRevision,
              ),
      'links' => ProjectLinksView(
        client: controller.client,
        projectId: current.id,
        refreshRevision: controller.linksRevision,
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
        disclaimer: 'Preliminary automated EDA check only. Full ERC, DRC, DFM, and qualified electrical engineer review are required before fabrication.',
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
        disclaimer: 'Preliminary automated HDL check only. Full simulation, formal verification, STA, DRC, and LVS signoff are required before tapeout or deployment.',
      ),
      'exports' => CodeWiringView(
        client: controller.client,
        projectId: current.id,
        studioKind: current.studioKind,
        targetRuntime: current.targetRuntime,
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
            style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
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
                  style: TextStyle(
                    fontSize: 13.5,
                    color: colors.mutedForeground,
                  ),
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
                          fontSize: 13.0,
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
                      fontSize: 13.0,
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
                    style: TextStyle(fontSize: 13.0, color: colors.warning),
                  ),
                ] else if (controller.error != null) ...[
                  const SizedBox(height: 10),
                  Text(
                    controller.error!,
                    textAlign: TextAlign.center,
                    style: TextStyle(fontSize: 12.5, color: colors.destructive),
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
                    : '${current.name} · ${(activeCategory.id == 'files' || activeCategory.id == 'asset_preview') && controller.activeFilePath != null ? controller.activeFilePath!.split('/').last : activeCategory.label}',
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
        if (controller.client != null) ...[
          _StudioLivePreviewButton(
            client: controller.client!,
            projectId: current.id,
          ),
          const SizedBox(width: 6),
        ],
        TapSurface(
          key: const Key('studio-workspace-lock-toggle'),
          borderRadius: AppRadii.radiusSm,
          color: controller.isWorkspaceLocked
              ? Colors.transparent
              : colors.tintFill(colors.warning),
          tooltip: controller.isWorkspaceLocked
              ? 'Workspace is locked (read-only). Click to unlock editing.'
              : 'Workspace is unlocked for editing. Click to lock (read-only).',
          onTap:
              actions.onToggleWorkspaceLock ??
              () => controller.setWorkspaceEditMode(
                controller.isWorkspaceLocked
                    ? StudioWorkspaceEditMode.editing
                    : StudioWorkspaceEditMode.readOnly,
              ),
          child: Container(
            height: 26,
            padding: const EdgeInsets.symmetric(horizontal: 8),
            decoration: BoxDecoration(
              borderRadius: AppRadii.radiusSm,
              border: Border.all(
                color: controller.isWorkspaceLocked
                    ? colors.hairline
                    : colors.warning.withValues(alpha: 0.45),
              ),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(
                  controller.isWorkspaceLocked
                      ? Icons.lock_outline
                      : Icons.lock_open_outlined,
                  size: 13.5,
                  color: controller.isWorkspaceLocked
                      ? colors.mutedForeground
                      : colors.warningText,
                ),
                const SizedBox(width: 4),
                Text(
                  controller.isWorkspaceLocked ? 'Read-only' : 'Editing',
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w500,
                    color: controller.isWorkspaceLocked
                        ? colors.mutedForeground
                        : colors.warningText,
                  ),
                ),
              ],
            ),
          ),
        ),
        const SizedBox(width: 4),
        if (!isChat && actions.onToggleChatSidebar != null)
          HeaderIconButton(
            key: const Key('studio-split-desk-toggle'),
            tooltip: chatSidebarOpen ? 'Hide chat' : 'Open chat',
            icon: chatSidebarOpen
                ? Icons.chat_bubble
                : Icons.chat_bubble_outline,
            onPressed: actions.onToggleChatSidebar,
          ),
      ],
    );

    if (isChat) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          header,
          ?topBanner,
          Expanded(child: chatPane ?? const SizedBox.shrink()),
        ],
      );
    }

    final isFlushFileStage =
        activeCategory.id == 'files' || activeCategory.id == 'asset_preview';
    final stageViewport = isFlushFileStage
        ? _buildViewport(context, current, activeCategory)
        : Padding(
            padding: const EdgeInsets.all(16),
            child: _buildViewport(context, current, activeCategory),
          );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        header,
        ?topBanner,
        Expanded(child: stageViewport),
      ],
    );
  }
}

class _StudioLivePreviewButton extends StatefulWidget {
  const _StudioLivePreviewButton({
    required this.client,
    required this.projectId,
  });

  final StudioApiClient client;
  final String projectId;

  @override
  State<_StudioLivePreviewButton> createState() =>
      _StudioLivePreviewButtonState();
}

class _StudioLivePreviewButtonState extends State<_StudioLivePreviewButton> {
  StudioLivePreviewStatus? _status;
  bool _busy = false;
  bool _building = false;

  @override
  void initState() {
    super.initState();
    unawaited(_refreshStatus());
  }

  @override
  void didUpdateWidget(covariant _StudioLivePreviewButton oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId ||
        !identical(oldWidget.client, widget.client)) {
      _status = null;
      unawaited(_refreshStatus());
    }
  }

  Future<void> _refreshStatus() async {
    final targetId = widget.projectId;
    try {
      final status = await widget.client.getLivePreviewStatus(targetId);
      if (!mounted || widget.projectId != targetId) return;
      setState(() => _status = status);
    } catch (_) {}
  }

  void _showMessage(
    String message, {
    bool isError = false,
    String? actionLabel,
    VoidCallback? onAction,
    String? dedupeKey,
  }) {
    if (!mounted) return;
    if (isError) {
      AppToast.error(
        context,
        message,
        actionLabel: actionLabel,
        onAction: onAction,
        dedupeKey: dedupeKey,
      );
    } else {
      AppToast.info(
        context,
        message,
        actionLabel: actionLabel,
        onAction: onAction,
        dedupeKey: dedupeKey,
      );
    }
  }

  void _showBuildingBanner(String buildCmd) {
    if (!mounted) return;
    AppToast.info(
      context,
      'Building preview with `$buildCmd`…',
      duration: const Duration(seconds: 30),
      dedupeKey: 'studio-live-preview-build',
    );
  }

  Future<void> _openPreviewUrl(String? rawUrl) async {
    if (rawUrl == null || rawUrl.isEmpty) return;
    final uri = Uri.tryParse(rawUrl);
    if (uri != null) {
      await launchUrl(uri, mode: LaunchMode.externalApplication);
    }
  }

  Future<void> _confirmAndBuildLive({String? dir}) async {
    if (_busy) return;
    final buildCmd = _status?.buildCommand;
    if (buildCmd == null || buildCmd.isEmpty) {
      _showMessage(
        'No built preview or build command found (expected just web/build, make web/build, or package.json build script).',
        isError: true,
      );
      return;
    }
    final confirmed = await showConfirmDialog(
      context,
      title: 'Build and preview',
      message:
          'Run `$buildCmd` outside the sandbox and start the loopback preview server?',
      confirmLabel: 'Build & preview',
      destructive: false,
      confirmKey: const Key('studio-live-preview-confirm-build'),
      icon: Icons.build_outlined,
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _building = true;
    });
    _showBuildingBanner(buildCmd);
    try {
      final status = await launchStudioLivePreview(
        widget.client,
        widget.projectId,
        dir: dir,
        build: true,
        operatorConfirmed: true,
      );
      if (!mounted) return;
      setState(() => _status = status);
      final url = status.url;
      _showMessage(
        url != null ? 'Preview ready at $url' : 'Preview ready.',
        actionLabel: url != null ? 'Open' : null,
        onAction: url != null ? () => unawaited(_openPreviewUrl(url)) : null,
        dedupeKey: 'studio-live-preview-build',
      );
    } catch (err) {
      _showMessage(err.toString(), isError: true);
    } finally {
      if (mounted) {
        setState(() {
          _busy = false;
          _building = false;
        });
      }
    }
  }

  Future<void> _openLive({String? dir}) async {
    if (_busy) return;
    final dirs = _status?.availableDirs ?? const <String>[];
    final buildCmd = _status?.buildCommand;
    if (dir == null && dirs.isEmpty && buildCmd != null) {
      await _confirmAndBuildLive();
      return;
    }
    setState(() => _busy = true);
    var promptBuild = false;
    try {
      final status = await launchStudioLivePreview(
        widget.client,
        widget.projectId,
        dir: dir,
      );
      if (!mounted) return;
      setState(() => _status = status);
    } catch (err) {
      final msg = err.toString();
      if (msg.contains('No built preview found') && buildCmd != null) {
        promptBuild = true;
      } else {
        _showMessage(msg, isError: true);
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
    if (promptBuild && mounted) {
      await _confirmAndBuildLive(dir: dir);
    }
  }

  Future<void> _stopLive() async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      final status = await widget.client.stopLivePreview(widget.projectId);
      if (!mounted) return;
      setState(() => _status = status);
      _showMessage('Live preview stopped.');
    } catch (err) {
      _showMessage(err.toString(), isError: true);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final running = _status?.running == true;
    final dirs = _status?.availableDirs ?? const <String>[];
    final activeDir = _status?.dir;
    final buildCmd = _status?.buildCommand;

    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        TapSurface(
          key: const Key('studio-live-preview-button'),
          borderRadius: AppRadii.radiusSm,
          color: running ? colors.tintFill(colors.success) : Colors.transparent,
          tooltip: _building && buildCmd != null
              ? 'Building preview with `$buildCmd`…'
              : (running
                    ? 'Open live preview (${activeDir ?? 'dist'} · ${_status?.url ?? ''})'
                    : (dirs.isEmpty && buildCmd != null
                          ? 'Build ($buildCmd) and serve on loopback'
                          : 'Serve built output (dist/) on loopback and open in browser')),
          onTap: _busy ? null : () => unawaited(_openLive()),
          child: Container(
            height: 26,
            padding: const EdgeInsets.symmetric(horizontal: 8),
            decoration: BoxDecoration(
              borderRadius: AppRadii.radiusSm,
              border: Border.all(
                color: running
                    ? colors.success.withValues(alpha: 0.45)
                    : colors.hairline,
              ),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (_busy)
                  SizedBox(
                    width: 12,
                    height: 12,
                    child: CircularProgressIndicator(
                      strokeWidth: 1.8,
                      color: running ? colors.success : colors.foreground,
                    ),
                  )
                else
                  Icon(
                    running ? Icons.open_in_new : Icons.play_arrow_rounded,
                    size: 14,
                    color: running ? colors.success : colors.foreground,
                  ),
                const SizedBox(width: 4),
                Text(
                  _building
                      ? 'Building…'
                      : (_busy
                            ? 'Starting…'
                            : (running ? 'Preview live' : 'Preview')),
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w500,
                    color: running ? colors.success : colors.foreground,
                  ),
                ),
              ],
            ),
          ),
        ),
        const SizedBox(width: 2),
        PopupMenu<String>(
          key: const Key('studio-live-preview-menu'),
          tooltip: 'Preview options',
          onSelected: (choice) {
            if (choice == 'build') {
              unawaited(_confirmAndBuildLive());
            } else if (choice == 'assets') {
              unawaited(
                launchStudioPreview(
                  widget.client,
                  widget.projectId,
                  sceneUrl: _status?.url,
                ),
              );
            } else if (choice == 'env') {
              unawaited(
                showStudioEnvironmentDialog(
                  context: context,
                  client: widget.client,
                  projectId: widget.projectId,
                ),
              );
            } else if (choice == 'stop') {
              unawaited(_stopLive());
            } else if (choice.startsWith('dir:')) {
              unawaited(_openLive(dir: choice.substring(4)));
            }
          },
          items: [
            if (buildCmd != null)
              MenuItem<String>(
                value: 'build',
                label: dirs.isEmpty
                    ? 'Build & preview ($buildCmd)…'
                    : 'Rebuild & preview ($buildCmd)…',
                icon: Icons.build_outlined,
              ),
            for (final dir in dirs)
              MenuItem<String>(
                value: 'dir:$dir',
                label: 'Serve $dir/',
                icon: activeDir == dir
                    ? Icons.check
                    : Icons.folder_open_outlined,
              ),
            MenuItem<String>(
              value: 'assets',
              label: 'Open asset preview',
              icon: Icons.layers_outlined,
              dividerBefore: dirs.isNotEmpty || buildCmd != null,
            ),
            const MenuItem<String>(
              value: 'env',
              label: 'Environment & services…',
              icon: Icons.developer_board_outlined,
            ),
            if (running)
              const MenuItem<String>(
                value: 'stop',
                label: 'Stop preview server',
                icon: Icons.stop_outlined,
                destructive: true,
                dividerBefore: true,
              ),
          ],
          child: SizedBox(
            width: 22,
            height: 26,
            child: Icon(
              Icons.arrow_drop_down,
              size: 16,
              color: colors.mutedForeground,
            ),
          ),
        ),
      ],
    );
  }
}
