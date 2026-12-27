import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../api/agent_api_client.dart';
import '../../api/hub_api_client.dart';
import '../../api/studio_api_client.dart';
import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import '../widgets/app_banner.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/app_divider.dart';
import '../widgets/search_field.dart';
import '../widgets/select.dart';
import '../widgets/settings_group.dart';
import '../widgets/shells.dart';
import '../widgets/status_badge.dart';
import '../widgets/tap_surface.dart';
import 'context_window_parser.dart';
import 'llama_server_controls.dart';
import 'mlx_server_controls.dart';

const List<(String id, String label)> customProviderAdapters = [
  ('openai', 'OpenAI Compatible'),
  ('openai_resp', 'OpenAI Responses'),
  ('anthropic', 'Anthropic'),
  ('gemini', 'Google Gemini'),
  ('open_router', 'OpenRouter'),
  ('deepseek', 'DeepSeek'),
  ('xai', 'xAI'),
  ('mistral', 'Mistral'),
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
      subtitle:
          'Isolated Studio provider credentials and OAuth tokens. Never shared with Agent or Hub unless copied.',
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
  });

  final ProviderVaultAdapter adapter;
  final String? initialProviderId;
  final bool daemonRunning;
  final ValueChanged<ProvidersCatalog>? onCatalogUpdated;
  final FutureOr<void> Function()? onOpenHfModels;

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
      ),
    );
  }
}

enum _CustomFormMode { none, create, edit }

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
  });

  final ProviderVaultAdapter adapter;
  final String? initialProviderId;
  final bool daemonRunning;
  final ValueChanged<ProvidersCatalog>? onCatalogUpdated;
  final bool showHeader;
  final PickDirectoryCallback? pickDirectory;
  final FutureOr<void> Function()? onOpenHfModels;

  @override
  State<ProviderVaultPanel> createState() => _ProviderVaultPanelState();
}

class _ProviderVaultPanelState extends State<ProviderVaultPanel> {
  ProvidersCatalog _catalog = const ProvidersCatalog();
  String? _selectedId;
  _CustomFormMode _customMode = _CustomFormMode.none;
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
    } catch (_) {} finally {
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
    } catch (_) {} finally {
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
        _customMode = _CustomFormMode.none;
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
        _customMode = _CustomFormMode.none;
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

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final selected = _selected;
    final editContextWindow =
        _customMode == _CustomFormMode.edit && selected?.defaultModel != null
        ? _catalog.models
              .where(
                (m) =>
                    m.provider == selected!.id && m.id == selected.defaultModel,
              )
              .map((m) => m.contextWindowTokens)
              .firstOrNull
        : null;

    if (!widget.daemonRunning) {
      return const SettingsOfflineState(
        message: 'Start the local daemon to view or update provider credentials.',
      );
    }

    return Column(
      children: [
        if (widget.showHeader) ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(32, 8, 32, 16),
            child: SettingsPageHeader(
              title: '${widget.adapter.profileLabel} Providers',
              subtitle: widget.adapter.subtitle,
              trailing: OutlinedButton.icon(
                onPressed: _loading || _busy ? null : _load,
                icon: const Icon(Icons.refresh, size: 14),
                label: const Text('Refresh'),
              ),
            ),
          ),
          const AppDivider(),
        ],
        if (_notice != null)
          Padding(
            padding: const EdgeInsets.fromLTRB(
              AppSpacing.lg,
              0,
              AppSpacing.lg,
              AppSpacing.sm,
            ),
            child: AppBanner(tone: AppTone.success, message: _notice!),
          ),
        if (_error != null && _customMode == _CustomFormMode.none)
          Padding(
            padding: const EdgeInsets.fromLTRB(
              AppSpacing.lg,
              0,
              AppSpacing.lg,
              AppSpacing.sm,
            ),
            child: AppBanner(
              tone: AppTone.destructive,
              message: _error!,
              selectable: true,
            ),
          ),
        Expanded(
          child: _loading
              ? const Center(child: CircularProgressIndicator())
              : LayoutBuilder(
                  builder: (context, constraints) {
                    final listWidth = constraints.maxWidth < 760 ? 210.0 : 256.0;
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
                          _customMode == _CustomFormMode.none &&
                          selected?.id == p.id;
                      return Padding(
                        padding: const EdgeInsets.only(bottom: 2),
                        child: TapSurface(
                          key: Key('provider-row-${p.id}'),
                          borderRadius: AppRadii.radiusMd,
                          selected: isSel,
                          selectedColor: colors.sidebarAccent,
                          onTap: () {
                            setState(() {
                              _customMode = _CustomFormMode.none;
                              _selectedId = p.id;
                              _notice = null;
                              _error = null;
                              _syncDrafts(p);
                            });
                          },
                          child: Padding(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 7,
                            ),
                            child: Row(
                              children: [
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
                                      color: isSel
                                          ? colors.sidebarAccentForeground
                                          : colors.sidebarForeground,
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 6),
                                ConstrainedBox(
                                  constraints: const BoxConstraints(
                                    maxWidth: 110,
                                  ),
                                  child: StatusBadge(
                                    label: p.configured
                                        ? (p.statusBadge.isNotEmpty
                                              ? p.statusBadge
                                              : 'ready')
                                        : 'unset',
                                    tone: p.configured
                                        ? AppTone.success
                                        : AppTone.neutral,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                      );
                    }

                    return Row(
                      children: [
                        Container(
                          width: listWidth,
                          color: colors.sidebar,
                          padding: const EdgeInsets.all(AppSpacing.sm),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              OutlinedButton.icon(
                                key: const Key('add-custom-provider-button'),
                                style: AppButtonStyles.compactOutlined(context),
                                onPressed: () {
                                  setState(() {
                                    _customMode = _CustomFormMode.create;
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
                              const SizedBox(height: 8),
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
                                                  'CONFIGURED (${configured.length})',
                                              first: true,
                                            ),
                                          for (final p in configured)
                                            buildProviderRow(p),
                                          if (showGroupLabels)
                                            ModalNavGroupLabel(
                                              label: 'UNSET (${unset.length})',
                                            ),
                                          for (final p in unset)
                                            buildProviderRow(p),
                                        ],
                                      ),
                              ),
                            ],
                          ),
                        ),
                    const AppVerticalDivider(),
                    Expanded(
                      child: _customMode != _CustomFormMode.none
                          ? _CustomProviderForm(
                              initialProvider:
                                  _customMode == _CustomFormMode.edit
                                  ? selected
                                  : null,
                              initialContextWindow: editContextWindow,
                              showSampling: widget.adapter.showSampling,
                              busy: _busy,
                              error: _error,
                              onCancel: () => setState(() {
                                _customMode = _CustomFormMode.none;
                                _error = null;
                              }),
                              onDelete:
                                  _customMode == _CustomFormMode.edit &&
                                      selected?.isCustom == true
                                  ? _deleteCustom
                                  : null,
                              onSubmit: _submitCustom,
                              loadHfModels: widget.adapter.loadHfModels,
                            )
                          : selected == null
                          ? Center(
                              child: Text(
                                'Select a provider to configure credentials.',
                                style: Theme.of(context).textTheme.bodySmall,
                              ),
                            )
                          : _buildDetail(context, selected),
                    ),
                      ],
                    );
                  },
                ),
        ),
        if (widget.adapter.copyFromAgent != null ||
            widget.adapter.resetVault != null)
          SettingsFooterBar(
            leading: Wrap(
              spacing: AppSpacing.sm,
              runSpacing: AppSpacing.xs,
              children: [
                if (widget.adapter.copyFromAgent != null)
                  OutlinedButton.icon(
                    key: const Key('hub-copy-from-agent-button'),
                    onPressed: _busy ? null : _copyFromAgent,
                    icon: const Icon(Icons.copy_outlined, size: 14),
                    label: const Text('Copy from Agent vault'),
                  ),
                if (widget.adapter.resetVault != null)
                  OutlinedButton.icon(
                    key: const Key('hub-reset-vault-button'),
                    style: AppButtonStyles.toolbarDestructive(context),
                    onPressed: _busy ? null : _resetVault,
                    icon: const Icon(Icons.warning_amber_outlined, size: 14),
                    label: Text('Reset ${widget.adapter.profileLabel} vault'),
                  ),
              ],
            ),
          ),
      ],
    );
  }

  Widget _buildDetail(BuildContext context, ProviderSummary selected) {
    final colors = AppColors.of(context);
    final supportsOAuth =
        selected.authKind == 'oAuth' || selected.authKind == 'either';
    return ListView(
      padding: const EdgeInsets.all(AppSpacing.xl),
      children: [
        Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Flexible(
                        child: Text(
                          selected.displayName,
                          overflow: TextOverflow.ellipsis,
                          style: Theme.of(context).textTheme.titleMedium,
                        ),
                      ),
                      const SizedBox(width: 8),
                      StatusBadge(
                        label: selected.configured
                            ? (selected.statusBadge.isNotEmpty
                                  ? selected.statusBadge
                                  : 'ready')
                            : 'unset',
                        tone: selected.configured
                            ? AppTone.success
                            : AppTone.neutral,
                      ),
                    ],
                  ),
                  const SizedBox(height: 2),
                  Text(
                    selected.adapter.isEmpty
                        ? selected.id
                        : '${selected.id} · ${selected.adapter}',
                    style: AppTypography.monoStyle(
                      13.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
            ),
            if (selected.isCustom) ...[
              if (widget.adapter.probeProviderModels != null &&
                  selected.adapter == 'openai' &&
                  (selected.baseUrl?.isNotEmpty == true)) ...[
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: _busy ? null : () => unawaited(_probeProvider(selected.id)),
                  child: const Text('Probe'),
                ),
                const SizedBox(width: 6),
              ],
              OutlinedButton(
                style: AppButtonStyles.compactOutlined(context),
                onPressed: _busy
                    ? null
                    : () => setState(() {
                        _customMode = _CustomFormMode.edit;
                        _error = null;
                        _notice = null;
                      }),
                child: const Text('Edit'),
              ),
              const SizedBox(width: 6),
              OutlinedButton(
                style: AppButtonStyles.compactDestructive(context),
                onPressed: _busy ? null : _deleteCustom,
                child: const Text('Delete'),
              ),
              const SizedBox(width: 6),
            ],
            if (selected.configured)
              OutlinedButton.icon(
                key: const Key('provider-remove-key-button'),
                style: AppButtonStyles.compactDestructive(context),
                onPressed: _busy ? null : _removeKey,
                icon: const Icon(Icons.delete_outline, size: 14),
                label: const Text('Remove key'),
              ),
          ],
        ),
        if (selected.id == 'mlx' &&
            widget.adapter.loadMlxServerStatus != null) ...[
          const SizedBox(height: AppSpacing.md),
          MlxServerControlsCard(
            status: _mlxStatus,
            busy: _busy,
            onRefresh: () => unawaited(_refreshMlxStatus()),
            onStart: widget.adapter.startMlxServer != null
                ? _startMlxServer
                : null,
            onStop: widget.adapter.stopMlxServer != null
                ? () => unawaited(_stopMlxServer())
                : null,
            onOpenHfModels: widget.onOpenHfModels != null
                ? () => unawaited(_openHfModels())
                : null,
          ),
          const SizedBox(height: AppSpacing.sm),
          Align(
            alignment: Alignment.centerLeft,
            child: OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: _busy ? null : () => unawaited(_probeProvider('mlx')),
              icon: const Icon(Icons.radar, size: 14),
              label: const Text('Probe live models'),
            ),
          ),
        ],
        if (selected.id == 'llama-cpp' &&
            widget.adapter.loadLlamaServerStatus != null) ...[
          const SizedBox(height: AppSpacing.md),
          LlamaServerControlsCard(
            status: _llamaStatus,
            busy: _busy,
            onRefresh: () => unawaited(_refreshLlamaStatus()),
            onStart: widget.adapter.startLlamaServer != null
                ? () => unawaited(_startLlamaServer())
                : null,
            onStop: widget.adapter.stopLlamaServer != null
                ? () => unawaited(_stopLlamaServer())
                : null,
            onOpenConfig: widget.adapter.loadLlamaServerConfig != null
                ? _openLlamaConfig
                : null,
            onCleanCache: widget.adapter.cleanLlamaServerCache,
            onOpenHfModels: widget.onOpenHfModels != null
                ? () => unawaited(_openHfModels())
                : null,
          ),
          const SizedBox(height: AppSpacing.sm),
          Align(
            alignment: Alignment.centerLeft,
            child: OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: _busy ? null : () => unawaited(_probeProvider('llama-cpp')),
              icon: const Icon(Icons.radar, size: 14),
              label: const Text('Probe live models'),
            ),
          ),
        ],
        if (selected.id == 'ollama' || selected.adapter == 'ollama') ...[
          const SizedBox(height: AppSpacing.md),
          Wrap(
            spacing: 8,
            runSpacing: 6,
            children: [
              if (widget.adapter.probeProviderModels != null)
                OutlinedButton.icon(
                  key: const Key('ollama-probe-models-button'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: _busy
                      ? null
                      : () => unawaited(_probeProvider(selected.id)),
                  icon: const Icon(Icons.radar, size: 14),
                  label: const Text('Probe live models'),
                ),
              if (widget.onOpenHfModels != null)
                OutlinedButton.icon(
                  key: const Key('ollama-open-hf-button'),
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () => unawaited(_openHfModels()),
                  icon: const Icon(Icons.downloading_outlined, size: 14),
                  label: const Text('Open Hugging Face'),
                ),
            ],
          ),
          if (widget.adapter.loadHfModels != null) ...[
            const SizedBox(height: AppSpacing.sm),
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.border),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    children: [
                      Expanded(
                        child: Text(
                          'Discover Hugging Face models (${_hfLibrary.models.length})',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.controlLabel(
                            colors.mutedForeground,
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      IconButton(
                        tooltip: 'Refresh HF models',
                        constraints: const BoxConstraints.tightFor(
                          width: 24,
                          height: 24,
                        ),
                        padding: EdgeInsets.zero,
                        onPressed: () => unawaited(_refreshHfModels()),
                        icon: const Icon(Icons.refresh, size: 14),
                      ),
                    ],
                  ),
                  if (_hfLibrary.models.isEmpty)
                    Text(
                      'No local Hugging Face GGUF models discovered yet.',
                      style: TextStyle(
                        fontSize: 13.0,
                        color: colors.mutedForeground,
                      ),
                    )
                  else
                    for (final model in _hfLibrary.models)
                      Padding(
                        padding: const EdgeInsets.only(top: 6),
                        child: Row(
                          children: [
                            Expanded(
                              child: Text(
                                model.ollamaRef,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  12.5,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                            const SizedBox(width: 6),
                            OutlinedButton(
                              style: AppButtonStyles.compactOutlined(
                                context,
                              ),
                              onPressed: () {
                                unawaited(
                                  Clipboard.setData(
                                    ClipboardData(text: model.ollamaRef),
                                  ),
                                );
                                setState(() {
                                  _notice =
                                      'Copied ${model.ollamaRef} (ollama run ${model.ollamaRef})';
                                });
                              },
                              child: const Text('Copy ref'),
                            ),
                            const SizedBox(width: 4),
                            OutlinedButton(
                              style: AppButtonStyles.compactOutlined(
                                context,
                              ),
                              onPressed: () {
                                unawaited(
                                  Clipboard.setData(
                                    ClipboardData(text: model.modelPath),
                                  ),
                                );
                                setState(() {
                                  _notice = 'Copied path ${model.modelPath}';
                                });
                              },
                              child: const Text('Copy path'),
                            ),
                          ],
                        ),
                      ),
                ],
              ),
            ),
          ],
        ],
        const SizedBox(height: AppSpacing.lg),
        SettingsGroup(
          title: 'Credentials',
          children: [
            Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(
                    'API Key',
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w500,
                      color: colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Row(
                    children: [
                      Expanded(
                        child: TextField(
                          key: const Key('provider-api-key-input'),
                          controller: _apiKeyCtrl,
                          obscureText: !_revealApiKey,
                          decoration: InputDecoration(
                            hintText: selected.configured
                                ? 'Enter a new API key to replace…'
                                : 'Paste API key…',
                            suffixIcon: IconButton(
                              tooltip: _revealApiKey
                                  ? 'Hide API key'
                                  : 'Reveal API key',
                              onPressed: () => setState(
                                () => _revealApiKey = !_revealApiKey,
                              ),
                              icon: Icon(
                                _revealApiKey
                                    ? Icons.visibility_off_outlined
                                    : Icons.visibility_outlined,
                                size: 15,
                              ),
                            ),
                          ),
                          onSubmitted: (_) => unawaited(_saveApiKey()),
                        ),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                      FilledButton(
                        key: const Key('provider-save-key-button'),
                        style: AppButtonStyles.fieldFilled(context),
                        onPressed: _busy ? null : _saveApiKey,
                        child: const Text('Save'),
                      ),
                    ],
                  ),
                  if (selected.envVars.isNotEmpty) ...[
                    const SizedBox(height: 6),
                    Text(
                      'Credential source env: ${selected.envVars.join(", ")}',
                      style: TextStyle(
                        fontSize: 13.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ],
              ),
            ),
            Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(
                    'Base URL override',
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w500,
                      color: colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Row(
                    children: [
                      Expanded(
                        child: TextField(
                          key: const Key('provider-base-url-input'),
                          controller: _baseUrlCtrl,
                          decoration: const InputDecoration(
                            hintText: 'https://api.example.com/v1',
                          ),
                        ),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                      OutlinedButton(
                        key: const Key('provider-save-url-button'),
                        style: AppButtonStyles.fieldOutlined(context),
                        onPressed: _busy ? null : _saveBaseUrl,
                        child: const Text('Save URL'),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ],
        ),
        if (supportsOAuth) ...[
          const SizedBox(height: AppSpacing.xl),
          SettingsGroup(
            title: 'ChatGPT OAuth Login',
            trailing: FilledButton(
              style: AppButtonStyles.compactFilled(context),
              onPressed: _busy ? null : _startOAuth,
              child: const Text('Start OAuth'),
            ),
            children: [
              if (_oauthAttempt != null &&
                  _oauthAttempt!.providerId == selected.id)
                Padding(
                  padding: AppInsets.card,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      TextButton.icon(
                        onPressed: () {
                          final uri = Uri.tryParse(_oauthAttempt!.url);
                          if (uri != null) {
                            unawaited(
                              launchUrl(
                                uri,
                                mode: LaunchMode.externalApplication,
                              ),
                            );
                          }
                        },
                        icon: const Icon(Icons.open_in_new, size: 14),
                        label: const Text('Open authorization link'),
                      ),
                      const SizedBox(height: 6),
                      Row(
                        children: [
                          Expanded(
                            child: TextField(
                              controller: _oauthPasteCtrl,
                              decoration: const InputDecoration(
                                hintText: 'Paste redirect URL or code…',
                              ),
                            ),
                          ),
                          const SizedBox(width: 8),
                          FilledButton(
                            style: AppButtonStyles.fieldFilled(context),
                            onPressed: _busy ? null : _completeOAuth,
                            child: const Text('Complete'),
                          ),
                          const SizedBox(width: 6),
                          TextButton(
                            onPressed: () {
                              final attempt = _oauthAttempt!;
                              _stopOAuthPollTimer();
                              unawaited(
                                widget.adapter.cancelChatGptLogin(
                                  attempt.providerId,
                                  attempt.attemptId,
                                ),
                              );
                              setState(() => _oauthAttempt = null);
                            },
                            child: const Text('Cancel'),
                          ),
                        ],
                      ),
                    ],
                  ),
                )
              else
                SettingsRow(
                  title: 'Browser sign-in',
                  subtitle:
                      'Authenticate with ChatGPT using the OAuth flow.',
                  trailing: StatusBadge(
                    label: selected.configured ? 'connected' : 'not connected',
                    tone: selected.configured
                        ? AppTone.success
                        : AppTone.neutral,
                  ),
                ),
            ],
          ),
        ],
      ],
    );
  }
}

class _CustomProviderForm extends StatefulWidget {
  const _CustomProviderForm({
    this.initialProvider,
    this.initialContextWindow,
    required this.showSampling,
    required this.busy,
    this.error,
    required this.onCancel,
    this.onDelete,
    required this.onSubmit,
    this.loadHfModels,
  });

  final ProviderSummary? initialProvider;
  final int? initialContextWindow;
  final bool showSampling;
  final bool busy;
  final String? error;
  final VoidCallback onCancel;
  final VoidCallback? onDelete;
  final Future<void> Function(Map<String, dynamic> body) onSubmit;
  final Future<HfLibrarySnapshot> Function()? loadHfModels;

  @override
  State<_CustomProviderForm> createState() => _CustomProviderFormState();
}

class _CustomProviderFormState extends State<_CustomProviderForm> {
  late final TextEditingController _nameCtrl;
  late final TextEditingController _urlCtrl;
  late final TextEditingController _keyCtrl;
  late final TextEditingController _modelCtrl;
  late final TextEditingController _ctxCtrl;
  late final TextEditingController _tempCtrl;
  late String _adapter;
  String? _effort;
  bool _revealKey = false;
  String? _localError;
  List<HfLocalModel> _hfModels = const [];

  @override
  void initState() {
    super.initState();
    final p = widget.initialProvider;
    _nameCtrl = TextEditingController(text: p?.displayName ?? '');
    _urlCtrl = TextEditingController(text: p?.baseUrl ?? '');
    _keyCtrl = TextEditingController();
    _modelCtrl = TextEditingController(text: p?.defaultModel ?? '');
    _ctxCtrl = TextEditingController(
      text: widget.initialContextWindow?.toString() ?? '',
    );
    _tempCtrl = TextEditingController();
    _adapter = (p?.adapter.isNotEmpty == true) ? p!.adapter : 'openai';
    _effort = p == null ? 'medium' : null;
    if (widget.loadHfModels != null) {
      unawaited(_loadHfModels());
    }
  }

  Future<void> _loadHfModels() async {
    try {
      final lib = await widget.loadHfModels!();
      if (!mounted) return;
      setState(() => _hfModels = lib.models);
    } catch (_) {}
  }

  @override
  void dispose() {
    _nameCtrl.dispose();
    _urlCtrl.dispose();
    _keyCtrl.dispose();
    _modelCtrl.dispose();
    _ctxCtrl.dispose();
    _tempCtrl.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final name = _nameCtrl.text.trim();
    final url = _urlCtrl.text.trim();
    if (name.isEmpty) {
      setState(() => _localError = 'Provider name is required.');
      return;
    }
    if (url.isEmpty) {
      setState(() => _localError = 'Base URL is required.');
      return;
    }
    final ctxParsed = parseContextWindowInput(_ctxCtrl.text);
    if (!ctxParsed.isOk) {
      setState(() => _localError = ctxParsed.error);
      return;
    }
    double? temp;
    if (widget.showSampling && _tempCtrl.text.trim().isNotEmpty) {
      final parsed = double.tryParse(_tempCtrl.text.trim());
      if (parsed == null || parsed < 0 || parsed > 2) {
        setState(
          () => _localError = 'Temperature must be between 0.0 and 2.0.',
        );
        return;
      }
      temp = parsed;
    }
    setState(() => _localError = null);
    final key = _keyCtrl.text.trim();
    final model = _modelCtrl.text.trim();
    final existing = widget.initialProvider;
    await widget.onSubmit({
      if (existing != null) 'id': existing.id,
      'displayName': name,
      'adapter': _adapter,
      'baseUrl': url,
      if (key.isNotEmpty) 'apiKey': key,
      'requiresApiKey': key.isNotEmpty
          ? true
          : (existing != null ? existing.authKind != 'none' : false),
      if (model.isNotEmpty) 'model': model,
      if (ctxParsed.value != null) 'contextWindowTokens': ctxParsed.value,
      if (widget.showSampling && _effort != null) 'effort': _effort,
      if (widget.showSampling && temp != null) 'temperature': temp,
    });
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final shownError = _localError ?? widget.error;
    final ctxHint = formatContextWindowHint(_ctxCtrl.text);
    final adapterValue = customProviderAdapters.any((a) => a.$1 == _adapter)
        ? _adapter
        : customProviderAdapters.first.$1;

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.xl),
      children: [
        Row(
          children: [
            Text(
              widget.initialProvider != null
                  ? 'Edit custom provider'
                  : 'Add custom provider',
              style: Theme.of(context).textTheme.titleMedium,
            ),
            const Spacer(),
            TextButton(onPressed: widget.onCancel, child: const Text('Back')),
          ],
        ),
        const SizedBox(height: AppSpacing.md),
        Row(
          children: [
            Expanded(
              child: TextField(
                key: const Key('custom-provider-name-input'),
                controller: _nameCtrl,
                decoration: const InputDecoration(hintText: 'Provider name'),
              ),
            ),
            const SizedBox(width: AppSpacing.sm),
            SizedBox(
              width: 210,
              child: Select<String>(
                value: adapterValue,
                hint: 'Adapter',
                options: [
                  for (final a in customProviderAdapters)
                    SelectOption(value: a.$1, label: a.$2),
                ],
                onChanged: (next) {
                  if (next != null) setState(() => _adapter = next);
                },
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.sm),
        TextField(
          key: const Key('custom-provider-url-input'),
          controller: _urlCtrl,
          decoration: const InputDecoration(
            hintText: 'Base URL (https://api.example.com/v1/)',
          ),
        ),
        const SizedBox(height: AppSpacing.sm),
        Row(
          children: [
            Expanded(
              child: TextField(
                key: const Key('custom-provider-key-input'),
                controller: _keyCtrl,
                obscureText: !_revealKey,
                decoration: InputDecoration(
                  hintText: widget.initialProvider?.configured == true
                      ? 'API key (blank = keep saved)'
                      : 'API key (optional)',
                  suffixIcon: IconButton(
                    tooltip: _revealKey ? 'Hide API key' : 'Reveal API key',
                    onPressed: () =>
                        setState(() => _revealKey = !_revealKey),
                    icon: Icon(
                      _revealKey
                          ? Icons.visibility_off_outlined
                          : Icons.visibility_outlined,
                      size: 15,
                    ),
                  ),
                ),
              ),
            ),
            const SizedBox(width: AppSpacing.sm),
            Expanded(
              child: TextField(
                key: const Key('custom-provider-model-input'),
                controller: _modelCtrl,
                style: AppTypography.monoStyle(13.5, color: colors.foreground),
                decoration: const InputDecoration(hintText: 'Model id'),
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.sm),
        TextField(
          controller: _ctxCtrl,
          onChanged: (_) => setState(() {}),
          style: AppTypography.monoStyle(13.5, color: colors.foreground),
          decoration: InputDecoration(
            hintText: 'Max context tokens (e.g. 128000 or 256K)',
            helperText: ctxHint,
          ),
        ),
        if (_hfModels.isNotEmpty) ...[
          const SizedBox(height: AppSpacing.sm),
          Text(
            'Discover HF models',
            style: AppTypography.controlLabel(colors.mutedForeground),
          ),
          const SizedBox(height: 4),
          Wrap(
            spacing: 6,
            runSpacing: 6,
            children: [
              for (final m in _hfModels)
                ActionChip(
                  label: Text(
                    _adapter == 'ollama' ? m.ollamaRef : m.id,
                    style: AppTypography.monoStyle(12.0),
                  ),
                  onPressed: () {
                    setState(() {
                      _modelCtrl.text = _adapter == 'ollama'
                          ? m.ollamaRef
                          : m.id;
                    });
                  },
                ),
            ],
          ),
        ],
        if (widget.showSampling) ...[
          const SizedBox(height: AppSpacing.sm),
          Row(
            children: [
              SizedBox(
                width: 180,
                child: Select<String>(
                  value: _effort,
                  hint: widget.initialProvider != null
                      ? 'Effort (keep existing)'
                      : 'Effort',
                  options: [
                    for (final e in effortTierOptions)
                      SelectOption(value: e, label: e),
                  ],
                  onChanged: (next) {
                    if (next != null) setState(() => _effort = next);
                  },
                ),
              ),
              const SizedBox(width: AppSpacing.sm),
              Expanded(
                child: TextField(
                  controller: _tempCtrl,
                  style: AppTypography.monoStyle(
                    13.5,
                    color: colors.foreground,
                  ),
                  decoration: const InputDecoration(
                    hintText: 'Temperature (0.0..2.0, optional)',
                  ),
                ),
              ),
            ],
          ),
        ],
        if (shownError != null) ...[
          const SizedBox(height: AppSpacing.sm),
          Text(
            shownError,
            style: TextStyle(fontSize: 13.5, color: colors.destructiveText),
          ),
        ],
        const SizedBox(height: AppSpacing.lg),
        Row(
          children: [
            if (widget.onDelete != null)
              OutlinedButton(
                style: AppButtonStyles.fieldDestructive(context),
                onPressed: widget.busy ? null : widget.onDelete,
                child: const Text('Delete provider'),
              ),
            const Spacer(),
            OutlinedButton(
              onPressed: widget.busy ? null : widget.onCancel,
              child: const Text('Cancel'),
            ),
            const SizedBox(width: AppSpacing.sm),
            FilledButton(
              key: const Key('custom-provider-save-button'),
              onPressed: widget.busy ? null : _submit,
              child: const Text('Save provider'),
            ),
          ],
        ),
      ],
    );
  }
}
