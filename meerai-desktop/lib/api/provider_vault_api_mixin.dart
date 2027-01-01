import 'model_catalog_mixin.dart';
import 'protocol_models.dart';

enum ProviderApiDialect {
  standard,
  studio;

  String get mutationMethod => this == studio ? 'PUT' : 'POST';
  String get apiKeySegment => this == studio ? 'key' : 'api-key';
  String get deleteCredentialSegment => this == studio ? 'key' : 'credential';
  String get chatGptPrefix => this == studio ? 'oauth/chatgpt' : 'chatgpt';
}

mixin ProviderVaultApiMixin on ModelCatalogApiMixin {
  ProviderApiDialect get providerApiDialect => ProviderApiDialect.standard;

  Future<ProvidersCatalog> setDefaultModel({
    required String provider,
    required String model,
    String? effort,
    bool clearEffort = false,
    double? temperature,
    bool clearTemperature = false,
  }) async {
    final json = await transport.request(
      'PUT',
      '$modelApiPrefix/defaults/model',
      body: {
        'provider': provider,
        'model': model,
        'effort': ?effort,
        if (clearEffort) 'clearEffort': true,
        'temperature': ?temperature,
        if (clearTemperature) 'clearTemperature': true,
      },
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<void> setProviderApiKey(String providerId, String apiKey) async {
    final d = providerApiDialect;
    final encId = Uri.encodeComponent(providerId);
    await transport.request(
      d.mutationMethod,
      '$modelApiPrefix/providers/$encId/${d.apiKeySegment}',
      body: {'apiKey': apiKey},
    );
  }

  @override
  Future<void> setProviderBaseUrl(String providerId, String? baseUrl) async {
    final d = providerApiDialect;
    final encId = Uri.encodeComponent(providerId);
    await transport.request(
      d.mutationMethod,
      '$modelApiPrefix/providers/$encId/base-url',
      body: {'baseUrl': baseUrl},
    );
  }

  Future<ProvidersCatalog> setProviderExtension(
    String providerId,
    ProviderExtension? extension,
  ) async {
    final d = providerApiDialect;
    final encId = Uri.encodeComponent(providerId);
    final json = await transport.request(
      d.mutationMethod,
      '$modelApiPrefix/providers/$encId/extension',
      body: {'extension': extension?.toJson()},
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  @override
  Future<ProvidersCatalog> setModelContextWindow(
    String providerId,
    String model,
    int? contextWindowTokens,
  ) async {
    final d = providerApiDialect;
    final encId = Uri.encodeComponent(providerId);
    final json = await transport.request(
      d.mutationMethod,
      '$modelApiPrefix/providers/$encId/context-window',
      body: {'model': model, 'contextWindowTokens': contextWindowTokens},
    );
    if (json is Map) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<ProvidersCatalog> saveCustomProvider(Map<String, dynamic> body) async {
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/custom',
      body: body,
    );
    if (json is Map && json['providers'] is Map) {
      return ProvidersCatalog.fromJson(
        Map<String, dynamic>.from(json['providers'] as Map),
      );
    }
    return fetchProvidersCatalog();
  }

  Future<ProvidersCatalog> deleteCustomProvider(String providerId) async {
    final encId = Uri.encodeComponent(providerId);
    final json = await transport.request(
      'DELETE',
      '$modelApiPrefix/providers/$encId',
    );
    if (json is Map && json['providers'] is Map) {
      return ProvidersCatalog.fromJson(
        Map<String, dynamic>.from(json['providers'] as Map),
      );
    }
    return fetchProvidersCatalog();
  }

  Future<void> deleteProviderCredential(String providerId) async {
    final d = providerApiDialect;
    final encId = Uri.encodeComponent(providerId);
    await transport.request(
      'DELETE',
      '$modelApiPrefix/providers/$encId/${d.deleteCredentialSegment}',
    );
  }

  Future<ChatGptLoginAttempt> startChatGptLogin(String providerId) async {
    final d = providerApiDialect;
    final encId = Uri.encodeComponent(providerId);
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/$encId/${d.chatGptPrefix}/start',
      body: const <String, dynamic>{},
    );
    return ChatGptLoginAttempt.fromJson(
      transport.expectMap(json, 'startChatGptLogin'),
    );
  }

  Future<ProvidersCatalog> pasteChatGptLogin(
    String providerId,
    String attemptId,
    String input,
  ) async {
    final d = providerApiDialect;
    final encId = Uri.encodeComponent(providerId);
    final encAttempt = Uri.encodeComponent(attemptId);
    final json = await transport.request(
      'POST',
      '$modelApiPrefix/providers/$encId/${d.chatGptPrefix}/$encAttempt/paste',
      body: {'input': input},
    );
    if (json is Map && json['providers'] is List) {
      return ProvidersCatalog.fromJson(Map<String, dynamic>.from(json));
    }
    return fetchProvidersCatalog();
  }

  Future<void> cancelChatGptLogin(String providerId, String attemptId) async {
    final d = providerApiDialect;
    final encId = Uri.encodeComponent(providerId);
    final encAttempt = Uri.encodeComponent(attemptId);
    await transport.request(
      'POST',
      '$modelApiPrefix/providers/$encId/${d.chatGptPrefix}/$encAttempt/cancel',
      body: const <String, dynamic>{},
    );
  }
}

mixin IsolatedProviderVaultMixin on ProviderVaultApiMixin {
  String get resetVaultPath;

  Future<CopyProvidersResult> copyProvidersFromAgent() =>
      transport.requestOptionalObject(
        'POST',
        '$modelApiPrefix/providers/copy-from-agent',
        CopyProvidersResult.fromJson,
        const CopyProvidersResult(),
        body: const <String, dynamic>{},
      );

  Future<void> resetVault() async {
    await transport.request(
      'POST',
      resetVaultPath,
      body: const <String, dynamic>{},
    );
  }
}
