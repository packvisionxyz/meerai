import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../ui/shared/git_author_fields.dart';
import 'json_api_transport.dart';
import 'model_catalog_api.dart';
import 'model_catalog_mixin.dart';
import 'protocol_models.dart';
import 'server_target.dart';
import 'sse_client.dart';
import 'workspace_vcs_models.dart';

export '../ui/shared/git_author_fields.dart' show WorkspaceGitDefaults;

typedef StudioGitDefaults = WorkspaceGitDefaults;

class StudioStarterRequirementInfo {
  const StudioStarterRequirementInfo({
    required this.toolchainId,
    required this.label,
    required this.tier,
    required this.installSource,
    required this.purpose,
    required this.installHint,
  });

  final String toolchainId;
  final String label;
  final String tier;
  final String installSource;
  final String purpose;
  final String installHint;

  bool get isCuratedBinary => installSource == 'curated_binary';

  String get tierLabel => switch (tier) {
    'core' => 'Required',
    'web_build' => 'Web build',
    'optional' => 'Optional',
    _ => tier,
  };

  factory StudioStarterRequirementInfo.fromJson(Map<String, dynamic> json) {
    return StudioStarterRequirementInfo(
      toolchainId: json['toolchainId']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      tier: json['tier']?.toString() ?? 'core',
      installSource: json['installSource']?.toString() ?? 'system',
      purpose: json['purpose']?.toString() ?? '',
      installHint: json['installHint']?.toString() ?? '',
    );
  }
}

class StudioStarterOptionInfo {
  const StudioStarterOptionInfo({
    required this.id,
    required this.label,
    required this.summary,
    this.tags = const [],
    this.requirements = const [],
  });

  final String id;
  final String label;
  final String summary;
  final List<String> tags;
  final List<StudioStarterRequirementInfo> requirements;

  bool matchesQuery(String rawQuery) {
    final q = rawQuery.trim().toLowerCase();
    if (q.isEmpty) return true;
    return id.toLowerCase().contains(q) ||
        label.toLowerCase().contains(q) ||
        summary.toLowerCase().contains(q) ||
        tags.any((t) => t.toLowerCase().contains(q));
  }

  factory StudioStarterOptionInfo.fromJson(Map<String, dynamic> json) {
    final reqs = json['requirements'];
    return StudioStarterOptionInfo(
      id: json['id']?.toString() ?? 'none',
      label: json['label']?.toString() ?? 'None',
      summary: json['summary']?.toString() ?? '',
      tags: (json['tags'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      requirements: reqs is List
          ? reqs
                .whereType<Map>()
                .map(
                  (e) => StudioStarterRequirementInfo.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
    );
  }
}

class StudioStarterPromptInfo {
  const StudioStarterPromptInfo({
    required this.icon,
    required this.title,
    required this.prompt,
  });

  final String icon;
  final String title;
  final String prompt;

  factory StudioStarterPromptInfo.fromJson(Map<String, dynamic> json) {
    return StudioStarterPromptInfo(
      icon: json['icon']?.toString() ?? 'widgets',
      title: json['title']?.toString() ?? '',
      prompt: json['prompt']?.toString() ?? '',
    );
  }
}

class StudioWorkbenchPanelInfo {
  const StudioWorkbenchPanelInfo({
    required this.id,
    required this.label,
    required this.section,
    required this.moduleId,
    required this.viewportKind,
    this.inspectEndpoint,
    required this.assetKinds,
    this.disclaimer,
  });

  final String id;
  final String label;
  final String section;
  final String moduleId;
  final String viewportKind;
  final String? inspectEndpoint;
  final List<String> assetKinds;
  final String? disclaimer;

  factory StudioWorkbenchPanelInfo.fromJson(Map<String, dynamic> json) {
    return StudioWorkbenchPanelInfo(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      section: json['section']?.toString() ?? 'Workspace',
      moduleId: json['moduleId']?.toString() ?? '',
      viewportKind: json['viewportKind']?.toString() ?? 'domain_inspect',
      inspectEndpoint: json['inspectEndpoint']?.toString(),
      assetKinds: (json['assetKinds'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      disclaimer: json['disclaimer']?.toString(),
    );
  }
}

class StudioTemplateInfo {
  const StudioTemplateInfo({
    required this.id,
    required this.name,
    required this.tagline,
    required this.description,
    required this.studioKind,
    required this.modules,
    this.targetRuntime,
    required this.category,
    required this.assetRoots,
    this.source = 'builtin',
    this.iconKey = 'widgets',
    this.starterOptions = const [],
    this.starterPrompts = const [],
    this.workbenchPanels = const [],
  });

  final String id;
  final String name;
  final String tagline;
  final String description;
  final String studioKind;
  final List<String> modules;
  final String? targetRuntime;
  final String category;
  final List<String> assetRoots;
  final String source;
  final String iconKey;
  final List<StudioStarterOptionInfo> starterOptions;
  final List<StudioStarterPromptInfo> starterPrompts;
  final List<StudioWorkbenchPanelInfo> workbenchPanels;

  factory StudioTemplateInfo.fromJson(Map<String, dynamic> json) {
    return StudioTemplateInfo(
      id: json['id']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      tagline: json['tagline']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      studioKind: json['studioKind']?.toString() ?? 'custom',
      modules: (json['modules'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      targetRuntime: json['targetRuntime']?.toString(),
      category: json['category']?.toString() ?? 'flagship',
      assetRoots: (json['assetRoots'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      source: json['source']?.toString() ?? 'builtin',
      iconKey: json['iconKey']?.toString() ?? 'widgets',
      starterOptions: (json['starterOptions'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                StudioStarterOptionInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      starterPrompts: (json['starterPrompts'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                StudioStarterPromptInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      workbenchPanels: (json['workbenchPanels'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                StudioWorkbenchPanelInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class StudioProjectInfo {
  const StudioProjectInfo({
    required this.id,
    required this.rootPath,
    required this.name,
    required this.studioKind,
    required this.modules,
    this.targetRuntime,
    this.manifestSha256,
    this.retentionDaysInfo,
    this.lastIndexedAtMs,
    required this.createdAtMs,
    required this.updatedAtMs,
  });

  final String id;
  final String rootPath;
  final String name;
  final String studioKind;
  final List<String> modules;
  final String? targetRuntime;
  final String? manifestSha256;
  final int? retentionDaysInfo;
  final int? lastIndexedAtMs;
  final int createdAtMs;
  final int updatedAtMs;

  factory StudioProjectInfo.fromJson(Map<String, dynamic> json) {
    return StudioProjectInfo(
      id: json['id']?.toString() ?? '',
      rootPath: json['rootPath']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      studioKind: json['studioKind']?.toString() ?? 'custom',
      modules: (json['modules'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      targetRuntime: json['targetRuntime']?.toString(),
      manifestSha256: json['manifestSha256']?.toString(),
      retentionDaysInfo: (json['retentionDaysInfo'] as num?)?.toInt(),
      lastIndexedAtMs: (json['lastIndexedAtMs'] as num?)?.toInt(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioMigrationItemInfo {
  const StudioMigrationItemInfo({
    required this.kind,
    required this.action,
    required this.relPath,
    required this.summary,
    this.guidance,
    required this.applied,
  });

  final String kind;
  final String action;
  final String relPath;
  final String summary;
  final String? guidance;
  final bool applied;

  bool get isLlmMergeRequired => action == 'llm_merge_required';

  factory StudioMigrationItemInfo.fromJson(Map<String, dynamic> json) {
    return StudioMigrationItemInfo(
      kind: json['kind']?.toString() ?? '',
      action: json['action']?.toString() ?? 'auto_apply',
      relPath: json['relPath']?.toString() ?? '',
      summary: json['summary']?.toString() ?? '',
      guidance: json['guidance']?.toString(),
      applied: json['applied'] == true,
    );
  }
}

class StudioMigrationReportInfo {
  const StudioMigrationReportInfo({
    required this.projectId,
    required this.fromVersion,
    required this.toVersion,
    this.targetRuntime,
    this.fromTemplateVersion,
    this.toTemplateVersion,
    required this.upToDate,
    required this.dryRun,
    this.checkpointId,
    this.commitSha,
    required this.items,
    required this.activeBuiltinSkills,
  });

  final String projectId;
  final int fromVersion;
  final int toVersion;
  final String? targetRuntime;
  final int? fromTemplateVersion;
  final int? toTemplateVersion;
  final bool upToDate;
  final bool dryRun;
  final String? checkpointId;
  final String? commitSha;
  final List<StudioMigrationItemInfo> items;
  final List<String> activeBuiltinSkills;

  List<StudioMigrationItemInfo> get pendingItems =>
      items.where((item) => !item.applied).toList(growable: false);

  bool get hasLlmMergeItems =>
      pendingItems.any((item) => item.isLlmMergeRequired);

  String get versionKey =>
      '$fromVersion->$toVersion|${targetRuntime ?? ''}:${fromTemplateVersion ?? 0}->${toTemplateVersion ?? 0}';

  factory StudioMigrationReportInfo.fromJson(Map<String, dynamic> json) {
    final rawItems = json['items'] as List<dynamic>? ?? const [];
    final rawSkills = json['activeBuiltinSkills'] as List<dynamic>? ?? const [];
    return StudioMigrationReportInfo(
      projectId: json['projectId']?.toString() ?? '',
      fromVersion: (json['fromVersion'] as num?)?.toInt() ?? 1,
      toVersion: (json['toVersion'] as num?)?.toInt() ?? 1,
      targetRuntime: json['targetRuntime']?.toString(),
      fromTemplateVersion: (json['fromTemplateVersion'] as num?)?.toInt(),
      toTemplateVersion: (json['toTemplateVersion'] as num?)?.toInt(),
      upToDate: json['upToDate'] == true,
      dryRun: json['dryRun'] == true,
      checkpointId: json['checkpointId']?.toString(),
      commitSha: json['commitSha']?.toString(),
      items: rawItems
          .whereType<Map>()
          .map(
            (e) =>
                StudioMigrationItemInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      activeBuiltinSkills: rawSkills.map((e) => e.toString()).toList(),
    );
  }
}

class StudioMigrateProjectResult {
  const StudioMigrateProjectResult({
    required this.report,
    this.directorThreadId,
  });

  final StudioMigrationReportInfo report;
  final String? directorThreadId;

  factory StudioMigrateProjectResult.fromJson(Map<String, dynamic> json) {
    final reportJson = json['report'];
    return StudioMigrateProjectResult(
      report: StudioMigrationReportInfo.fromJson(
        reportJson is Map
            ? Map<String, dynamic>.from(reportJson)
            : const <String, dynamic>{},
      ),
      directorThreadId: json['directorThreadId']?.toString(),
    );
  }
}

class StudioOpenProjectResult {
  const StudioOpenProjectResult({
    required this.status,
    required this.rootPath,
    required this.suggestedName,
    required this.hasManifest,
    this.project,
    this.migration,
  });

  final String status;
  final String rootPath;
  final String suggestedName;
  final bool hasManifest;
  final StudioProjectInfo? project;
  final StudioMigrationReportInfo? migration;

  bool get needsSetup => status == 'needs_setup';

  factory StudioOpenProjectResult.fromJson(Map<String, dynamic> json) {
    final projectJson = json['project'];
    final migrationJson = json['migration'];
    return StudioOpenProjectResult(
      status: json['status']?.toString() ?? 'needs_setup',
      rootPath: json['rootPath']?.toString() ?? '',
      suggestedName: json['suggestedName']?.toString() ?? 'Studio Project',
      hasManifest: json['hasManifest'] == true,
      project: projectJson is Map
          ? StudioProjectInfo.fromJson(Map<String, dynamic>.from(projectJson))
          : null,
      migration: migrationJson is Map
          ? StudioMigrationReportInfo.fromJson(
              Map<String, dynamic>.from(migrationJson),
            )
          : null,
    );
  }
}

class StudioFileEntry {
  const StudioFileEntry({
    required this.name,
    required this.relPath,
    required this.isDir,
    required this.sizeBytes,
    this.modifiedMs,
  });

  final String name;
  final String relPath;
  final bool isDir;
  final int sizeBytes;
  final int? modifiedMs;

  factory StudioFileEntry.fromJson(Map<String, dynamic> json) {
    return StudioFileEntry(
      name: json['name']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      isDir: json['isDir'] == true,
      sizeBytes: (json['sizeBytes'] as num?)?.toInt() ?? 0,
      modifiedMs: (json['modifiedMs'] as num?)?.toInt(),
    );
  }
}

class StudioRequirementBlockerInfo {
  const StudioRequirementBlockerInfo({
    required this.id,
    required this.kind,
    required this.status,
    required this.title,
    this.detail = '',
    this.suggestedAction,
    this.resolutionNote,
    this.createdBy,
    this.createdAtMs = 0,
    this.resolvedAtMs,
  });

  final String id;
  final String kind;
  final String status;
  final String title;
  final String detail;
  final String? suggestedAction;
  final String? resolutionNote;
  final String? createdBy;
  final int createdAtMs;
  final int? resolvedAtMs;

  bool get isOpen => status == 'open';

  factory StudioRequirementBlockerInfo.fromJson(Map<String, dynamic> json) {
    return StudioRequirementBlockerInfo(
      id: json['id']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'other',
      status: json['status']?.toString() ?? 'open',
      title: json['title']?.toString() ?? '',
      detail: json['detail']?.toString() ?? '',
      suggestedAction: json['suggestedAction']?.toString(),
      resolutionNote: json['resolutionNote']?.toString(),
      createdBy: json['createdBy']?.toString(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      resolvedAtMs: (json['resolvedAtMs'] as num?)?.toInt(),
    );
  }
}

class StudioDirListing {
  const StudioDirListing({
    required this.projectId,
    required this.rootPath,
    required this.relPath,
    this.parentRelPath,
    required this.entries,
  });

  final String projectId;
  final String rootPath;
  final String relPath;
  final String? parentRelPath;
  final List<StudioFileEntry> entries;

  factory StudioDirListing.fromJson(Map<String, dynamic> json) {
    final raw = json['entries'] as List<dynamic>? ?? const [];
    return StudioDirListing(
      projectId: json['projectId']?.toString() ?? '',
      rootPath: json['rootPath']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      parentRelPath: json['parentRelPath']?.toString(),
      entries: raw
          .whereType<Map>()
          .map((e) => StudioFileEntry.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
    );
  }
}

class StudioShaderValidationInfo {
  const StudioShaderValidationInfo({
    required this.language,
    required this.valid,
    required this.errors,
  });

  final String language;
  final bool valid;
  final List<String> errors;

  factory StudioShaderValidationInfo.fromJson(Map<String, dynamic> json) {
    final diags = json['diagnostics'];
    final errors = <String>[];
    if (diags is List) {
      for (final d in diags) {
        if (d is Map) {
          final msg = d['message']?.toString() ?? d.toString();
          errors.add(msg);
        } else {
          errors.add(d.toString());
        }
      }
    }
    return StudioShaderValidationInfo(
      language: json['language']?.toString() ?? 'unknown',
      valid: json['valid'] == true,
      errors: errors,
    );
  }
}

class StudioTextFile {
  const StudioTextFile({
    required this.projectId,
    required this.relPath,
    required this.content,
    this.sha256,
    required this.truncated,
    required this.sizeBytes,
  });

  final String projectId;
  final String relPath;
  final String content;
  final String? sha256;
  final bool truncated;
  final int sizeBytes;

  factory StudioTextFile.fromJson(Map<String, dynamic> json) {
    return StudioTextFile(
      projectId: json['projectId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      content: json['content']?.toString() ?? '',
      sha256: json['sha256']?.toString(),
      truncated: json['truncated'] == true,
      sizeBytes: (json['sizeBytes'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioManifestDoc {
  const StudioManifestDoc({
    required this.projectId,
    required this.relPath,
    required this.content,
    required this.sha256,
    required this.studioKind,
    required this.modules,
    this.targetRuntime,
    this.defaultProvider,
    this.defaultModel,
    this.defaultEffort,
  });

  final String projectId;
  final String relPath;
  final String content;
  final String sha256;
  final String studioKind;
  final List<String> modules;
  final String? targetRuntime;
  final String? defaultProvider;
  final String? defaultModel;
  final String? defaultEffort;

  factory StudioManifestDoc.fromJson(Map<String, dynamic> json) {
    return StudioManifestDoc(
      projectId: json['projectId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? 'studio.jsonc',
      content: json['content']?.toString() ?? '',
      sha256: json['sha256']?.toString() ?? '',
      studioKind: json['studioKind']?.toString() ?? 'custom',
      modules: (json['modules'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      targetRuntime: json['targetRuntime']?.toString(),
      defaultProvider: json['defaultProvider']?.toString(),
      defaultModel: json['defaultModel']?.toString(),
      defaultEffort: json['defaultEffort']?.toString(),
    );
  }
}

class StudioApiClient
    with ModelCatalogApiMixin
    implements ModelCatalogApi, LlamaServerApi, MlxServerApi, HfModelsApi {
  StudioApiClient({
    required ServerTarget target,
    HttpClient? httpClient,
    SseClient? sseClient,
    this.requestTimeout = const Duration(seconds: 30),
  }) : _transport = JsonApiTransport(
         target: target,
         apiName: 'Studio API',
         allowedPrefix: '/api/studio',
         httpClient: httpClient,
         sseClient: sseClient,
         requestTimeout: requestTimeout,
       );

  final JsonApiTransport _transport;
  final Duration requestTimeout;

  @override
  JsonApiTransport get transport => _transport;

  @override
  String get modelApiPrefix => '/api/studio';

  ServerTarget get target => _transport.target;

  void updateTarget(ServerTarget next) {
    _transport.updateTarget(next);
  }

  Future<dynamic> _request(
    String method,
    String path, {
    Map<String, String>? query,
    Object? body,
    Duration? timeout,
  }) => _transport.request(
    method,
    path,
    query: query,
    body: body,
    timeout: timeout,
  );

  Map<String, dynamic> _expectMap(Object? json, String context) =>
      _transport.expectMap(json, context);

  Future<List<StudioTemplateInfo>> fetchTemplates() async {
    final json = _expectMap(
      await _request('GET', '/api/studio/templates'),
      'templates',
    );
    final list = json['templates'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) =>
              StudioTemplateInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<List<StudioProjectInfo>> listProjects() async {
    final json = _expectMap(
      await _request('GET', '/api/studio/projects'),
      'projects',
    );
    final list = json['projects'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) => StudioProjectInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<StudioGitDefaults> getGitDefaults() async {
    final json = _expectMap(
      await _request('GET', '/api/studio/git/defaults'),
      'getGitDefaults',
    );
    return StudioGitDefaults.fromJson(json);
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
    final trimmedName = gitUserName?.trim() ?? '';
    final trimmedEmail = gitUserEmail?.trim() ?? '';
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects',
        body: {
          'name': name,
          'rootPath': rootPath,
          'templateId': templateId,
          'studioKind': ?studioKind,
          'modules': ?modules,
          'targetRuntime': ?targetRuntime,
          'scaffold': scaffold,
          if (trimmedName.isNotEmpty) 'gitUserName': trimmedName,
          if (trimmedEmail.isNotEmpty) 'gitUserEmail': trimmedEmail,
        },
      ),
      'createProject',
    );
    return StudioProjectInfo.fromJson(json);
  }

  Future<StudioOpenProjectResult> openProject(String rootPath) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/open',
        body: {'rootPath': rootPath},
      ),
      'openProject',
    );
    return StudioOpenProjectResult.fromJson(json);
  }

  Future<StudioMigrationReportInfo> fetchProjectMigration(
    String projectId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/migration',
      ),
      'fetchProjectMigration',
    );
    return StudioMigrationReportInfo.fromJson(json);
  }

  Future<StudioMigrateProjectResult> migrateProject(
    String projectId, {
    bool apply = true,
    bool invokeDirector = true,
    bool acknowledgeTemplateVersion = false,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/migrate',
        body: {
          'apply': apply,
          'invokeDirector': invokeDirector,
          'acknowledgeTemplateVersion': acknowledgeTemplateVersion,
        },
      ),
      'migrateProject',
    );
    return StudioMigrateProjectResult.fromJson(json);
  }

  Future<StudioDirListing> listProjectFiles(
    String projectId, {
    String path = '',
    bool showHidden = false,
  }) async {
    final encodedPath = Uri.encodeQueryComponent(path);
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/files?path=$encodedPath&hidden=${showHidden ? 'true' : 'false'}',
      ),
      'listProjectFiles',
    );
    return StudioDirListing.fromJson(json);
  }

  Future<StudioShaderValidationInfo> validateShader(
    String projectId,
    String assetId, {
    String? stage,
  }) async {
    final stageQuery = stage == null || stage.isEmpty
        ? ''
        : '?stage=${Uri.encodeQueryComponent(stage)}';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/shaders/${Uri.encodeComponent(assetId)}/validate$stageQuery',
      ),
      'validateShader',
    );
    return StudioShaderValidationInfo.fromJson(json);
  }

  Future<StudioTextFile> readProjectFile(
    String projectId,
    String path, {
    String? repo,
  }) async {
    final encodedPath = Uri.encodeQueryComponent(path);
    final repoQuery = (repo != null && repo.trim().isNotEmpty)
        ? '&repo=${Uri.encodeQueryComponent(repo.trim())}'
        : '';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/files/read?path=$encodedPath$repoQuery',
      ),
      'readProjectFile',
    );
    return StudioTextFile.fromJson(json);
  }

  Future<StudioTextFile> writeProjectFile(
    String projectId, {
    required String path,
    required String content,
    String? baseSha256,
    bool createIfMissing = false,
    String? repo,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/files/write',
        body: {
          'relPath': path,
          'content': content,
          'baseSha256': ?baseSha256,
          'createIfMissing': createIfMissing,
          if (repo != null && repo.trim().isNotEmpty) 'repo': repo.trim(),
        },
      ),
      'writeProjectFile',
    );
    return StudioTextFile.fromJson(json);
  }

  Future<void> deleteProject(String id) async {
    await _request('DELETE', '/api/studio/projects/${Uri.encodeComponent(id)}');
  }

  Future<StudioManifestDoc> getManifest(String id) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(id)}/manifest',
      ),
      'getManifest',
    );
    return StudioManifestDoc.fromJson(json);
  }

  Future<StudioManifestDoc> updateManifest(
    String id, {
    required String content,
    String? baseSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(id)}/manifest',
        body: {'content': content, 'baseSha256': ?baseSha256},
      ),
      'updateManifest',
    );
    return StudioManifestDoc.fromJson(json);
  }

  Future<StudioProjectInfo> updateModules(
    String id, {
    required List<String> modules,
    String? baseSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(id)}/modules',
        body: {'modules': modules, 'baseSha256': ?baseSha256},
      ),
      'updateModules',
    );
    return StudioProjectInfo.fromJson(json);
  }

  Future<StudioManifestDoc> updateProjectDefaults(
    String id, {
    String? defaultProvider,
    String? defaultModel,
    String? defaultEffort,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(id)}/defaults',
        body: {
          'defaultProvider': ?defaultProvider,
          'defaultModel': ?defaultModel,
          'defaultEffort': ?defaultEffort,
        },
      ),
      'updateProjectDefaults',
    );
    return StudioManifestDoc.fromJson(json);
  }

  Future<ProvidersCatalog> setDefaultModel({
    required String provider,
    required String model,
    String? effort,
    bool clearEffort = false,
    double? temperature,
    bool clearTemperature = false,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/defaults/model',
        body: {
          'provider': provider,
          'model': model,
          'effort': ?effort,
          if (clearEffort) 'clearEffort': true,
          'temperature': ?temperature,
          if (clearTemperature) 'clearTemperature': true,
        },
      ),
      'setDefaultModel',
    );
    return ProvidersCatalog.fromJson(json);
  }

  Future<StudioChatStateInfo> getChatState(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/chat',
      ),
      'getChatState',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<StudioChatStateInfo> sendChatPrompt(
    String projectId, {
    required String prompt,
    String? display,
    String? roleId,
    String? provider,
    String? model,
    String? effort,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/chat/prompt',
        body: {
          'prompt': prompt,
          if (display != null && display.trim().isNotEmpty) 'display': display,
          'roleId': ?roleId,
          'provider': ?provider,
          'model': ?model,
          'effort': ?effort,
          if (attachments.isNotEmpty) 'attachments': attachments,
        },
      ),
      'sendChatPrompt',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<StudioProjectInfo> renameProject(String projectId, String name) async {
    final json = _expectMap(
      await _request(
        'PATCH',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}',
        body: {'name': name},
      ),
      'renameProject',
    );
    return StudioProjectInfo.fromJson(json);
  }

  Future<StudioChatStateInfo> applyChatSkill(
    String projectId,
    String skillName, {
    String? roleId,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/chat/apply-skill',
        body: {'name': skillName, 'roleId': ?roleId},
      ),
      'applyChatSkill',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<void> cancelChat(String projectId) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/chat/cancel',
      body: const <String, dynamic>{},
    );
  }

  Future<void> approveChat(
    String projectId, {
    required String requestId,
    required String decision,
    String? scope,
    String? reason,
  }) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/chat/approve',
      body: {
        'requestId': requestId,
        'decision': decision,
        'scope': ?scope,
        'reason': ?reason,
      },
    );
  }

  Future<StudioChatStateInfo> resetChat(
    String projectId, {
    String? roleId,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/chat/reset',
        body: {'roleId': ?roleId},
      ),
      'resetChat',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<StudioChatStateInfo> setChatModel(
    String projectId, {
    String? roleId,
    required String provider,
    required String model,
  }) async {
    final query = (roleId != null && roleId.trim().isNotEmpty)
        ? '?roleId=${Uri.encodeQueryComponent(roleId.trim())}'
        : '';
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/chat/model$query',
        body: {'provider': provider, 'model': model},
      ),
      'setChatModel',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<StudioChatStateInfo> setChatSampling(
    String projectId, {
    String? roleId,
    String? effort,
    double? temperature,
    bool clearTemperature = false,
  }) async {
    final query = (roleId != null && roleId.trim().isNotEmpty)
        ? '?roleId=${Uri.encodeQueryComponent(roleId.trim())}'
        : '';
    final normalizedEffort = normalizeEffortWire(effort);
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/chat/sampling$query',
        body: {
          'effort': ?normalizedEffort,
          if (temperature != null && !clearTemperature)
            'temperature': temperature,
          if (clearTemperature) 'clearTemperature': true,
        },
      ),
      'setChatSampling',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<StudioChatStateInfo> setThreadModel(
    String projectId,
    String threadId, {
    required String provider,
    required String model,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}/model',
        body: {'provider': provider, 'model': model},
      ),
      'setThreadModel',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<StudioChatStateInfo> setThreadSampling(
    String projectId,
    String threadId, {
    String? effort,
    double? temperature,
    bool clearTemperature = false,
  }) async {
    final normalizedEffort = normalizeEffortWire(effort);
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}/sampling',
        body: {
          'effort': ?normalizedEffort,
          if (temperature != null && !clearTemperature)
            'temperature': temperature,
          if (clearTemperature) 'clearTemperature': true,
        },
      ),
      'setThreadSampling',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  @override
  Future<ProvidersCatalog> setModelContextWindow(
    String providerId,
    String model,
    int? contextWindowTokens,
  ) async {
    final json = await _request(
      'PUT',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/context-window',
      body: {'model': model, 'contextWindowTokens': contextWindowTokens},
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<void> setProviderApiKey(String providerId, String apiKey) async {
    await _request(
      'PUT',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/key',
      body: {'apiKey': apiKey},
    );
  }

  @override
  Future<void> setProviderBaseUrl(String providerId, String? baseUrl) async {
    await _request(
      'PUT',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/base-url',
      body: {'baseUrl': baseUrl},
    );
  }

  Future<ProvidersCatalog> setProviderExtension(
    String providerId,
    ProviderExtension? extension,
  ) async {
    final json = await _request(
      'PUT',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/extension',
      body: {'extension': extension?.toJson()},
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<void> deleteProviderCredential(String providerId) async {
    await _request(
      'DELETE',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/key',
    );
  }

  Future<void> saveCustomProvider(Map<String, dynamic> body) async {
    await _request('POST', '/api/studio/providers/custom', body: body);
  }

  Future<void> deleteCustomProvider(String providerId) async {
    await _request(
      'DELETE',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}',
    );
  }

  Future<ChatGptLoginAttempt> startChatGptLogin(String providerId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/providers/${Uri.encodeComponent(providerId)}/oauth/chatgpt/start',
        body: const <String, dynamic>{},
      ),
      'startChatGptLogin',
    );
    return ChatGptLoginAttempt.fromJson(json);
  }

  Future<void> pasteChatGptLogin(
    String providerId,
    String attemptId,
    String input,
  ) async {
    await _request(
      'POST',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/oauth/chatgpt/${Uri.encodeComponent(attemptId)}/paste',
      body: {'input': input},
    );
  }

  Future<void> cancelChatGptLogin(String providerId, String attemptId) async {
    await _request(
      'POST',
      '/api/studio/providers/${Uri.encodeComponent(providerId)}/oauth/chatgpt/${Uri.encodeComponent(attemptId)}/cancel',
      body: const <String, dynamic>{},
    );
  }

  Future<CopyProvidersResult> copyProvidersFromAgent() async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/providers/copy-from-agent',
        body: const <String, dynamic>{},
      ),
      'copyProvidersFromAgent',
    );
    return CopyProvidersResult.fromJson(json);
  }

  Future<void> resetVault() async {
    await _request(
      'POST',
      '/api/studio/providers/reset-vault',
      body: const <String, dynamic>{},
    );
  }

  Future<List<StudioMediaProviderInfo>> listMediaProviders() async {
    final json = _expectMap(
      await _request('GET', '/api/studio/media-providers'),
      'listMediaProviders',
    );
    final raw = json['providers'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map>()
        .map(
          (item) =>
              StudioMediaProviderInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<StudioMediaProviderInfo> saveMediaProvider({
    required String id,
    required String name,
    required String modality,
    String? baseUrl,
    String? defaultModel,
    String? apiKey,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/media-providers',
        body: {
          'id': id,
          'name': name,
          'modality': modality,
          'baseUrl': ?baseUrl,
          'defaultModel': ?defaultModel,
          'apiKey': ?apiKey,
        },
      ),
      'saveMediaProvider',
    );
    return StudioMediaProviderInfo.fromJson(json);
  }

  Future<void> deleteMediaProvider(String id) async {
    await _request(
      'DELETE',
      '/api/studio/media-providers/${Uri.encodeComponent(id)}',
    );
  }

  Future<List<WorkspaceCheckpointSummary>> fetchProjectCheckpoints(
    String projectId, {
    int limit = 50,
    String? repo,
  }) async {
    final query = <String, String>{
      'limit': '$limit',
      if (repo != null && repo.trim().isNotEmpty) 'repo': repo.trim(),
    };
    final qs = Uri(queryParameters: query).query;
    final json = await _request(
      'GET',
      '/api/studio/projects/$projectId/checkpoints?$qs',
    );
    final map = json is Map
        ? Map<String, dynamic>.from(json)
        : const <String, dynamic>{};
    final raw = map['checkpoints'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map>()
        .map(
          (e) =>
              WorkspaceCheckpointSummary.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<WorkspaceCheckpointSummary> createProjectCheckpoint(
    String projectId, {
    required String label,
    String? reason,
    String? snapshotId,
    List<String> tags = const [],
    String? repo,
  }) async {
    final qs = (repo != null && repo.trim().isNotEmpty)
        ? '?repo=${Uri.encodeQueryComponent(repo.trim())}'
        : '';
    final json = await _request(
      'POST',
      '/api/studio/projects/$projectId/checkpoints$qs',
      body: {
        'label': label,
        if (reason != null && reason.isNotEmpty) 'reason': reason,
        if (snapshotId != null && snapshotId.isNotEmpty)
          'snapshotId': snapshotId,
        if (tags.isNotEmpty) 'tags': tags,
      },
    );
    return WorkspaceCheckpointSummary.fromJson(
      Map<String, dynamic>.from(json as Map),
    );
  }

  Future<WorkspaceCheckpointDiff> diffProjectCheckpoint(
    String projectId,
    String fromRef, {
    String? toRef,
    bool includePatch = true,
    String? repo,
  }) async {
    final query = <String, String>{
      if (toRef != null && toRef.isNotEmpty) 'to': toRef,
      'patch': includePatch ? 'true' : 'false',
      if (repo != null && repo.trim().isNotEmpty) 'repo': repo.trim(),
    };
    final qs = Uri(queryParameters: query).query;
    final json = await _request(
      'GET',
      '/api/studio/projects/$projectId/checkpoints/$fromRef/diff?$qs',
    );
    return WorkspaceCheckpointDiff.fromJson(
      Map<String, dynamic>.from(json as Map),
    );
  }

  Future<WorkspaceCheckpointRestoreReport> restoreProjectCheckpoint(
    String projectId,
    String checkpointId, {
    List<String>? paths,
    String? reason,
    bool force = false,
    String? repo,
  }) async {
    final qs = (repo != null && repo.trim().isNotEmpty)
        ? '?repo=${Uri.encodeQueryComponent(repo.trim())}'
        : '';
    final json = await _request(
      'POST',
      '/api/studio/projects/$projectId/checkpoints/$checkpointId/restore$qs',
      body: {
        'checkpointId': checkpointId,
        'paths': ?paths,
        if (reason != null && reason.isNotEmpty) 'reason': reason,
        'force': force,
      },
    );
    return WorkspaceCheckpointRestoreReport.fromJson(
      Map<String, dynamic>.from(json as Map),
    );
  }

  WorkspaceChangesAdapter toChangesAdapter(String projectId, {String? repo}) {
    return WorkspaceChangesAdapter(
      listChanges: () async {
        final r = await listGitChanges(projectId, repo: repo);
        return WorkspaceGitChangesInfo(
          scopeId: r.projectId,
          isGitRepo: r.isGitRepo,
          entries: r.entries
              .map(
                (e) => WorkspaceGitChangeEntryInfo(
                  status: e.status,
                  path: e.path,
                  staged: e.staged,
                  unstaged: e.unstaged,
                ),
              )
              .toList(growable: false),
        );
      },
      getFileDiff: ({required path, status = 'M'}) async {
        final d = await getGitFileDiff(
          projectId,
          path: path,
          status: status,
          repo: repo,
        );
        return WorkspaceGitFileDiffInfo(
          path: d.path,
          status: d.status,
          additions: d.additions,
          deletions: d.deletions,
          rows: d.rows
              .map(
                (row) => WorkspaceGitDiffRowInfo(
                  kind: row.kind,
                  hunkHeader: row.hunkHeader,
                  left: row.left == null
                      ? null
                      : WorkspaceGitDiffCellInfo(
                          lineNo: row.left!.lineNo,
                          text: row.left!.text,
                        ),
                  right: row.right == null
                      ? null
                      : WorkspaceGitDiffCellInfo(
                          lineNo: row.right!.lineNo,
                          text: row.right!.text,
                        ),
                ),
              )
              .toList(growable: false),
        );
      },
      stageFile: ({required path, required staged}) =>
          stageGitFile(projectId, path: path, staged: staged, repo: repo),
    );
  }

  WorkspaceDocProposalAdapter toDocProposalAdapter(String projectId) {
    return WorkspaceDocProposalAdapter(
      propose: (prompt) async {
        final p = await proposeConstitutionUpdate(projectId, prompt: prompt);
        return WorkspaceDocProposalInfo(
          relPath: 'CONSTITUTION.md',
          baseSha256: p.baseSha256,
          proposedContent: p.proposedContent,
          diffLines: p.diffLines
              .map((l) => WorkspaceDocDiffLineInfo(kind: l.kind, text: l.text))
              .toList(growable: false),
          generatedBy: p.generatedBy,
          subtitle: 'Proposed Diff (base v${p.currentVersion})',
        );
      },
      apply: ({required content, baseSha256}) async {
        final saved = await updateConstitution(
          projectId,
          content: content,
          baseSha256: baseSha256,
        );
        return WorkspaceDocApplyResultInfo(
          content: saved.content,
          sha256: saved.sha256,
        );
      },
    );
  }

  Stream<SseEvent> subscribeEvents({
    String? lastEventId,
    void Function(bool isReconnect)? onOpen,
  }) {
    return _transport.subscribeEvents(
      '/api/studio/events',
      lastEventId: lastEventId,
      onOpen: onOpen,
    );
  }

  void close() => dispose();

  void dispose() {
    _transport.close();
  }

  Future<StudioConstitutionDoc> getConstitution(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/constitution',
      ),
      'getConstitution',
    );
    return StudioConstitutionDoc.fromJson(json);
  }

  Future<StudioConstitutionDoc> updateConstitution(
    String projectId, {
    required String content,
    String? baseSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/constitution',
        body: {'content': content, 'baseSha256': ?baseSha256},
      ),
      'updateConstitution',
    );
    return StudioConstitutionDoc.fromJson(json);
  }

  Future<StudioConstitutionProposalInfo> proposeConstitutionUpdate(
    String projectId, {
    required String prompt,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/constitution/propose',
        body: {'prompt': prompt},
      ),
      'proposeConstitutionUpdate',
    );
    return StudioConstitutionProposalInfo.fromJson(json);
  }

  Future<List<StudioThreadInfo>> listThreads(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads',
      ),
      'listThreads',
    );
    final list = json['threads'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((e) => StudioThreadInfo.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<StudioThreadInfo> createThread(
    String projectId, {
    String? kind,
    String? roleId,
    String? changeRequestId,
    String? title,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads',
        body: {
          'kind': ?kind,
          'roleId': ?roleId,
          'changeRequestId': ?changeRequestId,
          'title': ?title,
        },
      ),
      'createThread',
    );
    return StudioThreadInfo.fromJson(json);
  }

  Future<StudioThreadInfo> updateThreadRole(
    String projectId,
    String threadId, {
    required String roleId,
  }) async {
    final json = _expectMap(
      await _request(
        'PATCH',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}',
        body: {'roleId': roleId},
      ),
      'updateThreadRole',
    );
    return StudioThreadInfo.fromJson(json);
  }

  Future<StudioChatStateInfo> getThreadState(
    String projectId,
    String threadId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}',
      ),
      'getThreadState',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<void> deleteThread(String projectId, String threadId) async {
    await _request(
      'DELETE',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}',
    );
  }

  Future<StudioCompactReplaceThreadResult> compactAndReplaceThread(
    String projectId,
    String threadId, {
    String? focus,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}/compact-replace',
        body: {
          if (focus != null && focus.trim().isNotEmpty) 'focus': focus.trim(),
        },
      ),
      'compactAndReplaceThread',
    );
    return StudioCompactReplaceThreadResult.fromJson(json);
  }

  Future<StudioChatStateInfo> sendThreadPrompt(
    String projectId,
    String threadId, {
    required String prompt,
    String? display,
    String? roleId,
    String? provider,
    String? model,
    String? effort,
    List<Map<String, dynamic>> attachments = const [],
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}/prompt',
        body: {
          'prompt': prompt,
          if (display != null && display.trim().isNotEmpty) 'display': display,
          'roleId': ?roleId,
          'provider': ?provider,
          'model': ?model,
          'effort': ?effort,
          if (attachments.isNotEmpty) 'attachments': attachments,
        },
      ),
      'sendThreadPrompt',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<StudioChatStateInfo> applyThreadSkill(
    String projectId,
    String threadId,
    String skillName,
  ) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}/apply-skill',
        body: {'name': skillName},
      ),
      'applyThreadSkill',
    );
    return StudioChatStateInfo.fromJson(json);
  }

  Future<void> cancelThread(String projectId, String threadId) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}/cancel',
      body: const <String, dynamic>{},
    );
  }

  Future<void> approveThread(
    String projectId,
    String threadId, {
    required String requestId,
    required String decision,
    String? scope,
    String? reason,
  }) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}/approve',
      body: {
        'requestId': requestId,
        'decision': decision,
        'scope': ?scope,
        'reason': ?reason,
      },
    );
  }

  Future<void> answerThreadQuestion(
    String projectId,
    String threadId, {
    required String requestId,
    required List<StudioQuestionAnswerItem> answers,
    bool cancel = false,
  }) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/threads/${Uri.encodeComponent(threadId)}/answer',
      body: {
        'requestId': requestId,
        'answers': answers.map((a) => a.toJson()).toList(growable: false),
        'cancel': cancel,
      },
    );
  }

  Future<StudioNeedsReviewInfo> fetchNeedsReview(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/needs-review',
      ),
      'fetchNeedsReview',
    );
    return StudioNeedsReviewInfo.fromJson(json);
  }

  Future<StudioNetworkPolicyInfo> getProjectNetworkPolicy(
    String projectId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/network',
      ),
      'getProjectNetworkPolicy',
    );
    return StudioNetworkPolicyInfo.fromJson(json);
  }

  Future<StudioNetworkPolicyInfo> updateProjectNetworkPolicy(
    String projectId, {
    required String mode,
    required List<String> allowlist,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/network',
        body: {'mode': mode, 'allowlist': allowlist},
      ),
      'updateProjectNetworkPolicy',
    );
    return StudioNetworkPolicyInfo.fromJson(json);
  }

  Future<List<StudioBinaryStatusInfo>> listProjectBinaries(
    String projectId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/binaries',
      ),
      'listProjectBinaries',
    );
    final raw = json['binaries'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map>()
        .map(
          (e) => StudioBinaryStatusInfo.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<StudioBinaryStatusInfo> installProjectBinary(
    String projectId,
    String binaryId, {
    bool forceUpdate = false,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/binaries/${Uri.encodeComponent(binaryId)}/install',
        body: {if (forceUpdate) 'forceUpdate': true},
        timeout: const Duration(seconds: 150),
      ),
      'installProjectBinary',
    );
    return StudioBinaryStatusInfo.fromJson(json);
  }

  Future<StudioBinaryStatusInfo> removeProjectBinary(
    String projectId,
    String binaryId,
  ) async {
    final json = _expectMap(
      await _request(
        'DELETE',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/binaries/${Uri.encodeComponent(binaryId)}',
      ),
      'removeProjectBinary',
    );
    return StudioBinaryStatusInfo.fromJson(json);
  }

  Future<List<StudioPermissionRequestInfo>> listPermissionRequests(
    String projectId, {
    bool pendingOnly = false,
  }) async {
    final query = pendingOnly ? '?pending=true' : '';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/permissions$query',
      ),
      'listPermissionRequests',
    );
    final raw = json['requests'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map>()
        .map(
          (e) => StudioPermissionRequestInfo.fromJson(
            Map<String, dynamic>.from(e),
          ),
        )
        .toList(growable: false);
  }

  Future<StudioPermissionRequestInfo> decidePermissionRequest(
    String projectId,
    String requestId, {
    required bool approve,
    String? target,
    String? note,
  }) async {
    final trimmedTarget = target?.trim();
    final trimmedNote = note?.trim();
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/permissions/${Uri.encodeComponent(requestId)}/decide',
        body: {
          'approve': approve,
          if (trimmedTarget != null && trimmedTarget.isNotEmpty)
            'target': trimmedTarget,
          if (trimmedNote != null && trimmedNote.isNotEmpty)
            'note': trimmedNote,
        },
        timeout: const Duration(seconds: 150),
      ),
      'decidePermissionRequest',
    );
    return StudioPermissionRequestInfo.fromJson(json);
  }

  Future<void> approveSession(
    String projectId,
    String sessionId, {
    required String requestId,
    required String decision,
    String? scope,
    String? reason,
  }) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/sessions/${Uri.encodeComponent(sessionId)}/approve',
      body: {
        'requestId': requestId,
        'decision': decision,
        'scope': ?scope,
        'reason': ?reason,
      },
    );
  }

  Future<void> answerSessionQuestion(
    String projectId,
    String sessionId, {
    required String requestId,
    required List<StudioQuestionAnswerItem> answers,
    bool cancel = false,
  }) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/sessions/${Uri.encodeComponent(sessionId)}/answer',
      body: {
        'requestId': requestId,
        'answers': answers.map((a) => a.toJson()).toList(growable: false),
        'cancel': cancel,
      },
    );
  }

  Future<void> updateProjectGovernance(
    String projectId, {
    double? projectMaxCostUsd,
    Map<String, String> roleTierModels = const {},
  }) async {
    await _request(
      'PUT',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/governance',
      body: {
        'projectMaxCostUsd': projectMaxCostUsd,
        'roleTierModels': roleTierModels,
      },
    );
  }

  Future<StudioRoleInstructionsInfo> getRoleInstructions(
    String projectId,
    String roleId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/workers/${Uri.encodeComponent(roleId)}/instructions',
      ),
      'getRoleInstructions',
    );
    return StudioRoleInstructionsInfo.fromJson(json);
  }

  Future<StudioRoleInstructionsInfo> saveRoleInstructions(
    String projectId,
    String roleId, {
    required String content,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/workers/${Uri.encodeComponent(roleId)}/instructions',
        body: {'content': content},
      ),
      'saveRoleInstructions',
    );
    return StudioRoleInstructionsInfo.fromJson(json);
  }

  Future<void> saveCustomRole(
    String projectId, {
    required String roleId,
    required String label,
    String disciplineGroup = 'custom',
    String summary = '',
    String instructions = '',
    String toolProfile = 'creative',
    String approvalMode = 'ask',
    List<String> mcpServers = const [],
    double? maxCostUsd,
  }) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/roles',
      body: {
        'roleId': roleId,
        'label': label,
        'disciplineGroup': disciplineGroup,
        'summary': summary,
        'instructions': instructions,
        'toolProfile': toolProfile,
        'approvalMode': approvalMode,
        'mcpServers': mcpServers,
        'maxCostUsd': ?maxCostUsd,
      },
    );
  }

  Future<void> deleteCustomRole(String projectId, String roleId) async {
    await _request(
      'DELETE',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/roles/${Uri.encodeComponent(roleId)}',
    );
  }

  Future<List<StudioCustomToolInfo>> listCustomTools(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/tools',
      ),
      'listCustomTools',
    );
    final list = json['tools'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((e) => StudioCustomToolInfo.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<StudioCustomToolInfo> saveCustomTool(
    String projectId,
    StudioCustomToolInfo tool,
  ) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/tools',
        body: tool.toJson(),
      ),
      'saveCustomTool',
    );
    return StudioCustomToolInfo.fromJson(json);
  }

  Future<void> deleteCustomTool(String projectId, String toolId) async {
    await _request(
      'DELETE',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/tools/${Uri.encodeComponent(toolId)}',
    );
  }

  Future<List<StudioSkillInfo>> listProjectSkills(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/skills',
      ),
      'listProjectSkills',
    );
    final list = json['skills'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((e) => StudioSkillInfo.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<List<StudioBoardColumnInfo>> listBoardColumns(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/board/columns',
      ),
      'listBoardColumns',
    );
    return (json['columns'] as List<dynamic>? ?? const [])
        .whereType<Map>()
        .map(
          (e) => StudioBoardColumnInfo.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<StudioBoardColumnInfo> createBoardColumn(
    String projectId, {
    required String label,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/board/columns',
        body: {'label': label},
      ),
      'createBoardColumn',
    );
    return StudioBoardColumnInfo.fromJson(json);
  }

  Future<StudioBoardColumnInfo> renameBoardColumn(
    String projectId,
    String columnId, {
    required String label,
  }) async {
    final json = _expectMap(
      await _request(
        'PATCH',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/board/columns/${Uri.encodeComponent(columnId)}',
        body: {'label': label},
      ),
      'renameBoardColumn',
    );
    return StudioBoardColumnInfo.fromJson(json);
  }

  Future<void> deleteBoardColumn(String projectId, String columnId) async {
    await _request(
      'DELETE',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/board/columns/${Uri.encodeComponent(columnId)}',
    );
  }

  Future<List<StudioMilestoneInfo>> listMilestones(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/milestones',
      ),
      'listMilestones',
    );
    final list = json['milestones'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((e) => StudioMilestoneInfo.fromJson(Map<String, dynamic>.from(e)))
        .toList(growable: false);
  }

  Future<StudioMilestoneInfo> createMilestone(
    String projectId, {
    required String title,
    String description = '',
    int sortOrder = 0,
    String? targetDate,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/milestones',
        body: {
          'title': title,
          'description': description,
          'sortOrder': sortOrder,
          'targetDate': ?targetDate,
        },
      ),
      'createMilestone',
    );
    return StudioMilestoneInfo.fromJson(json);
  }

  Future<StudioMilestoneInfo> updateMilestone(
    String projectId,
    String milestoneId, {
    String? title,
    String? description,
    String? status,
    int? sortOrder,
    String? targetDate,
  }) async {
    final json = _expectMap(
      await _request(
        'PATCH',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/milestones/${Uri.encodeComponent(milestoneId)}',
        body: {
          'title': ?title,
          'description': ?description,
          'status': ?status,
          'sortOrder': ?sortOrder,
          'targetDate': ?targetDate,
        },
      ),
      'updateMilestone',
    );
    return StudioMilestoneInfo.fromJson(json);
  }

  Future<void> deleteMilestone(String projectId, String milestoneId) async {
    await _request(
      'DELETE',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/milestones/${Uri.encodeComponent(milestoneId)}',
    );
  }

  Future<List<StudioChangeRequestInfo>> listChangeRequests(
    String projectId, {
    String? milestoneId,
    String? status,
  }) async {
    final params = <String, String>{
      if (milestoneId != null && milestoneId.isNotEmpty)
        'milestoneId': milestoneId,
      if (status != null && status.isNotEmpty) 'status': status,
    };
    final query = params.isEmpty
        ? ''
        : '?${params.entries.map((e) => '${Uri.encodeQueryComponent(e.key)}=${Uri.encodeQueryComponent(e.value)}').join('&')}';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests$query',
      ),
      'listChangeRequests',
    );
    final list = json['changeRequests'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (e) => StudioChangeRequestInfo.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<StudioChangeRequestInfo> createChangeRequest(
    String projectId, {
    required String title,
    String brief = '',
    String? milestoneId,
    String? repoAlias,
    List<String> acceptanceCriteria = const [],
    List<String> dependsOn = const [],
    List<String> ownedPaths = const [],
    String? status,
    String? priority,
    String? assignee,
    String? columnId,
    String? executionMode,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests',
        body: {
          'title': title,
          'brief': brief,
          'milestoneId': ?milestoneId,
          if (repoAlias != null && repoAlias.trim().isNotEmpty)
            'repoAlias': repoAlias.trim(),
          'acceptanceCriteria': acceptanceCriteria,
          if (dependsOn.isNotEmpty) 'dependsOn': dependsOn,
          if (ownedPaths.isNotEmpty) 'ownedPaths': ownedPaths,
          'status': ?status,
          'priority': ?priority,
          'assignee': ?assignee,
          'columnId': ?columnId,
          'executionMode': ?executionMode,
        },
      ),
      'createChangeRequest',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<StudioChangeRequestDetailInfo> getChangeRequestDetail(
    String projectId,
    String crId, {
    int? logLimit,
    String? logBefore,
  }) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}',
        query: {
          if (logLimit != null) 'logLimit': '$logLimit',
          if (logBefore != null && logBefore.isNotEmpty) 'logBefore': logBefore,
        },
      ),
      'getChangeRequestDetail',
    );
    return StudioChangeRequestDetailInfo.fromJson(json);
  }

  Future<int?> updateProjectRetention(
    String projectId, {
    int? retentionDaysInfo,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/retention',
        body: {'retentionDaysInfo': retentionDaysInfo},
      ),
      'updateProjectRetention',
    );
    return (json['retentionDaysInfo'] as num?)?.toInt();
  }

  Future<List<StudioHistorySearchHitInfo>> searchHistory(
    String projectId,
    String query, {
    String? status,
    String? crId,
    int? limit,
  }) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/history/search',
        query: {
          'q': query,
          if (status != null && status.isNotEmpty && status != 'all')
            'status': status,
          if (crId != null && crId.isNotEmpty) 'crId': crId,
          if (limit != null) 'limit': '$limit',
        },
      ),
      'searchHistory',
    );
    return (json['hits'] as List<dynamic>? ?? const [])
        .whereType<Map>()
        .map(
          (e) => StudioHistorySearchHitInfo.fromJson(
            Map<String, dynamic>.from(e),
          ),
        )
        .toList(growable: false);
  }

  Future<StudioHistoryDocumentInfo> getHistoryDocument(
    String projectId,
    String issueKey,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/history/${Uri.encodeComponent(issueKey)}',
      ),
      'getHistoryDocument',
    );
    return StudioHistoryDocumentInfo.fromJson(json);
  }

  Future<StudioChangeRequestInfo> createChangeRequestFromReview(
    String projectId,
    String reviewId, {
    String? milestoneId,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/from-review/${Uri.encodeComponent(reviewId)}',
        body: {'milestoneId': ?milestoneId},
      ),
      'createChangeRequestFromReview',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<StudioChangeRequestInfo> updateChangeRequest(
    String projectId,
    String crId, {
    String? milestoneId,
    String? repoAlias,
    String? title,
    String? brief,
    List<String>? acceptanceCriteria,
    List<String>? dependsOn,
    List<String>? ownedPaths,
    String? status,
    String? priority,
    String? assignee,
    String? columnId,
    String? executionMode,
  }) async {
    final json = _expectMap(
      await _request(
        'PATCH',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}',
        body: {
          'milestoneId': ?milestoneId,
          'repoAlias': ?repoAlias,
          'title': ?title,
          'brief': ?brief,
          'acceptanceCriteria': ?acceptanceCriteria,
          'dependsOn': ?dependsOn,
          'ownedPaths': ?ownedPaths,
          'status': ?status,
          'priority': ?priority,
          'assignee': ?assignee,
          'columnId': ?columnId,
          'executionMode': ?executionMode,
        },
      ),
      'updateChangeRequest',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<List<StudioChangeRequestInfo>> reorderChangeRequests(
    String projectId,
    List<String> orderedIds,
  ) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/reorder',
        body: {'orderedIds': orderedIds},
      ),
      'reorderChangeRequests',
    );
    final raw = json['changeRequests'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map>()
        .map(
          (e) => StudioChangeRequestInfo.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<StudioChangeRequestInfo> stopChangeRequest(
    String projectId,
    String crId,
  ) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/stop',
        body: const <String, dynamic>{},
      ),
      'stopChangeRequest',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<StudioChangeRequestInfo> continueChangeRequest(
    String projectId,
    String crId, {
    String? prompt,
    String? schedule,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/continue',
        body: {'prompt': ?prompt, 'schedule': ?schedule},
      ),
      'continueChangeRequest',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<int> steerChangeRequest(
    String projectId,
    String crId, {
    required String prompt,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/steer',
        body: {'prompt': prompt},
      ),
      'steerChangeRequest',
    );
    return (json['steered'] as num?)?.toInt() ?? 0;
  }

  Future<StudioChangeRequestInfo> revertChangeRequest(
    String projectId,
    String crId, {
    bool force = false,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/revert',
        body: {'force': force},
      ),
      'revertChangeRequest',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<StudioCrSubtaskInfo> createChangeRequestSubtask(
    String projectId,
    String crId, {
    required String title,
    String? roleId,
    String? promptText,
    String? status,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/subtasks',
        body: {
          'title': title,
          'roleId': ?roleId,
          'promptText': ?promptText,
          'status': ?status,
        },
      ),
      'createChangeRequestSubtask',
    );
    final rawSubtask = json['subtask'];
    if (rawSubtask is Map) {
      return StudioCrSubtaskInfo.fromJson(
        Map<String, dynamic>.from(rawSubtask),
      );
    }
    return StudioCrSubtaskInfo.fromJson(json);
  }

  Future<StudioCrSubtaskInfo> updateChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId, {
    String? title,
    String? roleId,
    String? promptText,
    String? status,
    int? sortOrder,
  }) async {
    final json = _expectMap(
      await _request(
        'PATCH',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/subtasks/${Uri.encodeComponent(subtaskId)}',
        body: {
          'title': ?title,
          'roleId': ?roleId,
          'promptText': ?promptText,
          'status': ?status,
          'sortOrder': ?sortOrder,
        },
      ),
      'updateChangeRequestSubtask',
    );
    final rawSubtask = json['subtask'];
    if (rawSubtask is Map) {
      return StudioCrSubtaskInfo.fromJson(
        Map<String, dynamic>.from(rawSubtask),
      );
    }
    return StudioCrSubtaskInfo.fromJson(json);
  }

  Future<void> deleteChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId,
  ) async {
    await _request(
      'DELETE',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/subtasks/${Uri.encodeComponent(subtaskId)}',
    );
  }

  Future<StudioCrSubtaskInfo> moveChangeRequestSubtask(
    String projectId,
    String subtaskId, {
    required String targetChangeRequestId,
    required int targetIndex,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/subtasks/${Uri.encodeComponent(subtaskId)}/move',
        body: {
          'targetChangeRequestId': targetChangeRequestId,
          'targetIndex': targetIndex,
        },
      ),
      'moveChangeRequestSubtask',
    );
    return StudioCrSubtaskInfo.fromJson(json);
  }

  Future<StudioCrSubtaskInfo> retryChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId, {
    String? prompt,
    bool freshSession = false,
  }) async {
    final trimmed = prompt?.trim();
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/subtasks/${Uri.encodeComponent(subtaskId)}/retry',
        body: {
          if (trimmed != null && trimmed.isNotEmpty) 'prompt': trimmed,
          'freshSession': freshSession,
        },
      ),
      'retryChangeRequestSubtask',
    );
    final rawSubtask = json['subtask'];
    if (rawSubtask is Map<String, dynamic>) {
      return StudioCrSubtaskInfo.fromJson(rawSubtask);
    }
    return StudioCrSubtaskInfo.fromJson(json);
  }

  Future<StudioCrSubtaskInfo> startChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId, {
    String? prompt,
  }) async {
    final trimmed = prompt?.trim();
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/subtasks/${Uri.encodeComponent(subtaskId)}/start',
        body: {if (trimmed != null && trimmed.isNotEmpty) 'prompt': trimmed},
      ),
      'startChangeRequestSubtask',
    );
    final rawSubtask = json['subtask'];
    if (rawSubtask is Map<String, dynamic>) {
      return StudioCrSubtaskInfo.fromJson(rawSubtask);
    }
    return StudioCrSubtaskInfo.fromJson(json);
  }

  Future<StudioCrSubtaskInfo> stopChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId, {
    bool pause = false,
  }) async {
    final action = pause ? 'pause' : 'stop';
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/subtasks/${Uri.encodeComponent(subtaskId)}/$action',
        body: const <String, dynamic>{},
      ),
      'stopChangeRequestSubtask',
    );
    final rawSubtask = json['subtask'];
    if (rawSubtask is Map<String, dynamic>) {
      return StudioCrSubtaskInfo.fromJson(rawSubtask);
    }
    return StudioCrSubtaskInfo.fromJson(json);
  }

  Future<StudioCrSubtaskInfo> resumeChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId, {
    String? prompt,
    bool freshSession = false,
  }) async {
    final trimmed = prompt?.trim();
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/subtasks/${Uri.encodeComponent(subtaskId)}/resume',
        body: {
          if (trimmed != null && trimmed.isNotEmpty) 'prompt': trimmed,
          'freshSession': freshSession,
        },
      ),
      'resumeChangeRequestSubtask',
    );
    final rawSubtask = json['subtask'];
    if (rawSubtask is Map<String, dynamic>) {
      return StudioCrSubtaskInfo.fromJson(rawSubtask);
    }
    return StudioCrSubtaskInfo.fromJson(json);
  }

  Future<StudioCrSubtaskInfo> resetChangeRequestSubtask(
    String projectId,
    String crId,
    String subtaskId,
  ) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/subtasks/${Uri.encodeComponent(subtaskId)}/reset',
        body: const <String, dynamic>{},
      ),
      'resetChangeRequestSubtask',
    );
    final rawSubtask = json['subtask'];
    if (rawSubtask is Map<String, dynamic>) {
      return StudioCrSubtaskInfo.fromJson(rawSubtask);
    }
    return StudioCrSubtaskInfo.fromJson(json);
  }

  Future<StudioChangeRequestInfo> executeChangeRequest(
    String projectId,
    String crId, {
    String? executionMode,
    String? schedule,
    String? advisorRole,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/execute',
        body: {
          'executionMode': ?executionMode,
          'schedule': ?schedule,
          'advisorRole': ?advisorRole,
        },
      ),
      'executeChangeRequest',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<
    ({
      List<StudioChangeRequestInfo> started,
      List<StudioChangeRequestInfo> queued,
      List<String> skipped,
    })
  >
  scheduleBulkChangeRequests(
    String projectId, {
    String schedule = 'auto',
    List<String>? crIds,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/schedule-bulk',
        body: {
          'schedule': schedule,
          if (crIds != null && crIds.isNotEmpty) 'crIds': crIds,
        },
      ),
      'scheduleBulkChangeRequests',
    );
    final started = (json['started'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .map(StudioChangeRequestInfo.fromJson)
        .toList(growable: false);
    final queued = (json['queued'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .map(StudioChangeRequestInfo.fromJson)
        .toList(growable: false);
    final skipped = (json['skipped'] as List<dynamic>? ?? const [])
        .map((e) => e.toString())
        .toList(growable: false);
    return (started: started, queued: queued, skipped: skipped);
  }

  Future<
    ({
      List<StudioChangeRequestInfo> started,
      List<StudioChangeRequestInfo> queued,
      List<String> skipped,
    })
  >
  orchestrateTodoChangeRequests(String projectId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/orchestrate-todo',
        body: const {},
      ),
      'orchestrateTodoChangeRequests',
    );
    final started = (json['started'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .map(StudioChangeRequestInfo.fromJson)
        .toList(growable: false);
    final queued = (json['queued'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .map(StudioChangeRequestInfo.fromJson)
        .toList(growable: false);
    final skipped = (json['skipped'] as List<dynamic>? ?? const [])
        .map((e) => e.toString())
        .toList(growable: false);
    return (started: started, queued: queued, skipped: skipped);
  }

  Future<StudioCrDiffInfo> diffChangeRequest(
    String projectId,
    String crId, {
    bool includePatch = true,
  }) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/diff?includePatch=$includePatch',
      ),
      'diffChangeRequest',
    );
    return StudioCrDiffInfo.fromJson(json);
  }

  Future<StudioChangeRequestInfo> applyChangeRequest(
    String projectId,
    String crId, {
    bool commit = false,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/apply',
        body: {'commit': commit},
      ),
      'applyChangeRequest',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<StudioChangeRequestInfo> triggerChangeRequestReview(
    String projectId,
    String crId,
  ) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/review',
        body: const <String, dynamic>{},
      ),
      'triggerChangeRequestReview',
    );
    final crJson = json['changeRequest'];
    return StudioChangeRequestInfo.fromJson(
      crJson is Map ? Map<String, dynamic>.from(crJson) : json,
    );
  }

  Future<StudioChangeRequestInfo> addRequirementBlocker(
    String projectId,
    String crId, {
    required String kind,
    required String title,
    String detail = '',
    String? suggestedAction,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/blockers',
        body: {
          'kind': kind,
          'title': title,
          'detail': detail,
          if (suggestedAction != null && suggestedAction.trim().isNotEmpty)
            'suggestedAction': suggestedAction.trim(),
        },
      ),
      'addRequirementBlocker',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<StudioChangeRequestInfo> resolveRequirementBlocker(
    String projectId,
    String crId,
    String blockerId, {
    String? resolutionNote,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/blockers/${Uri.encodeComponent(blockerId)}/resolve',
        body: {
          if (resolutionNote != null && resolutionNote.trim().isNotEmpty)
            'resolutionNote': resolutionNote.trim(),
        },
      ),
      'resolveRequirementBlocker',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<StudioAutomationPolicyInfo> getProjectAutomationPolicy(
    String projectId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/automation',
      ),
      'getProjectAutomationPolicy',
    );
    return StudioAutomationPolicyInfo.fromJson(json);
  }

  Future<StudioAutomationPolicyInfo> updateProjectAutomationPolicy(
    String projectId, {
    required String mode,
    required bool autoCommit,
    required int maxReviewRounds,
    required String reviewerRole,
    List<String> verifyCommands = const [],
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/automation',
        body: {
          'mode': mode,
          'autoCommit': autoCommit,
          'maxReviewRounds': maxReviewRounds,
          'reviewerRole': reviewerRole,
          'verifyCommands': verifyCommands,
        },
      ),
      'updateProjectAutomationPolicy',
    );
    return StudioAutomationPolicyInfo.fromJson(json);
  }

  Future<StudioGitCommitInfo> commitProjectGitChanges(
    String projectId, {
    required String message,
    List<String>? paths,
    String? repo,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/changes/commit',
        body: {
          'message': message,
          'paths': ?paths,
          if (repo != null && repo.trim().isNotEmpty) 'repo': repo.trim(),
        },
      ),
      'commitProjectGitChanges',
    );
    return StudioGitCommitInfo.fromJson(json);
  }

  Future<StudioChangeRequestInfo> requestChangesOnCr(
    String projectId,
    String crId, {
    required String feedback,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}/request-changes',
        body: {'feedback': feedback},
      ),
      'requestChangesOnCr',
    );
    return StudioChangeRequestInfo.fromJson(json);
  }

  Future<void> deleteChangeRequest(String projectId, String crId) async {
    await _request(
      'DELETE',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/change-requests/${Uri.encodeComponent(crId)}',
    );
  }

  Future<StudioGitChangesInfo> listGitChanges(
    String projectId, {
    String? repo,
  }) async {
    final qs = (repo != null && repo.trim().isNotEmpty)
        ? '?repo=${Uri.encodeQueryComponent(repo.trim())}'
        : '';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/changes$qs',
      ),
      'listGitChanges',
    );
    return StudioGitChangesInfo.fromJson(json);
  }

  Future<StudioGitFileDiffInfo> getGitFileDiff(
    String projectId, {
    required String path,
    String status = 'M',
    String? repo,
  }) async {
    final query = <String, String>{
      'path': path,
      'status': status,
      if (repo != null && repo.trim().isNotEmpty) 'repo': repo.trim(),
    };
    final qs = Uri(queryParameters: query).query;
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/changes/diff?$qs',
      ),
      'getGitFileDiff',
    );
    return StudioGitFileDiffInfo.fromJson(json);
  }

  Future<void> stageGitFile(
    String projectId, {
    required String path,
    required bool staged,
    String? repo,
  }) async {
    final qs = (repo != null && repo.trim().isNotEmpty)
        ? '?repo=${Uri.encodeQueryComponent(repo.trim())}'
        : '';
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/changes/stage$qs',
      body: {'path': path, 'staged': staged},
    );
  }

  Future<List<String>> getPlaytestLogs(String projectId, String runId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/playtest/${Uri.encodeComponent(runId)}/logs',
      ),
      'getPlaytestLogs',
    );
    return (json['lines'] as List<dynamic>? ?? const [])
        .map((e) => e.toString())
        .toList(growable: false);
  }

  Future<void> stopPlaytest(String projectId, String runId) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/playtest/stop',
      body: {'runId': runId},
    );
  }

  Future<List<StudioWorkerInfo>> listWorkers(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/workers',
      ),
      'listWorkers',
    );
    final list = json['workers'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) => StudioWorkerInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<StudioWorkerInfo> updateWorker(
    String projectId,
    String roleId, {
    String? provider,
    String? model,
    String? effort,
    String? acpPreset,
    required List<String> mcpServers,
    required String toolProfile,
    required String approvalMode,
    double? maxCostUsd,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/workers/${Uri.encodeComponent(roleId)}',
        body: {
          'provider': ?provider,
          'model': ?model,
          'effort': ?effort,
          'acpPreset': ?acpPreset,
          'mcpServers': mcpServers,
          'toolProfile': toolProfile,
          'approvalMode': approvalMode,
          'maxCostUsd': ?maxCostUsd,
        },
      ),
      'updateWorker',
    );
    return StudioWorkerInfo.fromJson(json);
  }

  Future<StudioJobInfo> dispatchWorker(
    String projectId,
    String roleId, {
    required String jobKind,
    required String promptText,
    String? mcpServer,
    String? mcpTool,
    String? seed,
    String? sourceRelPath,
    String? outputRelPath,
    double? estimatedCostUsd,
    bool approvedByOperator = false,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/workers/${Uri.encodeComponent(roleId)}/dispatch',
        body: {
          'jobKind': jobKind,
          'promptText': promptText,
          'mcpServer': ?mcpServer,
          'mcpTool': ?mcpTool,
          'seed': ?seed,
          'sourceRelPath': ?sourceRelPath,
          'outputRelPath': ?outputRelPath,
          'estimatedCostUsd': ?estimatedCostUsd,
          'approvedByOperator': approvedByOperator,
        },
      ),
      'dispatchWorker',
    );
    return StudioJobInfo.fromJson(json);
  }

  Future<List<StudioJobInfo>> listJobs(
    String projectId, {
    int limit = 100,
  }) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/jobs?limit=$limit',
      ),
      'listJobs',
    );
    final list = json['jobs'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map((item) => StudioJobInfo.fromJson(Map<String, dynamic>.from(item)))
        .toList(growable: false);
  }

  Future<StudioJobInfo> cancelJob(String projectId, String jobId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/jobs/${Uri.encodeComponent(jobId)}/cancel',
        body: const <String, dynamic>{},
      ),
      'cancelJob',
    );
    return StudioJobInfo.fromJson(json);
  }

  Future<List<StudioMcpPresetInfo>> fetchMcpCatalog({
    String? projectId,
    String? scope,
  }) async {
    final params = <String>[
      if (scope != null && scope.isNotEmpty)
        'scope=${Uri.encodeComponent(scope)}',
      if (projectId != null && projectId.isNotEmpty)
        'projectId=${Uri.encodeComponent(projectId)}',
    ];
    final suffix = params.isEmpty ? '' : '?${params.join('&')}';
    final json = _expectMap(
      await _request('GET', '/api/studio/mcp/catalog$suffix'),
      'fetchMcpCatalog',
    );
    final list = json['presets'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) =>
              StudioMcpPresetInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<void> updateMcpConfig(
    String server, {
    String? projectId,
    required bool enabled,
    required String transport,
    String? command,
    List<String> args = const [],
    String? url,
    Map<String, String> env = const {},
  }) async {
    await _request(
      'PUT',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/config',
      body: {
        'projectId': ?projectId,
        'enabled': enabled,
        'transport': transport,
        'command': ?command,
        'args': args,
        'url': ?url,
        'env': env,
      },
    );
  }

  Future<void> deleteMcpConfig(String server, {String? projectId}) async {
    final suffix = projectId == null || projectId.isEmpty
        ? ''
        : '?projectId=${Uri.encodeComponent(projectId)}';
    await _request(
      'DELETE',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/config$suffix',
    );
  }

  Future<void> storeMcpCredentials(
    String server, {
    String? projectId,
    String? bearerToken,
    Map<String, String> env = const {},
  }) async {
    await _request(
      'POST',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/credentials',
      body: {'projectId': ?projectId, 'bearerToken': ?bearerToken, 'env': env},
    );
  }

  Future<void> clearMcpCredentials(String server, {String? projectId}) async {
    final suffix = projectId == null || projectId.isEmpty
        ? ''
        : '?projectId=${Uri.encodeComponent(projectId)}';
    await _request(
      'DELETE',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/credentials$suffix',
    );
  }

  Future<void> testMcpServer(String server, {String? projectId}) async {
    await _request(
      'POST',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/test',
      body: {'projectId': ?projectId},
    );
  }

  Future<void> reconnectMcpServer(String server, {String? projectId}) async {
    await _request(
      'POST',
      '/api/studio/mcp/${Uri.encodeComponent(server)}/reconnect',
      body: {'projectId': ?projectId},
    );
  }

  Future<void> trustProjectMcp(String projectId) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/mcp/trust',
      body: const <String, dynamic>{},
    );
  }

  Future<void> revokeProjectMcp(String projectId) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/mcp/revoke',
      body: const <String, dynamic>{},
    );
  }

  Future<StudioIndexSummaryInfo> reindexProject(String projectId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reindex',
        body: const <String, dynamic>{},
      ),
      'reindexProject',
    );
    return StudioIndexSummaryInfo.fromJson(json);
  }

  Future<List<StudioAssetInfo>> listAssets(
    String projectId, {
    String? kind,
  }) async {
    final suffix = kind == null || kind.isEmpty
        ? ''
        : '?kind=${Uri.encodeComponent(kind)}';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/assets$suffix',
      ),
      'listAssets',
    );
    final list = json['assets'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) => StudioAssetInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<StudioGraphData> getGraph(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/graph',
      ),
      'getGraph',
    );
    return StudioGraphData.fromJson(json);
  }

  Future<StudioDocumentData> getDocument(
    String projectId,
    String assetId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/assets/${Uri.encodeComponent(assetId)}/document',
      ),
      'getDocument',
    );
    return StudioDocumentData.fromJson(json);
  }

  Future<StudioDocumentData> updateDocument(
    String projectId,
    String assetId, {
    required String content,
    String? baseSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/assets/${Uri.encodeComponent(assetId)}/document',
        body: {'content': content, 'baseSha256': ?baseSha256},
      ),
      'updateDocument',
    );
    return StudioDocumentData.fromJson(json);
  }

  Future<PackAtlasResult> packAtlas(
    String projectId, {
    required String atlasName,
    required List<Map<String, dynamic>> sprites,
    int maxSize = 2048,
    bool powerOfTwo = true,
    int padding = 2,
    int extrude = 1,
    int maxAtlasPages = 4,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/atlas/pack',
        body: {
          'atlasName': atlasName,
          'sprites': sprites,
          'maxSize': maxSize,
          'powerOfTwo': powerOfTwo,
          'padding': padding,
          'extrude': extrude,
          'maxAtlasPages': maxAtlasPages,
        },
      ),
      'packAtlas',
    );
    return PackAtlasResult.fromJson(json);
  }

  Future<List<SpriteSliceRectInfo>> sliceSpritesheet(
    String projectId, {
    required int sheetWidth,
    required int sheetHeight,
    required int cellWidth,
    required int cellHeight,
    int margin = 0,
    int spacing = 0,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/sprites/slice',
        body: {
          'sheetWidth': sheetWidth,
          'sheetHeight': sheetHeight,
          'cellWidth': cellWidth,
          'cellHeight': cellHeight,
          'margin': margin,
          'spacing': spacing,
        },
      ),
      'sliceSpritesheet',
    );
    final list = json['rects'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) =>
              SpriteSliceRectInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<ArenaRunResult> runPromptArena(
    String projectId, {
    String? assetId,
    String? rawPromptYaml,
    Map<String, String> variables = const {},
    required List<Map<String, dynamic>> models,
    double? maxEvalCostUsd,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/dev/arena/run',
        body: {
          'assetId': ?assetId,
          'rawPromptYaml': ?rawPromptYaml,
          'variables': variables,
          'models': models,
          'maxEvalCostUsd': ?maxEvalCostUsd,
        },
      ),
      'runPromptArena',
    );
    return ArenaRunResult.fromJson(json);
  }

  Future<StudioEvalRunInfo> runEvalSuite(
    String projectId, {
    String? suiteAssetId,
    String? rawSuite,
    String? gitRef,
    required List<Map<String, dynamic>> models,
    double? maxEvalCostUsd,
    Map<String, String> mockOutputs = const {},
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/dev/evals/run',
        body: {
          'suiteAssetId': ?suiteAssetId,
          'rawSuite': ?rawSuite,
          'gitRef': ?gitRef,
          'models': models,
          'maxEvalCostUsd': ?maxEvalCostUsd,
          'mockOutputs': mockOutputs,
        },
      ),
      'runEvalSuite',
    );
    return StudioEvalRunInfo.fromJson(json);
  }

  Future<List<StudioEvalRunInfo>> listEvalRuns(
    String projectId, {
    int limit = 50,
  }) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/dev/evals?limit=$limit',
      ),
      'listEvalRuns',
    );
    final list = json['runs'] as List<dynamic>? ?? const [];
    return list
        .whereType<Map>()
        .map(
          (item) => StudioEvalRunInfo.fromJson(Map<String, dynamic>.from(item)),
        )
        .toList(growable: false);
  }

  Future<OtelTraceInfo> inspectOtelTrace(
    String projectId,
    String assetId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/dev/traces/${Uri.encodeComponent(assetId)}',
      ),
      'inspectOtelTrace',
    );
    return OtelTraceInfo.fromJson(json);
  }

  Future<A2aValidationInfo> validateA2aCard(
    String projectId, {
    String? assetId,
    String? rawCard,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/dev/a2a/validate',
        body: {'assetId': ?assetId, 'rawCard': ?rawCard},
      ),
      'validateA2aCard',
    );
    return A2aValidationInfo.fromJson(json);
  }

  Future<McpLabProbeInfo> probeMcpLab(
    String projectId, {
    String? assetId,
    String? server,
    int? tokenBudget,
    List<Map<String, dynamic>> tools = const [],
    String? appPayload,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/dev/mcp-lab/probe',
        body: {
          'assetId': ?assetId,
          'server': ?server,
          'tokenBudget': ?tokenBudget,
          'tools': tools,
          'appPayload': ?appPayload,
        },
      ),
      'probeMcpLab',
    );
    return McpLabProbeInfo.fromJson(json);
  }

  Future<AiSdkCodegenInfo> previewAiSdkCodegen(
    String projectId, {
    required String target,
    String? assetId,
    String? rawPromptYaml,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/dev/codegen/preview',
        body: {
          'target': target,
          'assetId': ?assetId,
          'rawPromptYaml': ?rawPromptYaml,
        },
      ),
      'previewAiSdkCodegen',
    );
    return AiSdkCodegenInfo.fromJson(json);
  }

  Future<String> exportDesignTokens(
    String projectId, {
    required String target,
    String? assetId,
    String? rawTokens,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/design/tokens/export',
        body: {'target': target, 'assetId': ?assetId, 'rawTokens': ?rawTokens},
      ),
      'exportDesignTokens',
    );
    return json['code']?.toString() ?? '';
  }

  Future<DesignAuditInfo> auditDesign(
    String projectId, {
    String wcagTarget = 'aa',
    String? designAssetId,
    String? rawDesign,
    String? tokensAssetId,
    String? rawTokens,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/design/audit',
        body: {
          'wcagTarget': wcagTarget,
          'designAssetId': ?designAssetId,
          'rawDesign': ?rawDesign,
          'tokensAssetId': ?tokensAssetId,
          'rawTokens': ?rawTokens,
        },
      ),
      'auditDesign',
    );
    return DesignAuditInfo.fromJson(json);
  }

  Future<String> exportDesignCode(
    String projectId, {
    required String target,
    String? designAssetId,
    String? rawDesign,
    String? tokensAssetId,
    String? rawTokens,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/design/export',
        body: {
          'target': target,
          'designAssetId': ?designAssetId,
          'rawDesign': ?rawDesign,
          'tokensAssetId': ?tokensAssetId,
          'rawTokens': ?rawTokens,
        },
      ),
      'exportDesignCode',
    );
    return json['code']?.toString() ?? '';
  }

  Future<ScreenLayoutInfo> layoutScreen(
    String projectId, {
    String? assetId,
    String? rawScreen,
    required double viewportWidth,
    required double viewportHeight,
    Map<String, String> mockVars = const {},
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/screen/layout',
        body: {
          'assetId': ?assetId,
          'rawScreen': ?rawScreen,
          'viewportWidth': viewportWidth,
          'viewportHeight': viewportHeight,
          'mockVars': mockVars,
        },
      ),
      'layoutScreen',
    );
    return ScreenLayoutInfo.fromJson(json);
  }

  Future<AudioWaveformInfo> getAudioWaveform(
    String projectId,
    String assetId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/audio/${Uri.encodeComponent(assetId)}/waveform',
      ),
      'getAudioWaveform',
    );
    return AudioWaveformInfo.fromJson(json);
  }

  Future<AudioBounceInfo> bounceAudioDaw(
    String projectId, {
    String? assetId,
    String? rawDaw,
    String? outputRelPath,
    bool exportStems = false,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/audio/bounce',
        body: {
          'assetId': ?assetId,
          'rawDaw': ?rawDaw,
          'outputRelPath': ?outputRelPath,
          if (exportStems) 'exportStems': true,
        },
      ),
      'bounceAudioDaw',
    );
    return AudioBounceInfo.fromJson(json);
  }

  Future<String> applyTranscriptCut(
    String projectId, {
    String? assetId,
    String? rawDaw,
    required String trackId,
    required String clipId,
    required int cutStartMs,
    required int cutEndMs,
    int crossfadeMs = 15,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/audio/transcript-cut',
        body: {
          'assetId': ?assetId,
          'rawDaw': ?rawDaw,
          'trackId': trackId,
          'clipId': clipId,
          'cutStartMs': cutStartMs,
          'cutEndMs': cutEndMs,
          'crossfadeMs': crossfadeMs,
        },
      ),
      'applyTranscriptCut',
    );
    return json['updatedDawJson']?.toString() ?? '';
  }

  Future<String> exportTimelineOtio(
    String projectId, {
    String? assetId,
    String? rawTimeline,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/timeline/otio',
        body: {'assetId': ?assetId, 'rawTimeline': ?rawTimeline},
      ),
      'exportTimelineOtio',
    );
    return json['otioJson']?.toString() ?? '';
  }

  Future<TimelineRenderPlanInfo> planTimelineRender(
    String projectId, {
    required String rawTimeline,
    String outputFormat = 'mp4',
    bool execute = false,
    String? outputRelPath,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/timeline/render',
        body: {
          'rawTimeline': rawTimeline,
          'outputFormat': outputFormat,
          if (execute) 'execute': true,
          'outputRelPath': ?outputRelPath,
        },
      ),
      'planTimelineRender',
    );
    return TimelineRenderPlanInfo.fromJson(json);
  }

  Future<String> convertSubtitles(
    String projectId, {
    required String rawSrt,
    required String format,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/subtitles/convert',
        body: {'rawSrt': rawSrt, 'format': format},
      ),
      'convertSubtitles',
    );
    return json['content']?.toString() ?? '';
  }

  Future<Map<String, dynamic>> inspectDomainAsset(
    String projectId, {
    required String endpoint,
    required String relPath,
    bool includeSvg = true,
  }) async {
    final normalized = endpoint.startsWith('/')
        ? endpoint.substring(1)
        : endpoint;
    return _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/$normalized',
        body: {'rel_path': relPath, 'include_svg': includeSvg},
      ),
      'inspectDomainAsset',
    );
  }

  Future<Map<String, dynamic>> inspectAecAsset(
    String projectId, {
    required String relPath,
    bool includeSvg = true,
  }) {
    return inspectDomainAsset(
      projectId,
      endpoint: 'aec/inspect',
      relPath: relPath,
      includeSvg: includeSvg,
    );
  }

  Future<MotionReframeInfo> reframeMotion(
    String projectId, {
    String? assetId,
    String? rawMotion,
    required String aspect,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/motion/reframe',
        body: {'assetId': ?assetId, 'rawMotion': ?rawMotion, 'aspect': aspect},
      ),
      'reframeMotion',
    );
    return MotionReframeInfo.fromJson(json);
  }

  Future<String> stepDotLottie(
    String projectId, {
    required String rawSm,
    required String currentState,
    required String event,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/motion/dotlottie-step',
        body: {'rawSm': rawSm, 'currentState': currentState, 'event': event},
      ),
      'stepDotLottie',
    );
    return json['nextState']?.toString() ?? currentState;
  }

  Future<int> captureTurntable(
    String projectId, {
    String? assetId,
    required String sceneId,
    String colorway = 'cobalt',
    int width = 256,
    int height = 256,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/snapshots/turntable',
        body: {
          'assetId': ?assetId,
          'sceneId': sceneId,
          'colorway': colorway,
          'width': width,
          'height': height,
        },
      ),
      'captureTurntable',
    );
    final list = json['snapshots'] as List<dynamic>? ?? const [];
    return list.length;
  }

  Future<String> simulatePhysics(
    String projectId, {
    required String rawPhysics,
    int ticks = 120,
    double dt = 1.0 / 60.0,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/physics/simulate-step',
        body: {'rawPhysics': rawPhysics, 'ticks': ticks, 'dt': dt},
      ),
      'simulatePhysics',
    );
    return jsonEncode(json);
  }

  Future<String> evaluateSpine(
    String projectId, {
    required String rawSpine,
    String? animation,
    double timeS = 0.0,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/spine/evaluate',
        body: {'rawSpine': rawSpine, 'animation': ?animation, 'timeS': timeS},
      ),
      'evaluateSpine',
    );
    return '${json['licenseNotice']} (bones: ${json['boneCount']}, ik: ${json['ikConstraintsEvaluated'] ?? 0}, path: ${json['pathConstraintsEvaluated']}, physics: ${json['physicsConstraintsEvaluated']})';
  }

  Future<Map<String, dynamic>> evaluateSpinePose(
    String projectId, {
    required String rawSpine,
    String? animation,
    double timeS = 0.0,
  }) async {
    return _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/spine/evaluate',
        body: {'rawSpine': rawSpine, 'animation': ?animation, 'timeS': timeS},
      ),
      'evaluateSpinePose',
    );
  }

  Future<int> applyGameCodegen(
    String projectId, {
    String? targetRuntime,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/codegen/apply',
        body: {'targetRuntime': ?targetRuntime},
      ),
      'applyGameCodegen',
    );
    final list = json['files'] as List<dynamic>? ?? const [];
    return list.length;
  }

  Future<String> startPlaytest(
    String projectId, {
    required String commandDisplay,
    required bool operatorConfirmed,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/playtest/start',
        body: {
          'commandDisplay': commandDisplay,
          'operatorConfirmed': operatorConfirmed,
        },
      ),
      'startPlaytest',
    );
    return json['id']?.toString() ?? '';
  }

  Future<Uri> buildPreviewLaunchUri(
    String projectId, {
    String? assetId,
    String? kind,
    String? sceneUrl,
  }) async {
    final previewPath =
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/preview';
    final query = <String, String>{
      if (assetId != null && assetId.isNotEmpty) 'asset': assetId,
      if (kind != null && kind.isNotEmpty) 'kind': kind,
      if (sceneUrl != null && sceneUrl.isNotEmpty) 'sceneUrl': sceneUrl,
    };
    final direct = target.resolve(previewPath, query.isEmpty ? null : query);
    if (!target.isLocal || target.authKind == ServerAuthKind.none) {
      return direct;
    }
    try {
      final json = await _transport.request('POST', '/api/auth/bootstrap');
      if (json is Map && json['token'] is String) {
        final next = query.isEmpty
            ? previewPath
            : '$previewPath?${Uri(queryParameters: query).query}';
        return target.resolve('/api/auth/bootstrap', {
          'token': json['token'] as String,
          'next': next,
        });
      }
    } catch (_) {}
    return direct;
  }

  Future<StudioLivePreviewStatus> getLivePreviewStatus(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/live-preview',
      ),
      'getLivePreviewStatus',
    );
    return StudioLivePreviewStatus.fromJson(json);
  }

  Future<StudioLivePreviewStatus> startLivePreview(
    String projectId, {
    String? dir,
    bool build = false,
    bool operatorConfirmed = false,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/live-preview/start',
        body: {
          if (dir != null && dir.isNotEmpty) 'dir': dir,
          if (build) 'build': true,
          if (operatorConfirmed) 'operatorConfirmed': true,
        },
        timeout: build ? const Duration(seconds: 310) : null,
      ),
      'startLivePreview',
    );
    return StudioLivePreviewStatus.fromJson(json);
  }

  Future<StudioLivePreviewStatus> stopLivePreview(String projectId) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/live-preview/stop',
        body: const <String, dynamic>{},
      ),
      'stopLivePreview',
    );
    return StudioLivePreviewStatus.fromJson(json);
  }

  Future<List<StudioToolchainStatusInfo>> fetchHostToolchains() async {
    final json = _expectMap(
      await _request('GET', '/api/studio/toolchains'),
      'fetchHostToolchains',
    );
    final list = json['toolchains'];
    if (list is! List) return const [];
    return list
        .whereType<Map>()
        .map(
          (e) => StudioToolchainStatusInfo.fromJson(
            Map<String, dynamic>.from(e),
          ),
        )
        .toList(growable: false);
  }

  Future<StudioEnvironmentReportInfo> inspectEnvironment(
    String projectId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/environment',
      ),
      'inspectEnvironment',
    );
    return StudioEnvironmentReportInfo.fromJson(json);
  }

  Future<StudioServiceRunsInfo> listServiceRuns(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/services',
      ),
      'listServiceRuns',
    );
    return StudioServiceRunsInfo.fromJson(json);
  }

  Future<StudioServiceRunsInfo> startServiceStack(
    String projectId, {
    required List<StudioDetectedServiceInfo> services,
    required bool operatorConfirmed,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/services/start',
        body: {
          'operatorConfirmed': operatorConfirmed,
          'services': [
            for (final s in services)
              {
                'id': s.id,
                'label': s.label,
                'command': s.command,
                'cwdRel': s.cwdRel,
              },
          ],
        },
      ),
      'startServiceStack',
    );
    return StudioServiceRunsInfo.fromJson(json);
  }

  Future<void> stopService(String projectId, String runId) async {
    await _request(
      'POST',
      '/api/studio/projects/${Uri.encodeComponent(projectId)}/services/stop',
      body: {'runId': runId},
    );
  }

  Future<List<StudioProjectRepoInfo>> listProjectRepos(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/repos',
      ),
      'listProjectRepos',
    );
    final raw = json['repos'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map>()
        .map(
          (e) => StudioProjectRepoInfo.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
  }

  Future<StudioRepoGraphInfo> fetchProjectRepoGraph(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/repos/graph',
      ),
      'fetchProjectRepoGraph',
    );
    return StudioRepoGraphInfo.fromJson(json);
  }

  Future<StudioProjectRepoInfo> bindProjectRepo(
    String projectId, {
    required String alias,
    required String rootPath,
    required String accessMode,
    String? issueKeyPrefix,
    String? role,
    List<String> dependsOn = const [],
    List<String> verifyCommands = const [],
    bool saveToManifest = true,
  }) async {
    final json = _expectMap(
      await _request(
        'PUT',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/repos/${Uri.encodeComponent(alias)}',
        body: {
          'rootPath': rootPath,
          'accessMode': accessMode,
          if (issueKeyPrefix != null && issueKeyPrefix.trim().isNotEmpty)
            'issueKeyPrefix': issueKeyPrefix.trim(),
          if (role != null && role.trim().isNotEmpty) 'role': role.trim(),
          'dependsOn': dependsOn,
          'verifyCommands': verifyCommands,
          'saveToManifest': saveToManifest,
        },
      ),
      'bindProjectRepo',
    );
    return StudioProjectRepoInfo.fromJson(json);
  }

  Future<bool> unbindProjectRepo(
    String projectId,
    String alias, {
    bool removeFromManifest = false,
  }) async {
    final query = removeFromManifest ? '?removeFromManifest=true' : '';
    final json = _expectMap(
      await _request(
        'DELETE',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/repos/${Uri.encodeComponent(alias)}$query',
      ),
      'unbindProjectRepo',
    );
    return json['deleted'] as bool? ?? false;
  }

  Future<List<StudioProjectLinkInfo>> listProjectLinks(String projectId) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/links',
      ),
      'listProjectLinks',
    );
    final raw = json['links'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map<String, dynamic>>()
        .map(StudioProjectLinkInfo.fromJson)
        .toList(growable: false);
  }

  Future<StudioProjectLinkInfo> createProjectLink(
    String projectId, {
    required String linkedProjectId,
    required String alias,
    required List<String> allowedRoots,
    String? pinnedSha256,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/links',
        body: {
          'linkedProjectId': linkedProjectId,
          'alias': alias,
          'allowedRoots': allowedRoots,
          if (pinnedSha256 != null && pinnedSha256.isNotEmpty)
            'pinnedSha256': pinnedSha256,
        },
      ),
      'createProjectLink',
    );
    return StudioProjectLinkInfo.fromJson(json);
  }

  Future<bool> deleteProjectLink(String projectId, String alias) async {
    final json = _expectMap(
      await _request(
        'DELETE',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/links/${Uri.encodeComponent(alias)}',
      ),
      'deleteProjectLink',
    );
    return json['deleted'] == true;
  }

  Future<List<StudioReviewInfo>> listReviews(
    String projectId, {
    String? status,
  }) async {
    final suffix = (status != null && status.isNotEmpty)
        ? '?status=${Uri.encodeQueryComponent(status)}'
        : '';
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews$suffix',
      ),
      'listReviews',
    );
    final raw = json['reviews'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map<String, dynamic>>()
        .map(StudioReviewInfo.fromJson)
        .toList(growable: false);
  }

  Future<StudioReviewInfo> createReview(
    String projectId, {
    required String assetId,
    String? snapshotId,
    required String title,
    required String severity,
    required String anchorKind,
    String anchorJson = '{}',
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews',
        body: {
          'assetId': assetId,
          'snapshotId': ?snapshotId,
          'title': title,
          'severity': severity,
          'anchorKind': anchorKind,
          'anchorJson': anchorJson,
        },
      ),
      'createReview',
    );
    return StudioReviewInfo.fromJson(json);
  }

  Future<StudioReviewInfo> updateReviewStatus(
    String projectId,
    String reviewId, {
    required String status,
  }) async {
    final json = _expectMap(
      await _request(
        'PATCH',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews/${Uri.encodeComponent(reviewId)}',
        body: {'status': status},
      ),
      'updateReviewStatus',
    );
    return StudioReviewInfo.fromJson(json);
  }

  Future<List<StudioReviewCommentInfo>> listReviewComments(
    String projectId,
    String reviewId,
  ) async {
    final json = _expectMap(
      await _request(
        'GET',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews/${Uri.encodeComponent(reviewId)}/comments',
      ),
      'listReviewComments',
    );
    final raw = json['comments'] as List<dynamic>? ?? const [];
    return raw
        .whereType<Map<String, dynamic>>()
        .map(StudioReviewCommentInfo.fromJson)
        .toList(growable: false);
  }

  Future<StudioReviewCommentInfo> addReviewComment(
    String projectId,
    String reviewId, {
    required String authorKind,
    required String body,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/reviews/${Uri.encodeComponent(reviewId)}/comments',
        body: {'authorKind': authorKind, 'body': body},
      ),
      'addReviewComment',
    );
    return StudioReviewCommentInfo.fromJson(json);
  }

  Future<SnapshotDiffInfo> diffSnapshots(
    String projectId, {
    required int width,
    required int height,
    required String baselineRgbaHex,
    required String candidateRgbaHex,
    int threshold = 8,
  }) async {
    final json = _expectMap(
      await _request(
        'POST',
        '/api/studio/projects/${Uri.encodeComponent(projectId)}/snapshots/diff',
        body: {
          'width': width,
          'height': height,
          'baselineRgbaHex': baselineRgbaHex,
          'candidateRgbaHex': candidateRgbaHex,
          'threshold': threshold,
        },
      ),
      'diffSnapshots',
    );
    return SnapshotDiffInfo.fromJson(json);
  }
}

class StudioProjectRepoInfo {
  const StudioProjectRepoInfo({
    required this.alias,
    this.issueKeyPrefix,
    this.role,
    this.dependsOn = const [],
    this.verifyCommands = const [],
    this.defaultAccess = 'read_only',
    this.bound = false,
    this.declaredInManifest = false,
    this.rootPath,
    this.accessMode = 'none',
    this.existsOnDisk = false,
    this.isGitRepo = false,
    this.defaultBranch,
    this.hasAgentsMd = false,
  });

  final String alias;
  final String? issueKeyPrefix;
  final String? role;
  final List<String> dependsOn;
  final List<String> verifyCommands;
  final String defaultAccess;
  final bool bound;
  final bool declaredInManifest;
  final String? rootPath;
  final String accessMode;
  final bool existsOnDisk;
  final bool isGitRepo;
  final String? defaultBranch;
  final bool hasAgentsMd;

  bool get isReadOnly => accessMode == 'read_only';
  bool get isReadWrite => accessMode == 'read_write';

  factory StudioProjectRepoInfo.fromJson(Map<String, dynamic> json) {
    return StudioProjectRepoInfo(
      alias: json['alias']?.toString() ?? '',
      issueKeyPrefix: json['issueKeyPrefix']?.toString(),
      role: json['role']?.toString(),
      dependsOn: (json['dependsOn'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      verifyCommands: (json['verifyCommands'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      defaultAccess: json['defaultAccess']?.toString() ?? 'read_only',
      bound: json['bound'] as bool? ?? false,
      declaredInManifest: json['declaredInManifest'] as bool? ?? false,
      rootPath: json['rootPath']?.toString(),
      accessMode: json['accessMode']?.toString() ?? 'none',
      existsOnDisk: json['existsOnDisk'] as bool? ?? false,
      isGitRepo: json['isGitRepo'] as bool? ?? false,
      defaultBranch: json['defaultBranch']?.toString(),
      hasAgentsMd: json['hasAgentsMd'] as bool? ?? false,
    );
  }
}

class StudioRepoTicketCountsInfo {
  const StudioRepoTicketCountsInfo({
    this.planned = 0,
    this.blocked = 0,
    this.queued = 0,
    this.inProgress = 0,
    this.inReview = 0,
    this.applied = 0,
    this.total = 0,
  });

  final int planned;
  final int blocked;
  final int queued;
  final int inProgress;
  final int inReview;
  final int applied;
  final int total;

  factory StudioRepoTicketCountsInfo.fromJson(Map<String, dynamic> json) {
    return StudioRepoTicketCountsInfo(
      planned: (json['planned'] as num?)?.toInt() ?? 0,
      blocked: (json['blocked'] as num?)?.toInt() ?? 0,
      queued: (json['queued'] as num?)?.toInt() ?? 0,
      inProgress: (json['inProgress'] as num?)?.toInt() ?? 0,
      inReview: (json['inReview'] as num?)?.toInt() ?? 0,
      applied: (json['applied'] as num?)?.toInt() ?? 0,
      total: (json['total'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioRepoGraphNodeInfo {
  const StudioRepoGraphNodeInfo({
    required this.alias,
    this.isPrimary = false,
    this.issueKeyPrefix,
    this.role,
    this.bound = false,
    this.accessMode = 'none',
    this.existsOnDisk = false,
    this.isGitRepo = false,
    this.hasAgentsMd = false,
    this.dependsOn = const [],
    this.ticketCounts = const StudioRepoTicketCountsInfo(),
  });

  final String alias;
  final bool isPrimary;
  final String? issueKeyPrefix;
  final String? role;
  final bool bound;
  final String accessMode;
  final bool existsOnDisk;
  final bool isGitRepo;
  final bool hasAgentsMd;
  final List<String> dependsOn;
  final StudioRepoTicketCountsInfo ticketCounts;

  factory StudioRepoGraphNodeInfo.fromJson(Map<String, dynamic> json) {
    return StudioRepoGraphNodeInfo(
      alias: json['alias']?.toString() ?? '',
      isPrimary: json['isPrimary'] as bool? ?? false,
      issueKeyPrefix: json['issueKeyPrefix']?.toString(),
      role: json['role']?.toString(),
      bound: json['bound'] as bool? ?? false,
      accessMode: json['accessMode']?.toString() ?? 'none',
      existsOnDisk: json['existsOnDisk'] as bool? ?? false,
      isGitRepo: json['isGitRepo'] as bool? ?? false,
      hasAgentsMd: json['hasAgentsMd'] as bool? ?? false,
      dependsOn: (json['dependsOn'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      ticketCounts: json['ticketCounts'] is Map
          ? StudioRepoTicketCountsInfo.fromJson(
              Map<String, dynamic>.from(json['ticketCounts'] as Map),
            )
          : const StudioRepoTicketCountsInfo(),
    );
  }
}

class StudioRepoGraphEdgeInfo {
  const StudioRepoGraphEdgeInfo({
    required this.fromAlias,
    required this.toAlias,
  });

  final String fromAlias;
  final String toAlias;

  factory StudioRepoGraphEdgeInfo.fromJson(Map<String, dynamic> json) {
    return StudioRepoGraphEdgeInfo(
      fromAlias: json['fromAlias']?.toString() ?? '',
      toAlias: json['toAlias']?.toString() ?? '',
    );
  }
}

class StudioCrossRepoTicketLinkInfo {
  const StudioCrossRepoTicketLinkInfo({
    required this.fromCrId,
    required this.fromIssueKey,
    required this.fromRepo,
    required this.fromStatus,
    required this.toCrId,
    required this.toIssueKey,
    required this.toRepo,
    required this.toStatus,
    required this.satisfied,
  });

  final String fromCrId;
  final String fromIssueKey;
  final String fromRepo;
  final String fromStatus;
  final String toCrId;
  final String toIssueKey;
  final String toRepo;
  final String toStatus;
  final bool satisfied;

  factory StudioCrossRepoTicketLinkInfo.fromJson(Map<String, dynamic> json) {
    return StudioCrossRepoTicketLinkInfo(
      fromCrId: json['fromCrId']?.toString() ?? '',
      fromIssueKey: json['fromIssueKey']?.toString() ?? '',
      fromRepo: json['fromRepo']?.toString() ?? '',
      fromStatus: json['fromStatus']?.toString() ?? '',
      toCrId: json['toCrId']?.toString() ?? '',
      toIssueKey: json['toIssueKey']?.toString() ?? '',
      toRepo: json['toRepo']?.toString() ?? '',
      toStatus: json['toStatus']?.toString() ?? '',
      satisfied: json['satisfied'] as bool? ?? false,
    );
  }
}

class StudioRepoImpactWarningInfo {
  const StudioRepoImpactWarningInfo({
    required this.upstreamRepo,
    required this.upstreamCrId,
    required this.upstreamIssueKey,
    required this.upstreamStatus,
    this.affectedRepos = const [],
    this.affectedTicketKeys = const [],
    required this.message,
  });

  final String upstreamRepo;
  final String upstreamCrId;
  final String upstreamIssueKey;
  final String upstreamStatus;
  final List<String> affectedRepos;
  final List<String> affectedTicketKeys;
  final String message;

  factory StudioRepoImpactWarningInfo.fromJson(Map<String, dynamic> json) {
    return StudioRepoImpactWarningInfo(
      upstreamRepo: json['upstreamRepo']?.toString() ?? '',
      upstreamCrId: json['upstreamCrId']?.toString() ?? '',
      upstreamIssueKey: json['upstreamIssueKey']?.toString() ?? '',
      upstreamStatus: json['upstreamStatus']?.toString() ?? '',
      affectedRepos: (json['affectedRepos'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      affectedTicketKeys:
          (json['affectedTicketKeys'] as List<dynamic>? ?? const [])
              .map((e) => e.toString())
              .toList(growable: false),
      message: json['message']?.toString() ?? '',
    );
  }
}

class StudioRepoGraphInfo {
  const StudioRepoGraphInfo({
    required this.projectId,
    this.nodes = const [],
    this.repoEdges = const [],
    this.ticketLinks = const [],
    this.impactWarnings = const [],
  });

  final String projectId;
  final List<StudioRepoGraphNodeInfo> nodes;
  final List<StudioRepoGraphEdgeInfo> repoEdges;
  final List<StudioCrossRepoTicketLinkInfo> ticketLinks;
  final List<StudioRepoImpactWarningInfo> impactWarnings;

  factory StudioRepoGraphInfo.fromJson(Map<String, dynamic> json) {
    return StudioRepoGraphInfo(
      projectId: json['projectId']?.toString() ?? '',
      nodes: (json['nodes'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioRepoGraphNodeInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
      repoEdges: (json['repoEdges'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioRepoGraphEdgeInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
      ticketLinks: (json['ticketLinks'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioCrossRepoTicketLinkInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
      impactWarnings: (json['impactWarnings'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioRepoImpactWarningInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
    );
  }
}

class StudioProjectLinkInfo {
  const StudioProjectLinkInfo({
    required this.projectId,
    required this.linkedProjectId,
    required this.alias,
    required this.allowedRoots,
    this.pinnedSha256,
    required this.readOnly,
    required this.createdAtMs,
  });

  final String projectId;
  final String linkedProjectId;
  final String alias;
  final List<String> allowedRoots;
  final String? pinnedSha256;
  final bool readOnly;
  final int createdAtMs;

  factory StudioProjectLinkInfo.fromJson(Map<String, dynamic> json) {
    return StudioProjectLinkInfo(
      projectId: json['projectId']?.toString() ?? '',
      linkedProjectId: json['linkedProjectId']?.toString() ?? '',
      alias: json['alias']?.toString() ?? '',
      allowedRoots: (json['allowedRoots'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      pinnedSha256: json['pinnedSha256']?.toString(),
      readOnly: json['readOnly'] != false,
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioReviewInfo {
  const StudioReviewInfo({
    required this.id,
    required this.projectId,
    required this.assetId,
    this.snapshotId,
    required this.title,
    required this.status,
    required this.severity,
    required this.anchorKind,
    required this.anchorJson,
    this.sessionId,
    required this.createdAtMs,
    required this.updatedAtMs,
  });

  final String id;
  final String projectId;
  final String assetId;
  final String? snapshotId;
  final String title;
  final String status;
  final String severity;
  final String anchorKind;
  final String anchorJson;
  final String? sessionId;
  final int createdAtMs;
  final int updatedAtMs;

  factory StudioReviewInfo.fromJson(Map<String, dynamic> json) {
    return StudioReviewInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      assetId: json['assetId']?.toString() ?? '',
      snapshotId: json['snapshotId']?.toString(),
      title: json['title']?.toString() ?? '',
      status: json['status']?.toString() ?? 'open',
      severity: json['severity']?.toString() ?? 'note',
      anchorKind: json['anchorKind']?.toString() ?? 'image_2d',
      anchorJson: json['anchorJson']?.toString() ?? '{}',
      sessionId: json['sessionId']?.toString(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioReviewCommentInfo {
  const StudioReviewCommentInfo({
    required this.id,
    required this.reviewId,
    required this.authorKind,
    required this.body,
    required this.createdAtMs,
  });

  final String id;
  final String reviewId;
  final String authorKind;
  final String body;
  final int createdAtMs;

  factory StudioReviewCommentInfo.fromJson(Map<String, dynamic> json) {
    return StudioReviewCommentInfo(
      id: json['id']?.toString() ?? '',
      reviewId: json['reviewId']?.toString() ?? '',
      authorKind: json['authorKind']?.toString() ?? 'operator',
      body: json['body']?.toString() ?? '',
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class SnapshotDiffInfo {
  const SnapshotDiffInfo({
    required this.width,
    required this.height,
    required this.totalPixels,
    required this.changedPixels,
    required this.changedPixelPct,
    this.minX,
    this.minY,
    this.maxX,
    this.maxY,
  });

  final int width;
  final int height;
  final int totalPixels;
  final int changedPixels;
  final double changedPixelPct;
  final int? minX;
  final int? minY;
  final int? maxX;
  final int? maxY;

  factory SnapshotDiffInfo.fromJson(Map<String, dynamic> json) {
    final bbox = json['boundingBox'] as Map<String, dynamic>?;
    return SnapshotDiffInfo(
      width: (json['width'] as num?)?.toInt() ?? 0,
      height: (json['height'] as num?)?.toInt() ?? 0,
      totalPixels: (json['totalPixels'] as num?)?.toInt() ?? 0,
      changedPixels: (json['changedPixels'] as num?)?.toInt() ?? 0,
      changedPixelPct: (json['changedPixelPct'] as num?)?.toDouble() ?? 0.0,
      minX: (bbox?['minX'] as num?)?.toInt(),
      minY: (bbox?['minY'] as num?)?.toInt(),
      maxX: (bbox?['maxX'] as num?)?.toInt(),
      maxY: (bbox?['maxY'] as num?)?.toInt(),
    );
  }
}

class TimelineRenderPlanInfo {
  const TimelineRenderPlanInfo({
    required this.ffmpegAvailable,
    required this.outputFormat,
    required this.notice,
    required this.commandArgs,
    this.executed = false,
    this.outputRelPath,
    this.bytesWritten,
    this.resolvedBinary,
  });

  final bool ffmpegAvailable;
  final String outputFormat;
  final String notice;
  final List<String> commandArgs;
  final bool executed;
  final String? outputRelPath;
  final int? bytesWritten;
  final String? resolvedBinary;

  factory TimelineRenderPlanInfo.fromJson(Map<String, dynamic> json) {
    return TimelineRenderPlanInfo(
      ffmpegAvailable: json['ffmpegAvailable'] as bool? ?? false,
      outputFormat: json['outputFormat']?.toString() ?? 'mp4',
      notice: json['notice']?.toString() ?? '',
      commandArgs: (json['commandArgs'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      executed: json['executed'] as bool? ?? false,
      outputRelPath: json['outputRelPath']?.toString(),
      bytesWritten: (json['bytesWritten'] as num?)?.toInt(),
      resolvedBinary: json['resolvedBinary']?.toString(),
    );
  }
}

class MotionReframeInfo {
  const MotionReframeInfo({
    required this.compId,
    required this.targetWidth,
    required this.targetHeight,
    required this.clippedIds,
  });

  final String compId;
  final double targetWidth;
  final double targetHeight;
  final List<String> clippedIds;

  factory MotionReframeInfo.fromJson(Map<String, dynamic> json) {
    return MotionReframeInfo(
      compId: json['compId']?.toString() ?? '',
      targetWidth: (json['targetWidth'] as num?)?.toDouble() ?? 1920.0,
      targetHeight: (json['targetHeight'] as num?)?.toDouble() ?? 1080.0,
      clippedIds: (json['clippedIds'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
    );
  }
}

class AudioWaveformInfo {
  const AudioWaveformInfo({
    required this.sampleRate,
    required this.channels,
    required this.durationMs,
    required this.integratedLufs,
    required this.truePeakDbtp,
    required this.waveformPeaks,
    required this.spectrogramBins,
  });

  final int sampleRate;
  final int channels;
  final int durationMs;
  final double integratedLufs;
  final double truePeakDbtp;
  final List<double> waveformPeaks;
  final List<double> spectrogramBins;

  factory AudioWaveformInfo.fromJson(Map<String, dynamic> json) {
    return AudioWaveformInfo(
      sampleRate: (json['sampleRate'] as num?)?.toInt() ?? 48000,
      channels: (json['channels'] as num?)?.toInt() ?? 2,
      durationMs: (json['durationMs'] as num?)?.toInt() ?? 0,
      integratedLufs: (json['integratedLufs'] as num?)?.toDouble() ?? -70.0,
      truePeakDbtp: (json['truePeakDbtp'] as num?)?.toDouble() ?? -96.0,
      waveformPeaks: (json['waveformPeaks'] as List<dynamic>? ?? const [])
          .map((e) => (e as num).toDouble())
          .toList(growable: false),
      spectrogramBins: (json['spectrogramBins'] as List<dynamic>? ?? const [])
          .map((e) => (e as num).toDouble())
          .toList(growable: false),
    );
  }
}

class AudioBounceInfo {
  const AudioBounceInfo({
    required this.wavSizeBytes,
    required this.sha256,
    this.writtenRelPath,
    this.stemPaths = const [],
    required this.sampleRate,
    required this.channels,
    required this.durationMs,
    required this.integratedLufs,
    required this.truePeakDbtp,
    required this.waveformPeaks,
  });

  final int wavSizeBytes;
  final String sha256;
  final String? writtenRelPath;
  final List<String> stemPaths;
  final int sampleRate;
  final int channels;
  final int durationMs;
  final double integratedLufs;
  final double truePeakDbtp;
  final List<double> waveformPeaks;

  factory AudioBounceInfo.fromJson(Map<String, dynamic> json) {
    return AudioBounceInfo(
      wavSizeBytes: (json['wavSizeBytes'] as num?)?.toInt() ?? 0,
      sha256: json['sha256']?.toString() ?? '',
      writtenRelPath: json['writtenRelPath']?.toString(),
      stemPaths: (json['stemPaths'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      sampleRate: (json['sampleRate'] as num?)?.toInt() ?? 48000,
      channels: (json['channels'] as num?)?.toInt() ?? 2,
      durationMs: (json['durationMs'] as num?)?.toInt() ?? 0,
      integratedLufs: (json['integratedLufs'] as num?)?.toDouble() ?? -70.0,
      truePeakDbtp: (json['truePeakDbtp'] as num?)?.toDouble() ?? -96.0,
      waveformPeaks: (json['waveformPeaks'] as List<dynamic>? ?? const [])
          .map((e) => (e as num).toDouble())
          .toList(growable: false),
    );
  }
}

class DesignAuditIssueInfo {
  const DesignAuditIssueInfo({
    required this.artboardId,
    required this.nodeId,
    required this.rule,
    required this.severity,
    required this.message,
  });

  final String artboardId;
  final String nodeId;
  final String rule;
  final String severity;
  final String message;

  factory DesignAuditIssueInfo.fromJson(Map<String, dynamic> json) {
    return DesignAuditIssueInfo(
      artboardId: json['artboardId']?.toString() ?? '',
      nodeId: json['nodeId']?.toString() ?? '',
      rule: json['rule']?.toString() ?? '',
      severity: json['severity']?.toString() ?? 'warning',
      message: json['message']?.toString() ?? '',
    );
  }
}

class DesignAuditInfo {
  const DesignAuditInfo({
    required this.designId,
    required this.wcagTarget,
    required this.passed,
    required this.issues,
  });

  final String designId;
  final String wcagTarget;
  final bool passed;
  final List<DesignAuditIssueInfo> issues;

  factory DesignAuditInfo.fromJson(Map<String, dynamic> json) {
    return DesignAuditInfo(
      designId: json['designId']?.toString() ?? '',
      wcagTarget: json['wcagTarget']?.toString() ?? 'aa',
      passed: json['passed'] as bool? ?? false,
      issues: (json['issues'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => DesignAuditIssueInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class ComputedRectInfo {
  const ComputedRectInfo({
    required this.id,
    required this.kind,
    required this.label,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.overflows,
  });

  final String id;
  final String kind;
  final String label;
  final double x;
  final double y;
  final double width;
  final double height;
  final bool overflows;

  factory ComputedRectInfo.fromJson(Map<String, dynamic> json) {
    return ComputedRectInfo(
      id: json['id']?.toString() ?? '',
      kind: json['kind']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      x: (json['x'] as num?)?.toDouble() ?? 0.0,
      y: (json['y'] as num?)?.toDouble() ?? 0.0,
      width: (json['width'] as num?)?.toDouble() ?? 0.0,
      height: (json['height'] as num?)?.toDouble() ?? 0.0,
      overflows: json['overflows'] as bool? ?? false,
    );
  }
}

class ScreenLayoutInfo {
  const ScreenLayoutInfo({
    required this.screenId,
    required this.viewportWidth,
    required this.viewportHeight,
    required this.safeX,
    required this.safeY,
    required this.safeWidth,
    required this.safeHeight,
    required this.widgets,
    required this.warnings,
    required this.threejsCanvasUiCode,
  });

  final String screenId;
  final double viewportWidth;
  final double viewportHeight;
  final double safeX;
  final double safeY;
  final double safeWidth;
  final double safeHeight;
  final List<ComputedRectInfo> widgets;
  final List<String> warnings;
  final String threejsCanvasUiCode;

  factory ScreenLayoutInfo.fromJson(Map<String, dynamic> json) {
    return ScreenLayoutInfo(
      screenId: json['screenId']?.toString() ?? '',
      viewportWidth: (json['viewportWidth'] as num?)?.toDouble() ?? 1280.0,
      viewportHeight: (json['viewportHeight'] as num?)?.toDouble() ?? 800.0,
      safeX: (json['safeX'] as num?)?.toDouble() ?? 0.0,
      safeY: (json['safeY'] as num?)?.toDouble() ?? 0.0,
      safeWidth: (json['safeWidth'] as num?)?.toDouble() ?? 1280.0,
      safeHeight: (json['safeHeight'] as num?)?.toDouble() ?? 800.0,
      widgets: (json['widgets'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => ComputedRectInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      warnings: (json['warnings'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      threejsCanvasUiCode: json['threejsCanvasUiCode']?.toString() ?? '',
    );
  }
}

class ArenaModelOutputInfo {
  const ArenaModelOutputInfo({
    required this.provider,
    required this.model,
    required this.outputText,
    this.schemaValid,
    required this.ttftMs,
    required this.latencyMs,
    required this.inputTokens,
    required this.outputTokens,
    required this.cacheReadTokens,
    required this.costUsd,
  });

  final String provider;
  final String model;
  final String outputText;
  final bool? schemaValid;
  final int ttftMs;
  final int latencyMs;
  final int inputTokens;
  final int outputTokens;
  final int cacheReadTokens;
  final double costUsd;

  factory ArenaModelOutputInfo.fromJson(Map<String, dynamic> json) {
    return ArenaModelOutputInfo(
      provider: json['provider']?.toString() ?? '',
      model: json['model']?.toString() ?? '',
      outputText: json['outputText']?.toString() ?? '',
      schemaValid: json['schemaValid'] as bool?,
      ttftMs: (json['ttftMs'] as num?)?.toInt() ?? 0,
      latencyMs: (json['latencyMs'] as num?)?.toInt() ?? 0,
      inputTokens: (json['inputTokens'] as num?)?.toInt() ?? 0,
      outputTokens: (json['outputTokens'] as num?)?.toInt() ?? 0,
      cacheReadTokens: (json['cacheReadTokens'] as num?)?.toInt() ?? 0,
      costUsd: (json['costUsd'] as num?)?.toDouble() ?? 0.0,
    );
  }
}

class ArenaRunResult {
  const ArenaRunResult({
    required this.promptId,
    required this.renderedSystem,
    required this.renderedUser,
    required this.totalCostUsd,
    required this.budgetStopped,
    required this.outputs,
  });

  final String promptId;
  final String renderedSystem;
  final String renderedUser;
  final double totalCostUsd;
  final bool budgetStopped;
  final List<ArenaModelOutputInfo> outputs;

  factory ArenaRunResult.fromJson(Map<String, dynamic> json) {
    return ArenaRunResult(
      promptId: json['promptId']?.toString() ?? '',
      renderedSystem: json['renderedSystem']?.toString() ?? '',
      renderedUser: json['renderedUser']?.toString() ?? '',
      totalCostUsd: (json['totalCostUsd'] as num?)?.toDouble() ?? 0.0,
      budgetStopped: json['budgetStopped'] as bool? ?? false,
      outputs: (json['outputs'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => ArenaModelOutputInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class StudioEvalRunInfo {
  const StudioEvalRunInfo({
    required this.id,
    required this.projectId,
    this.suiteAssetId,
    this.gitRef,
    required this.models,
    required this.status,
    required this.summaryJson,
    this.totalCostUsd,
    required this.startedAtMs,
    this.completedAtMs,
  });

  final String id;
  final String projectId;
  final String? suiteAssetId;
  final String? gitRef;
  final List<String> models;
  final String status;
  final String summaryJson;
  final double? totalCostUsd;
  final int startedAtMs;
  final int? completedAtMs;

  factory StudioEvalRunInfo.fromJson(Map<String, dynamic> json) {
    return StudioEvalRunInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      suiteAssetId: json['suiteAssetId']?.toString(),
      gitRef: json['gitRef']?.toString(),
      models: (json['models'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      status: json['status']?.toString() ?? 'queued',
      summaryJson: json['summaryJson']?.toString() ?? '{}',
      totalCostUsd: (json['totalCostUsd'] as num?)?.toDouble(),
      startedAtMs: (json['startedAtMs'] as num?)?.toInt() ?? 0,
      completedAtMs: (json['completedAtMs'] as num?)?.toInt(),
    );
  }
}

class OtelSpanInfo {
  const OtelSpanInfo({
    required this.traceId,
    required this.spanId,
    this.parentSpanId,
    required this.name,
    required this.startTimeMs,
    required this.endTimeMs,
    required this.attributes,
  });

  final String traceId;
  final String spanId;
  final String? parentSpanId;
  final String name;
  final int startTimeMs;
  final int endTimeMs;
  final Map<String, String> attributes;

  factory OtelSpanInfo.fromJson(Map<String, dynamic> json) {
    return OtelSpanInfo(
      traceId: json['traceId']?.toString() ?? '',
      spanId: json['spanId']?.toString() ?? '',
      parentSpanId: json['parentSpanId']?.toString(),
      name: json['name']?.toString() ?? '',
      startTimeMs: (json['startTimeMs'] as num?)?.toInt() ?? 0,
      endTimeMs: (json['endTimeMs'] as num?)?.toInt() ?? 0,
      attributes: (json['attributes'] as Map<dynamic, dynamic>? ?? const {})
          .map((k, v) => MapEntry(k.toString(), v.toString())),
    );
  }
}

class OtelTraceInfo {
  const OtelTraceInfo({
    required this.traceId,
    required this.spanCount,
    required this.totalDurationMs,
    required this.inputTokens,
    required this.outputTokens,
    required this.cacheReadTokens,
    required this.cacheHitPct,
    required this.modelsUsed,
    required this.spans,
    required this.exportedJson,
  });

  final String traceId;
  final int spanCount;
  final int totalDurationMs;
  final int inputTokens;
  final int outputTokens;
  final int cacheReadTokens;
  final double cacheHitPct;
  final List<String> modelsUsed;
  final List<OtelSpanInfo> spans;
  final String exportedJson;

  factory OtelTraceInfo.fromJson(Map<String, dynamic> json) {
    return OtelTraceInfo(
      traceId: json['traceId']?.toString() ?? '',
      spanCount: (json['spanCount'] as num?)?.toInt() ?? 0,
      totalDurationMs: (json['totalDurationMs'] as num?)?.toInt() ?? 0,
      inputTokens: (json['inputTokens'] as num?)?.toInt() ?? 0,
      outputTokens: (json['outputTokens'] as num?)?.toInt() ?? 0,
      cacheReadTokens: (json['cacheReadTokens'] as num?)?.toInt() ?? 0,
      cacheHitPct: (json['cacheHitPct'] as num?)?.toDouble() ?? 0.0,
      modelsUsed: (json['modelsUsed'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      spans: (json['spans'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => OtelSpanInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      exportedJson: json['exportedJson']?.toString() ?? '{}',
    );
  }
}

class A2aValidationInfo {
  const A2aValidationInfo({
    required this.valid,
    required this.errors,
    required this.warnings,
  });

  final bool valid;
  final List<String> errors;
  final List<String> warnings;

  factory A2aValidationInfo.fromJson(Map<String, dynamic> json) {
    return A2aValidationInfo(
      valid: json['valid'] as bool? ?? false,
      errors: (json['errors'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      warnings: (json['warnings'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
    );
  }
}

class McpLabProbeInfo {
  const McpLabProbeInfo({
    required this.server,
    required this.totalEstimatedTokens,
    required this.tokenBudget,
    required this.withinBudget,
    required this.flaggedTools,
    this.sanitizedAppPayload,
    required this.strippedItems,
    required this.truncated,
  });

  final String server;
  final int totalEstimatedTokens;
  final int tokenBudget;
  final bool withinBudget;
  final List<String> flaggedTools;
  final String? sanitizedAppPayload;
  final int strippedItems;
  final bool truncated;

  factory McpLabProbeInfo.fromJson(Map<String, dynamic> json) {
    return McpLabProbeInfo(
      server: json['server']?.toString() ?? '',
      totalEstimatedTokens:
          (json['totalEstimatedTokens'] as num?)?.toInt() ?? 0,
      tokenBudget: (json['tokenBudget'] as num?)?.toInt() ?? 0,
      withinBudget: json['withinBudget'] as bool? ?? false,
      flaggedTools: (json['flaggedTools'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      sanitizedAppPayload: json['sanitizedAppPayload']?.toString(),
      strippedItems: (json['strippedItems'] as num?)?.toInt() ?? 0,
      truncated: json['truncated'] as bool? ?? false,
    );
  }
}

class AiSdkCodegenInfo {
  const AiSdkCodegenInfo({
    required this.target,
    required this.promptId,
    required this.code,
  });

  final String target;
  final String promptId;
  final String code;

  factory AiSdkCodegenInfo.fromJson(Map<String, dynamic> json) {
    return AiSdkCodegenInfo(
      target: json['target']?.toString() ?? '',
      promptId: json['promptId']?.toString() ?? '',
      code: json['code']?.toString() ?? '',
    );
  }
}

class StudioIndexSummaryInfo {
  const StudioIndexSummaryInfo({
    required this.projectId,
    required this.indexedCount,
    required this.removedCount,
    required this.warningCount,
    required this.errorCount,
  });

  final String projectId;
  final int indexedCount;
  final int removedCount;
  final int warningCount;
  final int errorCount;

  factory StudioIndexSummaryInfo.fromJson(Map<String, dynamic> json) {
    return StudioIndexSummaryInfo(
      projectId: json['projectId']?.toString() ?? '',
      indexedCount: (json['indexedCount'] as num?)?.toInt() ?? 0,
      removedCount: (json['removedCount'] as num?)?.toInt() ?? 0,
      warningCount: (json['warningCount'] as num?)?.toInt() ?? 0,
      errorCount: (json['errorCount'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioAssetInfo {
  const StudioAssetInfo({
    required this.id,
    required this.projectId,
    required this.relPath,
    required this.kind,
    required this.contentSha256,
    required this.sizeBytes,
    required this.metadataJson,
    required this.diagnosticsJson,
    this.thumbnailRelPath,
    required this.parseState,
    required this.updatedAtMs,
  });

  final String id;
  final String projectId;
  final String relPath;
  final String kind;
  final String contentSha256;
  final int sizeBytes;
  final String metadataJson;
  final String diagnosticsJson;
  final String? thumbnailRelPath;
  final String parseState;
  final int updatedAtMs;

  String get fileName {
    final idx = relPath.lastIndexOf('/');
    return idx >= 0 ? relPath.substring(idx + 1) : relPath;
  }

  factory StudioAssetInfo.fromJson(Map<String, dynamic> json) {
    return StudioAssetInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'texture',
      contentSha256: json['contentSha256']?.toString() ?? '',
      sizeBytes: (json['sizeBytes'] as num?)?.toInt() ?? 0,
      metadataJson: json['metadataJson']?.toString() ?? '{}',
      diagnosticsJson: json['diagnosticsJson']?.toString() ?? '[]',
      thumbnailRelPath: json['thumbnailRelPath']?.toString(),
      parseState: json['parseState']?.toString() ?? 'ok',
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioAssetEdgeInfo {
  const StudioAssetEdgeInfo({
    required this.projectId,
    required this.fromAssetId,
    required this.toRelPath,
    this.toAssetId,
    required this.relation,
  });

  final String projectId;
  final String fromAssetId;
  final String toRelPath;
  final String? toAssetId;
  final String relation;

  factory StudioAssetEdgeInfo.fromJson(Map<String, dynamic> json) {
    return StudioAssetEdgeInfo(
      projectId: json['projectId']?.toString() ?? '',
      fromAssetId: json['fromAssetId']?.toString() ?? '',
      toRelPath: json['toRelPath']?.toString() ?? '',
      toAssetId: json['toAssetId']?.toString(),
      relation: json['relation']?.toString() ?? '',
    );
  }
}

class StudioGraphData {
  const StudioGraphData({
    required this.projectId,
    required this.assets,
    required this.edges,
  });

  final String projectId;
  final List<StudioAssetInfo> assets;
  final List<StudioAssetEdgeInfo> edges;

  factory StudioGraphData.fromJson(Map<String, dynamic> json) {
    return StudioGraphData(
      projectId: json['projectId']?.toString() ?? '',
      assets: (json['assets'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => StudioAssetInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      edges: (json['edges'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioAssetEdgeInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class StudioDocumentData {
  const StudioDocumentData({
    required this.projectId,
    required this.assetId,
    required this.relPath,
    required this.content,
    required this.sha256,
  });

  final String projectId;
  final String assetId;
  final String relPath;
  final String content;
  final String sha256;

  factory StudioDocumentData.fromJson(Map<String, dynamic> json) {
    return StudioDocumentData(
      projectId: json['projectId']?.toString() ?? '',
      assetId: json['assetId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      content: json['content']?.toString() ?? '',
      sha256: json['sha256']?.toString() ?? '',
    );
  }
}

class AtlasPlacementInfo {
  const AtlasPlacementInfo({
    required this.id,
    required this.pageIndex,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.extrude,
  });

  final String id;
  final int pageIndex;
  final int x;
  final int y;
  final int width;
  final int height;
  final int extrude;

  factory AtlasPlacementInfo.fromJson(Map<String, dynamic> json) {
    return AtlasPlacementInfo(
      id: json['id']?.toString() ?? '',
      pageIndex: (json['pageIndex'] as num?)?.toInt() ?? 0,
      x: (json['x'] as num?)?.toInt() ?? 0,
      y: (json['y'] as num?)?.toInt() ?? 0,
      width: (json['width'] as num?)?.toInt() ?? 0,
      height: (json['height'] as num?)?.toInt() ?? 0,
      extrude: (json['extrude'] as num?)?.toInt() ?? 0,
    );
  }
}

class AtlasPageInfo {
  const AtlasPageInfo({
    required this.index,
    required this.imageName,
    required this.width,
    required this.height,
    required this.utilizationPct,
    required this.placements,
  });

  final int index;
  final String imageName;
  final int width;
  final int height;
  final double utilizationPct;
  final List<AtlasPlacementInfo> placements;

  factory AtlasPageInfo.fromJson(Map<String, dynamic> json) {
    return AtlasPageInfo(
      index: (json['index'] as num?)?.toInt() ?? 0,
      imageName: json['imageName']?.toString() ?? '',
      width: (json['width'] as num?)?.toInt() ?? 0,
      height: (json['height'] as num?)?.toInt() ?? 0,
      utilizationPct: (json['utilizationPct'] as num?)?.toDouble() ?? 0.0,
      placements: (json['placements'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => AtlasPlacementInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
    );
  }
}

class PackAtlasResult {
  const PackAtlasResult({
    required this.atlasName,
    required this.pages,
    required this.texturePackerJson,
    required this.libgdxAtlas,
  });

  final String atlasName;
  final List<AtlasPageInfo> pages;
  final String texturePackerJson;
  final String libgdxAtlas;

  factory PackAtlasResult.fromJson(Map<String, dynamic> json) {
    return PackAtlasResult(
      atlasName: json['atlasName']?.toString() ?? '',
      pages: (json['pages'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => AtlasPageInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      texturePackerJson: json['texturePackerJson']?.toString() ?? '{}',
      libgdxAtlas: json['libgdxAtlas']?.toString() ?? '',
    );
  }
}

class SpriteSliceRectInfo {
  const SpriteSliceRectInfo({
    required this.id,
    required this.x,
    required this.y,
    required this.width,
    required this.height,
  });

  final String id;
  final int x;
  final int y;
  final int width;
  final int height;

  factory SpriteSliceRectInfo.fromJson(Map<String, dynamic> json) {
    return SpriteSliceRectInfo(
      id: json['id']?.toString() ?? '',
      x: (json['x'] as num?)?.toInt() ?? 0,
      y: (json['y'] as num?)?.toInt() ?? 0,
      width: (json['width'] as num?)?.toInt() ?? 0,
      height: (json['height'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioConstitutionDoc {
  const StudioConstitutionDoc({
    required this.projectId,
    required this.relPath,
    required this.content,
    required this.sha256,
  });

  final String projectId;
  final String relPath;
  final String content;
  final String sha256;

  factory StudioConstitutionDoc.fromJson(Map<String, dynamic> json) {
    return StudioConstitutionDoc(
      projectId: json['projectId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? 'CONSTITUTION.md',
      content: json['content']?.toString() ?? '',
      sha256: json['sha256']?.toString() ?? '',
    );
  }
}

class StudioWorkerInfo {
  const StudioWorkerInfo({
    required this.projectId,
    required this.roleId,
    required this.label,
    required this.disciplineGroup,
    this.summary = '',
    this.provider,
    this.model,
    this.effort,
    this.acpPreset,
    required this.mcpServers,
    required this.toolProfile,
    required this.approvalMode,
    this.maxCostUsd,
    required this.spentUsd,
    this.updatedAtMs,
  });

  final String projectId;
  final String roleId;
  final String label;
  final String disciplineGroup;
  final String summary;
  final String? provider;
  final String? model;
  final String? effort;
  final String? acpPreset;
  final List<String> mcpServers;
  final String toolProfile;
  final String approvalMode;
  final double? maxCostUsd;
  final double spentUsd;
  final int? updatedAtMs;

  factory StudioWorkerInfo.fromJson(Map<String, dynamic> json) {
    return StudioWorkerInfo(
      projectId: json['projectId']?.toString() ?? '',
      roleId: json['roleId']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      disciplineGroup: json['disciplineGroup']?.toString() ?? 'shared',
      summary: json['summary']?.toString() ?? '',
      provider: json['provider']?.toString(),
      model: json['model']?.toString(),
      effort: json['effort']?.toString(),
      acpPreset: json['acpPreset']?.toString(),
      mcpServers: (json['mcpServers'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      toolProfile: json['toolProfile']?.toString() ?? 'creative',
      approvalMode: json['approvalMode']?.toString() ?? 'ask',
      maxCostUsd: (json['maxCostUsd'] as num?)?.toDouble(),
      spentUsd: (json['spentUsd'] as num?)?.toDouble() ?? 0.0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt(),
    );
  }
}

class StudioLivePreviewStatus {
  const StudioLivePreviewStatus({
    required this.running,
    this.url,
    this.dir,
    this.availableDirs = const [],
    this.buildCommand,
    this.startedAtMs,
  });

  final bool running;
  final String? url;
  final String? dir;
  final List<String> availableDirs;
  final String? buildCommand;
  final int? startedAtMs;

  factory StudioLivePreviewStatus.fromJson(Map<String, dynamic> json) {
    final rawDirs = json['availableDirs'];
    final rawBuild = json['buildCommand']?.toString().trim();
    return StudioLivePreviewStatus(
      running: json['running'] == true,
      url: json['url']?.toString(),
      dir: json['dir']?.toString(),
      availableDirs: rawDirs is List
          ? rawDirs.map((e) => e.toString()).toList(growable: false)
          : const [],
      buildCommand: (rawBuild != null && rawBuild.isNotEmpty) ? rawBuild : null,
      startedAtMs: (json['startedAtMs'] as num?)?.toInt(),
    );
  }
}

class StudioToolchainStatusInfo {
  const StudioToolchainStatusInfo({
    required this.id,
    required this.label,
    required this.executable,
    required this.category,
    required this.installed,
    this.version,
    this.resolvedPath,
    required this.installHint,
  });

  final String id;
  final String label;
  final String executable;
  final String category;
  final bool installed;
  final String? version;
  final String? resolvedPath;
  final String installHint;

  factory StudioToolchainStatusInfo.fromJson(Map<String, dynamic> json) {
    return StudioToolchainStatusInfo(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      executable: json['executable']?.toString() ?? '',
      category: json['category']?.toString() ?? '',
      installed: json['installed'] == true,
      version: json['version']?.toString(),
      resolvedPath: json['resolvedPath']?.toString(),
      installHint: json['installHint']?.toString() ?? '',
    );
  }
}

class StudioDockerDaemonStatusInfo {
  const StudioDockerDaemonStatusInfo({
    required this.cliInstalled,
    required this.daemonRunning,
    this.serverVersion,
    this.error,
  });

  final bool cliInstalled;
  final bool daemonRunning;
  final String? serverVersion;
  final String? error;

  factory StudioDockerDaemonStatusInfo.fromJson(Map<String, dynamic> json) {
    return StudioDockerDaemonStatusInfo(
      cliInstalled: json['cliInstalled'] == true,
      daemonRunning: json['daemonRunning'] == true,
      serverVersion: json['serverVersion']?.toString(),
      error: json['error']?.toString(),
    );
  }
}

class StudioDetectedServiceInfo {
  const StudioDetectedServiceInfo({
    required this.id,
    required this.label,
    required this.kind,
    required this.command,
    required this.cwdRel,
    this.requires = const [],
    this.destructive = false,
    this.blockedReason,
  });

  final String id;
  final String label;
  final String kind;
  final String command;
  final String cwdRel;
  final List<String> requires;
  final bool destructive;
  final String? blockedReason;

  factory StudioDetectedServiceInfo.fromJson(Map<String, dynamic> json) {
    final req = json['requires'];
    return StudioDetectedServiceInfo(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      kind: json['kind']?.toString() ?? '',
      command: json['command']?.toString() ?? '',
      cwdRel: json['cwdRel']?.toString() ?? '.',
      requires: req is List
          ? req.map((e) => e.toString()).toList(growable: false)
          : const [],
      destructive: json['destructive'] == true,
      blockedReason: json['blockedReason']?.toString(),
    );
  }
}

class StudioEnvironmentPrereqInfo {
  const StudioEnvironmentPrereqInfo({
    required this.label,
    required this.satisfied,
    required this.detail,
  });

  final String label;
  final bool satisfied;
  final String detail;

  factory StudioEnvironmentPrereqInfo.fromJson(Map<String, dynamic> json) {
    return StudioEnvironmentPrereqInfo(
      label: json['label']?.toString() ?? '',
      satisfied: json['satisfied'] == true,
      detail: json['detail']?.toString() ?? '',
    );
  }
}

class StudioEnvironmentReportInfo {
  const StudioEnvironmentReportInfo({
    required this.projectId,
    required this.rootPath,
    required this.toolchains,
    required this.docker,
    required this.services,
    required this.prerequisites,
    required this.disclosure,
  });

  final String projectId;
  final String rootPath;
  final List<StudioToolchainStatusInfo> toolchains;
  final StudioDockerDaemonStatusInfo docker;
  final List<StudioDetectedServiceInfo> services;
  final List<StudioEnvironmentPrereqInfo> prerequisites;
  final String disclosure;

  factory StudioEnvironmentReportInfo.fromJson(Map<String, dynamic> json) {
    final tc = json['toolchains'];
    final svc = json['services'];
    final pre = json['prerequisites'];
    return StudioEnvironmentReportInfo(
      projectId: json['projectId']?.toString() ?? '',
      rootPath: json['rootPath']?.toString() ?? '',
      toolchains: tc is List
          ? tc
                .whereType<Map>()
                .map(
                  (e) => StudioToolchainStatusInfo.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      docker: StudioDockerDaemonStatusInfo.fromJson(
        json['docker'] is Map
            ? Map<String, dynamic>.from(json['docker'] as Map)
            : const <String, dynamic>{},
      ),
      services: svc is List
          ? svc
                .whereType<Map>()
                .map(
                  (e) => StudioDetectedServiceInfo.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      prerequisites: pre is List
          ? pre
                .whereType<Map>()
                .map(
                  (e) => StudioEnvironmentPrereqInfo.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      disclosure: json['disclosure']?.toString() ?? '',
    );
  }
}

class StudioServiceRunStatusInfo {
  const StudioServiceRunStatusInfo({
    required this.id,
    required this.label,
    required this.runId,
    required this.command,
    required this.cwdRel,
    required this.running,
    this.exitCode,
    required this.startedAtMs,
    this.logs = const [],
  });

  final String id;
  final String label;
  final String runId;
  final String command;
  final String cwdRel;
  final bool running;
  final int? exitCode;
  final int startedAtMs;
  final List<String> logs;

  factory StudioServiceRunStatusInfo.fromJson(Map<String, dynamic> json) {
    final rawLogs = json['logs'];
    return StudioServiceRunStatusInfo(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      runId: json['runId']?.toString() ?? '',
      command: json['command']?.toString() ?? '',
      cwdRel: json['cwdRel']?.toString() ?? '.',
      running: json['running'] == true,
      exitCode: (json['exitCode'] as num?)?.toInt(),
      startedAtMs: (json['startedAtMs'] as num?)?.toInt() ?? 0,
      logs: rawLogs is List
          ? rawLogs.map((e) => e.toString()).toList(growable: false)
          : const [],
    );
  }
}

class StudioServiceRunsInfo {
  const StudioServiceRunsInfo({
    required this.runs,
    required this.disclosure,
  });

  final List<StudioServiceRunStatusInfo> runs;
  final String disclosure;

  factory StudioServiceRunsInfo.fromJson(Map<String, dynamic> json) {
    final rawRuns = json['runs'];
    return StudioServiceRunsInfo(
      runs: rawRuns is List
          ? rawRuns
                .whereType<Map>()
                .map(
                  (e) => StudioServiceRunStatusInfo.fromJson(
                    Map<String, dynamic>.from(e),
                  ),
                )
                .toList(growable: false)
          : const [],
      disclosure: json['disclosure']?.toString() ?? '',
    );
  }
}

class StudioJobActivityInfo {
  const StudioJobActivityInfo({
    required this.phase,
    required this.label,
    this.detail,
    required this.step,
    required this.phaseStartedAtMs,
    this.lastProviderEventAtMs,
    required this.llmRetries,
  });

  final String phase;
  final String label;
  final String? detail;
  final int step;
  final int phaseStartedAtMs;
  final int? lastProviderEventAtMs;
  final int llmRetries;

  factory StudioJobActivityInfo.fromJson(Map<String, dynamic> json) {
    return StudioJobActivityInfo(
      phase: json['phase']?.toString() ?? '',
      label: json['label']?.toString() ?? 'Working',
      detail: json['detail']?.toString(),
      step: (json['step'] as num?)?.toInt() ?? 0,
      phaseStartedAtMs: (json['phaseStartedAtMs'] as num?)?.toInt() ?? 0,
      lastProviderEventAtMs: (json['lastProviderEventAtMs'] as num?)?.toInt(),
      llmRetries: (json['llmRetries'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioJobInfo {
  const StudioJobInfo({
    required this.id,
    required this.projectId,
    required this.jobKind,
    required this.workerRole,
    this.mcpServer,
    this.mcpTool,
    required this.status,
    required this.promptText,
    required this.paramsJson,
    this.seed,
    this.sourceAssetId,
    this.outputAssetId,
    this.costUsd,
    this.errorMessage,
    required this.createdAtMs,
    this.completedAtMs,
    this.activity,
  });

  final String id;
  final String projectId;
  final String jobKind;
  final String workerRole;
  final String? mcpServer;
  final String? mcpTool;
  final String status;
  final String promptText;
  final String paramsJson;
  final String? seed;
  final String? sourceAssetId;
  final String? outputAssetId;
  final double? costUsd;
  final String? errorMessage;
  final int createdAtMs;
  final int? completedAtMs;
  final StudioJobActivityInfo? activity;

  Map<String, dynamic>? get _decodedParams {
    try {
      final decoded = jsonDecode(paramsJson);
      if (decoded is Map) {
        return Map<String, dynamic>.from(decoded);
      }
    } catch (_) {}
    return null;
  }

  String? _trimmedParam(String key) {
    final value = _decodedParams?[key]?.toString().trim();
    return (value == null || value.isEmpty) ? null : value;
  }

  String? get changeRequestId => _trimmedParam('changeRequestId');
  String? get changeRequestTitle => _trimmedParam('changeRequestTitle');
  String? get changeRequestIssueKey => _trimmedParam('changeRequestIssueKey');
  String? get subtaskId => _trimmedParam('subtaskId');
  String? get subtaskTitle => _trimmedParam('subtaskTitle');
  String? get subtaskKind => _trimmedParam('subtaskKind');
  String? get assistantOutput => _trimmedParam('assistantOutput');

  List<StudioCrLogEntryInfo> get embeddedLogs {
    final raw = _decodedParams?['logs'];
    if (raw is! List) return const [];
    final linkedSubtaskId = subtaskId;
    return raw
        .whereType<Map>()
        .map((item) {
          final map = Map<String, dynamic>.from(item);
          final entry = StudioCrLogEntryInfo.fromJson(map);
          if (entry.jobId != null && entry.subtaskId != null) {
            return entry;
          }
          return StudioCrLogEntryInfo(
            timestampMs: entry.timestampMs,
            level: entry.level,
            source: entry.source,
            message: entry.message,
            jobId: entry.jobId ?? id,
            subtaskId: entry.subtaskId ?? linkedSubtaskId,
          );
        })
        .toList(growable: false);
  }

  factory StudioJobInfo.fromJson(Map<String, dynamic> json) {
    return StudioJobInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      jobKind: json['jobKind']?.toString() ?? 'generate',
      workerRole: json['workerRole']?.toString() ?? '',
      mcpServer: json['mcpServer']?.toString(),
      mcpTool: json['mcpTool']?.toString(),
      status: json['status']?.toString() ?? 'queued',
      promptText: json['promptText']?.toString() ?? '',
      paramsJson: json['paramsJson']?.toString() ?? '{}',
      seed: json['seed']?.toString(),
      sourceAssetId: json['sourceAssetId']?.toString(),
      outputAssetId: json['outputAssetId']?.toString(),
      costUsd: (json['costUsd'] as num?)?.toDouble(),
      errorMessage: json['errorMessage']?.toString(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      completedAtMs: (json['completedAtMs'] as num?)?.toInt(),
      activity: json['activity'] is Map
          ? StudioJobActivityInfo.fromJson(
              Map<String, dynamic>.from(json['activity'] as Map),
            )
          : null,
    );
  }
}

class StudioMcpPresetInfo {
  const StudioMcpPresetInfo({
    required this.id,
    required this.name,
    required this.category,
    required this.kind,
    required this.transports,
    required this.authModes,
    required this.defaultApprovalMode,
    required this.isOpenWeights,
    required this.estimatedUnitCostUsd,
    required this.requiresExplicitApproval,
    required this.enabled,
    required this.configured,
    required this.trusted,
    required this.status,
    required this.hasCredentials,
    this.detail,
  });

  final String id;
  final String name;
  final String category;
  final String kind;
  final List<String> transports;
  final List<String> authModes;
  final String defaultApprovalMode;
  final bool isOpenWeights;
  final double estimatedUnitCostUsd;
  final bool requiresExplicitApproval;
  final bool enabled;
  final bool configured;
  final bool trusted;
  final String status;
  final bool hasCredentials;
  final String? detail;

  factory StudioMcpPresetInfo.fromJson(Map<String, dynamic> json) {
    return StudioMcpPresetInfo(
      id: json['id']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      category: json['category']?.toString() ?? 'custom',
      kind: json['kind']?.toString() ?? 'generator',
      transports: (json['transports'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      authModes: (json['authModes'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      defaultApprovalMode: json['defaultApprovalMode']?.toString() ?? 'ask',
      isOpenWeights: json['isOpenWeights'] == true,
      estimatedUnitCostUsd:
          (json['estimatedUnitCostUsd'] as num?)?.toDouble() ?? 0.0,
      requiresExplicitApproval: json['requiresExplicitApproval'] == true,
      enabled: json['enabled'] == true,
      configured: json['configured'] == true,
      trusted: json['trusted'] == true,
      status: json['status']?.toString() ?? 'disabled',
      hasCredentials: json['hasCredentials'] == true,
      detail: json['detail']?.toString(),
    );
  }
}

class StudioChatEntryInfo {
  const StudioChatEntryInfo({
    required this.id,
    required this.kind,
    required this.role,
    required this.text,
    this.reasoning,
    this.toolName,
    this.args,
    this.output,
    this.editDiff = const <AgentUnifiedLine>[],
    this.status,
    required this.atMs,
  });

  final String id;
  final String kind;
  final String role;
  final String text;
  final String? reasoning;
  final String? toolName;
  final String? args;
  final String? output;
  final List<AgentUnifiedLine> editDiff;
  final String? status;
  final int atMs;

  factory StudioChatEntryInfo.fromJson(Map<String, dynamic> json) {
    final rawDiff = json['editDiff'] as List<dynamic>? ?? const [];
    return StudioChatEntryInfo(
      id: json['id']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'system',
      role: json['role']?.toString() ?? 'system',
      text: json['text']?.toString() ?? '',
      reasoning: json['reasoning']?.toString(),
      toolName: json['toolName']?.toString(),
      args: json['args']?.toString(),
      output: json['output']?.toString(),
      editDiff: rawDiff
          .whereType<Map>()
          .map((e) => AgentUnifiedLine.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      status: json['status']?.toString(),
      atMs: (json['atMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioChatApprovalInfo {
  const StudioChatApprovalInfo({
    required this.requestId,
    required this.toolName,
    required this.summary,
    this.effect,
  });

  final String requestId;
  final String toolName;
  final String summary;
  final String? effect;

  factory StudioChatApprovalInfo.fromJson(Map<String, dynamic> json) {
    return StudioChatApprovalInfo(
      requestId: json['requestId']?.toString() ?? '',
      toolName: json['toolName']?.toString() ?? '',
      summary: json['summary']?.toString() ?? '',
      effect: json['effect']?.toString(),
    );
  }
}

class StudioChatStateInfo {
  const StudioChatStateInfo({
    required this.projectId,
    this.threadId,
    this.sessionId,
    required this.roleId,
    required this.roleLabel,
    required this.provider,
    required this.model,
    this.effort,
    this.temperature,
    this.acpPreset,
    this.approvalMode = 'auto',
    required this.status,
    this.activeTool,
    this.streamingText = '',
    this.streamingReasoning = '',
    this.entries = const [],
    this.pendingApprovals = const [],
    this.pendingQuestions = const [],
    this.error,
  });

  final String projectId;
  final String? threadId;
  final String? sessionId;
  final String roleId;
  final String roleLabel;
  final String provider;
  final String model;
  final String? effort;
  final double? temperature;
  final String? acpPreset;
  final String approvalMode;
  final String status;
  final String? activeTool;
  final String streamingText;
  final String streamingReasoning;
  final List<StudioChatEntryInfo> entries;
  final List<StudioChatApprovalInfo> pendingApprovals;
  final List<StudioChatQuestionInfo> pendingQuestions;
  final String? error;

  factory StudioChatStateInfo.fromJson(Map<String, dynamic> json) {
    return StudioChatStateInfo(
      projectId: json['projectId']?.toString() ?? '',
      threadId: json['threadId']?.toString(),
      sessionId: json['sessionId']?.toString(),
      roleId: json['roleId']?.toString() ?? 'director',
      roleLabel: json['roleLabel']?.toString() ?? 'Director',
      provider: json['provider']?.toString() ?? '',
      model: json['model']?.toString() ?? '',
      effort: json['effort']?.toString(),
      temperature: (json['temperature'] as num?)?.toDouble(),
      acpPreset: json['acpPreset']?.toString(),
      approvalMode: json['approvalMode']?.toString() ?? 'auto',
      status: json['status']?.toString() ?? 'idle',
      activeTool: json['activeTool']?.toString(),
      streamingText: json['streamingText']?.toString() ?? '',
      streamingReasoning: json['streamingReasoning']?.toString() ?? '',
      entries: (json['entries'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioChatEntryInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      pendingApprovals: (json['pendingApprovals'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                StudioChatApprovalInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      pendingQuestions: (json['pendingQuestions'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                StudioChatQuestionInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      error: json['error']?.toString(),
    );
  }
}

class StudioChatQuestionOptionInfo {
  const StudioChatQuestionOptionInfo({
    required this.label,
    this.description = '',
  });

  final String label;
  final String description;

  factory StudioChatQuestionOptionInfo.fromJson(Map<String, dynamic> json) {
    return StudioChatQuestionOptionInfo(
      label: json['label']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
    );
  }
}

class StudioChatQuestionPromptInfo {
  const StudioChatQuestionPromptInfo({
    required this.header,
    required this.question,
    this.options = const [],
    this.multiSelect = false,
  });

  final String header;
  final String question;
  final List<StudioChatQuestionOptionInfo> options;
  final bool multiSelect;

  factory StudioChatQuestionPromptInfo.fromJson(Map<String, dynamic> json) {
    return StudioChatQuestionPromptInfo(
      header: json['header']?.toString() ?? '',
      question: json['question']?.toString() ?? '',
      options: (json['options'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioChatQuestionOptionInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
      multiSelect: json['multiSelect'] == true,
    );
  }
}

class StudioChatQuestionInfo {
  const StudioChatQuestionInfo({
    required this.requestId,
    this.questions = const [],
  });

  final String requestId;
  final List<StudioChatQuestionPromptInfo> questions;

  factory StudioChatQuestionInfo.fromJson(Map<String, dynamic> json) {
    return StudioChatQuestionInfo(
      requestId: json['requestId']?.toString() ?? '',
      questions: (json['questions'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioChatQuestionPromptInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
    );
  }
}

class StudioQuestionAnswerItem {
  const StudioQuestionAnswerItem({
    required this.header,
    this.selected = const [],
  });

  final String header;
  final List<String> selected;

  Map<String, dynamic> toJson() => {'header': header, 'selected': selected};
}

class StudioThreadInfo {
  const StudioThreadInfo({
    required this.id,
    required this.projectId,
    required this.kind,
    this.roleId,
    this.changeRequestId,
    this.sessionId,
    required this.title,
    required this.status,
    this.worktreePath,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
  });

  final String id;
  final String projectId;
  final String kind;
  final String? roleId;
  final String? changeRequestId;
  final String? sessionId;
  final String title;
  final String status;
  final String? worktreePath;
  final int createdAtMs;
  final int updatedAtMs;

  factory StudioThreadInfo.fromJson(Map<String, dynamic> json) {
    return StudioThreadInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'director',
      roleId: json['roleId']?.toString(),
      changeRequestId: json['changeRequestId']?.toString(),
      sessionId: json['sessionId']?.toString(),
      title: json['title']?.toString() ?? 'Thread',
      status: json['status']?.toString() ?? 'idle',
      worktreePath: json['worktreePath']?.toString(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioCompactReplaceThreadResult {
  const StudioCompactReplaceThreadResult({
    required this.thread,
    this.memorySummary,
    this.memorySaved = false,
  });

  final StudioThreadInfo thread;
  final String? memorySummary;
  final bool memorySaved;

  factory StudioCompactReplaceThreadResult.fromJson(Map<String, dynamic> json) {
    final rawThread = json['thread'];
    return StudioCompactReplaceThreadResult(
      thread: StudioThreadInfo.fromJson(
        rawThread is Map
            ? Map<String, dynamic>.from(rawThread)
            : const <String, dynamic>{},
      ),
      memorySummary: json['memorySummary']?.toString(),
      memorySaved: json['memorySaved'] == true,
    );
  }
}

class StudioNeedsReviewApprovalInfo {
  const StudioNeedsReviewApprovalInfo({
    required this.projectId,
    this.threadId,
    this.jobId,
    required this.sessionId,
    required this.roleId,
    required this.requestId,
    required this.toolName,
    required this.summary,
    this.effect,
  });

  final String projectId;
  final String? threadId;
  final String? jobId;
  final String sessionId;
  final String roleId;
  final String requestId;
  final String toolName;
  final String summary;
  final String? effect;

  factory StudioNeedsReviewApprovalInfo.fromJson(Map<String, dynamic> json) {
    return StudioNeedsReviewApprovalInfo(
      projectId: json['projectId']?.toString() ?? '',
      threadId: json['threadId']?.toString(),
      jobId: json['jobId']?.toString(),
      sessionId: json['sessionId']?.toString() ?? '',
      roleId: json['roleId']?.toString() ?? 'director',
      requestId: json['requestId']?.toString() ?? '',
      toolName: json['toolName']?.toString() ?? '',
      summary: json['summary']?.toString() ?? '',
      effect: json['effect']?.toString(),
    );
  }
}

class StudioNeedsReviewQuestionInfo {
  const StudioNeedsReviewQuestionInfo({
    required this.projectId,
    this.threadId,
    this.jobId,
    required this.sessionId,
    required this.roleId,
    required this.requestId,
    this.questions = const [],
  });

  final String projectId;
  final String? threadId;
  final String? jobId;
  final String sessionId;
  final String roleId;
  final String requestId;
  final List<StudioChatQuestionPromptInfo> questions;

  factory StudioNeedsReviewQuestionInfo.fromJson(Map<String, dynamic> json) {
    return StudioNeedsReviewQuestionInfo(
      projectId: json['projectId']?.toString() ?? '',
      threadId: json['threadId']?.toString(),
      jobId: json['jobId']?.toString(),
      sessionId: json['sessionId']?.toString() ?? '',
      roleId: json['roleId']?.toString() ?? 'director',
      requestId: json['requestId']?.toString() ?? '',
      questions: (json['questions'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioChatQuestionPromptInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
    );
  }
}

class StudioNetworkPolicyInfo {
  const StudioNetworkPolicyInfo({
    this.mode = 'deny',
    this.allowlist = const [],
  });

  final String mode;
  final List<String> allowlist;

  factory StudioNetworkPolicyInfo.fromJson(Map<String, dynamic> json) {
    return StudioNetworkPolicyInfo(
      mode: json['mode']?.toString() ?? 'deny',
      allowlist: (json['allowlist'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
    );
  }
}

class StudioBinaryStatusInfo {
  const StudioBinaryStatusInfo({
    required this.id,
    required this.label,
    required this.description,
    required this.replaces,
    required this.executable,
    required this.preferredRelPath,
    required this.source,
    this.resolvedPath,
    required this.projectBinPath,
    this.cacheBinPath,
    this.recommendedHosts = const [],
    this.installable = false,
  });

  final String id;
  final String label;
  final String description;
  final String replaces;
  final String executable;
  final String preferredRelPath;
  final String source;
  final String? resolvedPath;
  final String projectBinPath;
  final String? cacheBinPath;
  final List<String> recommendedHosts;
  final bool installable;

  bool get isInstalledInProject => source == 'project';

  factory StudioBinaryStatusInfo.fromJson(Map<String, dynamic> json) {
    return StudioBinaryStatusInfo(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      replaces: json['replaces']?.toString() ?? '',
      executable: json['executable']?.toString() ?? '',
      preferredRelPath: json['preferredRelPath']?.toString() ?? '',
      source: json['source']?.toString() ?? 'none',
      resolvedPath: json['resolvedPath']?.toString(),
      projectBinPath: json['projectBinPath']?.toString() ?? '',
      cacheBinPath: json['cacheBinPath']?.toString(),
      recommendedHosts: (json['recommendedHosts'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      installable: json['installable'] == true,
    );
  }
}

class StudioPermissionRequestInfo {
  const StudioPermissionRequestInfo({
    required this.id,
    required this.projectId,
    this.threadId,
    required this.roleId,
    required this.kind,
    required this.target,
    this.reason = '',
    this.status = 'pending',
    this.decisionNote,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
  });

  final String id;
  final String projectId;
  final String? threadId;
  final String roleId;
  final String kind;
  final String target;
  final String reason;
  final String status;
  final String? decisionNote;
  final int createdAtMs;
  final int updatedAtMs;

  factory StudioPermissionRequestInfo.fromJson(Map<String, dynamic> json) {
    return StudioPermissionRequestInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      threadId: json['threadId']?.toString(),
      roleId: json['roleId']?.toString() ?? 'director',
      kind: json['kind']?.toString() ?? 'network',
      target: json['target']?.toString() ?? '',
      reason: json['reason']?.toString() ?? '',
      status: json['status']?.toString() ?? 'pending',
      decisionNote: json['decisionNote']?.toString(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioAutomationPolicyInfo {
  const StudioAutomationPolicyInfo({
    this.mode = 'autonomous',
    this.autoCommit = true,
    this.maxReviewRounds = 3,
    this.reviewerRole = 'critic-qa',
    this.verifyCommands = const [],
  });

  final String mode;
  final bool autoCommit;
  final int maxReviewRounds;
  final String reviewerRole;
  final List<String> verifyCommands;

  factory StudioAutomationPolicyInfo.fromJson(Map<String, dynamic> json) {
    return StudioAutomationPolicyInfo(
      mode: json['mode']?.toString() ?? 'autonomous',
      autoCommit: json['autoCommit'] is bool
          ? json['autoCommit'] as bool
          : true,
      maxReviewRounds: (json['maxReviewRounds'] as num?)?.toInt() ?? 3,
      reviewerRole: json['reviewerRole']?.toString() ?? 'critic-qa',
      verifyCommands:
          (json['verifyCommands'] as List?)
              ?.map((e) => e.toString())
              .toList(growable: false) ??
          const [],
    );
  }
}

class StudioGitCommitInfo {
  const StudioGitCommitInfo({
    required this.committed,
    this.commitOid,
    this.shortOid,
    this.message,
    this.filesCommitted = 0,
  });

  final bool committed;
  final String? commitOid;
  final String? shortOid;
  final String? message;
  final int filesCommitted;

  factory StudioGitCommitInfo.fromJson(Map<String, dynamic> json) {
    return StudioGitCommitInfo(
      committed: json['committed'] == true,
      commitOid: json['commitOid']?.toString(),
      shortOid: json['shortOid']?.toString(),
      message: json['message']?.toString(),
      filesCommitted: (json['filesCommitted'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioNeedsReviewChangeRequestInfo {
  const StudioNeedsReviewChangeRequestInfo({
    required this.id,
    this.issueKey = '',
    required this.title,
    this.status = 'in_review',
    this.attentionReason,
    this.executionMode = 'checkpoint_direct',
    this.reviewRound = 0,
    this.maxReviewRounds = 3,
    this.reviewerRunning = false,
    this.lastReviewVerdict,
    this.lastReviewSummary,
    this.subtasksCompleted = 0,
    this.subtasksTotal = 0,
    this.filesChanged = 0,
    this.updatedAtMs = 0,
  });

  final String id;
  final String issueKey;
  final String title;
  final String status;
  final String? attentionReason;
  final String executionMode;
  final int reviewRound;
  final int maxReviewRounds;
  final bool reviewerRunning;
  final String? lastReviewVerdict;
  final String? lastReviewSummary;
  final int subtasksCompleted;
  final int subtasksTotal;
  final int filesChanged;
  final int updatedAtMs;

  factory StudioNeedsReviewChangeRequestInfo.fromJson(
    Map<String, dynamic> json,
  ) {
    return StudioNeedsReviewChangeRequestInfo(
      id: json['id']?.toString() ?? '',
      issueKey: json['issueKey']?.toString() ?? '',
      title: json['title']?.toString() ?? '',
      status: json['status']?.toString() ?? 'in_review',
      attentionReason: json['attentionReason']?.toString(),
      executionMode: json['executionMode']?.toString() ?? 'auto',
      reviewRound: (json['reviewRound'] as num?)?.toInt() ?? 0,
      maxReviewRounds: (json['maxReviewRounds'] as num?)?.toInt() ?? 3,
      reviewerRunning: json['reviewerRunning'] == true,
      lastReviewVerdict: json['lastReviewVerdict']?.toString(),
      lastReviewSummary: json['lastReviewSummary']?.toString(),
      subtasksCompleted: (json['subtasksCompleted'] as num?)?.toInt() ?? 0,
      subtasksTotal: (json['subtasksTotal'] as num?)?.toInt() ?? 0,
      filesChanged: (json['filesChanged'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioNeedsReviewInfo {
  const StudioNeedsReviewInfo({
    this.approvals = const [],
    this.questions = const [],
    this.changeRequestsInReview = const [],
    this.changeRequests = const [],
    this.permissionRequests = const [],
  });

  final List<StudioNeedsReviewApprovalInfo> approvals;
  final List<StudioNeedsReviewQuestionInfo> questions;
  final List<String> changeRequestsInReview;
  final List<StudioNeedsReviewChangeRequestInfo> changeRequests;
  final List<StudioPermissionRequestInfo> permissionRequests;

  int get totalCount =>
      approvals.length +
      questions.length +
      (changeRequests.isNotEmpty
          ? changeRequests.length
          : changeRequestsInReview.length) +
      permissionRequests.length;

  factory StudioNeedsReviewInfo.fromJson(Map<String, dynamic> json) {
    return StudioNeedsReviewInfo(
      approvals: (json['approvals'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioNeedsReviewApprovalInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
      questions: (json['questions'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioNeedsReviewQuestionInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
      changeRequestsInReview:
          (json['changeRequestsInReview'] as List<dynamic>? ?? const [])
              .map((e) => e.toString())
              .toList(growable: false),
      changeRequests: (json['changeRequests'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioNeedsReviewChangeRequestInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
      permissionRequests:
          (json['permissionRequests'] as List<dynamic>? ?? const [])
              .whereType<Map>()
              .map(
                (e) => StudioPermissionRequestInfo.fromJson(
                  Map<String, dynamic>.from(e),
                ),
              )
              .toList(growable: false),
    );
  }
}

class StudioConstitutionDiffLineInfo {
  const StudioConstitutionDiffLineInfo({
    required this.kind,
    required this.text,
  });

  final String kind;
  final String text;

  factory StudioConstitutionDiffLineInfo.fromJson(Map<String, dynamic> json) {
    return StudioConstitutionDiffLineInfo(
      kind: json['kind']?.toString() ?? 'context',
      text: json['text']?.toString() ?? '',
    );
  }
}

class StudioConstitutionProposalInfo {
  const StudioConstitutionProposalInfo({
    required this.baseSha256,
    required this.currentVersion,
    required this.proposedContent,
    this.diffLines = const [],
    required this.generatedBy,
  });

  final String baseSha256;
  final int currentVersion;
  final String proposedContent;
  final List<StudioConstitutionDiffLineInfo> diffLines;
  final String generatedBy;

  factory StudioConstitutionProposalInfo.fromJson(Map<String, dynamic> json) {
    return StudioConstitutionProposalInfo(
      baseSha256: json['baseSha256']?.toString() ?? '',
      currentVersion: (json['currentVersion'] as num?)?.toInt() ?? 0,
      proposedContent: json['proposedContent']?.toString() ?? '',
      diffLines: (json['diffLines'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioConstitutionDiffLineInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
      generatedBy: json['generatedBy']?.toString() ?? 'structured',
    );
  }
}

class StudioRoleInstructionsInfo {
  const StudioRoleInstructionsInfo({
    required this.projectId,
    required this.roleId,
    required this.relPath,
    required this.content,
  });

  final String projectId;
  final String roleId;
  final String relPath;
  final String content;

  factory StudioRoleInstructionsInfo.fromJson(Map<String, dynamic> json) {
    return StudioRoleInstructionsInfo(
      projectId: json['projectId']?.toString() ?? '',
      roleId: json['roleId']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      content: json['content']?.toString() ?? '',
    );
  }
}

class StudioCustomToolInfo {
  const StudioCustomToolInfo({
    required this.id,
    required this.description,
    required this.command,
    this.args = const [],
    this.enabled = true,
    this.effect = 'execute',
    this.timeoutMs = 30000,
  });

  final String id;
  final String description;
  final String command;
  final List<String> args;
  final bool enabled;
  final String effect;
  final int timeoutMs;

  factory StudioCustomToolInfo.fromJson(Map<String, dynamic> json) {
    return StudioCustomToolInfo(
      id: json['id']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      command: json['command']?.toString() ?? '',
      args: (json['args'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      enabled: json['enabled'] != false,
      effect: json['effect']?.toString() ?? 'execute',
      timeoutMs: (json['timeoutMs'] as num?)?.toInt() ?? 30000,
    );
  }

  Map<String, dynamic> toJson() => {
    'id': id,
    'description': description,
    'command': command,
    'args': args,
    'enabled': enabled,
    'effect': effect,
    'timeoutMs': timeoutMs,
  };
}

class StudioSkillInfo {
  const StudioSkillInfo({
    required this.id,
    required this.description,
    required this.relPath,
    this.source = '.meerai',
    this.modelInvocable = true,
  });

  final String id;
  final String description;
  final String relPath;
  final String source;
  final bool modelInvocable;

  factory StudioSkillInfo.fromJson(Map<String, dynamic> json) {
    return StudioSkillInfo(
      id: json['id']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      relPath: json['relPath']?.toString() ?? '',
      source: json['source']?.toString() ?? '.meerai',
      modelInvocable: json['modelInvocable'] != false,
    );
  }
}

class StudioMilestoneInfo {
  const StudioMilestoneInfo({
    required this.id,
    required this.projectId,
    required this.title,
    this.description = '',
    this.status = 'planned',
    this.sortOrder = 0,
    this.targetDate,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
  });

  final String id;
  final String projectId;
  final String title;
  final String description;
  final String status;
  final int sortOrder;
  final String? targetDate;
  final int createdAtMs;
  final int updatedAtMs;

  factory StudioMilestoneInfo.fromJson(Map<String, dynamic> json) {
    return StudioMilestoneInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      title: json['title']?.toString() ?? '',
      description: json['description']?.toString() ?? '',
      status: json['status']?.toString() ?? 'planned',
      sortOrder: (json['sortOrder'] as num?)?.toInt() ?? 0,
      targetDate: json['targetDate']?.toString(),
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioBoardColumnInfo {
  const StudioBoardColumnInfo({
    required this.id,
    required this.label,
    this.sortOrder = 0,
  });

  final String id;
  final String label;
  final int sortOrder;

  static const Set<String> builtInIds = {
    'backlog',
    'todo',
    'in_progress',
    'in_review',
    'done',
  };

  static const List<StudioBoardColumnInfo> defaultColumns = [
    StudioBoardColumnInfo(id: 'backlog', label: 'Backlog', sortOrder: 0),
    StudioBoardColumnInfo(id: 'todo', label: 'To Do', sortOrder: 1),
    StudioBoardColumnInfo(
      id: 'in_progress',
      label: 'In Progress',
      sortOrder: 2,
    ),
    StudioBoardColumnInfo(id: 'in_review', label: 'In Review', sortOrder: 3),
    StudioBoardColumnInfo(id: 'done', label: 'Done', sortOrder: 4),
  ];

  bool get isBuiltIn => builtInIds.contains(id);

  StudioBoardColumnInfo copyWith({String? id, String? label, int? sortOrder}) {
    return StudioBoardColumnInfo(
      id: id ?? this.id,
      label: label ?? this.label,
      sortOrder: sortOrder ?? this.sortOrder,
    );
  }

  factory StudioBoardColumnInfo.fromJson(Map<String, dynamic> json) {
    return StudioBoardColumnInfo(
      id: json['id']?.toString() ?? '',
      label: json['label']?.toString() ?? '',
      sortOrder: (json['sortOrder'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioContextSnapshot {
  const StudioContextSnapshot({
    this.contextWindowTokens = 0,
    this.highWatermarkTokens = 0,
    this.estimatedTotalTokens = 0,
  });

  final int contextWindowTokens;
  final int highWatermarkTokens;
  final int estimatedTotalTokens;

  int get availableTokens => contextWindowTokens > estimatedTotalTokens
      ? contextWindowTokens - estimatedTotalTokens
      : 0;

  double get usedRatio => contextWindowTokens <= 0
      ? 0.0
      : (estimatedTotalTokens / contextWindowTokens).clamp(0.0, 1.0);

  bool get overHighWatermark =>
      highWatermarkTokens > 0 && estimatedTotalTokens >= highWatermarkTokens;

  factory StudioContextSnapshot.fromJson(Map<String, dynamic> json) {
    return StudioContextSnapshot(
      contextWindowTokens: (json['contextWindowTokens'] as num?)?.toInt() ?? 0,
      highWatermarkTokens: (json['highWatermarkTokens'] as num?)?.toInt() ?? 0,
      estimatedTotalTokens:
          (json['estimatedTotalTokens'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioCrSubtaskInfo {
  const StudioCrSubtaskInfo({
    required this.id,
    required this.changeRequestId,
    required this.projectId,
    required this.roleId,
    required this.title,
    this.promptText = '',
    this.dependsOn = const [],
    this.status = 'pending',
    this.kind = 'implementation',
    this.sortOrder = 0,
    this.jobId,
    this.threadId,
    this.outputPaths = const [],
    this.handoffNote,
    this.costUsd = 0.0,
    this.createdAtMs = 0,
    this.completedAtMs,
    this.context,
  });

  final String id;
  final String changeRequestId;
  final String projectId;
  final String roleId;
  final String title;
  final String promptText;
  final List<String> dependsOn;
  final String status;
  final String kind;
  final int sortOrder;
  final String? jobId;
  final String? threadId;
  final List<String> outputPaths;
  final String? handoffNote;
  final double costUsd;
  final int createdAtMs;
  final int? completedAtMs;
  final StudioContextSnapshot? context;

  StudioCrSubtaskInfo copyWith({
    String? id,
    String? changeRequestId,
    String? projectId,
    String? roleId,
    String? title,
    String? promptText,
    List<String>? dependsOn,
    String? status,
    String? kind,
    int? sortOrder,
    String? jobId,
    String? threadId,
    List<String>? outputPaths,
    String? handoffNote,
    double? costUsd,
    int? createdAtMs,
    int? completedAtMs,
    StudioContextSnapshot? context,
  }) {
    return StudioCrSubtaskInfo(
      id: id ?? this.id,
      changeRequestId: changeRequestId ?? this.changeRequestId,
      projectId: projectId ?? this.projectId,
      roleId: roleId ?? this.roleId,
      title: title ?? this.title,
      promptText: promptText ?? this.promptText,
      dependsOn: dependsOn ?? this.dependsOn,
      status: status ?? this.status,
      kind: kind ?? this.kind,
      sortOrder: sortOrder ?? this.sortOrder,
      jobId: jobId ?? this.jobId,
      threadId: threadId ?? this.threadId,
      outputPaths: outputPaths ?? this.outputPaths,
      handoffNote: handoffNote ?? this.handoffNote,
      costUsd: costUsd ?? this.costUsd,
      createdAtMs: createdAtMs ?? this.createdAtMs,
      completedAtMs: completedAtMs ?? this.completedAtMs,
      context: context ?? this.context,
    );
  }

  factory StudioCrSubtaskInfo.fromJson(Map<String, dynamic> json) {
    final ctxJson = json['context'];
    return StudioCrSubtaskInfo(
      id: json['id']?.toString() ?? '',
      changeRequestId: json['changeRequestId']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      roleId: json['roleId']?.toString() ?? 'director',
      title: json['title']?.toString() ?? '',
      promptText: json['promptText']?.toString() ?? '',
      dependsOn: (json['dependsOn'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      status: json['status']?.toString() ?? 'pending',
      kind: json['kind']?.toString() ?? 'implementation',
      sortOrder: (json['sortOrder'] as num?)?.toInt() ?? 0,
      jobId: json['jobId']?.toString(),
      threadId: json['threadId']?.toString(),
      outputPaths: (json['outputPaths'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      handoffNote: json['handoffNote']?.toString(),
      costUsd: (json['costUsd'] as num?)?.toDouble() ?? 0.0,
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      completedAtMs: (json['completedAtMs'] as num?)?.toInt(),
      context: ctxJson is Map
          ? StudioContextSnapshot.fromJson(Map<String, dynamic>.from(ctxJson))
          : null,
    );
  }
}

class StudioTicketCommitInfo {
  const StudioTicketCommitInfo({
    required this.sha,
    required this.shortSha,
    this.summary = '',
    this.committedAtMs = 0,
  });

  final String sha;
  final String shortSha;
  final String summary;
  final int committedAtMs;

  factory StudioTicketCommitInfo.fromJson(Map<String, dynamic> json) {
    final sha = json['sha']?.toString() ?? '';
    final short = json['shortSha']?.toString() ?? '';
    return StudioTicketCommitInfo(
      sha: sha,
      shortSha: short.isNotEmpty
          ? short
          : (sha.length > 7 ? sha.substring(0, 7) : sha),
      summary: json['summary']?.toString() ?? '',
      committedAtMs: (json['committedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioChangeRequestInfo {
  const StudioChangeRequestInfo({
    required this.id,
    required this.projectId,
    this.issueKey = '',
    this.milestoneId,
    this.repoAlias,
    required this.title,
    this.brief = '',
    this.acceptanceCriteria = const [],
    this.acceptanceCriteriaDone = const [],
    this.dependsOn = const [],
    this.ownedPaths = const [],
    this.requirementBlockers = const [],
    this.reviewQueuePosition,
    this.status = 'planned',
    this.attentionReason,
    this.priority = 'medium',
    this.assignee,
    this.columnId,
    this.origin = 'operator',
    this.executionMode = 'checkpoint_direct',
    this.worktreePath,
    this.baseCheckpointId,
    this.headCheckpointId,
    this.threadId,
    this.commitSha,
    this.commits = const [],
    this.reviewRound = 0,
    this.lastReviewVerdict,
    this.lastReviewSummary,
    this.sortOrder = 0,
    this.subtasks = const [],
    this.totalCostUsd = 0.0,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
  });

  final String id;
  final String projectId;
  final String issueKey;
  final String? milestoneId;
  final String? repoAlias;
  final String title;
  final String brief;
  final List<String> acceptanceCriteria;
  final List<bool> acceptanceCriteriaDone;
  final List<String> dependsOn;

  bool isAcceptanceCriterionDone(int index) {
    if (status == 'applied' || lastReviewVerdict == 'approved') return true;
    if (index >= 0 && index < acceptanceCriteriaDone.length) {
      return acceptanceCriteriaDone[index];
    }
    return false;
  }

  final List<String> ownedPaths;
  final List<StudioRequirementBlockerInfo> requirementBlockers;
  final int? reviewQueuePosition;

  List<StudioRequirementBlockerInfo> get openRequirementBlockers =>
      requirementBlockers.where((b) => b.isOpen).toList(growable: false);

  bool get isRequirementBlocked =>
      status == 'blocked' || requirementBlockers.any((b) => b.isOpen);

  String? get attentionLabel => switch (attentionReason) {
    'needs_operator' => 'Needs your decision',
    'work_incomplete' => 'Work incomplete',
    'review_stalled' => 'Review stalled',
    'review_exhausted' => 'Review rounds used up',
    'review_failed' => 'Review failed',
    'apply_failed' => 'Apply failed',
    'subtask_failed' => 'Worker failed',
    'provider_unavailable' => 'Provider unavailable',
    'budget_exceeded' => 'Budget exceeded',
    'interrupted' => 'Interrupted',
    _ => null,
  };
  final String status;
  final String? attentionReason;
  final String priority;
  final String? assignee;
  final String? columnId;
  final String origin;
  final String executionMode;
  final String? worktreePath;
  final String? baseCheckpointId;
  final String? headCheckpointId;
  final String? threadId;
  final String? commitSha;
  final List<StudioTicketCommitInfo> commits;
  final int reviewRound;
  final String? lastReviewVerdict;
  final String? lastReviewSummary;
  final int sortOrder;
  final List<StudioCrSubtaskInfo> subtasks;
  final double totalCostUsd;
  final int createdAtMs;
  final int updatedAtMs;

  StudioChangeRequestInfo copyWith({
    String? id,
    String? projectId,
    String? issueKey,
    String? milestoneId,
    String? repoAlias,
    String? title,
    String? brief,
    List<String>? acceptanceCriteria,
    List<bool>? acceptanceCriteriaDone,
    List<String>? dependsOn,
    List<String>? ownedPaths,
    List<StudioRequirementBlockerInfo>? requirementBlockers,
    int? reviewQueuePosition,
    bool clearReviewQueuePosition = false,
    String? status,
    String? attentionReason,
    bool clearAttentionReason = false,
    String? priority,
    String? assignee,
    bool clearAssignee = false,
    String? columnId,
    bool clearColumnId = false,
    String? origin,
    String? executionMode,
    String? worktreePath,
    String? baseCheckpointId,
    String? headCheckpointId,
    String? threadId,
    String? commitSha,
    List<StudioTicketCommitInfo>? commits,
    int? reviewRound,
    String? lastReviewVerdict,
    String? lastReviewSummary,
    int? sortOrder,
    List<StudioCrSubtaskInfo>? subtasks,
    double? totalCostUsd,
    int? createdAtMs,
    int? updatedAtMs,
  }) {
    return StudioChangeRequestInfo(
      id: id ?? this.id,
      projectId: projectId ?? this.projectId,
      issueKey: issueKey ?? this.issueKey,
      milestoneId: milestoneId ?? this.milestoneId,
      repoAlias: repoAlias ?? this.repoAlias,
      title: title ?? this.title,
      brief: brief ?? this.brief,
      acceptanceCriteria: acceptanceCriteria ?? this.acceptanceCriteria,
      acceptanceCriteriaDone:
          acceptanceCriteriaDone ?? this.acceptanceCriteriaDone,
      dependsOn: dependsOn ?? this.dependsOn,
      ownedPaths: ownedPaths ?? this.ownedPaths,
      requirementBlockers: requirementBlockers ?? this.requirementBlockers,
      reviewQueuePosition: clearReviewQueuePosition
          ? null
          : (reviewQueuePosition ?? this.reviewQueuePosition),
      status: status ?? this.status,
      attentionReason: clearAttentionReason
          ? null
          : (attentionReason ?? this.attentionReason),
      priority: priority ?? this.priority,
      assignee: clearAssignee ? null : (assignee ?? this.assignee),
      columnId: clearColumnId ? null : (columnId ?? this.columnId),
      origin: origin ?? this.origin,
      executionMode: executionMode ?? this.executionMode,
      worktreePath: worktreePath ?? this.worktreePath,
      baseCheckpointId: baseCheckpointId ?? this.baseCheckpointId,
      headCheckpointId: headCheckpointId ?? this.headCheckpointId,
      threadId: threadId ?? this.threadId,
      commitSha: commitSha ?? this.commitSha,
      commits: commits ?? this.commits,
      reviewRound: reviewRound ?? this.reviewRound,
      lastReviewVerdict: lastReviewVerdict ?? this.lastReviewVerdict,
      lastReviewSummary: lastReviewSummary ?? this.lastReviewSummary,
      sortOrder: sortOrder ?? this.sortOrder,
      subtasks: subtasks ?? this.subtasks,
      totalCostUsd: totalCostUsd ?? this.totalCostUsd,
      createdAtMs: createdAtMs ?? this.createdAtMs,
      updatedAtMs: updatedAtMs ?? this.updatedAtMs,
    );
  }

  factory StudioChangeRequestInfo.fromJson(Map<String, dynamic> json) {
    final commits = (json['commits'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .map(StudioTicketCommitInfo.fromJson)
        .toList(growable: false);
    final rawCommitSha = json['commitSha']?.toString();
    return StudioChangeRequestInfo(
      id: json['id']?.toString() ?? '',
      projectId: json['projectId']?.toString() ?? '',
      issueKey: json['issueKey']?.toString() ?? '',
      milestoneId: json['milestoneId']?.toString(),
      repoAlias: json['repoAlias']?.toString(),
      title: json['title']?.toString() ?? '',
      brief: json['brief']?.toString() ?? '',
      acceptanceCriteria:
          (json['acceptanceCriteria'] as List<dynamic>? ?? const [])
              .map((e) => e.toString())
              .toList(growable: false),
      acceptanceCriteriaDone:
          (json['acceptanceCriteriaDone'] as List<dynamic>? ?? const [])
              .map((e) => e == true)
              .toList(growable: false),
      dependsOn: (json['dependsOn'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      ownedPaths: (json['ownedPaths'] as List<dynamic>? ?? const [])
          .map((e) => e.toString())
          .toList(growable: false),
      requirementBlockers:
          (json['requirementBlockers'] as List<dynamic>? ?? const [])
              .whereType<Map>()
              .map(
                (e) => StudioRequirementBlockerInfo.fromJson(
                  Map<String, dynamic>.from(e),
                ),
              )
              .toList(growable: false),
      reviewQueuePosition: (json['reviewQueuePosition'] as num?)?.toInt(),
      status: json['status']?.toString() ?? 'planned',
      attentionReason: json['attentionReason']?.toString(),
      priority: json['priority']?.toString() ?? 'medium',
      assignee: json['assignee']?.toString(),
      columnId: json['columnId']?.toString(),
      origin: json['origin']?.toString() ?? 'operator',
      executionMode: json['executionMode']?.toString() ?? 'auto',
      worktreePath: json['worktreePath']?.toString(),
      baseCheckpointId: json['baseCheckpointId']?.toString(),
      headCheckpointId: json['headCheckpointId']?.toString(),
      threadId: json['threadId']?.toString(),
      commitSha: (rawCommitSha != null && rawCommitSha.isNotEmpty)
          ? rawCommitSha
          : (commits.isNotEmpty ? commits.first.sha : null),
      commits: commits,
      reviewRound: (json['reviewRound'] as num?)?.toInt() ?? 0,
      lastReviewVerdict: json['lastReviewVerdict']?.toString(),
      lastReviewSummary: json['lastReviewSummary']?.toString(),
      sortOrder: (json['sortOrder'] as num?)?.toInt() ?? 0,
      subtasks: (json['subtasks'] as List<dynamic>? ?? const [])
          .whereType<Map<String, dynamic>>()
          .map(StudioCrSubtaskInfo.fromJson)
          .toList(growable: false),
      totalCostUsd: (json['totalCostUsd'] as num?)?.toDouble() ?? 0.0,
      createdAtMs: (json['createdAtMs'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updatedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioCrLogEntryInfo {
  const StudioCrLogEntryInfo({
    this.id = 0,
    required this.timestampMs,
    required this.level,
    required this.source,
    required this.message,
    this.jobId,
    this.subtaskId,
  });

  final int id;
  final int timestampMs;
  final String level;
  final String source;
  final String message;
  final String? jobId;
  final String? subtaskId;

  factory StudioCrLogEntryInfo.fromJson(Map<String, dynamic> json) {
    final jobId = json['jobId']?.toString().trim();
    final subtaskId = json['subtaskId']?.toString().trim();
    return StudioCrLogEntryInfo(
      id: (json['id'] as num?)?.toInt() ?? 0,
      timestampMs: (json['timestampMs'] as num?)?.toInt() ?? 0,
      level: json['level']?.toString() ?? 'info',
      source: json['source']?.toString() ?? 'scheduler',
      message: json['message']?.toString() ?? '',
      jobId: (jobId == null || jobId.isEmpty) ? null : jobId,
      subtaskId: (subtaskId == null || subtaskId.isEmpty) ? null : subtaskId,
    );
  }
}

class StudioHistorySearchHitInfo {
  const StudioHistorySearchHitInfo({
    required this.issueKey,
    this.crId,
    required this.title,
    required this.source,
    required this.status,
    this.level,
    required this.snippet,
    required this.timestampMs,
  });

  final String issueKey;
  final String? crId;
  final String title;
  final String source;
  final String status;
  final String? level;
  final String snippet;
  final int timestampMs;

  factory StudioHistorySearchHitInfo.fromJson(Map<String, dynamic> json) {
    return StudioHistorySearchHitInfo(
      issueKey: json['issueKey']?.toString() ?? '',
      crId: json['crId']?.toString(),
      title: json['title']?.toString() ?? '',
      source: json['source']?.toString() ?? 'summary',
      status: json['status']?.toString() ?? 'applied',
      level: json['level']?.toString(),
      snippet: json['snippet']?.toString() ?? '',
      timestampMs: (json['timestampMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class StudioHistoryDocumentInfo {
  const StudioHistoryDocumentInfo({
    required this.issueKey,
    required this.title,
    required this.status,
    required this.content,
    required this.truncated,
  });

  final String issueKey;
  final String title;
  final String status;
  final String content;
  final bool truncated;

  factory StudioHistoryDocumentInfo.fromJson(Map<String, dynamic> json) {
    return StudioHistoryDocumentInfo(
      issueKey: json['issueKey']?.toString() ?? '',
      title: json['title']?.toString() ?? '',
      status: json['status']?.toString() ?? 'applied',
      content: json['content']?.toString() ?? '',
      truncated: json['truncated'] == true,
    );
  }
}

class StudioTicketHistoryEntryInfo {
  const StudioTicketHistoryEntryInfo({
    required this.timestampMs,
    required this.actor,
    required this.kind,
    required this.summary,
  });

  final int timestampMs;
  final String actor;
  final String kind;
  final String summary;

  factory StudioTicketHistoryEntryInfo.fromJson(Map<String, dynamic> json) {
    return StudioTicketHistoryEntryInfo(
      timestampMs: (json['timestampMs'] as num?)?.toInt() ?? 0,
      actor: json['actor']?.toString() ?? 'operator',
      kind: json['kind']?.toString() ?? 'updated',
      summary: json['summary']?.toString() ?? '',
    );
  }
}

class StudioChangeRequestDetailInfo {
  const StudioChangeRequestDetailInfo({
    required this.changeRequest,
    this.subtasks = const [],
    this.jobs = const [],
    this.logs = const [],
    this.hasMoreLogs = false,
    this.totalLogCount = 0,
    this.history = const [],
  });

  final StudioChangeRequestInfo changeRequest;
  final List<StudioCrSubtaskInfo> subtasks;
  final List<StudioJobInfo> jobs;
  final List<StudioCrLogEntryInfo> logs;
  final bool hasMoreLogs;
  final int totalLogCount;
  final List<StudioTicketHistoryEntryInfo> history;

  factory StudioChangeRequestDetailInfo.fromJson(Map<String, dynamic> json) {
    final crJson = json['changeRequest'];
    final logs = (json['logs'] as List<dynamic>? ?? const [])
        .whereType<Map>()
        .map(
          (e) => StudioCrLogEntryInfo.fromJson(Map<String, dynamic>.from(e)),
        )
        .toList(growable: false);
    return StudioChangeRequestDetailInfo(
      changeRequest: StudioChangeRequestInfo.fromJson(
        crJson is Map ? Map<String, dynamic>.from(crJson) : const {},
      ),
      subtasks: (json['subtasks'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioCrSubtaskInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      jobs: (json['jobs'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((e) => StudioJobInfo.fromJson(Map<String, dynamic>.from(e)))
          .toList(growable: false),
      logs: logs,
      hasMoreLogs: json['hasMoreLogs'] == true,
      totalLogCount: (json['totalLogCount'] as num?)?.toInt() ?? logs.length,
      history: (json['history'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioTicketHistoryEntryInfo.fromJson(
              Map<String, dynamic>.from(e),
            ),
          )
          .toList(growable: false),
    );
  }
}

class StudioCrDiffFileInfo {
  const StudioCrDiffFileInfo({
    required this.path,
    required this.kind,
    this.addedLines,
    this.deletedLines,
  });

  final String path;
  final String kind;
  final int? addedLines;
  final int? deletedLines;

  factory StudioCrDiffFileInfo.fromJson(Map<String, dynamic> json) {
    return StudioCrDiffFileInfo(
      path: json['path']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'modified',
      addedLines: (json['addedLines'] as num?)?.toInt(),
      deletedLines: (json['deletedLines'] as num?)?.toInt(),
    );
  }
}

class StudioCrDiffInfo {
  const StudioCrDiffInfo({
    required this.changeRequestId,
    required this.executionMode,
    this.worktreePath,
    this.filesChanged = 0,
    this.files = const [],
    this.patch,
    this.patchTruncated = false,
  });

  final String changeRequestId;
  final String executionMode;
  final String? worktreePath;
  final int filesChanged;
  final List<StudioCrDiffFileInfo> files;
  final String? patch;
  final bool patchTruncated;

  factory StudioCrDiffInfo.fromJson(Map<String, dynamic> json) {
    return StudioCrDiffInfo(
      changeRequestId: json['changeRequestId']?.toString() ?? '',
      executionMode: json['executionMode']?.toString() ?? 'auto',
      worktreePath: json['worktreePath']?.toString(),
      filesChanged: (json['filesChanged'] as num?)?.toInt() ?? 0,
      files: (json['files'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioCrDiffFileInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
      patch: json['patch']?.toString(),
      patchTruncated: json['patchTruncated'] == true,
    );
  }
}

class StudioGitChangeEntryInfo {
  const StudioGitChangeEntryInfo({
    required this.status,
    required this.path,
    this.staged = false,
    this.unstaged = false,
  });

  final String status;
  final String path;
  final bool staged;
  final bool unstaged;

  factory StudioGitChangeEntryInfo.fromJson(Map<String, dynamic> json) {
    return StudioGitChangeEntryInfo(
      status: json['status']?.toString() ?? 'M',
      path: json['path']?.toString() ?? '',
      staged: json['staged'] == true,
      unstaged: json['unstaged'] == true,
    );
  }
}

class StudioGitChangesInfo {
  const StudioGitChangesInfo({
    required this.projectId,
    this.isGitRepo = false,
    this.entries = const [],
  });

  final String projectId;
  final bool isGitRepo;
  final List<StudioGitChangeEntryInfo> entries;

  factory StudioGitChangesInfo.fromJson(Map<String, dynamic> json) {
    return StudioGitChangesInfo(
      projectId: json['projectId']?.toString() ?? '',
      isGitRepo: json['isGitRepo'] == true,
      entries: (json['entries'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) =>
                StudioGitChangeEntryInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class StudioGitDiffCellInfo {
  const StudioGitDiffCellInfo({this.lineNo, required this.text});

  final int? lineNo;
  final String text;

  factory StudioGitDiffCellInfo.fromJson(Map<String, dynamic> json) {
    return StudioGitDiffCellInfo(
      lineNo: (json['lineNo'] as num?)?.toInt(),
      text: json['text']?.toString() ?? '',
    );
  }
}

class StudioGitDiffRowInfo {
  const StudioGitDiffRowInfo({
    required this.kind,
    this.hunkHeader,
    this.left,
    this.right,
  });

  final String kind;
  final String? hunkHeader;
  final StudioGitDiffCellInfo? left;
  final StudioGitDiffCellInfo? right;

  factory StudioGitDiffRowInfo.fromJson(Map<String, dynamic> json) {
    final l = json['left'];
    final r = json['right'];
    return StudioGitDiffRowInfo(
      kind: json['kind']?.toString() ?? 'context',
      hunkHeader: json['hunkHeader']?.toString(),
      left: l is Map
          ? StudioGitDiffCellInfo.fromJson(Map<String, dynamic>.from(l))
          : null,
      right: r is Map
          ? StudioGitDiffCellInfo.fromJson(Map<String, dynamic>.from(r))
          : null,
    );
  }
}

class StudioGitFileDiffInfo {
  const StudioGitFileDiffInfo({
    required this.path,
    required this.status,
    this.additions = 0,
    this.deletions = 0,
    this.rows = const [],
  });

  final String path;
  final String status;
  final int additions;
  final int deletions;
  final List<StudioGitDiffRowInfo> rows;

  factory StudioGitFileDiffInfo.fromJson(Map<String, dynamic> json) {
    return StudioGitFileDiffInfo(
      path: json['path']?.toString() ?? '',
      status: json['status']?.toString() ?? 'M',
      additions: (json['additions'] as num?)?.toInt() ?? 0,
      deletions: (json['deletions'] as num?)?.toInt() ?? 0,
      rows: (json['rows'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map(
            (e) => StudioGitDiffRowInfo.fromJson(Map<String, dynamic>.from(e)),
          )
          .toList(growable: false),
    );
  }
}

class StudioMediaProviderInfo {
  const StudioMediaProviderInfo({
    required this.id,
    required this.name,
    required this.modality,
    this.baseUrl,
    this.defaultModel,
    this.hasApiKey = false,
  });

  final String id;
  final String name;
  final String modality;
  final String? baseUrl;
  final String? defaultModel;
  final bool hasApiKey;

  factory StudioMediaProviderInfo.fromJson(Map<String, dynamic> json) {
    return StudioMediaProviderInfo(
      id: json['id']?.toString() ?? '',
      name: json['name']?.toString() ?? '',
      modality: json['modality']?.toString() ?? 'image',
      baseUrl: json['baseUrl']?.toString(),
      defaultModel: json['defaultModel']?.toString(),
      hasApiKey: json['hasApiKey'] == true,
    );
  }
}
