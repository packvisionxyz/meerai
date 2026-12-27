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
  Future<MlxServerActionResult> startMlxServer({String? model});
  Future<MlxServerActionResult> stopMlxServer();
}

abstract interface class HfModelsApi {
  Future<HfDownloadStatus> fetchHfDownloadStatus();
  Future<HfDownloadStatus> startHfDownload(Map<String, dynamic> body);
  Future<HfDownloadStatus> cancelHfDownload();
  Future<HfLibrarySnapshot> fetchHfModels();
  Future<HfDownloadStatus> setHfDownloadDir(String? downloadDir);
  Future<HfLibrarySnapshot> deleteHfModel(String repoId);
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
  Future<ProviderProbeResult> probeProviderModels(String providerId) async {
    final encoded = Uri.encodeComponent(providerId);
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/$encoded/probe',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return ProviderProbeResult.fromJson(Map<String, dynamic>.from(json));
    }
    return ProviderProbeResult(providerId: providerId, reachable: false);
  }

  @override
  Future<LlamaServerStatus> fetchLlamaServerStatus() async {
    final json = await transport.request(
      'GET',
      '$modelApiPrefix/providers/llama-cpp/server',
    );
    if (json is Map) {
      return LlamaServerStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerStatus();
  }

  @override
  Future<LlamaServerConfig> fetchLlamaServerConfig() async {
    final json = await transport.request(
      'GET',
      '$modelApiPrefix/providers/llama-cpp/config',
    );
    if (json is Map) {
      return LlamaServerConfig.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerConfig();
  }

  @override
  Future<LlamaServerConfig> saveLlamaServerConfig(String content) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/llama-cpp/config',
      body: {'content': content},
    );
    if (json is Map) {
      return LlamaServerConfig.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerConfig();
  }

  @override
  Future<LlamaServerConfig> upsertLlamaServerModel(
    Map<String, dynamic> body,
  ) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/llama-cpp/config/model',
      body: body,
    );
    if (json is Map) {
      return LlamaServerConfig.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerConfig();
  }

  @override
  Future<LlamaServerConfig> removeLlamaServerModel(String modelId) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/llama-cpp/config/model/remove',
      body: {'id': modelId},
    );
    if (json is Map) {
      return LlamaServerConfig.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerConfig();
  }

  @override
  Future<LlamaServerActionResult> startLlamaServer() async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/llama-cpp/server/start',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return LlamaServerActionResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerActionResult(status: LlamaServerStatus());
  }

  @override
  Future<LlamaServerActionResult> stopLlamaServer() async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/llama-cpp/server/stop',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return LlamaServerActionResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerActionResult(status: LlamaServerStatus());
  }

  @override
  Future<LlamaServerStatus> setLlamaServerCacheDir(String? cacheDir) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/llama-cpp/cache',
      body: {'cacheDir': cacheDir},
    );
    if (json is Map) {
      return LlamaServerStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaServerStatus();
  }

  @override
  Future<LlamaCacheCleanupResult> cleanLlamaServerCache() async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/llama-cpp/cache/clean',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return LlamaCacheCleanupResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const LlamaCacheCleanupResult();
  }

  @override
  Future<MlxServerStatus> fetchMlxServerStatus() async {
    final json = await transport.request(
      'GET',
      '$modelApiPrefix/providers/mlx/server',
    );
    if (json is Map) {
      return MlxServerStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const MlxServerStatus();
  }

  @override
  Future<MlxServerActionResult> startMlxServer({String? model}) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/mlx/server/start',
      body: {
        if (model != null && model.trim().isNotEmpty) 'model': model.trim(),
      },
    );
    if (json is Map) {
      return MlxServerActionResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const MlxServerActionResult(status: MlxServerStatus());
  }

  @override
  Future<MlxServerActionResult> stopMlxServer() async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/mlx/server/stop',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return MlxServerActionResult.fromJson(Map<String, dynamic>.from(json));
    }
    return const MlxServerActionResult(status: MlxServerStatus());
  }

  @override
  Future<HfDownloadStatus> fetchHfDownloadStatus() async {
    final json = await transport.request('GET', '$modelApiPrefix/hf/download');
    if (json is Map) {
      return HfDownloadStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfDownloadStatus();
  }

  @override
  Future<HfDownloadStatus> startHfDownload(Map<String, dynamic> body) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/hf/download',
      body: body,
    );
    if (json is Map) {
      return HfDownloadStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfDownloadStatus();
  }

  @override
  Future<HfDownloadStatus> cancelHfDownload() async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/hf/download/cancel',
      body: const <String, dynamic>{},
    );
    if (json is Map) {
      return HfDownloadStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfDownloadStatus();
  }

  @override
  Future<HfLibrarySnapshot> fetchHfModels() async {
    final json = await transport.request('GET', '$modelApiPrefix/hf/models');
    if (json is Map) {
      return HfLibrarySnapshot.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfLibrarySnapshot();
  }

  @override
  Future<HfDownloadStatus> setHfDownloadDir(String? downloadDir) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/hf/config',
      body: {'downloadDir': downloadDir},
    );
    if (json is Map) {
      return HfDownloadStatus.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfDownloadStatus();
  }

  @override
  Future<HfLibrarySnapshot> deleteHfModel(String repoId) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/hf/models/delete',
      body: {'repoId': repoId},
    );
    if (json is Map) {
      return HfLibrarySnapshot.fromJson(Map<String, dynamic>.from(json));
    }
    return const HfLibrarySnapshot();
  }
}
