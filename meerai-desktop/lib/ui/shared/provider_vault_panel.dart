import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/agent_api_client.dart';
import '../../api/hub_api_client.dart';
import '../../api/studio_api_client.dart';
import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import '../widgets/app_banner.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/app_divider.dart';
import '../widgets/resizable_pane.dart';
import '../widgets/search_field.dart';
import '../widgets/settings_group.dart';
import '../widgets/shells.dart';
import '../widgets/tap_surface.dart';
import 'custom_provider_form.dart';
import 'provider_detail_view.dart';
import 'provider_model_controls.dart';
import 'llama_server_controls.dart';

const List<(String id, String label)> customProviderAdapters = [
  ('openai', 'OpenAI Compatible'),
  ('openai_resp', 'OpenAI Responses'),
  ('anthropic', 'Anthropic'),
  ('gemini', 'Google Gemini'),
  ('open_router', 'OpenRouter'),
  ('deepseek', 'DeepSeek'),
  ('xai', 'xAI'),
  ('mistral', 'Mistral'),
  ('fireworks', 'Fireworks'),
  ('moonshot', 'Moonshot'),
  ('zai', 'Z.AI'),
  ('qwen_cloud', 'Qwen Cloud'),
  ('ollama', 'Ollama'),
];

const List<String> effortTierOptions = [
  'low',
  'medium',
  'high',
  'extrahigh',
  'max',
];

class ProviderVaultAdapter {
  const ProviderVaultAdapter({
    required this.profileLabel,
    required this.subtitle,
    required this.showSampling,
    required this.loadCatalog,
    required this.setApiKey,
    required this.setBaseUrl,
    required this.setProviderExtension,
    required this.removeCredential,
    required this.saveCustomProvider,
    required this.deleteCustomProvider,
    required this.startChatGptLogin,
    required this.pasteChatGptLogin,
    required this.cancelChatGptLogin,
    this.copyFromAgent,
    this.resetVault,
    this.probeProviderModels,
    this.loadLlamaServerStatus,
    this.startLlamaServer,
    this.stopLlamaServer,
    this.loadLlamaServerConfig,
    this.saveLlamaServerConfig,
    this.upsertLlamaServerModel,
    this.removeLlamaServerModel,
    this.setLlamaServerCacheDir,
    this.cleanLlamaServerCache,
    this.loadMlxServerStatus,
    this.startMlxServer,
    this.stopMlxServer,
    this.loadHfModels,
  });

  factory ProviderVaultAdapter.agent(AgentApiClient client) {
    return ProviderVaultAdapter(
      profileLabel: 'Agent',
      subtitle: 'Provider API keys, OAuth tokens, and base URLs only. Environment variables live in the Hub Vault.',
      showSampling: true,
      loadCatalog: client.fetchProvidersCatalog,
      setApiKey: (id, key) async {
        await client.setProviderApiKey(id, key);
        return client.fetchProvidersCatalog();
      },
      setBaseUrl: (id, url) async {
        await client.setProviderBaseUrl(id, url);
        return client.fetchProvidersCatalog();
      },
      setProviderExtension: client.setProviderExtension,
      removeCredential: (id) async {
        await client.deleteProviderCredential(id);
        return client.fetchProvidersCatalog();
      },
      saveCustomProvider: client.saveCustomProvider,
      deleteCustomProvider: client.deleteCustomProvider,
      startChatGptLogin: client.startChatGptLogin,
      pasteChatGptLogin: client.pasteChatGptLogin,
      cancelChatGptLogin: client.cancelChatGptLogin,
      probeProviderModels: client.probeProviderModels,
      loadLlamaServerStatus: client.fetchLlamaServerStatus,
      startLlamaServer: client.startLlamaServer,
      stopLlamaServer: client.stopLlamaServer,
      loadLlamaServerConfig: client.fetchLlamaServerConfig,
      saveLlamaServerConfig: client.saveLlamaServerConfig,
      upsertLlamaServerModel: client.upsertLlamaServerModel,
      removeLlamaServerModel: client.removeLlamaServerModel,
      setLlamaServerCacheDir: client.setLlamaServerCacheDir,
      cleanLlamaServerCache: client.cleanLlamaServerCache,
      loadMlxServerStatus: client.fetchMlxServerStatus,
      startMlxServer: (model) => client.startMlxServer(model: model),
      stopMlxServer: client.stopMlxServer,
      loadHfModels: client.fetchHfModels,
    );
  }

  factory ProviderVaultAdapter.hub(HubApiClient client) {
    return ProviderVaultAdapter(
      profileLabel: 'Hub',
      subtitle: 'Hub provider API keys, OAuth tokens, and base URLs only. Environment variables live in the Hub Vault.',
      showSampling: false,
      loadCatalog: client.fetchProvidersCatalog,
      setApiKey: (id, key) async {
        await client.setProviderApiKey(id, key);
        return client.fetchProvidersCatalog();
      },
      setBaseUrl: (id, url) async {
        await client.setProviderBaseUrl(id, url);
        return client.fetchProvidersCatalog();
      },
      setProviderExtension: client.setProviderExtension,
      removeCredential: (id) async {
        await client.deleteProviderCredential(id);
        return client.fetchProvidersCatalog();
      },
      saveCustomProvider: client.saveCustomProvider,
      deleteCustomProvider: client.deleteCustomProvider,
      startChatGptLogin: client.startChatGptLogin,
      pasteChatGptLogin: client.pasteChatGptLogin,
      cancelChatGptLogin: client.cancelChatGptLogin,
      copyFromAgent: client.copyProvidersFromAgent,
      resetVault: client.resetVault,
      probeProviderModels: client.probeProviderModels,
      loadLlamaServerStatus: client.fetchLlamaServerStatus,
      startLlamaServer: client.startLlamaServer,
      stopLlamaServer: client.stopLlamaServer,
      loadLlamaServerConfig: client.fetchLlamaServerConfig,
      saveLlamaServerConfig: client.saveLlamaServerConfig,
      upsertLlamaServerModel: client.upsertLlamaServerModel,
      removeLlamaServerModel: client.removeLlamaServerModel,
      setLlamaServerCacheDir: client.setLlamaServerCacheDir,
      cleanLlamaServerCache: client.cleanLlamaServerCache,
      loadMlxServerStatus: client.fetchMlxServerStatus,
      startMlxServer: (model) => client.startMlxServer(model: model),
      stopMlxServer: client.stopMlxServer,
      loadHfModels: client.fetchHfModels,
    );
  }

  factory ProviderVaultAdapter.studio(StudioApiClient client) {
    return ProviderVaultAdapter(
      profileLabel: 'Studio',
      subtitle: 'Isolated Studio provider credentials and OAuth tokens. Never shared with Agent or Hub unless copied.',
      showSampling: false,
      loadCatalog: client.fetchProvidersCatalog,
      setApiKey: (id, key) async {
        await client.setProviderApiKey(id, key);
        return client.fetchProvidersCatalog();
      },
      setBaseUrl: (id, url) async {
        await client.setProviderBaseUrl(id, url);
        return client.fetchProvidersCatalog();
      },
      setProviderExtension: client.setProviderExtension,
      removeCredential: (id) async {
        await client.deleteProviderCredential(id);
        return client.fetchProvidersCatalog();
      },
      saveCustomProvider: (body) async {
        await client.saveCustomProvider(body);
        return client.fetchProvidersCatalog();
      },
      deleteCustomProvider: (id) async {
        await client.deleteCustomProvider(id);
        return client.fetchProvidersCatalog();
      },
      startChatGptLogin: client.startChatGptLogin,
      pasteChatGptLogin: (id, attemptId, input) async {
        await client.pasteChatGptLogin(id, attemptId, input);
        return client.fetchProvidersCatalog();
      },
      cancelChatGptLogin: client.cancelChatGptLogin,
      copyFromAgent: client.copyProvidersFromAgent,
      resetVault: client.resetVault,
      probeProviderModels: client.probeProviderModels,
      loadLlamaServerStatus: client.fetchLlamaServerStatus,
      startLlamaServer: client.startLlamaServer,
      stopLlamaServer: client.stopLlamaServer,
      loadLlamaServerConfig: client.fetchLlamaServerConfig,
      saveLlamaServerConfig: client.saveLlamaServerConfig,
      upsertLlamaServerModel: client.upsertLlamaServerModel,
      removeLlamaServerModel: client.removeLlamaServerModel,
      setLlamaServerCacheDir: client.setLlamaServerCacheDir,
      cleanLlamaServerCache: client.cleanLlamaServerCache,
      loadMlxServerStatus: client.fetchMlxServerStatus,
      startMlxServer: (model) => client.startMlxServer(model: model),
      stopMlxServer: client.stopMlxServer,
      loadHfModels: client.fetchHfModels,
    );
  }

  final String profileLabel;
  final String subtitle;
  final bool showSampling;
  final Future<ProvidersCatalog> Function() loadCatalog;
  final Future<ProvidersCatalog> Function(String providerId, String apiKey)
  setApiKey;
  final Future<ProvidersCatalog> Function(String providerId, String? baseUrl)
  setBaseUrl;
  final Future<ProvidersCatalog> Function(
    String providerId,
    ProviderExtension? extension,
  )
  setProviderExtension;
  final Future<ProvidersCatalog> Function(String providerId) removeCredential;
  final Future<ProvidersCatalog> Function(Map<String, dynamic> body)
  saveCustomProvider;
  final Future<ProvidersCatalog> Function(String providerId)
  deleteCustomProvider;
  final Future<ChatGptLoginAttempt> Function(String providerId)
  startChatGptLogin;
  final Future<ProvidersCatalog> Function(
    String providerId,
    String attemptId,
    String input,
  )
  pasteChatGptLogin;
  final Future<void> Function(String providerId, String attemptId)
  cancelChatGptLogin;
  final Future<CopyProvidersResult> Function()? copyFromAgent;
  final Future<void> Function()? resetVault;
  final Future<ProviderProbeResult> Function(String providerId)?
  probeProviderModels;
  final Future<LlamaServerStatus> Function()? loadLlamaServerStatus;
  final Future<LlamaServerActionResult> Function()? startLlamaServer;
  final Future<LlamaServerActionResult> Function()? stopLlamaServer;
  final Future<LlamaServerConfig> Function()? loadLlamaServerConfig;
  final Future<LlamaServerConfig> Function(String content)?
  saveLlamaServerConfig;
  final Future<LlamaServerConfig> Function(Map<String, dynamic> body)?
  upsertLlamaServerModel;
  final Future<LlamaServerConfig> Function(String modelId)?
  removeLlamaServerModel;
  final Future<LlamaServerStatus> Function(String? cacheDir)?
  setLlamaServerCacheDir;
  final Future<LlamaCacheCleanupResult> Function()? cleanLlamaServerCache;
  final Future<MlxServerStatus> Function()? loadMlxServerStatus;
  final Future<MlxServerActionResult> Function(String? model)? startMlxServer;
  final Future<MlxServerActionResult> Function()? stopMlxServer;
  final Future<HfLibrarySnapshot> Function()? loadHfModels;
}

class ProviderVaultDialog extends StatelessWidget {
  const ProviderVaultDialog({
    super.key,
    required this.adapter,
    this.initialProviderId,
    this.daemonRunning = true,
    this.onCatalogUpdated,
    this.onOpenHfModels,
    this.onOpenLocalServers,
  });

  final ProviderVaultAdapter adapter;
  final String? initialProviderId;
  final bool daemonRunning;
  final ValueChanged<ProvidersCatalog>? onCatalogUpdated;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onOpenLocalServers;

  @override
  Widget build(BuildContext context) {
    return DialogShell(
      title: '${adapter.profileLabel} Providers',
      icon: Icons.key_outlined,
      maxWidth: 980,
      maxHeight: 700,
      child: ProviderVaultPanel(
        adapter: adapter,
        initialProviderId: initialProviderId,
        daemonRunning: daemonRunning,
        onCatalogUpdated: onCatalogUpdated,
        showHeader: false,
        onOpenHfModels: onOpenHfModels,
        onOpenLocalServers: onOpenLocalServers,
      ),
    );
  }
}

class ProviderVaultPanel extends StatefulWidget {
  const ProviderVaultPanel({
    super.key,
    required this.adapter,
    this.initialProviderId,
    this.daemonRunning = true,
    this.onCatalogUpdated,
    this.showHeader = true,
    this.pickDirectory,
    this.onOpenHfModels,
    this.onOpenLocalServers,
  });

  final ProviderVaultAdapter adapter;
  final String? initialProviderId;
  final bool daemonRunning;
  final ValueChanged<ProvidersCatalog>? onCatalogUpdated;
  final bool showHeader;
  final PickDirectoryCallback? pickDirectory;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onOpenLocalServers;

  @override
  State<ProviderVaultPanel> createState() => _ProviderVaultPanelState();
}

class _ProviderVaultPanelState extends State<ProviderVaultPanel> {
  ProvidersCatalog _catalog = const ProvidersCatalog();
  String? _selectedId;
  CustomFormMode _customMode = CustomFormMode.none;
  bool _loading = false;
  bool _busy = false;
  bool _revealApiKey = false;
  LlamaServerStatus? _llamaStatus;
  MlxServerStatus? _mlxStatus;
  HfLibrarySnapshot _hfLibrary = const HfLibrarySnapshot();
  bool _refreshingLlama = false;
  bool _refreshingMlx = false;
  String? _error;
  String? _notice;
  ChatGptLoginAttempt? _oauthAttempt;
  Timer? _oauthPollTimer;
  bool _oauthPolling = false;
  bool _oauthStartedConfigured = false;

  final TextEditingController _apiKeyCtrl = TextEditingController();
  final TextEditingController _baseUrlCtrl = TextEditingController();
  ProviderExtension? _extensionDraft;
  final TextEditingController _oauthPasteCtrl = TextEditingController();
  final TextEditingController _searchCtrl = TextEditingController();

  List<ProviderSummary> get _sortedProviders {
    final sorted = List<ProviderSummary>.from(_catalog.providers)
      ..sort((a, b) {
        final aConf = a.configured ? 0 : 1;
        final bConf = b.configured ? 0 : 1;
        if (aConf != bConf) return aConf.compareTo(bConf);
        final byName = a.displayName.toLowerCase().compareTo(
          b.displayName.toLowerCase(),
        );
        return byName != 0 ? byName : a.id.compareTo(b.id);
      });
    return sorted;
  }

  @override
  void initState() {
    super.initState();
    _selectedId = widget.initialProviderId;
    if (widget.daemonRunning) {
      unawaited(_load());
    }
  }

  @override
  void didUpdateWidget(covariant ProviderVaultPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!oldWidget.daemonRunning && widget.daemonRunning) {
      unawaited(_load());
    }
  }

  @override
  void dispose() {
    _oauthPollTimer?.cancel();
    _apiKeyCtrl.dispose();
    _baseUrlCtrl.dispose();
    _oauthPasteCtrl.dispose();
    _searchCtrl.dispose();
    super.dispose();
  }

  ProviderSummary? get _selected {
    final list = _sortedProviders;
    if (list.isEmpty) return null;
    if (_selectedId != null) {
      for (final p in list) {
        if (p.id == _selectedId) return p;
      }
    }
    if (_catalog.defaultProvider != null) {
      for (final p in list) {
        if (p.id == _catalog.defaultProvider) return p;
      }
    }
    return list.first;
  }

  void _syncDrafts(ProviderSummary? provider) {
    _apiKeyCtrl.clear();
    _revealApiKey = false;
    _baseUrlCtrl.text = provider?.baseUrl ?? '';
    _extensionDraft = provider?.extension;
    if (provider?.id == 'llama-cpp') {
      unawaited(_refreshLlamaStatus());
    }
    if (provider?.id == 'mlx') {
      unawaited(_refreshMlxStatus());
    }
    if (provider?.id == 'ollama' || provider?.adapter == 'ollama') {
      unawaited(_refreshHfModels());
    }
  }

  Future<void> _refreshHfModels() async {
    final cb = widget.adapter.loadHfModels;
    if (cb == null) return;
    try {
      final lib = await cb();
      if (!mounted) return;
      setState(() => _hfLibrary = lib);
    } catch (_) {}
  }

  Future<void> _openHfModels() async {
    final cb = widget.onOpenHfModels;
    if (cb == null) return;
    await cb();
    if (!mounted) return;
    await _refreshHfModels();
    await _load();
    if (widget.adapter.loadLlamaServerStatus != null) {
      unawaited(_refreshLlamaStatus());
    }
    if (widget.adapter.loadMlxServerStatus != null) {
      unawaited(_refreshMlxStatus());
    }
  }

  Future<void> _refreshLlamaStatus() async {
    final cb = widget.adapter.loadLlamaServerStatus;
    if (cb == null || _refreshingLlama) return;
    _refreshingLlama = true;
    try {
      final status = await cb();
      if (!mounted) return;
      setState(() => _llamaStatus = status);
    } catch (_) {
    } finally {
      _refreshingLlama = false;
    }
  }

  Future<void> _probeProvider(String providerId) async {
    final cb = widget.adapter.probeProviderModels;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final res = await cb(providerId);
      if (!mounted) return;
      setState(() {
        if (res.providers.providers.isNotEmpty) {
          _catalog = res.providers;
          widget.onCatalogUpdated?.call(res.providers);
        }
        if (res.reachable) {
          _notice =
              'Probed ${res.models.length} model${res.models.length == 1 ? '' : 's'} from $providerId.';
        } else {
          _error = res.error ?? 'Server unreachable.';
        }
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _startLlamaServer() async {
    final cb = widget.adapter.startLlamaServer;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _llamaStatus = res.status;
        if (res.providers != null) {
          _catalog = res.providers!;
          widget.onCatalogUpdated?.call(res.providers!);
        }
        _notice = 'llama-server: ${res.status.state.replaceAll('_', ' ')}.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _refreshMlxStatus() async {
    final cb = widget.adapter.loadMlxServerStatus;
    if (cb == null || _refreshingMlx) return;
    _refreshingMlx = true;
    try {
      final status = await cb();
      if (!mounted) return;
      setState(() => _mlxStatus = status);
    } catch (_) {
    } finally {
      _refreshingMlx = false;
    }
  }

  Future<void> _startMlxServer(String? model) async {
    final cb = widget.adapter.startMlxServer;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final res = await cb(model);
      if (!mounted) return;
      setState(() {
        _mlxStatus = res.status;
        if (res.providers != null) {
          _catalog = res.providers!;
          widget.onCatalogUpdated?.call(res.providers!);
        }
        _notice = 'mlx_lm.server started.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _stopMlxServer() async {
    final cb = widget.adapter.stopMlxServer;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _mlxStatus = res.status;
        if (res.providers != null) {
          _catalog = res.providers!;
          widget.onCatalogUpdated?.call(res.providers!);
        }
        _notice = 'mlx_lm.server stopped.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _stopLlamaServer() async {
    final cb = widget.adapter.stopLlamaServer;
    if (cb == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _llamaStatus = res.status;
        if (res.providers != null) {
          _catalog = res.providers!;
          widget.onCatalogUpdated?.call(res.providers!);
        }
        _notice = 'llama-server stopped.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  void _openLlamaConfig() {
    if (widget.adapter.loadLlamaServerConfig == null ||
        widget.adapter.saveLlamaServerConfig == null ||
        widget.adapter.upsertLlamaServerModel == null) {
      return;
    }
    showDialog<void>(
      context: context,
      builder: (_) => LlamaServerConfigDialog(
        loadConfig: widget.adapter.loadLlamaServerConfig!,
        onSaveConfig: (content) async {
          final cfg = await widget.adapter.saveLlamaServerConfig!(content);
          if (widget.adapter.probeProviderModels != null) {
            unawaited(_probeProvider('llama-cpp'));
          } else {
            unawaited(_load());
          }
          return cfg;
        },
        onUpsertModel: (body) async {
          final cfg = await widget.adapter.upsertLlamaServerModel!(body);
          if (widget.adapter.probeProviderModels != null) {
            unawaited(_probeProvider('llama-cpp'));
          } else {
            unawaited(_load());
          }
          return cfg;
        },
        onRemoveModel: widget.adapter.removeLlamaServerModel,
        recentLogs: _llamaStatus?.recentLogs ?? const [],
        initialStatus: _llamaStatus,
        onSaveCacheDir: widget.adapter.setLlamaServerCacheDir,
        onCleanCache: widget.adapter.cleanLlamaServerCache,
        onStatusUpdated: (updated) {
          if (mounted) setState(() => _llamaStatus = updated);
        },
        loadHfModels: widget.adapter.loadHfModels,
        onOpenHfModels: widget.onOpenHfModels != null ? _openHfModels : null,
        onConfigReloaded: () => widget.adapter.probeProviderModels != null
            ? unawaited(_probeProvider('llama-cpp'))
            : unawaited(_load()),
        pickDirectory: widget.pickDirectory,
      ),
    );
  }

  Future<void> _load() async {
    setState(() {
      _loading = _catalog.providers.isEmpty;
      _error = null;
    });
    try {
      final catalog = await widget.adapter.loadCatalog();
      if (!mounted) return;
      _catalog = catalog;
      widget.onCatalogUpdated?.call(catalog);
      final chosen = _selected;
      _selectedId = chosen?.id;
      _syncDrafts(chosen);
      setState(() => _loading = false);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  void _applyCatalog(
    ProvidersCatalog catalog, {
    String? notice,
    String? selectId,
  }) {
    _catalog = catalog;
    widget.onCatalogUpdated?.call(catalog);
    if (selectId != null) _selectedId = selectId;
    _syncDrafts(_selected);
    _notice = notice;
    _error = null;
  }

  Future<bool> _confirm(String title, String body, String confirmLabel) {
    return showConfirmDialog(
      context,
      title: title,
      message: body,
      confirmLabel: confirmLabel,
    );
  }

  Future<void> _saveApiKey() async {
    final provider = _selected;
    final key = _apiKeyCtrl.text.trim();
    if (provider == null || key.isEmpty || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final next = await widget.adapter.setApiKey(provider.id, key);
      if (!mounted) return;
      setState(
        () => _applyCatalog(
          next,
          notice: 'Saved API key for ${provider.displayName}.',
        ),
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _saveBaseUrl() async {
    final provider = _selected;
    if (provider == null || _busy) return;
    final raw = _baseUrlCtrl.text.trim();
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final next = await widget.adapter.setBaseUrl(
        provider.id,
        raw.isEmpty ? null : raw,
      );
      if (!mounted) return;
      setState(
        () => _applyCatalog(
          next,
          notice: 'Updated Base URL for ${provider.displayName}.',
        ),
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _saveProviderExtension() async {
    final provider = _selected;
    if (provider == null || _busy) return;
    final nextExtension = _extensionDraft != null && !_extensionDraft!.isEmpty
        ? _extensionDraft
        : null;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final next = await widget.adapter.setProviderExtension(
        provider.id,
        nextExtension,
      );
      if (!mounted) return;
      setState(
        () => _applyCatalog(
          next,
          notice: nextExtension == null
              ? 'Reset settings for ${provider.displayName}.'
              : 'Saved settings for ${provider.displayName}.',
        ),
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _clearProviderExtension() async {
    final provider = _selected;
    if (provider == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final next = await widget.adapter.setProviderExtension(provider.id, null);
      if (!mounted) return;
      setState(
        () => _applyCatalog(
          next,
          notice: 'Reset settings for ${provider.displayName}.',
        ),
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _removeKey() async {
    final provider = _selected;
    if (provider == null || _busy) return;
    final confirmed = await _confirm(
      'Remove provider credential?',
      'Delete stored credentials for ${provider.displayName}?',
      'Remove',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final next = await widget.adapter.removeCredential(provider.id);
      if (!mounted) return;
      setState(
        () => _applyCatalog(
          next,
          notice: 'Removed credential for ${provider.displayName}.',
        ),
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _deleteCustom() async {
    final provider = _selected;
    if (provider == null || !provider.isCustom || _busy) return;
    final confirmed = await _confirm(
      'Delete custom provider?',
      'Delete ${provider.displayName} (${provider.id}), its stored key, and model history?',
      'Delete provider',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final next = await widget.adapter.deleteCustomProvider(provider.id);
      if (!mounted) return;
      setState(() {
        _customMode = CustomFormMode.none;
        _selectedId =
            next.defaultProvider ??
            (next.providers.isNotEmpty ? next.providers.first.id : null);
        _applyCatalog(next, notice: 'Deleted custom provider ${provider.id}.');
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _submitCustom(Map<String, dynamic> body) async {
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final next = await widget.adapter.saveCustomProvider(body);
      if (!mounted) return;
      setState(() {
        _customMode = CustomFormMode.none;
        _applyCatalog(
          next,
          selectId: body['id']?.toString(),
          notice: 'Saved custom provider ${body['displayName']}.',
        );
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  void _stopOAuthPollTimer() {
    _oauthPollTimer?.cancel();
    _oauthPollTimer = null;
  }

  Future<void> _pollOAuthCompletion(Timer timer) async {
    final attempt = _oauthAttempt;
    if (!mounted || attempt == null) {
      timer.cancel();
      _oauthPollTimer = null;
      return;
    }
    if (_oauthPolling || _busy) return;
    _oauthPolling = true;
    try {
      final polled = await widget.adapter.loadCatalog();
      if (!mounted || _oauthAttempt?.attemptId != attempt.attemptId) return;
      final configured = polled.providers.any(
        (p) => p.id == attempt.providerId && p.configured,
      );
      if (!_oauthStartedConfigured && configured) {
        _stopOAuthPollTimer();
        _oauthPasteCtrl.clear();
        setState(() {
          _oauthAttempt = null;
          _applyCatalog(polled, notice: 'OAuth sign-in completed.');
        });
      }
    } catch (_) {
    } finally {
      _oauthPolling = false;
    }
  }

  Future<void> _startOAuth() async {
    final provider = _selected;
    if (provider == null || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final attempt = await widget.adapter.startChatGptLogin(provider.id);
      if (!mounted) return;
      _stopOAuthPollTimer();
      _oauthStartedConfigured = provider.configured;
      setState(() => _oauthAttempt = attempt);
      _oauthPollTimer = Timer.periodic(
        const Duration(milliseconds: 1500),
        _pollOAuthCompletion,
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _completeOAuth() async {
    final attempt = _oauthAttempt;
    final pasted = _oauthPasteCtrl.text.trim();
    if (attempt == null || pasted.isEmpty || _busy) return;
    _stopOAuthPollTimer();
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      var next = await widget.adapter.pasteChatGptLogin(
        attempt.providerId,
        attempt.attemptId,
        pasted,
      );
      if (!mounted) return;
      _oauthPasteCtrl.clear();
      var configured = next.providers.any(
        (p) => p.id == attempt.providerId && p.configured,
      );
      for (var i = 0; !configured && i < 10 && mounted; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 300));
        if (!mounted) return;
        try {
          final polled = await widget.adapter.loadCatalog();
          next = polled;
          configured = polled.providers.any(
            (p) => p.id == attempt.providerId && p.configured,
          );
        } catch (_) {
          break;
        }
      }
      if (!mounted) return;
      setState(() {
        _oauthAttempt = null;
        _applyCatalog(
          next,
          notice: configured
              ? 'OAuth sign-in completed.'
              : 'OAuth callback submitted. Refreshing provider status…',
        );
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _copyFromAgent() async {
    final copyFn = widget.adapter.copyFromAgent;
    if (copyFn == null || _busy) return;
    final confirmed = await _confirm(
      'Copy credentials from Agent vault?',
      'Copy stored provider credentials from the Agent vault into the ${widget.adapter.profileLabel} vault? Existing entries in ${widget.adapter.profileLabel} will be kept.',
      'Copy credentials',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final result = await copyFn();
      final catalog = await widget.adapter.loadCatalog();
      if (!mounted) return;
      setState(() {
        _applyCatalog(
          catalog,
          notice:
              'Copied ${result.copied} provider(s), skipped ${result.skipped}.',
        );
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _resetVault() async {
    final resetFn = widget.adapter.resetVault;
    if (resetFn == null || _busy) return;
    final confirmed = await _confirm(
      'Reset ${widget.adapter.profileLabel} vault?',
      'Erase all encrypted provider credentials stored inside the ${widget.adapter.profileLabel} vault.',
      'Reset vault',
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      await resetFn();
      final catalog = await widget.adapter.loadCatalog();
      if (!mounted) return;
      setState(
        () => _applyCatalog(
          catalog,
          notice: '${widget.adapter.profileLabel} vault reset.',
        ),
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Widget _buildBanners() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (_notice != null)
          Padding(
            padding: const EdgeInsets.fromLTRB(24, 12, 24, 0),
            child: AppBanner(
              tone: AppTone.success,
              message: _notice!,
              trailing: IconButton(
                tooltip: 'Dismiss',
                onPressed: () => setState(() => _notice = null),
                icon: const Icon(Icons.close, size: 14),
              ),
            ),
          ),
        if (_error != null && _customMode == CustomFormMode.none)
          Padding(
            padding: const EdgeInsets.fromLTRB(24, 12, 24, 0),
            child: AppBanner(
              tone: AppTone.destructive,
              message: _error!,
              selectable: true,
              trailing: IconButton(
                tooltip: 'Dismiss',
                onPressed: () => setState(() => _error = null),
                icon: const Icon(Icons.close, size: 14),
              ),
            ),
          ),
      ],
    );
  }

  List<Widget> _vaultScopeActions(BuildContext context) {
    final buttons = <Widget>[
      if (widget.adapter.copyFromAgent != null)
        OutlinedButton.icon(
          key: const Key('hub-copy-from-agent-button'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: _busy ? null : _copyFromAgent,
          icon: const Icon(Icons.copy_outlined, size: 14),
          label: const Text('Copy from Agent'),
        ),
      if (widget.adapter.resetVault != null)
        OutlinedButton.icon(
          key: const Key('hub-reset-vault-button'),
          style: AppButtonStyles.compactOutlined(context),
          onPressed: _busy ? null : _resetVault,
          icon: const Icon(Icons.restart_alt_outlined, size: 14),
          label: Text('Reset ${widget.adapter.profileLabel} vault'),
        ),
    ];
    return buttons;
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (!widget.daemonRunning) {
      return const SettingsOfflineState(
        message:
            'Start the local daemon to view or update provider credentials.',
      );
    }

    final scopeButtons = _vaultScopeActions(context);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (widget.showHeader) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(24, 8, 24, 14),
            child: SettingsPageHeader(
              title: '${widget.adapter.profileLabel} Providers',
              subtitle: widget.adapter.subtitle,
              trailing: Wrap(
                spacing: AppSpacing.sm,
                runSpacing: AppSpacing.xs,
                children: [
                  OutlinedButton.icon(
                    onPressed: _loading || _busy ? null : _load,
                    icon: const Icon(Icons.refresh, size: 14),
                    label: const Text('Refresh'),
                  ),
                ],
              ),
            ),
          ),
          const AppDivider(),
        ] else if (scopeButtons.isNotEmpty ||
            _customMode != CustomFormMode.none)
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 12, 20, 0),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    _customMode != CustomFormMode.none
                        ? 'Custom provider'
                        : '${widget.adapter.profileLabel} credential vault',
                    style: AppTypography.caption(
                      AppColors.of(context).mutedForeground,
                    ),
                  ),
                ),
                Wrap(
                  spacing: AppSpacing.sm,
                  runSpacing: AppSpacing.xs,
                  children: scopeButtons,
                ),
              ],
            ),
          ),
        _buildBanners(),
        Expanded(
          child: _loading && _catalog.providers.isEmpty
              ? const Center(child: CircularProgressIndicator())
              : Padding(
                  padding: const EdgeInsets.all(AppSpacing.lg),
                  child: LayoutBuilder(
                    builder: (context, constraints) {
                      final listWidth = constraints.maxWidth < 760
                          ? 216.0
                          : 248.0;
                      final query = _searchCtrl.text.trim().toLowerCase();
                      final filtered = [
                        for (final p in _sortedProviders)
                          if (query.isEmpty ||
                              p.displayName.toLowerCase().contains(query) ||
                              p.id.toLowerCase().contains(query) ||
                              p.adapter.toLowerCase().contains(query))
                            p,
                      ];
                      final configured = [
                        for (final p in filtered)
                          if (p.configured) p,
                      ];
                      final unset = [
                        for (final p in filtered)
                          if (!p.configured) p,
                      ];
                      final showGroupLabels =
                          configured.isNotEmpty && unset.isNotEmpty;

                      Widget buildProviderRow(ProviderSummary p) {
                        final isSel =
                            _customMode == CustomFormMode.none &&
                            _selected?.id == p.id;
                        return Padding(
                          padding: const EdgeInsets.only(bottom: 2),
                          child: TapSurface(
                            key: Key('provider-row-${p.id}'),
                            borderRadius: AppRadii.radiusMd,
                            selected: isSel,
                            selectedColor: colors.sidebarAccent,
                            onTap: () {
                              setState(() {
                                _customMode = CustomFormMode.none;
                                _selectedId = p.id;
                                _notice = null;
                                _error = null;
                                _syncDrafts(p);
                              });
                            },
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 10,
                                vertical: 8,
                              ),
                              child: Row(
                                children: [
                                  ProviderStatusDot(configured: p.configured),
                                  const SizedBox(width: 8),
                                  Expanded(
                                    child: Text(
                                      p.displayName,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        fontSize: 13.5,
                                        fontWeight: isSel
                                            ? FontWeight.w600
                                            : FontWeight.w400,
                                        color: colors.foreground,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                        );
                      }

                      return Row(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          ResizablePane(
                            persistenceKey: 'provider_vault.list',
                            handleKey: const Key(
                              'provider-vault-list-resize-handle',
                            ),
                            minWidth: 180,
                            maxWidth: (constraints.maxWidth - 320).clamp(
                              180.0,
                              360.0,
                            ),
                            defaultWidth: listWidth,
                            edge: PaneEdge.left,
                            showDivider: false,
                            child: Container(
                              decoration: BoxDecoration(
                                color: colors.card.withValues(alpha: 0.6),
                                borderRadius: AppRadii.radiusLg,
                              ),
                              padding: const EdgeInsets.all(AppSpacing.sm),
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: [
                                  OutlinedButton.icon(
                                    key: const Key(
                                      'add-custom-provider-button',
                                    ),
                                    style: AppButtonStyles.compactOutlined(
                                      context,
                                    ),
                                    onPressed: () {
                                      setState(() {
                                        _customMode = CustomFormMode.create;
                                        _error = null;
                                        _notice = null;
                                      });
                                    },
                                    icon: const Icon(Icons.add, size: 14),
                                    label: const Text('Add custom provider'),
                                  ),
                                  const SizedBox(height: 8),
                                  SearchField(
                                    fieldKey: const Key(
                                      'provider-vault-search-input',
                                    ),
                                    controller: _searchCtrl,
                                    compact: true,
                                    hintText: 'Filter providers…',
                                    onChanged: (_) => setState(() {}),
                                  ),
                                  const SizedBox(height: 6),
                                  Expanded(
                                    child: filtered.isEmpty
                                        ? Center(
                                            child: Text(
                                              _catalog.providers.isEmpty
                                                  ? 'No providers reported.'
                                                  : 'No matching providers.',
                                              style: Theme.of(context)
                                                  .textTheme
                                                  .bodySmall,
                                            ),
                                          )
                                        : ListView(
                                            children: [
                                              if (showGroupLabels)
                                                ModalNavGroupLabel(
                                                  label:
                                                      'CONNECTED (${configured.length})',
                                                  first: true,
                                                ),
                                              for (final p in configured)
                                                buildProviderRow(p),
                                              if (showGroupLabels)
                                                ModalNavGroupLabel(
                                                  label:
                                                      'NOT CONNECTED (${unset.length})',
                                                ),
                                              for (final p in unset)
                                                buildProviderRow(p),
                                            ],
                                          ),
                                  ),
                                ],
                              ),
                            ),
                          ),
                          const SizedBox(width: AppSpacing.lg),
                          Expanded(
                            child: _customMode != CustomFormMode.none
                                ? CustomProviderForm(
                                    key: ValueKey<String>(
                                      '${_customMode.name}:${_customMode == CustomFormMode.edit ? _selected?.id ?? '' : ''}',
                                    ),
                                    initialProvider:
                                        _customMode == CustomFormMode.edit
                                        ? _selected
                                        : null,
                                    initialContextWindow: _editContextWindow,
                                    showSampling: widget.adapter.showSampling,
                                    busy: _busy,
                                    error: _error,
                                    onCancel: () => setState(() {
                                      _customMode = CustomFormMode.none;
                                      _error = null;
                                    }),
                                    onDelete:
                                        _customMode == CustomFormMode.edit &&
                                            _selected?.isCustom == true
                                        ? _deleteCustom
                                        : null,
                                    onSubmit: _submitCustom,
                                    loadHfModels: widget.adapter.loadHfModels,
                                  )
                                : _selected == null
                                ? Center(
                                    child: Text(
                                      'Select a provider to configure credentials.',
                                      style: Theme.of(context)
                                          .textTheme
                                          .bodySmall,
                                    ),
                                  )
                                : _buildDetail(context, _selected!),
                          ),
                        ],
                      );
                    },
                  ),
                ),
        ),
        if (widget.showHeader &&
            scopeButtons.isNotEmpty &&
            _customMode == CustomFormMode.none)
          SettingsFooterBar(
            leading: Wrap(
              spacing: AppSpacing.sm,
              runSpacing: AppSpacing.xs,
              children: scopeButtons,
            ),
          ),
      ],
    );
  }

  int? get _editContextWindow {
    final sel = _selected;
    if (_customMode != CustomFormMode.edit || sel?.defaultModel == null) {
      return null;
    }
    return _catalog.models
        .where((m) => m.provider == sel!.id && m.id == sel.defaultModel)
        .map((m) => m.contextWindowTokens)
        .firstOrNull;
  }

  Widget _buildDetail(BuildContext context, ProviderSummary selected) {
    return buildProviderDetailView(
      context,
      adapter: widget.adapter,
      selected: selected,
      busy: _busy,
      revealApiKey: _revealApiKey,
      apiKeyCtrl: _apiKeyCtrl,
      baseUrlCtrl: _baseUrlCtrl,
      extensionDraft: _extensionDraft,
      onExtensionChanged: (next) => setState(() => _extensionDraft = next),
      onSaveExtension: _saveProviderExtension,
      onResetExtension: _clearProviderExtension,
      oauthPasteCtrl: _oauthPasteCtrl,
      oauthAttempt: _oauthAttempt,
      llamaStatus: _llamaStatus,
      mlxStatus: _mlxStatus,
      hfLibrary: _hfLibrary,
      onToggleReveal: () => setState(() => _revealApiKey = !_revealApiKey),
      onSaveApiKey: _saveApiKey,
      onSaveBaseUrl: _saveBaseUrl,
      onRemoveKey: _removeKey,
      onEditCustom: () => setState(() {
        _customMode = CustomFormMode.edit;
        _error = null;
        _notice = null;
      }),
      onDeleteCustom: _deleteCustom,
      onProbe: (id) => unawaited(_probeProvider(id)),
      onRefreshLlama: () => unawaited(_refreshLlamaStatus()),
      onStartLlama: () => unawaited(_startLlamaServer()),
      onStopLlama: () => unawaited(_stopLlamaServer()),
      onOpenLlamaConfig: _openLlamaConfig,
      onRefreshMlx: () => unawaited(_refreshMlxStatus()),
      onStartMlx: (m) => _startMlxServer(m),
      onStopMlx: () => unawaited(_stopMlxServer()),
      onOpenHfModels: widget.onOpenHfModels != null ? _openHfModels : null,
      onOpenLocalServers: widget.onOpenLocalServers,
      onRefreshHfModels: () => unawaited(_refreshHfModels()),
      onStartOAuth: () => unawaited(_startOAuth()),
      onCompleteOAuth: () => unawaited(_completeOAuth()),
      onCancelOAuth: () {
        final attempt = _oauthAttempt;
        if (attempt == null) return;
        _stopOAuthPollTimer();
        unawaited(
          widget.adapter.cancelChatGptLogin(
            attempt.providerId,
            attempt.attemptId,
          ),
        );
        setState(() => _oauthAttempt = null);
      },
      onCopyNotice: (msg) => setState(() => _notice = msg),
    );
  }
}
