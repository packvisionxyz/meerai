import 'json_api_transport.dart';
import 'model_catalog_api.dart';
import 'protocol_models.dart';

abstract interface class LlamaServerApi {
  Future<LlamaServerStatus> fetchLlamaServerStatus();
  Future<LlamaServerConfig> fetchLlamaServerConfig();
  Future<LlamaServerConfig> saveLlamaServerConfig(String content);
  Future<LlamaServerConfig> upsertLlamaServerModel(Map<String, dynamic> body);
  Future<LlamaServerConfig> removeLlamaServerModel(String modelId);
  Future<LlamaServerActionResult> startLlamaServer();
  Future<LlamaServerActionResult> stopLlamaServer();
  Future<LlamaServerStatus> setLlamaServerCacheDir(String? cacheDir);
  Future<LlamaCacheCleanupResult> cleanLlamaServerCache();
}

abstract interface class MlxServerApi {
  Future<MlxServerStatus> fetchMlxServerStatus();
  Future<MlxServerActionResult> startMlxServer({
    String? model,
    MlxServerOptions? options,
  });
  Future<MlxServerStatus> setMlxServerOptions(MlxServerOptions options);
  Future<MlxServerActionResult> stopMlxServer();
}

abstract interface class HfModelsApi {
  Future<HfDownloadStatus> fetchHfDownloadStatus();
  Future<HfDownloadStatus> startHfDownload(Map<String, dynamic> body);
  Future<HfDownloadStatus> cancelHfDownload();
  Future<HfLibrarySnapshot> fetchHfModels();
  Future<HfDownloadStatus> setHfDownloadDir(String? downloadDir);
  Future<HfLibrarySnapshot> deleteHfModel(String repoId);
  Future<SystemHardwareProfile> fetchSystemHardware();
  Future<HfRepoInspection> inspectHfRepo(String repoId, {String? revision});
}

mixin ModelCatalogApiMixin
    implements ModelCatalogApi, LlamaServerApi, MlxServerApi, HfModelsApi {
  JsonApiTransport get transport;

  String get modelApiPrefix;

  @override
  Future<ProvidersCatalog> fetchProvidersCatalog() async {
    final json = await transport.request('GET', '$modelApiPrefix/providers');
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    if (json is List) {
      return ProvidersCatalog(
        providers: json
            .whereType<Map>()
            .map((e) => ProviderSummary.fromJson(Map<String, dynamic>.from(e)))
            .toList(growable: false),
      );
    }
    return const ProvidersCatalog();
  }

  Future<List<ProviderSummary>> listProviders() async {
    return (await fetchProvidersCatalog()).providers;
  }

  @override
  Future<ProviderProbeResult> probeProviderModels(String providerId) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/${Uri.encodeComponent(providerId)}/probe',
        ProviderProbeResult.fromJson,
        ProviderProbeResult(providerId: providerId, reachable: false),
        body: const <String, dynamic>{},
      );

  @override
  Future<LlamaServerStatus> fetchLlamaServerStatus() =>
      transport.requestOptionalObject(
        'GET',
        '$modelApiPrefix/providers/llama-cpp/server',
        LlamaServerStatus.fromJson,
        const LlamaServerStatus(),
      );

  @override
  Future<LlamaServerConfig> fetchLlamaServerConfig() =>
      transport.requestOptionalObject(
        'GET',
        '$modelApiPrefix/providers/llama-cpp/config',
        LlamaServerConfig.fromJson,
        const LlamaServerConfig(),
      );

  @override
  Future<LlamaServerConfig> saveLlamaServerConfig(String content) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/llama-cpp/config',
        LlamaServerConfig.fromJson,
        const LlamaServerConfig(),
        body: {'content': content},
      );

  @override
  Future<LlamaServerConfig> upsertLlamaServerModel(Map<String, dynamic> body) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/llama-cpp/config/model',
        LlamaServerConfig.fromJson,
        const LlamaServerConfig(),
        body: body,
      );

  @override
  Future<LlamaServerConfig> removeLlamaServerModel(String modelId) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/llama-cpp/config/model/remove',
        LlamaServerConfig.fromJson,
        const LlamaServerConfig(),
        body: {'id': modelId},
      );

  @override
  Future<LlamaServerActionResult> startLlamaServer() =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/llama-cpp/server/start',
        LlamaServerActionResult.fromJson,
        const LlamaServerActionResult(status: LlamaServerStatus()),
        body: const <String, dynamic>{},
      );

  @override
  Future<LlamaServerActionResult> stopLlamaServer() =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/llama-cpp/server/stop',
        LlamaServerActionResult.fromJson,
        const LlamaServerActionResult(status: LlamaServerStatus()),
        body: const <String, dynamic>{},
      );

  @override
  Future<LlamaServerStatus> setLlamaServerCacheDir(String? cacheDir) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/llama-cpp/cache',
        LlamaServerStatus.fromJson,
        const LlamaServerStatus(),
        body: {'cacheDir': cacheDir},
      );

  @override
  Future<LlamaCacheCleanupResult> cleanLlamaServerCache() =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/llama-cpp/cache/clean',
        LlamaCacheCleanupResult.fromJson,
        const LlamaCacheCleanupResult(),
        body: const <String, dynamic>{},
      );

  @override
  Future<MlxServerStatus> fetchMlxServerStatus() =>
      transport.requestOptionalObject(
        'GET',
        '$modelApiPrefix/providers/mlx/server',
        MlxServerStatus.fromJson,
        const MlxServerStatus(),
      );

  @override
  Future<MlxServerActionResult> startMlxServer({
    String? model,
    MlxServerOptions? options,
  }) => transport.requestOptionalObject(
    'POST',
    '$modelApiPrefix/providers/mlx/server/start',
    MlxServerActionResult.fromJson,
    const MlxServerActionResult(status: MlxServerStatus()),
    body: {
      if (model != null && model.trim().isNotEmpty) 'model': model.trim(),
      if (options != null) 'options': options.toJson(),
    },
  );

  @override
  Future<MlxServerStatus> setMlxServerOptions(MlxServerOptions options) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/mlx/config',
        MlxServerStatus.fromJson,
        const MlxServerStatus(),
        body: {'options': options.toJson()},
      );

  @override
  Future<SystemHardwareProfile> fetchSystemHardware() =>
      transport.requestOptionalObject(
        'GET',
        '$modelApiPrefix/system/hardware',
        SystemHardwareProfile.fromJson,
        const SystemHardwareProfile(),
      );

  @override
  Future<HfRepoInspection> inspectHfRepo(String repoId, {String? revision}) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/hf/inspect',
        HfRepoInspection.fromJson,
        const HfRepoInspection(),
        body: {
          'repoId': repoId,
          if (revision != null && revision.trim().isNotEmpty)
            'revision': revision.trim(),
        },
      );

  @override
  Future<MlxServerActionResult> stopMlxServer() =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/mlx/server/stop',
        MlxServerActionResult.fromJson,
        const MlxServerActionResult(status: MlxServerStatus()),
        body: const <String, dynamic>{},
      );

  @override
  Future<HfDownloadStatus> fetchHfDownloadStatus() =>
      transport.requestOptionalObject(
        'GET',
        '$modelApiPrefix/hf/download',
        HfDownloadStatus.fromJson,
        const HfDownloadStatus(),
      );

  @override
  Future<HfDownloadStatus> startHfDownload(Map<String, dynamic> body) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/hf/download',
        HfDownloadStatus.fromJson,
        const HfDownloadStatus(),
        body: body,
      );

  @override
  Future<HfDownloadStatus> cancelHfDownload() =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/hf/download/cancel',
        HfDownloadStatus.fromJson,
        const HfDownloadStatus(),
        body: const <String, dynamic>{},
      );

  @override
  Future<HfLibrarySnapshot> fetchHfModels() => transport.requestOptionalObject(
    'GET',
    '$modelApiPrefix/hf/models',
    HfLibrarySnapshot.fromJson,
    const HfLibrarySnapshot(),
  );

  @override
  Future<HfDownloadStatus> setHfDownloadDir(String? downloadDir) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/hf/config',
        HfDownloadStatus.fromJson,
        const HfDownloadStatus(),
        body: {'downloadDir': downloadDir},
      );

  @override
  Future<HfLibrarySnapshot> deleteHfModel(String repoId) =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/hf/models/delete',
        HfLibrarySnapshot.fromJson,
        const HfLibrarySnapshot(),
        body: {'repoId': repoId},
      );
}
