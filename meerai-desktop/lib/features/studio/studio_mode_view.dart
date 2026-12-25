import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/server_target.dart';
import '../../api/studio_api_client.dart';
import '../../daemon/daemon_controller.dart';
import '../../shell/shell_chrome_state.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/status_badge.dart';
import 'studio_controller.dart';
import 'template_gallery_dialog.dart';
import 'viewports/agent_flow_view.dart';
import 'viewports/agent_trace_view.dart';
import 'viewports/asset_preview_tabs.dart';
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
import 'viewports/video_nle_view.dart';
import 'viewports/worker_jobs_view.dart';

typedef StudioClientFactory = StudioApiClient Function(ServerTarget target);

class StudioModeView extends StatefulWidget {
  const StudioModeView({
    super.key,
    required this.daemonController,
    required this.chrome,
    this.sidebarHeader,
    this.clientFactory,
    this.pickDirectory,
    this.onOpenHub,
    this.onOpenProviders,
    this.onOpenGlobalSettings,
    this.onNavStateChanged,
  });

  final DaemonController daemonController;
  final ShellChromeState chrome;
  final Widget? sidebarHeader;
  final StudioClientFactory? clientFactory;
  final PickDirectoryCallback? pickDirectory;
  final VoidCallback? onOpenHub;
  final VoidCallback? onOpenProviders;
  final VoidCallback? onOpenGlobalSettings;
  final VoidCallback? onNavStateChanged;

  @override
  State<StudioModeView> createState() => _StudioModeViewState();
}

class _StudioModeViewState extends State<StudioModeView> {
  final StudioController _controller = StudioController();
  StudioApiClient? _ownedClient;
  String? _lastTargetKey;
  bool _backendInitialized = false;

  @override
  void initState() {
    super.initState();
    _controller.addListener(_onStudioChanged);
    widget.daemonController.addListener(_syncDaemonClient);
    widget.chrome.onStudioNewProject = () => unawaited(_openTemplateGallery());
    widget.chrome.onStudioRefresh = () => unawaited(_controller.refresh());
    widget.chrome.onStudioNavigateTo = (projectId, {tab}) async {
      await _controller.selectProject(projectId, tab: tab);
    };
    _syncDaemonClient();
  }

  @override
  void didUpdateWidget(covariant StudioModeView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.daemonController != widget.daemonController) {
      oldWidget.daemonController.removeListener(_syncDaemonClient);
      widget.daemonController.addListener(_syncDaemonClient);
      _syncDaemonClient();
    }
  }

  @override
  void dispose() {
    widget.daemonController.removeListener(_syncDaemonClient);
    _controller.removeListener(_onStudioChanged);
    _controller.dispose();
    _ownedClient?.dispose();
    super.dispose();
  }

  void _syncDaemonClient() {
    final running = widget.daemonController.isRunning;
    final target = widget.daemonController.validServerTarget;
    if (!running || target == null) {
      if (_backendInitialized || _lastTargetKey != null || _ownedClient != null) {
        _lastTargetKey = null;
        _backendInitialized = false;
        _controller.setClient(null);
        _ownedClient?.dispose();
        _ownedClient = null;
      }
      if (mounted) setState(() {});
      return;
    }
    final key = '${target.baseUri}|${target.authorizationHeader}';
    if (!_backendInitialized || key != _lastTargetKey) {
      _lastTargetKey = key;
      _backendInitialized = true;
      final client =
          widget.clientFactory?.call(target) ?? StudioApiClient(target: target);
      _ownedClient?.dispose();
      _ownedClient = client;
      _controller.setClient(client);
    }
    if (mounted) setState(() {});
  }

  void _onStudioChanged() {
    final project = _controller.activeProject;
    widget.chrome.updateStudio(
      activeProjectId: project?.id,
      activeProjectName: project?.name,
      activeKind: project?.studioKind,
      activeModules: project?.modules ?? const [],
      activeTab: _controller.activeTab,
    );
    widget.onNavStateChanged?.call();
    if (mounted) setState(() {});
  }

  Future<void> _openTemplateGallery() async {
    final result = await showDialog<TemplateGalleryResult>(
      context: context,
      builder: (_) => TemplateGalleryDialog(
        templates: _controller.templates,
        pickDirectory: widget.pickDirectory,
      ),
    );
    if (result == null || !mounted) return;
    try {
      await _controller.createProject(
        name: result.name,
        rootPath: result.rootPath,
        templateId: result.templateId,
        studioKind: result.studioKind,
        modules: result.modules,
        targetRuntime: result.targetRuntime,
      );
    } catch (err) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('Failed to create Studio project: $err')),
      );
    }
  }

  Future<void> _confirmUnregister(StudioProjectInfo project) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove Studio project?',
      message:
          'Remove "${project.name}" from the Studio registry. Workspace files on disk will not be deleted.',
      confirmLabel: 'Remove',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    await _controller.deleteProject(project.id);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final project = _controller.activeProject;

    return ListenableBuilder(
      listenable: widget.chrome,
      builder: (context, _) {
        return Row(
          children: [
            if (widget.chrome.studioLeftRailOpen)
              Container(
                width: widget.chrome.studioLeftWidth,
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(right: BorderSide(color: colors.hairline)),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (widget.sidebarHeader != null) widget.sidebarHeader!,
                    Padding(
                      padding: const EdgeInsets.fromLTRB(12, 10, 12, 8),
                      child: Row(
                        children: [
                          Expanded(
                            child: Text(
                              'Projects',
                              style: TextStyle(
                                fontSize: 11.5,
                                fontWeight: FontWeight.w600,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ),
                          FilledButton.icon(
                            key: const Key('studio-new-project-btn'),
                            style: FilledButton.styleFrom(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 8,
                                vertical: 4,
                              ),
                              minimumSize: const Size(0, 26),
                              textStyle: const TextStyle(fontSize: 11.5),
                            ),
                            onPressed: _controller.client == null
                                ? null
                                : () => unawaited(_openTemplateGallery()),
                            icon: const Icon(Icons.add, size: 13),
                            label: const Text('New'),
                          ),
                        ],
                      ),
                    ),
                    if (_controller.projects.isNotEmpty)
                      SizedBox(
                        height: (_controller.projects.length * 40.0).clamp(
                          40.0,
                          160.0,
                        ),
                        child: ListView(
                          padding: const EdgeInsets.symmetric(horizontal: 8),
                          children: [
                            for (final item in _controller.projects)
                              _ProjectRow(
                                project: item,
                                selected: item.id == project?.id,
                                onTap: () => unawaited(
                                  _controller.selectProject(item.id),
                                ),
                              ),
                          ],
                        ),
                      ),
                    if (project != null) ...[
                      Divider(height: 1, color: colors.hairline),
                      Expanded(
                        child: Column(
                          children: [
                            Expanded(
                              flex: 3,
                              child: _ModuleCategoryRail(
                                categories: _controller.activeCategories,
                                activeTab: _controller.activeTab,
                                onSelect: _controller.selectTab,
                              ),
                            ),
                            Divider(height: 1, color: colors.hairline),
                            Expanded(
                              flex: 2,
                              child: _AssetTreeSection(controller: _controller),
                            ),
                          ],
                        ),
                      ),
                      Divider(height: 1, color: colors.hairline),
                      Padding(
                        padding: const EdgeInsets.all(8),
                        child: Row(
                          children: [
                            Expanded(
                              child: OutlinedButton.icon(
                                onPressed: widget.onOpenProviders,
                                icon: const Icon(Icons.key_outlined, size: 13),
                                label: const Text('Providers'),
                              ),
                            ),
                            const SizedBox(width: 6),
                            IconButton(
                              key: const Key('studio-unregister-project-btn'),
                              tooltip: 'Remove project from registry',
                              onPressed: () =>
                                  unawaited(_confirmUnregister(project)),
                              icon: Icon(
                                Icons.delete_outline,
                                size: 16,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ] else
                      const Spacer(),
                  ],
                ),
              ),
            Expanded(
              child: _StudioStage(
                controller: _controller,
                project: project,
                daemonStatus: widget.daemonController.status,
                daemonRunning: widget.daemonController.isRunning,
                daemonError: widget.daemonController.lastError,
                studioEnabled:
                    widget.daemonController.statusInfo?.studioEnabled,
                onStartDaemon: () =>
                    unawaited(widget.daemonController.startServer()),
                onNewProject: _openTemplateGallery,
                onOpenHub: widget.onOpenHub,
              ),
            ),
            if (widget.chrome.studioRightRailOpen && project != null)
              Container(
                width: widget.chrome.studioRightWidth,
                decoration: BoxDecoration(
                  color: colors.card,
                  border: Border(left: BorderSide(color: colors.hairline)),
                ),
                child: _StudioInspectorPane(
                  project: project,
                  manifest: _controller.activeManifest,
                  onToggleModule: (moduleId) =>
                      unawaited(_controller.toggleModule(moduleId)),
                ),
              ),
          ],
        );
      },
    );
  }
}

class _ProjectRow extends StatelessWidget {
  const _ProjectRow({
    required this.project,
    required this.selected,
    required this.onTap,
  });

  final StudioProjectInfo project;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return InkWell(
      key: Key('studio-project-${project.id}'),
      onTap: onTap,
      borderRadius: BorderRadius.circular(6),
      child: Container(
        height: 36,
        margin: const EdgeInsets.only(bottom: 4),
        padding: const EdgeInsets.symmetric(horizontal: 8),
        decoration: BoxDecoration(
          color: selected ? colors.tintFill(colors.primary) : Colors.transparent,
          borderRadius: BorderRadius.circular(6),
          border: Border.all(
            color: selected ? colors.primary.withValues(alpha: 0.4) : Colors.transparent,
          ),
        ),
        child: Row(
          children: [
            Expanded(
              child: Text(
                project.name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 12.5,
                  fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            const SizedBox(width: 6),
            StatusBadge(label: studioModuleLabel(project.studioKind)),
          ],
        ),
      ),
    );
  }
}

class _ModuleCategoryRail extends StatelessWidget {
  const _ModuleCategoryRail({
    required this.categories,
    required this.activeTab,
    required this.onSelect,
  });

  final List<StudioNavCategory> categories;
  final String activeTab;
  final ValueChanged<String> onSelect;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final sections = <String, List<StudioNavCategory>>{};
    for (final cat in categories) {
      sections.putIfAbsent(cat.section, () => []).add(cat);
    }
    return ListView(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
      children: [
        for (final entry in sections.entries) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(6, 8, 6, 4),
            child: Text(
              entry.key.toUpperCase(),
              style: TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.w600,
                letterSpacing: 0.7,
                color: colors.mutedForeground,
              ),
            ),
          ),
          for (final cat in entry.value)
            InkWell(
              key: Key('studio-rail-${cat.id}'),
              onTap: () => onSelect(cat.id),
              borderRadius: BorderRadius.circular(6),
              child: Container(
                height: 30,
                padding: const EdgeInsets.symmetric(horizontal: 8),
                decoration: BoxDecoration(
                  color: activeTab == cat.id
                      ? colors.accent
                      : Colors.transparent,
                  borderRadius: BorderRadius.circular(6),
                ),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        cat.label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12,
                          color: activeTab == cat.id
                              ? colors.foregroundStrong
                              : colors.foreground,
                        ),
                      ),
                    ),
                    if (cat.phaseLabel != null)
                      Text(
                        cat.phaseLabel!,
                        style: TextStyle(
                          fontSize: 9.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                  ],
                ),
              ),
            ),
        ],
      ],
    );
  }
}

class _StudioStage extends StatelessWidget {
  const _StudioStage({
    required this.controller,
    required this.project,
    required this.daemonStatus,
    required this.daemonRunning,
    required this.daemonError,
    required this.studioEnabled,
    required this.onStartDaemon,
    required this.onNewProject,
    this.onOpenHub,
  });

  final StudioController controller;
  final StudioProjectInfo? project;
  final DaemonStatus daemonStatus;
  final bool daemonRunning;
  final String? daemonError;
  final bool? studioEnabled;
  final VoidCallback onStartDaemon;
  final VoidCallback onNewProject;
  final VoidCallback? onOpenHub;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final studioDisabled = daemonRunning && studioEnabled == false;
    final daemonStarting = daemonStatus == DaemonStatus.starting;
    final daemonStoppedOrError =
        !daemonRunning && daemonStatus != DaemonStatus.starting;
    if (project == null) {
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
                  'Create games, video, audio, design & AI',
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
                    daemonError ?? 'Local daemon is not running.',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontSize: 12,
                      color: daemonStatus == DaemonStatus.error
                          ? colors.destructive
                          : colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 10),
                  OutlinedButton.icon(
                    key: const Key('studio-start-daemon-btn'),
                    onPressed: onStartDaemon,
                    icon: const Icon(Icons.play_arrow, size: 15),
                    label: const Text('Start Daemon'),
                  ),
                ] else if (studioDisabled) ...[
                  const SizedBox(height: 12),
                  Text(
                    'Studio mode is disabled on this daemon.',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontSize: 12,
                      color: colors.warning,
                    ),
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
                FilledButton.icon(
                  key: const Key('studio-empty-new-project'),
                  onPressed:
                      controller.client == null ||
                          !daemonRunning ||
                          studioDisabled
                      ? null
                      : onNewProject,
                  icon: const Icon(Icons.add, size: 15),
                  label: const Text('New Studio Project'),
                ),
                if (onOpenHub != null) ...[
                  const SizedBox(height: 12),
                  TextButton(
                    key: const Key('studio-crosslink-hub'),
                    onPressed: onOpenHub,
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

    return Padding(
      padding: const EdgeInsets.all(20),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      current.name,
                      style: TextStyle(
                        fontSize: 18,
                        fontWeight: FontWeight.w700,
                        color: colors.foregroundStrong,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      current.rootPath,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 11.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
              StatusBadge(label: studioModuleLabel(current.studioKind)),
            ],
          ),
          const SizedBox(height: 16),
          Divider(height: 1, color: colors.hairline),
          const SizedBox(height: 16),
          Expanded(
            child: switch (activeCategory.id) {
              'overview' => WorkerJobsView(
                client: controller.client,
                project: current,
              ),
              'constitution' => ConstitutionView(
                client: controller.client,
                projectId: current.id,
                manifest: controller.activeManifest,
              ),
              'asset_preview' => AssetPreviewTabs(
                client: controller.client,
                projectId: current.id,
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
              ),
              'game_2d' => SpriteWorkshopView(
                client: controller.client,
                projectId: current.id,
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
              ),
              'design_tokens' => DesignTokensView(
                client: controller.client,
                projectId: current.id,
              ),
              'game_screens' => ScreenDesignerView(
                client: controller.client,
                projectId: current.id,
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
              ),
              'game_3d' => Model3DViewport(
                client: controller.client,
                projectId: current.id,
              ),
              'spatial_staging' => Model3DViewport(
                client: controller.client,
                projectId: current.id,
                spatialMode: true,
              ),
              'game_spine' => SpineEditorView(
                client: controller.client,
                projectId: current.id,
              ),
              'game_physics' => PhysicsSandboxView(
                client: controller.client,
                projectId: current.id,
              ),
              'game_vfx' => const SimpleGameToolView(
                title: 'GFX / VFX & Shaders',
                subtitle: 'Validates .vfx.json emitters, .wgsl/.glsl shaders, and *.tsl.ts schemas.',
                badge: 'VFX / TSL',
              ),
              'game_maps' => const SimpleGameToolView(
                title: 'Maps & Levels',
                subtitle: 'Inspects .map3d.json modular placements, Gaussian splats, and .map2d.json/.tmj/.ldtk tilemaps.',
                badge: 'Maps 2D/3D',
              ),
              'game_narrative' => const SimpleGameToolView(
                title: 'Narrative & Dialogue Graph',
                subtitle: 'Simulates branching choices and audits dead-end nodes and missing locale keys.',
                badge: 'Narrative',
              ),
              'review' => ReviewDiffView(
                client: controller.client,
                projectId: current.id,
              ),
              'links' => ProjectLinksView(
                client: controller.client,
                projectId: current.id,
              ),
              'comic_pages' => ComicLayoutView(projectId: current.id),
              'course_builder' => CourseStudioView(projectId: current.id),
              'exports' => CodeWiringView(
                client: controller.client,
                projectId: current.id,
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
            },
          ),
        ],
      ),
    );
  }
}

class _StudioInspectorPane extends StatelessWidget {
  const _StudioInspectorPane({
    required this.project,
    required this.manifest,
    required this.onToggleModule,
  });

  final StudioProjectInfo project;
  final StudioManifestDoc? manifest;
  final ValueChanged<String> onToggleModule;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ListView(
      padding: const EdgeInsets.all(12),
      children: [
        Text(
          'INSPECTOR',
          style: TextStyle(
            fontSize: 10,
            fontWeight: FontWeight.w600,
            letterSpacing: 0.7,
            color: colors.mutedForeground,
          ),
        ),
        const SizedBox(height: 10),
        _MetaRow(label: 'Profile', value: 'Studio (isolated DB & vault)'),
        _MetaRow(label: 'Kind', value: studioModuleLabel(project.studioKind)),
        if (project.targetRuntime != null)
          _MetaRow(label: 'Target', value: project.targetRuntime!),
        if (manifest != null)
          _MetaRow(
            label: 'Manifest SHA',
            value: manifest!.sha256.substring(
              0,
              manifest!.sha256.length.clamp(0, 12),
            ),
          ),
        const SizedBox(height: 12),
        Text(
          'MODULES',
          style: TextStyle(
            fontSize: 10,
            fontWeight: FontWeight.w600,
            letterSpacing: 0.7,
            color: colors.mutedForeground,
          ),
        ),
        const SizedBox(height: 6),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: [
            for (final moduleId in allStudioModules)
              FilterChip(
                label: Text(studioModuleLabel(moduleId)),
                selected: project.modules.contains(moduleId),
                onSelected: (_) => onToggleModule(moduleId),
              ),
          ],
        ),
      ],
    );
  }
}

class _AssetTreeSection extends StatelessWidget {
  const _AssetTreeSection({required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final items = controller.filteredAssets;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(10, 6, 6, 4),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  'ASSETS (${items.length})',
                  style: TextStyle(
                    fontSize: 10,
                    fontWeight: FontWeight.w600,
                    letterSpacing: 0.7,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              IconButton(
                key: const Key('studio-reindex-assets-btn'),
                tooltip: 'Reindex project assets',
                iconSize: 14,
                visualDensity: VisualDensity.compact,
                onPressed: controller.reindexing
                    ? null
                    : () => unawaited(controller.reindexActiveProject()),
                icon: const Icon(Icons.refresh),
              ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(8, 0, 8, 6),
          child: SizedBox(
            height: 28,
            child: TextField(
              key: const Key('studio-asset-search'),
              onChanged: controller.setAssetFilter,
              style: const TextStyle(fontSize: 11.5),
              decoration: const InputDecoration(
                hintText: 'Filter assets...',
                isDense: true,
                contentPadding: EdgeInsets.symmetric(
                  horizontal: 8,
                  vertical: 6,
                ),
              ),
            ),
          ),
        ),
        Expanded(
          child: items.isEmpty
              ? Padding(
                  padding: const EdgeInsets.all(10),
                  child: Text(
                    'No indexed assets yet.',
                    style: TextStyle(
                      fontSize: 11,
                      color: colors.mutedForeground,
                    ),
                  ),
                )
              : ListView.builder(
                  padding: const EdgeInsets.symmetric(horizontal: 6),
                  itemCount: items.length,
                  itemBuilder: (context, idx) {
                    final asset = items[idx];
                    final active =
                        controller.activeTab == 'asset_preview' &&
                        controller.activeAssetId == asset.id;
                    return GestureDetector(
                      key: Key('studio-asset-row-${asset.id}'),
                      onTap: () => controller.openAsset(asset, pin: false),
                      onDoubleTap: () => controller.openAsset(asset, pin: true),
                      child: Container(
                        height: 26,
                        padding: const EdgeInsets.symmetric(horizontal: 6),
                        decoration: BoxDecoration(
                          color: active ? colors.accent : Colors.transparent,
                          borderRadius: BorderRadius.circular(4),
                        ),
                        child: Row(
                          children: [
                            Expanded(
                              child: Text(
                                asset.fileName,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 11.5,
                                  color: active
                                      ? colors.foregroundStrong
                                      : colors.foreground,
                                ),
                              ),
                            ),
                            Text(
                              asset.kind,
                              style: TextStyle(
                                fontSize: 9.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ],
                        ),
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}

class _MetaRow extends StatelessWidget {
  const _MetaRow({required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 6),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 84,
            child: Text(
              label,
              style: TextStyle(fontSize: 11, color: colors.mutedForeground),
            ),
          ),
          Expanded(
            child: Text(
              value,
              style: TextStyle(fontSize: 11.5, color: colors.foreground),
            ),
          ),
        ],
      ),
    );
  }
}
