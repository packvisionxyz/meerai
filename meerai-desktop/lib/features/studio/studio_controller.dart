import 'package:flutter/foundation.dart';

import '../../api/studio_api_client.dart';
import 'viewports/asset_preview_tabs.dart';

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
  'ai_dev',
  'motion',
  'spatial_3d',
  'comic_story',
  'course_docs',
];

String studioModuleLabel(String id) {
  return switch (id) {
    'game' => 'Game',
    'video' => 'Video',
    'audio' => 'Audio',
    'design' => 'Design',
    'ai_dev' => 'AI Dev',
    'motion' => 'Motion',
    'spatial_3d' => '3D Stage',
    'comic_story' => 'Story',
    'course_docs' => 'Course',
    'custom' => 'Custom',
    _ => id,
  };
}

List<StudioNavCategory> studioCategoriesForModules(List<String> modules) {
  final out = <StudioNavCategory>[
    const StudioNavCategory(
      id: 'overview',
      label: 'Overview & Workers',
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
      phaseLabel: 'Phase 9',
    ),
    const StudioNavCategory(
      id: 'links',
      label: 'Project Links',
      section: 'Workspace',
      phaseLabel: 'Phase 9',
    ),
    const StudioNavCategory(
      id: 'exports',
      label: 'Exports',
      section: 'Workspace',
      phaseLabel: 'Phase 5-8',
    ),
  ];

  final active = modules.toSet();
  if (active.contains('ai_dev')) {
    out.addAll(const [
      StudioNavCategory(
        id: 'ai_prompt_arena',
        label: 'Prompt Arena',
        section: 'AI Dev',
        moduleId: 'ai_dev',
        phaseLabel: 'Phase 4',
      ),
      StudioNavCategory(
        id: 'ai_eval_matrix',
        label: 'Eval Matrix',
        section: 'AI Dev',
        moduleId: 'ai_dev',
        phaseLabel: 'Phase 4',
      ),
      StudioNavCategory(
        id: 'ai_agent_flows',
        label: 'Agent Flows & A2A',
        section: 'AI Dev',
        moduleId: 'ai_dev',
        phaseLabel: 'Phase 4',
      ),
      StudioNavCategory(
        id: 'ai_traces',
        label: 'Traces',
        section: 'AI Dev',
        moduleId: 'ai_dev',
        phaseLabel: 'Phase 4',
      ),
      StudioNavCategory(
        id: 'ai_mcp_lab',
        label: 'MCP Lab',
        section: 'AI Dev',
        moduleId: 'ai_dev',
        phaseLabel: 'Phase 4',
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
        phaseLabel: 'Phase 5',
      ),
      StudioNavCategory(
        id: 'design_tokens',
        label: 'Design Tokens',
        section: 'Design',
        moduleId: 'design',
        phaseLabel: 'Phase 5',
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
        phaseLabel: 'Phase 6',
      ),
      StudioNavCategory(
        id: 'audio_sfx',
        label: 'SFX Bank',
        section: 'Audio',
        moduleId: 'audio',
        phaseLabel: 'Phase 6',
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
        phaseLabel: 'Phase 7',
      ),
      StudioNavCategory(
        id: 'video_captions',
        label: 'Captions',
        section: 'Video',
        moduleId: 'video',
        phaseLabel: 'Phase 7',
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
        phaseLabel: 'Phase 7',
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
        phaseLabel: 'Phase 8',
      ),
      StudioNavCategory(
        id: 'game_2d',
        label: '2D & Sprites',
        section: 'Game',
        moduleId: 'game',
        phaseLabel: 'Phase 3',
      ),
      StudioNavCategory(
        id: 'game_spine',
        label: 'Spine & AnimSM',
        section: 'Game',
        moduleId: 'game',
        phaseLabel: 'Phase 8',
      ),
      StudioNavCategory(
        id: 'game_vfx',
        label: 'VFX & Shaders',
        section: 'Game',
        moduleId: 'game',
        phaseLabel: 'Phase 8',
      ),
      StudioNavCategory(
        id: 'game_maps',
        label: 'Maps & Levels',
        section: 'Game',
        moduleId: 'game',
        phaseLabel: 'Phase 8',
      ),
      StudioNavCategory(
        id: 'game_screens',
        label: 'Screens & HUD',
        section: 'Game',
        moduleId: 'game',
        phaseLabel: 'Phase 5',
      ),
      StudioNavCategory(
        id: 'game_narrative',
        label: 'Narrative',
        section: 'Game',
        moduleId: 'game',
        phaseLabel: 'Phase 8',
      ),
      StudioNavCategory(
        id: 'game_physics',
        label: 'Physics',
        section: 'Game',
        moduleId: 'game',
        phaseLabel: 'Phase 8',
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
        phaseLabel: 'Phase 8',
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
        phaseLabel: 'Phase 9',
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
        phaseLabel: 'Phase 9',
      ),
    );
  }
  return out;
}

class StudioController extends ChangeNotifier {
  StudioController({StudioApiClient? client}) : _client = client;

  StudioApiClient? _client;
  bool loading = false;
  String? error;
  List<StudioTemplateInfo> templates = const [];
  List<StudioProjectInfo> projects = const [];
  String? activeProjectId;
  String activeTab = 'overview';
  StudioManifestDoc? activeManifest;
  List<StudioAssetInfo> assets = const [];
  String assetFilter = '';
  final List<StudioAssetTab> openTabs = [];
  String? activeAssetId;
  bool reindexing = false;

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

  void setClient(StudioApiClient? next) {
    if (identical(_client, next)) return;
    _client = next;
    if (_client != null) {
      refresh();
    } else {
      templates = const [];
      projects = const [];
      activeProjectId = null;
      activeManifest = null;
      assets = const [];
      openTabs.clear();
      activeAssetId = null;
      error = null;
      notifyListeners();
    }
  }

  Future<void> refresh() async {
    final client = _client;
    if (client == null) return;
    loading = true;
    error = null;
    notifyListeners();
    try {
      final fetchedTemplates = await client.fetchTemplates();
      final fetchedProjects = await client.listProjects();
      templates = fetchedTemplates;
      projects = fetchedProjects;
      if (activeProjectId == null ||
          !projects.any((p) => p.id == activeProjectId)) {
        activeProjectId = projects.isEmpty ? null : projects.first.id;
      }
      await _loadActiveManifest();
      await _loadAssets();
    } catch (err) {
      error = err.toString();
    } finally {
      loading = false;
      notifyListeners();
    }
  }

  Future<void> selectProject(String projectId, {String? tab}) async {
    activeProjectId = projectId;
    openTabs.clear();
    activeAssetId = null;
    final cats = activeCategories;
    if (tab != null && cats.any((c) => c.id == tab)) {
      activeTab = tab;
    } else if (!cats.any((c) => c.id == activeTab)) {
      activeTab = 'overview';
    }
    notifyListeners();
    await _loadActiveManifest();
    await _loadAssets();
    notifyListeners();
  }

  void selectTab(String tabId) {
    if (activeTab == tabId) return;
    activeTab = tabId;
    notifyListeners();
  }

  void setAssetFilter(String query) {
    if (assetFilter == query) return;
    assetFilter = query;
    notifyListeners();
  }

  void openAsset(StudioAssetInfo asset, {bool pin = false}) {
    final existingIdx = openTabs.indexWhere((t) => t.asset.id == asset.id);
    if (existingIdx >= 0) {
      if (pin) openTabs[existingIdx].pinned = true;
      activeAssetId = asset.id;
      activeTab = 'asset_preview';
      notifyListeners();
      return;
    }
    if (pin) {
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
    activeTab = 'asset_preview';
    notifyListeners();
  }

  void pinTab(String assetId) {
    final idx = openTabs.indexWhere((t) => t.asset.id == assetId);
    if (idx < 0 || openTabs[idx].pinned) return;
    openTabs[idx].pinned = true;
    notifyListeners();
  }

  void closeTab(String assetId) {
    openTabs.removeWhere((t) => t.asset.id == assetId);
    if (activeAssetId == assetId) {
      activeAssetId = openTabs.isEmpty ? null : openTabs.last.asset.id;
      if (openTabs.isEmpty && activeTab == 'asset_preview') {
        activeTab = 'overview';
      }
    }
    notifyListeners();
  }

  Future<void> reindexActiveProject() async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null || reindexing) return;
    reindexing = true;
    notifyListeners();
    try {
      await client.reindexProject(project.id);
      await _loadAssets();
      error = null;
    } catch (err) {
      error = err.toString();
    } finally {
      reindexing = false;
      notifyListeners();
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
    );
    projects = [created, ...projects.where((p) => p.id != created.id)];
    activeProjectId = created.id;
    activeTab = 'overview';
    await _loadActiveManifest();
    notifyListeners();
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
    notifyListeners();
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
    notifyListeners();
  }

  Future<void> _loadActiveManifest() async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) {
      activeManifest = null;
      return;
    }
    try {
      activeManifest = await client.getManifest(project.id);
    } catch (_) {
      activeManifest = null;
    }
  }

  Future<void> _loadAssets() async {
    final client = _client;
    final project = activeProject;
    if (client == null || project == null) {
      assets = const [];
      return;
    }
    try {
      assets = await client.listAssets(project.id);
    } catch (_) {
      assets = const [];
    }
  }
}
