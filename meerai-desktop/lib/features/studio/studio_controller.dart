import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path/path.dart' as p;

import '../../api/sse_client.dart';
import '../../api/studio_api_client.dart';
import '../../core/async_controller_mixin.dart';
import '../../ui/shared/workspace_file_operations.dart';
import '../../utils/coalesced_refresh.dart';
import 'viewports/asset_preview_tabs.dart';

enum StudioWorkspaceEditMode { readOnly, editing }

class StudioOpenFileTab {
  StudioOpenFileTab({required this.relPath, this.pinned = false});

  final String relPath;
  bool pinned;

  String get fileName {
    final parts = relPath.split('/');
    return parts.isEmpty ? relPath : parts.last;
  }
}

String normalizeStudioRelPath(String raw) {
  var value = raw.trim().replaceAll('\\', '/');
  while (value.startsWith('./')) {
    value = value.substring(2);
  }
  while (value.startsWith('/')) {
    value = value.substring(1);
  }
  return value;
}

class StudioNavCategory {
  const StudioNavCategory({
    required this.id,
    required this.label,
    required this.section,
    this.moduleId,
    this.phaseLabel,
  });

  final String id;
  final String label;
  final String section;
  final String? moduleId;
  final String? phaseLabel;
}

const List<String> allStudioModules = [
  'game',
  'video',
  'audio',
  'design',
  'dev',
  'motion',
  'spatial_3d',
  'comic_story',
  'course_docs',
  'architecture',
  'civil',
  'eda',
  'hdl',
];

String studioModuleLabel(String id) {
  return switch (id) {
    'game' => 'Game',
    'video' => 'Video',
    'audio' => 'Audio',
    'design' => 'Design',
    'dev' => 'Dev',
    'motion' => 'Motion',
    'spatial_3d' => '3D Stage',
    'comic_story' => 'Story',
    'course_docs' => 'Course',
    'architecture' => 'Architecture',
    'civil' => 'Civil',
    'eda' => 'EDA / PCB',
    'hdl' => 'IC / HDL',
    'custom' => 'Custom',
    _ => id,
  };
}

String studioModuleDescription(String id) {
  return switch (id) {
    'game' => 'Three.js 3D/2D scenes, sprites, Spine rigs, physics, VFX, maps, and narrative.',
    'video' => 'Timeline NLE, captions, OTIO/MP4 export, and shot workflows.',
    'audio' => 'DAW multitrack mixing, SFX bank, Foley, and LUFS mastering.',
    'design' => 'Design Canvas artboards, WCAG audits, and DTCG tokens.',
    'dev' => 'Frontend, backend, APIs, tests, plus optional Prompt Arena, Evals, Traces, and MCP Lab.',
    'motion' => 'Motion Canvas kinetic typography and dotLottie animation.',
    'spatial_3d' =>
      'Spatial 3D staging, lighting rigs, and product turntables.',
    'comic_story' =>
      'Comic panels, gutters, speech balloons, and story sheets.',
    'course_docs' => 'Lessons, quizzes, decks, and narrated course docs.',
    'architecture' => 'IFC models, DXF drawings, 3D massing, BOQ schedules, and code compliance checks.',
    'civil' => 'GeoJSON site parcels, CAD plans, structural calculation sheets, and civil BOQ takeoffs.',
    'eda' => 'KiCad schematics, PCB layouts, Gerber previews, SPICE netlists, and BOM schedules.',
    'hdl' => 'Verilog/SystemVerilog RTL, SDC timing constraints, VCD waveforms, and LEF/DEF layouts.',
    _ => 'Domain tools, viewports, and specialist workers.',
  };
}

List<StudioNavCategory> studioCategoriesForModules(List<String> modules) {
  final out = <StudioNavCategory>[
    const StudioNavCategory(
      id: 'chat',
      label: 'Studio Chat',
      section: 'Workspace',
    ),
    const StudioNavCategory(id: 'board', label: 'Board', section: 'Workspace'),
    const StudioNavCategory(
      id: 'overview',
      label: 'Overview & Workers',
      section: 'Workspace',
    ),
    const StudioNavCategory(id: 'files', label: 'Files', section: 'Workspace'),
    const StudioNavCategory(
      id: 'changes',
      label: 'Git Changes',
      section: 'Workspace',
    ),
    const StudioNavCategory(
      id: 'constitution',
      label: 'Manifest & Constitution',
      section: 'Workspace',
    ),
    const StudioNavCategory(
      id: 'review',
      label: 'Review Pins',
      section: 'Workspace',
    ),
    const StudioNavCategory(
      id: 'checkpoints',
      label: 'Checkpoints',
      section: 'Workspace',
    ),
    const StudioNavCategory(
      id: 'links',
      label: 'Project Links',
      section: 'Workspace',
    ),
    const StudioNavCategory(
      id: 'exports',
      label: 'Exports',
      section: 'Workspace',
    ),
  ];

  final active = modules.toSet();
  if (active.contains('dev')) {
    out.addAll(const [
      StudioNavCategory(
        id: 'ai_prompt_arena',
        label: 'Prompt Arena',
        section: 'Dev',
        moduleId: 'dev',
      ),
      StudioNavCategory(
        id: 'ai_eval_matrix',
        label: 'Eval Matrix',
        section: 'Dev',
        moduleId: 'dev',
      ),
      StudioNavCategory(
        id: 'ai_agent_flows',
        label: 'Agent Flows & A2A',
        section: 'Dev',
        moduleId: 'dev',
      ),
      StudioNavCategory(
        id: 'ai_traces',
        label: 'Traces',
        section: 'Dev',
        moduleId: 'dev',
      ),
      StudioNavCategory(
        id: 'ai_mcp_lab',
        label: 'MCP Lab',
        section: 'Dev',
        moduleId: 'dev',
      ),
    ]);
  }
  if (active.contains('design')) {
    out.addAll(const [
      StudioNavCategory(
        id: 'design_canvas',
        label: 'Design Canvas',
        section: 'Design',
        moduleId: 'design',
      ),
      StudioNavCategory(
        id: 'design_tokens',
        label: 'Design Tokens',
        section: 'Design',
        moduleId: 'design',
      ),
    ]);
  }
  if (active.contains('audio')) {
    out.addAll(const [
      StudioNavCategory(
        id: 'audio_daw',
        label: 'DAW & Mix',
        section: 'Audio',
        moduleId: 'audio',
      ),
      StudioNavCategory(
        id: 'audio_sfx',
        label: 'SFX Bank',
        section: 'Audio',
        moduleId: 'audio',
      ),
    ]);
  }
  if (active.contains('video')) {
    out.addAll(const [
      StudioNavCategory(
        id: 'video_timeline',
        label: 'Timeline NLE',
        section: 'Video',
        moduleId: 'video',
      ),
      StudioNavCategory(
        id: 'video_captions',
        label: 'Captions',
        section: 'Video',
        moduleId: 'video',
      ),
    ]);
  }
  if (active.contains('motion')) {
    out.add(
      const StudioNavCategory(
        id: 'motion_graphics',
        label: 'Motion Graphics',
        section: 'Motion',
        moduleId: 'motion',
      ),
    );
  }
  if (active.contains('game')) {
    out.addAll(const [
      StudioNavCategory(
        id: 'game_3d',
        label: '3D Models & Splats',
        section: 'Game',
        moduleId: 'game',
      ),
      StudioNavCategory(
        id: 'game_2d',
        label: '2D & Sprites',
        section: 'Game',
        moduleId: 'game',
      ),
      StudioNavCategory(
        id: 'game_spine',
        label: 'Spine & AnimSM',
        section: 'Game',
        moduleId: 'game',
      ),
      StudioNavCategory(
        id: 'game_vfx',
        label: 'VFX & Shaders',
        section: 'Game',
        moduleId: 'game',
      ),
      StudioNavCategory(
        id: 'game_maps',
        label: 'Maps & Levels',
        section: 'Game',
        moduleId: 'game',
      ),
      StudioNavCategory(
        id: 'game_screens',
        label: 'Screens & HUD',
        section: 'Game',
        moduleId: 'game',
      ),
      StudioNavCategory(
        id: 'game_narrative',
        label: 'Narrative',
        section: 'Game',
        moduleId: 'game',
      ),
      StudioNavCategory(
        id: 'game_physics',
        label: 'Physics',
        section: 'Game',
        moduleId: 'game',
      ),
    ]);
  }
  if (active.contains('spatial_3d')) {
    out.add(
      const StudioNavCategory(
        id: 'spatial_staging',
        label: '3D Staging',
        section: '3D Stage',
        moduleId: 'spatial_3d',
      ),
    );
  }
  if (active.contains('comic_story')) {
    out.add(
      const StudioNavCategory(
        id: 'comic_pages',
        label: 'Comic Pages',
        section: 'Story',
        moduleId: 'comic_story',
      ),
    );
  }
  if (active.contains('course_docs')) {
    out.add(
      const StudioNavCategory(
        id: 'course_builder',
        label: 'Course Builder',
        section: 'Course',
        moduleId: 'course_docs',
      ),
    );
  }
  if (active.contains('architecture')) {
    out.add(
      const StudioNavCategory(
        id: 'aec_bim',
        label: 'BIM & CAD',
        section: 'Architecture',
        moduleId: 'architecture',
      ),
    );
  }
  if (active.contains('civil')) {
    out.add(
      const StudioNavCategory(
        id: 'aec_civil',
        label: 'Site, Calcs & BOQ',
        section: 'Civil',
        moduleId: 'civil',
      ),
    );
  }
  if (active.contains('eda')) {
    out.add(
      const StudioNavCategory(
        id: 'eda_workbench',
        label: 'PCB & Electronics',
        section: 'EDA',
        moduleId: 'eda',
      ),
    );
  }
  if (active.contains('hdl')) {
    out.add(
      const StudioNavCategory(
        id: 'hdl_workbench',
        label: 'IC, RTL & Waveforms',
        section: 'HDL',
        moduleId: 'hdl',
      ),
    );
  }
  return out;
}

class StudioController extends ChangeNotifier with AsyncControllerMixin {
  StudioController({this._client}) {
    if (_client != null) {
      _subscribeSse();
    }
  }

  StudioApiClient? _client;
  StreamSubscription<SseEvent>? _sseSub;
  int boardRevision = 0;
  int crDetailRevision = 0;
  int needsReviewRevision = 0;
  int projectRevision = 0;
  int threadsRevision = 0;
  int runsRevision = 0;
  int workspaceRevision = 0;
  int constitutionRevision = 0;
  int workersRevision = 0;
  int mcpRevision = 0;
  int reviewsRevision = 0;
  int checkpointsRevision = 0;
  int evalRunsRevision = 0;
  int linksRevision = 0;
  final ValueNotifier<int> providersRevision = ValueNotifier<int>(0);

  void bumpBoardRevision() {
    boardRevision++;
    crDetailRevision++;
    safeNotify();
  }

  void bumpNeedsReviewRevision() {
    needsReviewRevision++;
    safeNotify();
  }

  bool loading = false;
  set error(String? value) => setError(value, notify: false);
  List<StudioTemplateInfo> templates = const [];
  List<StudioProjectInfo> projects = const [];
  String? activeProjectId;
  String activeTab = 'chat';
  StudioManifestDoc? activeManifest;
  List<StudioAssetInfo> assets = const [];
  List<StudioJobInfo> runningJobs = const [];
  int _projectSeq = 0;
  int _dirSeq = 0;
  int _previewSeq = 0;
  final CoalescedRefresh _runningJobsRefresh = CoalescedRefresh();
  final CoalescedRefresh _assetsRefresh = CoalescedRefresh();
  final CoalescedRefresh _projectsRefresh = CoalescedRefresh();
  final CoalescedRefresh _workspaceDirRefresh = CoalescedRefresh();
  String assetFilter = '';
  final List<StudioAssetTab> openTabs = [];
  String? activeAssetId;
  final List<StudioOpenFileTab> openFileTabs = [];
  String? activeFilePath;
  final Map<String, StudioWorkspaceEditMode> _editModeByProject = {};
  final Set<String> _dirtyFilePaths = {};
  bool reindexing = false;

  StudioWorkspaceEditMode get workspaceEditMode =>
      _editModeByProject[activeProject?.id] ?? StudioWorkspaceEditMode.readOnly;

  bool get isWorkspaceLocked =>
      workspaceEditMode == StudioWorkspaceEditMode.readOnly;

  bool get hasDirtyFiles => _dirtyFilePaths.isNotEmpty;

  int get dirtyFileCount => _dirtyFilePaths.length;

  void setWorkspaceEditMode(StudioWorkspaceEditMode mode) {
    final projectId = activeProject?.id;
    if (projectId == null) return;
    final previous =
        _editModeByProject[projectId] ?? StudioWorkspaceEditMode.readOnly;
    _editModeByProject[projectId] = mode;
    if (mode == StudioWorkspaceEditMode.readOnly) {
      _dirtyFilePaths.clear();
    }
    if (previous != mode || mode == StudioWorkspaceEditMode.readOnly) {
      safeNotify();
    }
  }

  void setFileDirty(String relPath, bool dirty) {
    final normalized = normalizeStudioRelPath(relPath);
    if (normalized.isEmpty) return;
    final changed = dirty
        ? _dirtyFilePaths.add(normalized)
        : _dirtyFilePaths.remove(normalized);
    if (changed) safeNotify();
  }

  String currentDir = '';
  String? parentDir;
  List<StudioFileEntry> dirEntries = const [];
  bool dirLoading = false;
  String? dirError;
  bool showHiddenFiles = false;
  String? selectedFilePath;
  StudioTextFile? selectedFile;
  String? fileReadError;
  List<StudioProjectRepoInfo> projectRepos = const [];
  String? activeFilesRepoAlias;

  StudioProjectRepoInfo? get activeFilesRepo {
    final alias = activeFilesRepoAlias;
    if (alias == null) return null;
    for (final repo in projectRepos) {
      if (repo.alias == alias &&
          repo.bound &&
          repo.existsOnDisk &&
          repo.rootPath != null &&
          repo.accessMode != 'none') {
        return repo;
      }
    }
    return null;
  }

  void selectFilesRepo(String? alias) {
    final next = (alias == null || alias.trim().isEmpty || alias == 'primary')
        ? null
        : alias.trim();
    if (activeFilesRepoAlias == next) return;
    activeFilesRepoAlias = next;
    safeNotify();
  }

  Future<void> refreshProjectRepos() async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) {
      projectRepos = const [];
      activeFilesRepoAlias = null;
      return;
    }
    try {
      final fetched = await client.listProjectRepos(project.id);
      if (isDisposed || activeProjectId != project.id) return;
      projectRepos = fetched;
      if (activeFilesRepoAlias != null && activeFilesRepo == null) {
        activeFilesRepoAlias = null;
      }
      safeNotify();
    } catch (_) {}
  }

  StudioApiClient? get client => _client;

  List<StudioAssetInfo> get filteredAssets {
    final q = assetFilter.trim().toLowerCase();
    if (q.isEmpty) return assets;
    return assets
        .where(
          (a) =>
              a.relPath.toLowerCase().contains(q) ||
              a.kind.toLowerCase().contains(q),
        )
        .toList(growable: false);
  }

  StudioProjectInfo? get activeProject {
    final id = activeProjectId;
    if (id == null) return projects.isEmpty ? null : projects.first;
    for (final project in projects) {
      if (project.id == id) return project;
    }
    return projects.isEmpty ? null : projects.first;
  }

  List<StudioNavCategory> get activeCategories {
    final project = activeProject;
    if (project == null) return const [];
    return studioCategoriesForModules(project.modules);
  }

  String get activeTabLabel {
    if (activeTab == 'asset_preview') return 'Asset Preview';
    if (activeTab == 'files' && activeFilePath != null) {
      final parts = activeFilePath!.split('/');
      return parts.isEmpty ? activeFilePath! : parts.last;
    }
    for (final cat in activeCategories) {
      if (cat.id == activeTab) return cat.label;
    }
    return 'Studio Chat';
  }

  StudioAssetInfo? assetForPath(String relPath) {
    final normalized = normalizeStudioRelPath(relPath);
    for (final asset in assets) {
      if (normalizeStudioRelPath(asset.relPath) == normalized) {
        return asset;
      }
    }
    return null;
  }

  Future<StudioProjectInfo?> renameProject(
    String projectId,
    String name,
  ) async {
    final client = _client;
    if (client == null) return null;
    final trimmed = name.trim();
    if (trimmed.isEmpty) return null;
    final updated = await client.renameProject(projectId, trimmed);
    if (isDisposed) return updated;
    projects = [
      for (final item in projects)
        if (item.id == projectId) updated else item,
    ];
    if (activeProjectId == projectId) {
      try {
        activeManifest = await client.getManifest(projectId);
      } catch (_) {}
    }
    safeNotify();
    return updated;
  }

  Future<void> updateProjectDefaults({
    String? provider,
    String? model,
    String? effort,
  }) async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) return;
    activeManifest = await client.updateProjectDefaults(
      project.id,
      defaultProvider: provider,
      defaultModel: model,
      defaultEffort: effort,
    );
    safeNotify();
  }

  void setClient(StudioApiClient? next) {
    if (identical(_client, next)) return;
    unawaited(_sseSub?.cancel());
    _sseSub = null;
    _client = next;
    if (_client != null) {
      _subscribeSse();
      refresh();
    } else {
      templates = const [];
      projects = const [];
      activeProjectId = null;
      activeManifest = null;
      assets = const [];
      runningJobs = const [];
      openTabs.clear();
      activeAssetId = null;
      openFileTabs.clear();
      activeFilePath = null;
      _dirtyFilePaths.clear();
      _resetFileBrowser();
      error = null;
      safeNotify();
    }
  }

  void _resyncAll() {
    boardRevision++;
    crDetailRevision++;
    needsReviewRevision++;
    projectRevision++;
    threadsRevision++;
    runsRevision++;
    workspaceRevision++;
    constitutionRevision++;
    workersRevision++;
    mcpRevision++;
    reviewsRevision++;
    checkpointsRevision++;
    evalRunsRevision++;
    linksRevision++;
    providersRevision.value++;
    unawaited(_reloadProjects());
    unawaited(_loadActiveManifest());
    unawaited(refreshProjectRepos());
    unawaited(_loadAssets());
    unawaited(refreshRunningJobs());
    safeNotify();
  }

  void _subscribeSse() {
    final client = _client;
    if (client == null) return;
    unawaited(_sseSub?.cancel());
    _sseSub = client
        .subscribeEvents(
          onOpen: (isReconnect) {
            if (isReconnect && !isDisposed) {
              _resyncAll();
            }
          },
        )
        .listen(_handleSseEvent, onError: (_) {});
  }

  void _handleSseEvent(SseEvent event) {
    if (isDisposed) return;
    final json = event.tryDecodeJson();
    if (json == null) return;
    final type = json['type']?.toString();
    if (type == null || type.isEmpty) return;
    final rawData = json['data'];
    final data = rawData is Map ? rawData : null;
    final projectId =
        data?['project_id']?.toString() ?? data?['projectId']?.toString();
    final currentProjectId = activeProject?.id;

    if (type == 'resync_required') {
      _resyncAll();
      return;
    }
    if (type == 'providers_updated') {
      providersRevision.value++;
      safeNotify();
      return;
    }
    if (type == 'mcp_config_updated') {
      mcpRevision++;
      projectRevision++;
      safeNotify();
      return;
    }
    if (type == 'project_updated') {
      unawaited(_reloadProjects());
      if (projectId == null ||
          currentProjectId == null ||
          projectId == currentProjectId) {
        projectRevision++;
        unawaited(_loadActiveManifest());
        unawaited(refreshProjectRepos());
      }
      safeNotify();
      return;
    }
    if (type == 'project_removed') {
      unawaited(_reloadProjects(removedProjectId: projectId));
      projectRevision++;
      safeNotify();
      return;
    }

    if (projectId != null &&
        currentProjectId != null &&
        projectId != currentProjectId) {
      return;
    }
    switch (type) {
      case 'initiative_updated':
      case 'epic_updated':
        boardRevision++;
        crDetailRevision++;
        safeNotify();
      case 'job_updated':
        boardRevision++;
        crDetailRevision++;
        needsReviewRevision++;
        runsRevision++;
        unawaited(refreshRunningJobs());
        safeNotify();
      case 'job_activity_updated':
        runsRevision++;
        unawaited(refreshRunningJobs());
        safeNotify();
      case 'change_request_updated':
        final status = data?['status']?.toString();
        crDetailRevision++;
        if (status != 'log') {
          boardRevision++;
          needsReviewRevision++;
          runsRevision++;
          unawaited(refreshRunningJobs());
        }
        safeNotify();
      case 'thread_updated':
        threadsRevision++;
        needsReviewRevision++;
        safeNotify();
      case 'approval_requested':
      case 'approval_resolved':
      case 'question_requested':
      case 'question_resolved':
      case 'permission_requested':
      case 'permission_updated':
        needsReviewRevision++;
        threadsRevision++;
        boardRevision++;
        runsRevision++;
        safeNotify();
      case 'asset_indexed':
      case 'asset_removed':
        unawaited(_loadAssets());
      case 'workspace_changed':
        workspaceRevision++;
        if (!dirLoading) {
          unawaited(
            _workspaceDirRefresh.trigger(
              () => navigateDir(currentDir, notifyStart: false),
              shouldContinue: () => !isDisposed,
            ),
          );
        }
        safeNotify();
      case 'constitution_updated':
        constitutionRevision++;
        projectRevision++;
        unawaited(_loadActiveManifest());
        safeNotify();
      case 'worker_config_updated':
        workersRevision++;
        projectRevision++;
        safeNotify();
      case 'review_created':
      case 'review_updated':
        reviewsRevision++;
        needsReviewRevision++;
        safeNotify();
      case 'checkpoint_created':
        checkpointsRevision++;
        workspaceRevision++;
        safeNotify();
      case 'eval_run_updated':
        evalRunsRevision++;
        safeNotify();
      case 'project_link_updated':
        linksRevision++;
        projectRevision++;
        safeNotify();
    }
  }

  void _resetFileBrowser() {
    currentDir = '';
    parentDir = null;
    dirEntries = const [];
    dirLoading = false;
    dirError = null;
    selectedFilePath = null;
    selectedFile = null;
    fileReadError = null;
    projectRepos = const [];
    activeFilesRepoAlias = null;
  }

  @override
  void dispose() {
    unawaited(_sseSub?.cancel());
    _sseSub = null;
    providersRevision.dispose();
    super.dispose();
  }

  Future<void> refresh() async {
    final client = _client;
    if (client == null) return;
    loading = true;
    error = null;
    safeNotify();
    try {
      final results = await Future.wait<Object>([
        client.fetchTemplates(),
        client.listProjects(),
      ]);
      if (isDisposed) return;
      templates = results[0] as List<StudioTemplateInfo>;
      projects = results[1] as List<StudioProjectInfo>;
      if (activeProjectId == null ||
          !projects.any((p) => p.id == activeProjectId)) {
        activeProjectId = projects.isEmpty ? null : projects.first.id;
      }
      final seq = _projectSeq;
      final targetId = activeProjectId;
      await Future.wait([
        _loadActiveManifest(
          expectedSeq: seq,
          expectedProjectId: targetId,
          notify: false,
        ),
        _loadAssets(
          expectedSeq: seq,
          expectedProjectId: targetId,
          notify: false,
        ),
        if (targetId != null) navigateDir(currentDir, notifyStart: false),
      ]);
      if (isDisposed || seq != _projectSeq) return;
      unawaited(refreshRunningJobs());
      if (targetId == null) {
        _resetFileBrowser();
      }
    } catch (err) {
      error = err.toString();
    } finally {
      loading = false;
      safeNotify();
    }
  }

  Future<StudioOpenProjectResult> openProject(String rootPath) async {
    final client = _client;
    if (client == null) {
      throw StateError('Daemon is not running');
    }
    final result = await client.openProject(rootPath);
    if (result.project != null) {
      final fetched = await client.listProjects();
      if (isDisposed) return result;
      projects = fetched;
      _resetFileBrowser();
      await selectProject(result.project!.id);
    }
    return result;
  }

  Future<void> selectProject(String projectId, {String? tab}) async {
    final seq = ++_projectSeq;
    activeProjectId = projectId;
    runningJobs = const [];
    openTabs.clear();
    activeAssetId = null;
    openFileTabs.clear();
    activeFilePath = null;
    _dirtyFilePaths.clear();
    _resetFileBrowser();
    final cats = activeCategories;
    if (tab != null && cats.any((c) => c.id == tab)) {
      activeTab = tab;
    } else if (!cats.any((c) => c.id == activeTab)) {
      activeTab = 'chat';
    }
    safeNotify();
    await Future.wait([
      _loadActiveManifest(
        expectedSeq: seq,
        expectedProjectId: projectId,
        notify: false,
      ),
      refreshProjectRepos(),
      _loadAssets(
        expectedSeq: seq,
        expectedProjectId: projectId,
        notify: false,
      ),
      navigateDir('', notifyStart: false),
    ]);
    if (isDisposed || seq != _projectSeq || activeProjectId != projectId) {
      return;
    }
    unawaited(refreshRunningJobs());
    safeNotify();
  }

  Future<void> navigateDir(String relPath, {bool notifyStart = true}) async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) return;
    final seq = ++_dirSeq;
    final projSeq = _projectSeq;
    final projectId = project.id;
    dirLoading = true;
    dirError = null;
    if (notifyStart) safeNotify();
    try {
      final listing = await client.listProjectFiles(
        projectId,
        path: relPath,
        showHidden: showHiddenFiles,
      );
      if (isDisposed ||
          seq != _dirSeq ||
          projSeq != _projectSeq ||
          activeProjectId != projectId) {
        return;
      }
      currentDir = listing.relPath;
      parentDir = listing.parentRelPath;
      dirEntries = listing.entries;
    } catch (err) {
      if (isDisposed ||
          seq != _dirSeq ||
          projSeq != _projectSeq ||
          activeProjectId != projectId) {
        return;
      }
      dirError = err.toString();
    } finally {
      if (seq == _dirSeq) {
        dirLoading = false;
        safeNotify();
      }
    }
  }

  Future<void> navigateUp() async {
    final parent = parentDir;
    if (parent == null) return;
    await navigateDir(parent);
  }

  Future<void> toggleShowHiddenFiles() async {
    showHiddenFiles = !showHiddenFiles;
    await navigateDir(currentDir);
  }

  void _upsertOpenFileTab(String normalized, {required bool pin}) {
    final existingIdx = openFileTabs.indexWhere((t) => t.relPath == normalized);
    if (existingIdx >= 0) {
      if (pin) openFileTabs[existingIdx].pinned = true;
      activeFilePath = normalized;
      return;
    }
    if (pin) {
      openFileTabs.add(StudioOpenFileTab(relPath: normalized, pinned: true));
    } else {
      final transientIdx = openFileTabs.indexWhere((t) => !t.pinned);
      if (transientIdx >= 0) {
        openFileTabs[transientIdx] = StudioOpenFileTab(
          relPath: normalized,
          pinned: false,
        );
      } else {
        openFileTabs.add(StudioOpenFileTab(relPath: normalized, pinned: false));
      }
    }
    activeFilePath = normalized;
  }

  Future<void> openFilePreview(String relPath, {bool pin = false}) async {
    final normalized = normalizeStudioRelPath(relPath);
    if (normalized.isEmpty) return;
    _upsertOpenFileTab(normalized, pin: pin);
    activeTab = 'files';
    selectedFilePath = normalized;
    final matchingAsset = assetForPath(normalized);
    if (matchingAsset != null) {
      activeAssetId = matchingAsset.id;
    }
    selectedFile = null;
    fileReadError = null;
    safeNotify();
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) return;
    final seq = ++_previewSeq;
    final projSeq = _projectSeq;
    final projectId = project.id;
    try {
      final file = await client.readProjectFile(projectId, normalized);
      if (isDisposed ||
          seq != _previewSeq ||
          projSeq != _projectSeq ||
          activeProjectId != projectId ||
          selectedFilePath != normalized) {
        return;
      }
      selectedFile = file;
    } catch (err) {
      if (isDisposed ||
          seq != _previewSeq ||
          projSeq != _projectSeq ||
          activeProjectId != projectId ||
          selectedFilePath != normalized) {
        return;
      }
      fileReadError = err.toString();
    } finally {
      if (seq == _previewSeq) {
        safeNotify();
      }
    }
  }

  void pinFileTab(String relPath) {
    final normalized = normalizeStudioRelPath(relPath);
    final idx = openFileTabs.indexWhere((t) => t.relPath == normalized);
    if (idx < 0 || openFileTabs[idx].pinned) return;
    openFileTabs[idx].pinned = true;
    safeNotify();
  }

  void closeFileTab(String relPath) {
    final normalized = normalizeStudioRelPath(relPath);
    final removedIdx = openFileTabs.indexWhere((t) => t.relPath == normalized);
    if (removedIdx < 0) return;
    openFileTabs.removeAt(removedIdx);
    _dirtyFilePaths.remove(normalized);
    if (activeFilePath == normalized) {
      if (openFileTabs.isEmpty) {
        activeFilePath = null;
        selectedFilePath = null;
        selectedFile = null;
        fileReadError = null;
      } else {
        final nextIdx = (removedIdx - 1).clamp(0, openFileTabs.length - 1);
        final nextPath = openFileTabs[nextIdx].relPath;
        activeFilePath = nextPath;
        selectedFilePath = nextPath;
      }
    }
    safeNotify();
  }

  Future<void> createAndOpenFile({
    required String relPath,
    required String content,
  }) async {
    final normalized = normalizeStudioRelPath(relPath);
    final project = activeProject;
    if (project == null || normalized.isEmpty) return;
    final client = _client;
    StudioTextFile? written;
    if (client != null) {
      try {
        written = await client.writeProjectFile(
          project.id,
          path: normalized,
          content: content,
          createIfMissing: true,
        );
      } catch (_) {
        written = null;
      }
    }
    if (written == null &&
        project.rootPath.trim().isNotEmpty &&
        Directory(project.rootPath).existsSync()) {
      final canonicalRoot = await Directory(project.rootPath)
          .resolveSymbolicLinks();
      final targetPath = await resolveSafeMutationPath(
        canonicalRoot,
        normalized,
      );
      if (targetPath == null) {
        throw StateError('Invalid or unsafe path: $normalized');
      }
      final file = File(targetPath);
      await Directory(p.dirname(file.path)).create(recursive: true);
      await file.writeAsString(content);
    }
    await _loadAssets();
    await navigateDir(currentDir, notifyStart: false);
    if (written != null) {
      _upsertOpenFileTab(normalized, pin: true);
      activeTab = 'files';
      selectedFilePath = normalized;
      selectedFile = written;
      fileReadError = null;
      safeNotify();
      return;
    }
    await openFilePreview(normalized, pin: true);
  }

  void selectTab(String tabId) {
    if (activeTab == tabId) return;
    activeTab = tabId;
    safeNotify();
  }

  void setAssetFilter(String query) {
    if (assetFilter == query) return;
    assetFilter = query;
    safeNotify();
  }

  void openAsset(StudioAssetInfo asset, {bool pin = false}) {
    final existingIdx = openTabs.indexWhere((t) => t.asset.id == asset.id);
    if (existingIdx >= 0) {
      if (pin) openTabs[existingIdx].pinned = true;
    } else if (pin) {
      openTabs.add(StudioAssetTab(asset: asset, pinned: true));
    } else {
      final transientIdx = openTabs.indexWhere((t) => !t.pinned);
      if (transientIdx >= 0) {
        openTabs[transientIdx] = StudioAssetTab(asset: asset, pinned: false);
      } else {
        openTabs.add(StudioAssetTab(asset: asset, pinned: false));
      }
    }
    activeAssetId = asset.id;
    unawaited(openFilePreview(asset.relPath, pin: pin));
  }

  void pinTab(String assetId) {
    final idx = openTabs.indexWhere((t) => t.asset.id == assetId);
    if (idx < 0 || openTabs[idx].pinned) return;
    openTabs[idx].pinned = true;
    safeNotify();
  }

  void closeTab(String assetId) {
    openTabs.removeWhere((t) => t.asset.id == assetId);
    if (activeAssetId == assetId) {
      activeAssetId = openTabs.isEmpty ? null : openTabs.last.asset.id;
      if (openTabs.isEmpty && activeTab == 'asset_preview') {
        activeTab = 'overview';
      }
    }
    safeNotify();
  }

  Future<void> reindexActiveProject() async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null || reindexing) return;
    reindexing = true;
    safeNotify();
    try {
      await client.reindexProject(project.id);
      await _loadAssets();
      error = null;
    } catch (err) {
      error = err.toString();
    } finally {
      reindexing = false;
      safeNotify();
    }
  }

  Future<StudioGitDefaults> fetchGitDefaults() async {
    final client = _client;
    if (client == null) {
      return const StudioGitDefaults();
    }
    try {
      return await client.getGitDefaults();
    } catch (_) {
      return const StudioGitDefaults();
    }
  }

  Future<List<StudioToolchainStatusInfo>> fetchHostToolchains() async {
    final client = _client;
    if (client == null) {
      return const [];
    }
    try {
      return await client.fetchHostToolchains();
    } catch (_) {
      return const [];
    }
  }

  Future<StudioProjectInfo> createProject({
    required String name,
    required String rootPath,
    required String templateId,
    String? studioKind,
    List<String>? modules,
    String? targetRuntime,
    bool scaffold = true,
    String? gitUserName,
    String? gitUserEmail,
  }) async {
    final client = _client;
    if (client == null) {
      throw StateError('Daemon is not connected');
    }
    final created = await client.createProject(
      name: name,
      rootPath: rootPath,
      templateId: templateId,
      studioKind: studioKind,
      modules: modules,
      targetRuntime: targetRuntime,
      scaffold: scaffold,
      gitUserName: gitUserName,
      gitUserEmail: gitUserEmail,
    );
    projects = [created, ...projects.where((p) => p.id != created.id)];
    activeProjectId = created.id;
    activeTab = 'overview';
    await _loadActiveManifest();
    safeNotify();
    return created;
  }

  Future<void> deleteProject(String id) async {
    final client = _client;
    if (client == null) return;
    await client.deleteProject(id);
    projects = projects.where((p) => p.id != id).toList(growable: false);
    if (activeProjectId == id) {
      activeProjectId = projects.isEmpty ? null : projects.first.id;
      activeTab = 'overview';
      await _loadActiveManifest();
    }
    safeNotify();
  }

  Future<void> toggleModule(String moduleId) async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) return;
    final next = List<String>.from(project.modules);
    if (next.contains(moduleId)) {
      next.remove(moduleId);
    } else {
      next.add(moduleId);
    }
    final updated = await client.updateModules(
      project.id,
      modules: next,
      baseSha256: activeManifest?.sha256,
    );
    projects = projects
        .map((p) => p.id == updated.id ? updated : p)
        .toList(growable: false);
    if (!activeCategories.any((c) => c.id == activeTab)) {
      activeTab = 'overview';
    }
    await _loadActiveManifest();
    safeNotify();
  }

  Future<void> _reloadProjects({String? removedProjectId}) async {
    if (_client == null) return;
    return _projectsRefresh.trigger(
      () async {
        final currentClient = _client;
        if (currentClient == null || isDisposed) return;
        try {
          final fetched = await currentClient.listProjects();
          if (isDisposed) return;
          projects = fetched;
          final currentId = activeProjectId;
          final removedActive =
              removedProjectId != null && currentId == removedProjectId;
          if (removedActive ||
              (currentId != null && !projects.any((p) => p.id == currentId)) ||
              (currentId == null && projects.isNotEmpty)) {
            final nextId = projects.isEmpty ? null : projects.first.id;
            if (nextId == null) {
              activeProjectId = null;
              activeManifest = null;
              assets = const [];
              runningJobs = const [];
              openTabs.clear();
              activeAssetId = null;
              openFileTabs.clear();
              activeFilePath = null;
              _dirtyFilePaths.clear();
              _resetFileBrowser();
            } else {
              await selectProject(nextId);
              return;
            }
          }
          safeNotify();
        } catch (_) {}
      },
      shouldContinue: () => !isDisposed,
    );
  }

  Future<void> _loadActiveManifest({
    int? expectedSeq,
    String? expectedProjectId,
    bool notify = true,
  }) async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) {
      activeManifest = null;
      if (notify) safeNotify();
      return;
    }
    final seq = expectedSeq ?? _projectSeq;
    final projectId = expectedProjectId ?? project.id;
    try {
      final manifest = await client.getManifest(projectId);
      if (isDisposed || seq != _projectSeq || activeProjectId != projectId) {
        return;
      }
      activeManifest = manifest;
      if (notify) safeNotify();
    } catch (_) {
      if (isDisposed || seq != _projectSeq || activeProjectId != projectId) {
        return;
      }
      activeManifest = null;
      if (notify) safeNotify();
    }
  }

  Future<void> refreshRunningJobs() async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) {
      if (runningJobs.isNotEmpty) {
        runningJobs = const [];
        safeNotify();
      }
      return;
    }
    return _runningJobsRefresh.trigger(
      () async {
        final currentClient = _client;
        final currentProject = activeProject;
        if (currentClient == null || currentProject == null) return;
        try {
          final targetId = currentProject.id;
          final fetched = await currentClient.listJobs(targetId, limit: 100);
          if (isDisposed || activeProjectId != targetId) return;
          final active = fetched
              .where((j) => j.status == 'running' || j.status == 'queued')
              .toList();
          active.sort((a, b) {
            final aRank = a.status == 'running' ? 0 : 1;
            final bRank = b.status == 'running' ? 0 : 1;
            if (aRank != bRank) return aRank.compareTo(bRank);
            return b.createdAtMs.compareTo(a.createdAtMs);
          });
          runningJobs = active;
          safeNotify();
        } catch (_) {}
      },
      shouldContinue: () => !isDisposed,
    );
  }

  Future<void> _loadAssets({
    int? expectedSeq,
    String? expectedProjectId,
    bool notify = true,
  }) async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) {
      assets = const [];
      if (notify) safeNotify();
      return;
    }
    final seq = expectedSeq ?? _projectSeq;
    final projectId = expectedProjectId ?? project.id;
    Future<void> run() async {
      final currentClient = _client;
      if (currentClient == null || isDisposed) return;
      try {
        final loaded = await currentClient.listAssets(projectId);
        if (isDisposed || seq != _projectSeq || activeProjectId != projectId) {
          return;
        }
        assets = loaded;
        if (notify) safeNotify();
      } catch (_) {
        if (isDisposed || seq != _projectSeq || activeProjectId != projectId) {
          return;
        }
        assets = const [];
        if (notify) safeNotify();
      }
    }

    if (expectedSeq != null) {
      await run();
      return;
    }
    return _assetsRefresh.trigger(run, shouldContinue: () => !isDisposed);
  }
}
