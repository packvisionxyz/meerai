import 'protocol_models.dart';

abstract interface class ModelCatalogApi {
  Future<ProvidersCatalog> fetchProvidersCatalog();

  Future<ProvidersCatalog> setModelContextWindow(
    String providerId,
    String model,
    int? contextWindowTokens,
  );

  Future<ProviderProbeResult> probeProviderModels(String providerId);

  Future<void> setProviderBaseUrl(String providerId, String? baseUrl);

  Future<LlamaServerStatus> fetchLlamaServerStatus();

  Future<LlamaServerActionResult> startLlamaServer();

  Future<LlamaServerActionResult> stopLlamaServer();

  Future<LlamaServerConfig> fetchLlamaServerConfig();

  Future<LlamaServerConfig> saveLlamaServerConfig(String content);

  Future<LlamaServerConfig> upsertLlamaServerModel(Map<String, dynamic> body);

  Future<LlamaServerConfig> removeLlamaServerModel(String modelId);

  Future<LlamaServerStatus> setLlamaServerCacheDir(String? cacheDir);

  Future<LlamaCacheCleanupResult> cleanLlamaServerCache();

  Future<MlxServerStatus> fetchMlxServerStatus();

  Future<MlxServerActionResult> startMlxServer({
    String? model,
    MlxServerOptions? options,
  });

  Future<MlxServerStatus> setMlxServerOptions(MlxServerOptions options);

  Future<MlxServerActionResult> stopMlxServer();

  Future<SystemHardwareProfile> fetchSystemHardware();

  Future<HfRepoInspection> inspectHfRepo(String repoId, {String? revision});

  Future<HfLibrarySnapshot> fetchHfModels();
}
