import 'dart:async';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_card.dart';
import '../widgets/app_divider.dart';
import '../widgets/code_box.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/copy_button.dart';
import '../widgets/empty_state.dart';
import '../widgets/field.dart';
import '../widgets/search_field.dart';
import '../widgets/segmented_control.dart';
import '../widgets/select.dart';
import '../widgets/shells.dart';
import '../widgets/status_badge.dart';
import '../widgets/switch_row.dart';
import '../widgets/tap_surface.dart';
import 'context_window_field.dart';
import 'context_window_parser.dart';
import 'hf_models_panel.dart';
import 'llama_models_ini.dart';
import 'local_model_runtime.dart';

typedef PickFileCallback = Future<String?> Function({
  String? initialDirectory,
  List<String> extensions,
});

Future<String?> _defaultPickFile({
  String? initialDirectory,
  List<String> extensions = const ['gguf'],
}) async {
  final groups = extensions.isEmpty
      ? const <XTypeGroup>[]
      : [XTypeGroup(label: 'GGUF models', extensions: extensions)];
  final file = await openFile(
    initialDirectory: initialDirectory,
    acceptedTypeGroups: groups,
  );
  return file?.path;
}

enum _ConfigTab { models, defaults, raw }

class _KvControllers {
  _KvControllers({String key = '', String value = ''})
    : keyCtrl = TextEditingController(text: key),
      valueCtrl = TextEditingController(text: value);

  final TextEditingController keyCtrl;
  final TextEditingController valueCtrl;

  void dispose() {
    keyCtrl.dispose();
    valueCtrl.dispose();
  }
}

class LlamaServerConfigDialog extends StatefulWidget {
  const LlamaServerConfigDialog({
    super.key,
    required this.loadConfig,
    required this.onSaveConfig,
    required this.onUpsertModel,
    this.onRemoveModel,
    this.recentLogs = const [],
    this.initialStatus,
    this.onSaveCacheDir,
    this.onCleanCache,
    this.onOpenCacheDir,
    this.onStatusUpdated,
    this.loadHfModels,
    this.onOpenHfModels,
    this.onConfigReloaded,
    this.pickDirectory,
    this.pickFile,
  });

  final Future<LlamaServerConfig> Function() loadConfig;
  final Future<LlamaServerConfig> Function(String content) onSaveConfig;
  final Future<LlamaServerConfig> Function(Map<String, dynamic> body)
  onUpsertModel;
  final Future<LlamaServerConfig> Function(String modelId)? onRemoveModel;
  final List<String> recentLogs;
  final LlamaServerStatus? initialStatus;
  final Future<LlamaServerStatus> Function(String? cacheDir)? onSaveCacheDir;
  final Future<LlamaCacheCleanupResult> Function()? onCleanCache;
  final Future<void> Function(String path)? onOpenCacheDir;
  final ValueChanged<LlamaServerStatus>? onStatusUpdated;
  final Future<HfLibrarySnapshot> Function()? loadHfModels;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onConfigReloaded;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;

  @override
  State<LlamaServerConfigDialog> createState() =>
      _LlamaServerConfigDialogState();
}

class _LlamaServerConfigDialogState extends State<LlamaServerConfigDialog> {
  final TextEditingController _iniCtrl = TextEditingController();
  final TextEditingController _cacheCtrl = TextEditingController();
  final TextEditingController _searchCtrl = TextEditingController();

  final TextEditingController _modelIdCtrl = TextEditingController();
  final TextEditingController _modelPathCtrl = TextEditingController();
  final TextEditingController _hfRepoCtrl = TextEditingController();
  final TextEditingController _hfFileCtrl = TextEditingController();
  final TextEditingController _mmprojCtrl = TextEditingController();
  final TextEditingController _draftCtrl = TextEditingController();
  final TextEditingController _shardCtrl = TextEditingController();
  final TextEditingController _ctxCtrl = TextEditingController();
  final TextEditingController _imgTokensCtrl = TextEditingController();
  final TextEditingController _tempCtrl = TextEditingController();
  final TextEditingController _topPCtrl = TextEditingController();
  final TextEditingController _topKCtrl = TextEditingController();

  final TextEditingController _defNglCtrl = TextEditingController();
  final TextEditingController _defNpCtrl = TextEditingController();
  final TextEditingController _defCtkCtrl = TextEditingController();
  final TextEditingController _defCtvCtrl = TextEditingController();
  final TextEditingController _defFitTargetCtrl = TextEditingController();

  final List<_KvControllers> _presetExtraCtrls = [];
  final List<_KvControllers> _defaultExtraCtrls = [];

  _ConfigTab _tab = _ConfigTab.models;
  LlamaServerStatus? _status;
  HfLibrarySnapshot _hfLibrary = const HfLibrarySnapshot();
  bool _showHfDiscover = false;
  bool _showAdvanced = false;
  bool _creatingNew = false;
  String? _editingOriginalId;
  LlamaPresetSource _presetSource = LlamaPresetSource.local;
  bool _loadOnStartup = false;
  String _defFa = '';
  String _presetBaseline = '';
  String _defaultsBaseline = '';

  String _path = '';
  String _lastLoadedIni = '';
  List<LlamaServerPresetModel> _presets = const [];
  bool _loading = true;
  bool _busy = false;
  String? _error;
  String? _notice;

  bool get _hasPresetForm => _creatingNew || _editingOriginalId != null;

  bool get _rawDirty => _iniCtrl.text != _lastLoadedIni;

  bool get _presetDirty =>
      _hasPresetForm && _computePresetSnapshot() != _presetBaseline;

  bool get _defaultsDirty => _computeDefaultsSnapshot() != _defaultsBaseline;

  @override
  void initState() {
    super.initState();
    _status = widget.initialStatus;
    _cacheCtrl.text = widget.initialStatus?.cacheDirOverride ?? '';
    _attachPresetListeners();
    _attachDefaultsListeners();
    _iniCtrl.addListener(_handleFieldChanged);
    _searchCtrl.addListener(_handleFieldChanged);
    unawaited(_load());
    if (widget.loadHfModels != null) {
      unawaited(_refreshHfModels());
    }
  }

  void _attachPresetListeners() {
    for (final ctrl in [
      _modelIdCtrl,
      _modelPathCtrl,
      _hfRepoCtrl,
      _hfFileCtrl,
      _mmprojCtrl,
      _draftCtrl,
      _shardCtrl,
      _ctxCtrl,
      _imgTokensCtrl,
      _tempCtrl,
      _topPCtrl,
      _topKCtrl,
    ]) {
      ctrl.addListener(_handleFieldChanged);
    }
  }

  void _attachDefaultsListeners() {
    for (final ctrl in [
      _defNglCtrl,
      _defNpCtrl,
      _defCtkCtrl,
      _defCtvCtrl,
      _defFitTargetCtrl,
    ]) {
      ctrl.addListener(_handleFieldChanged);
    }
  }

  void _handleFieldChanged() {
    if (mounted) setState(() {});
  }

  @override
  void dispose() {
    _iniCtrl.removeListener(_handleFieldChanged);
    _searchCtrl.removeListener(_handleFieldChanged);
    _iniCtrl.dispose();
    _cacheCtrl.dispose();
    _searchCtrl.dispose();
    _modelIdCtrl.dispose();
    _modelPathCtrl.dispose();
    _hfRepoCtrl.dispose();
    _hfFileCtrl.dispose();
    _mmprojCtrl.dispose();
    _draftCtrl.dispose();
    _shardCtrl.dispose();
    _ctxCtrl.dispose();
    _imgTokensCtrl.dispose();
    _tempCtrl.dispose();
    _topPCtrl.dispose();
    _topKCtrl.dispose();
    _defNglCtrl.dispose();
    _defNpCtrl.dispose();
    _defCtkCtrl.dispose();
    _defCtvCtrl.dispose();
    _defFitTargetCtrl.dispose();
    _disposeKvList(_presetExtraCtrls);
    _disposeKvList(_defaultExtraCtrls);
    super.dispose();
  }

  void _disposeKvList(List<_KvControllers> list) {
    for (final pair in list) {
      pair.keyCtrl.removeListener(_handleFieldChanged);
      pair.valueCtrl.removeListener(_handleFieldChanged);
      pair.dispose();
    }
    list.clear();
  }

  void _replaceKvList(
    List<_KvControllers> target,
    List<LlamaIniKeyValue> entries,
  ) {
    _disposeKvList(target);
    for (final entry in entries) {
      final pair = _KvControllers(key: entry.key, value: entry.value);
      pair.keyCtrl.addListener(_handleFieldChanged);
      pair.valueCtrl.addListener(_handleFieldChanged);
      target.add(pair);
    }
  }

  void _addKvRow(List<_KvControllers> target) {
    final pair = _KvControllers();
    pair.keyCtrl.addListener(_handleFieldChanged);
    pair.valueCtrl.addListener(_handleFieldChanged);
    setState(() => target.add(pair));
  }

  void _removeKvRow(List<_KvControllers> target, int index) {
    setState(() {
      final removed = target.removeAt(index);
      removed.keyCtrl.removeListener(_handleFieldChanged);
      removed.valueCtrl.removeListener(_handleFieldChanged);
      removed.dispose();
    });
  }

  String _computePresetSnapshot() {
    final extras = _presetExtraCtrls
        .map((pair) => '${pair.keyCtrl.text}=${pair.valueCtrl.text}')
        .join('\n');
    return [
      _modelIdCtrl.text,
      _presetSource.name,
      _modelPathCtrl.text,
      _hfRepoCtrl.text,
      _hfFileCtrl.text,
      _mmprojCtrl.text,
      _draftCtrl.text,
      _shardCtrl.text,
      _loadOnStartup.toString(),
      _ctxCtrl.text,
      _imgTokensCtrl.text,
      _tempCtrl.text,
      _topPCtrl.text,
      _topKCtrl.text,
      extras,
    ].join('\x00');
  }

  String _computeDefaultsSnapshot() {
    final extras = _defaultExtraCtrls
        .map((pair) => '${pair.keyCtrl.text}=${pair.valueCtrl.text}')
        .join('\n');
    return [
      _defNglCtrl.text,
      _defNpCtrl.text,
      _defFa,
      _defCtkCtrl.text,
      _defCtvCtrl.text,
      _defFitTargetCtrl.text,
      extras,
    ].join('\x00');
  }

  String _restartSuffix() => _status?.isManaged == true
      ? ' Restart llama-server to apply updated presets.'
      : '';

  void _loadDefaultsIntoControllers(String content) {
    final defaults = extractStructuredDefaults(content);
    _defNglCtrl.text = defaults['ngl'] ?? '';
    _defNpCtrl.text = defaults['np'] ?? '';
    final rawFa = (defaults['fa'] ?? '').toLowerCase();
    _defFa = const {'on', 'off', 'auto'}.contains(rawFa) ? rawFa : '';
    _defCtkCtrl.text = defaults['ctk'] ?? '';
    _defCtvCtrl.text = defaults['ctv'] ?? '';
    _defFitTargetCtrl.text = defaults['fit-target'] ?? '';
    _replaceKvList(_defaultExtraCtrls, extractExtraDefaultEntries(content));
    _defaultsBaseline = _computeDefaultsSnapshot();
  }

  void _loadPresetIntoForm(LlamaServerPresetModel preset, String iniContent) {
    final hasLocal = preset.model != null && preset.model!.trim().isNotEmpty;
    final hasHf =
        (preset.hfRepo != null && preset.hfRepo!.trim().isNotEmpty) ||
        (preset.hfFile != null && preset.hfFile!.trim().isNotEmpty);
    _creatingNew = false;
    _editingOriginalId = preset.id;
    _presetSource = (!hasLocal && hasHf)
        ? LlamaPresetSource.hfRepo
        : LlamaPresetSource.local;
    _modelIdCtrl.text = preset.id;
    _modelPathCtrl.text = preset.model ?? '';
    _hfRepoCtrl.text = preset.hfRepo ?? '';
    _hfFileCtrl.text = preset.hfFile ?? '';
    _mmprojCtrl.text = preset.mmproj ?? '';
    _draftCtrl.text = preset.modelDraft ?? '';
    _shardCtrl.text = preset.shard ?? '';
    _loadOnStartup = preset.loadOnStartup == true;
    _ctxCtrl.text = preset.ctxSize?.toString() ?? '';
    _imgTokensCtrl.text = preset.imageMaxTokens?.toString() ?? '';
    _tempCtrl.text = preset.temp != null ? formatLlamaFloat(preset.temp!) : '';
    _topPCtrl.text = preset.topP != null ? formatLlamaFloat(preset.topP!) : '';
    _topKCtrl.text = preset.topK?.toString() ?? '';
    final extras = extractExtraPresetEntries(iniContent, preset.id);
    _replaceKvList(_presetExtraCtrls, extras);
    _showAdvanced =
        _draftCtrl.text.trim().isNotEmpty ||
        _shardCtrl.text.trim().isNotEmpty ||
        extras.isNotEmpty;
    _presetBaseline = _computePresetSnapshot();
  }

  void _clearPresetForm({bool creatingNew = false}) {
    _creatingNew = creatingNew;
    _editingOriginalId = null;
    _presetSource = LlamaPresetSource.local;
    _modelIdCtrl.clear();
    _modelPathCtrl.clear();
    _hfRepoCtrl.clear();
    _hfFileCtrl.clear();
    _mmprojCtrl.clear();
    _draftCtrl.clear();
    _shardCtrl.clear();
    _loadOnStartup = false;
    _ctxCtrl.clear();
    _imgTokensCtrl.clear();
    _tempCtrl.clear();
    _topPCtrl.clear();
    _topKCtrl.clear();
    _replaceKvList(_presetExtraCtrls, const []);
    _showAdvanced = false;
    _presetBaseline = _computePresetSnapshot();
  }

  void _applyConfig(
    LlamaServerConfig cfg, {
    String? openPresetId,
    bool preserveEmptyForm = false,
  }) {
    _path = cfg.path;
    _lastLoadedIni = cfg.content;
    _iniCtrl.text = cfg.content;
    _presets = cfg.models;
    _loadDefaultsIntoControllers(cfg.content);

    if (openPresetId != null) {
      final match = _findPreset(openPresetId);
      if (match != null) {
        _loadPresetIntoForm(match, cfg.content);
        return;
      }
    }
    if (preserveEmptyForm && _presets.isEmpty) {
      _clearPresetForm(creatingNew: false);
      return;
    }
    if (_editingOriginalId != null) {
      final existing = _findPreset(_editingOriginalId!);
      if (existing != null) {
        _loadPresetIntoForm(existing, cfg.content);
        return;
      }
    }
    if (_presets.isNotEmpty) {
      _loadPresetIntoForm(_presets.first, cfg.content);
    } else {
      _clearPresetForm(creatingNew: false);
    }
  }

  LlamaServerPresetModel? _findPreset(String id) {
    for (final preset in _presets) {
      if (preset.id == id) return preset;
    }
    return null;
  }

  Future<bool> _confirmDiscardIfNeeded({
    required bool checkPreset,
    required bool checkDefaults,
    required bool checkRaw,
  }) async {
    final dirty =
        (checkPreset && _presetDirty) ||
        (checkDefaults && _defaultsDirty) ||
        (checkRaw && _rawDirty);
    if (!dirty) return true;
    return showConfirmDialog(
      context,
      title: 'Discard unsaved changes?',
      message: 'You have unsaved edits that will be lost.',
      confirmLabel: 'Discard',
      destructive: true,
    );
  }

  Future<void> _switchTab(_ConfigTab next) async {
    if (next == _tab || _busy) return;
    final canProceed = await _confirmDiscardIfNeeded(
      checkPreset: _tab == _ConfigTab.models,
      checkDefaults: _tab == _ConfigTab.defaults,
      checkRaw: _tab == _ConfigTab.raw,
    );
    if (!canProceed || !mounted) return;
    setState(() {
      if (_tab == _ConfigTab.models) {
        if (_editingOriginalId != null) {
          final match = _findPreset(_editingOriginalId!);
          if (match != null) {
            _loadPresetIntoForm(match, _lastLoadedIni);
          } else {
            _clearPresetForm(creatingNew: false);
          }
        } else if (_creatingNew) {
          if (_presets.isNotEmpty) {
            _loadPresetIntoForm(_presets.first, _lastLoadedIni);
          } else {
            _clearPresetForm(creatingNew: false);
          }
        }
      } else if (_tab == _ConfigTab.defaults) {
        _loadDefaultsIntoControllers(_lastLoadedIni);
      } else if (_tab == _ConfigTab.raw) {
        _iniCtrl.text = _lastLoadedIni;
      }
      _error = null;
      _tab = next;
    });
  }

  Future<void> _openPreset(LlamaServerPresetModel preset) async {
    if (_busy) return;
    if (!_creatingNew && _editingOriginalId == preset.id) return;
    final canProceed = await _confirmDiscardIfNeeded(
      checkPreset: true,
      checkDefaults: false,
      checkRaw: false,
    );
    if (!canProceed || !mounted) return;
    setState(() {
      _loadPresetIntoForm(preset, _lastLoadedIni);
      _error = null;
      _notice = null;
    });
  }

  Future<void> _startNewPreset() async {
    if (_busy) return;
    if (_creatingNew) return;
    final canProceed = await _confirmDiscardIfNeeded(
      checkPreset: true,
      checkDefaults: false,
      checkRaw: false,
    );
    if (!canProceed || !mounted) return;
    setState(() {
      _clearPresetForm(creatingNew: true);
      _error = null;
      _notice = null;
    });
  }

  void _resetPresetForm() {
    setState(() {
      if (_editingOriginalId != null) {
        final existing = _findPreset(_editingOriginalId!);
        if (existing != null) {
          _loadPresetIntoForm(existing, _lastLoadedIni);
        }
      } else if (_creatingNew) {
        _clearPresetForm(creatingNew: true);
      }
      _error = null;
    });
  }

  Future<void> _load() async {
    try {
      final cfg = await widget.loadConfig();
      if (!mounted) return;
      setState(() {
        _applyConfig(cfg, preserveEmptyForm: true);
        _loading = false;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  Future<void> _refreshHfModels() async {
    final cb = widget.loadHfModels;
    if (cb == null) return;
    try {
      final lib = await cb();
      if (!mounted) return;
      setState(() => _hfLibrary = lib);
    } catch (_) {}
  }

  Future<void> _reloadConfigIfClean() async {
    try {
      final cfg = await widget.loadConfig();
      if (!mounted) return;
      final isClean = !_rawDirty && !_presetDirty && !_defaultsDirty;
      setState(() {
        _path = cfg.path;
        _presets = cfg.models;
        if (isClean) {
          _applyConfig(cfg, preserveEmptyForm: true);
        }
      });
    } catch (_) {}
  }

  Future<void> _openHfModels() async {
    final cb = widget.onOpenHfModels;
    if (cb == null) return;
    await cb();
    if (!mounted) return;
    await _refreshHfModels();
    await _reloadConfigIfClean();
  }

  Future<void> _addHfModelPreset(HfLocalModel model) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final cfg = await widget.onUpsertModel({
        'id': model.id,
        'model': model.modelPath,
        if (model.draftPath != null) 'modelDraft': model.draftPath,
        if (model.shards.isNotEmpty) 'shard': model.shards.join(','),
        if (model.mmprojPath != null) 'mmproj': model.mmprojPath,
      });
      if (!mounted) return;
      setState(() {
        _applyConfig(cfg, openPresetId: model.id);
        _notice = 'Added [${model.id}] to models.ini.${_restartSuffix()}';
      });
      widget.onConfigReloaded?.call();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _pickFileInto(TextEditingController ctrl) async {
    final picker = widget.pickFile ?? _defaultPickFile;
    final current = ctrl.text.trim();
    String? initialDir;
    if (current.isNotEmpty) {
      final slash = current.lastIndexOf('/');
      if (slash > 0) initialDir = current.substring(0, slash);
    }
    initialDir ??= _status?.cacheDir;
    final picked = await picker(
      initialDirectory: initialDir,
      extensions: const ['gguf'],
    );
    if (picked == null || picked.isEmpty || !mounted) return;
    ctrl.text = picked;
  }

  Future<void> _browseCacheDir() async {
    final picker = resolvePickDirectory(widget.pickDirectory);
    final current = _cacheCtrl.text.trim();
    final initial = current.isNotEmpty ? current : _status?.cacheDir;
    final picked = await picker(initialDirectory: initial);
    if (picked == null || picked.isEmpty || !mounted) return;
    setState(() => _cacheCtrl.text = picked);
  }

  Future<void> _saveCacheDir() async {
    final cb = widget.onSaveCacheDir;
    if (cb == null || _busy) return;
    final raw = _cacheCtrl.text.trim();
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final updated = await cb(raw.isEmpty ? null : raw);
      if (!mounted) return;
      _status = updated;
      _cacheCtrl.text = updated.cacheDirOverride ?? '';
      widget.onStatusUpdated?.call(updated);
      final restartHint = updated.isManaged
          ? ' Restart llama-server to apply.'
          : '';
      setState(
        () => _notice = raw.isEmpty
            ? 'Cleared LLAMA_CACHE override.$restartHint'
            : 'Saved LLAMA_CACHE override.$restartHint',
      );
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _openCacheDir() async {
    final dir = _status?.cacheDir;
    if (dir == null || dir.isEmpty) return;
    setState(() {
      _error = null;
      _notice = null;
    });
    try {
      final cb = widget.onOpenCacheDir ?? openLocalDirectory;
      await cb(dir);
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  Future<void> _cleanCacheDir() async {
    final cb = widget.onCleanCache;
    final dir = _status?.cacheDir ?? '';
    if (cb == null || _busy) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Clean cached llama.cpp models?',
      message:
          'Delete cached model files, partial downloads, and lock folders in:\n$dir\n\nUnrelated files are kept.',
      confirmLabel: 'Clean cache',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final res = await cb();
      if (!mounted) return;
      setState(() {
        _notice = res.removedEntries == 0
            ? 'Cache is already empty.'
            : 'Removed ${res.removedEntries} item${res.removedEntries == 1 ? '' : 's'} (${formatHfBytes(res.freedBytes)}).';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  List<LlamaIniKeyValue>? _collectExtraEntries(
    List<_KvControllers> ctrls,
    String label,
  ) {
    final result = <LlamaIniKeyValue>[];
    for (final pair in ctrls) {
      final key = pair.keyCtrl.text.trim();
      final value = pair.valueCtrl.text.trim();
      if (key.isEmpty && value.isEmpty) continue;
      final keyErr = validateLlamaIniKey(key);
      if (keyErr != null) {
        setState(() => _error = '$label: $keyErr');
        return null;
      }
      if (value.isEmpty) {
        setState(() => _error = '$label: value is required for "$key".');
        return null;
      }
      result.add(LlamaIniKeyValue(key: key, value: value));
    }
    return result;
  }

  Future<void> _savePreset() async {
    if (_busy) return;
    final id = _modelIdCtrl.text.trim();
    final idError = validateLlamaPresetId(id);
    if (idError != null) {
      setState(() => _error = idError);
      return;
    }
    final duplicate = _presets.any(
      (preset) => preset.id == id && preset.id != _editingOriginalId,
    );
    if (duplicate) {
      setState(() => _error = 'A preset named [$id] already exists.');
      return;
    }

    final ctx = parseContextWindowInput(_ctxCtrl.text);
    if (!ctx.isOk) {
      setState(() => _error = ctx.error);
      return;
    }
    if (ctx.value != null && ctx.value! <= 0) {
      setState(() => _error = 'Context window must be greater than 0.');
      return;
    }

    final imgRaw = _imgTokensCtrl.text.trim();
    int? imgTokens;
    if (imgRaw.isNotEmpty) {
      imgTokens = int.tryParse(imgRaw);
      if (imgTokens == null || imgTokens < 0) {
        setState(
          () => _error = 'Max image tokens must be a non-negative integer.',
        );
        return;
      }
    }

    final tempRaw = _tempCtrl.text.trim();
    double? temp;
    if (tempRaw.isNotEmpty) {
      temp = double.tryParse(tempRaw);
      if (temp == null || !temp.isFinite || temp < 0.0 || temp > 2.0) {
        setState(() => _error = 'Temperature must be between 0.0 and 2.0.');
        return;
      }
    }

    final topPRaw = _topPCtrl.text.trim();
    double? topP;
    if (topPRaw.isNotEmpty) {
      topP = double.tryParse(topPRaw);
      if (topP == null || !topP.isFinite || topP < 0.0 || topP > 1.0) {
        setState(() => _error = 'Top-P must be between 0.0 and 1.0.');
        return;
      }
    }

    final topKRaw = _topKCtrl.text.trim();
    int? topK;
    if (topKRaw.isNotEmpty) {
      topK = int.tryParse(topKRaw);
      if (topK == null || topK < 0) {
        setState(() => _error = 'Top-K must be a non-negative integer.');
        return;
      }
    }

    final extras = _collectExtraEntries(_presetExtraCtrls, 'Custom flags');
    if (extras == null) return;

    final draft = LlamaPresetDraft(
      id: id,
      source: _presetSource,
      modelPath: _modelPathCtrl.text,
      hfRepo: _hfRepoCtrl.text,
      hfFile: _hfFileCtrl.text,
      mmproj: _mmprojCtrl.text,
      modelDraft: _draftCtrl.text,
      shard: _shardCtrl.text,
      loadOnStartup: _loadOnStartup,
      ctxSize: ctx.value,
      imageMaxTokens: imgTokens,
      temp: temp,
      topP: topP,
      topK: topK,
      extraEntries: extras,
    );

    final updatedIni = upsertLlamaIniModelSection(
      _lastLoadedIni,
      originalId: _creatingNew ? null : _editingOriginalId,
      draft: draft,
    );

    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final cfg = await widget.onSaveConfig(updatedIni);
      if (!mounted) return;
      final verb = _creatingNew ? 'Added' : 'Saved';
      setState(() {
        _applyConfig(cfg, openPresetId: id);
        _notice = '$verb [$id] in models.ini.${_restartSuffix()}';
      });
      widget.onConfigReloaded?.call();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _saveDefaults() async {
    if (_busy) return;
    final extras = _collectExtraEntries(
      _defaultExtraCtrls,
      'Custom defaults',
    );
    if (extras == null) return;
    final updatedIni = updateLlamaIniDefaults(
      _lastLoadedIni,
      structuredDefaults: {
        'ngl': _defNglCtrl.text,
        'np': _defNpCtrl.text,
        'fa': _defFa,
        'ctk': _defCtkCtrl.text,
        'ctv': _defCtvCtrl.text,
        'fit-target': _defFitTargetCtrl.text,
      },
      extraEntries: extras,
    );
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final cfg = await widget.onSaveConfig(updatedIni);
      if (!mounted) return;
      setState(() {
        _applyConfig(cfg, openPresetId: _editingOriginalId);
        _notice = 'Saved [*] defaults in models.ini.${_restartSuffix()}';
      });
      widget.onConfigReloaded?.call();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _saveRaw() async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final cfg = await widget.onSaveConfig(_iniCtrl.text);
      if (!mounted) return;
      setState(() {
        _applyConfig(
          cfg,
          openPresetId: _editingOriginalId,
          preserveEmptyForm: true,
        );
        _notice = 'Saved models.ini.${_restartSuffix()}';
      });
      widget.onConfigReloaded?.call();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _removePreset(String id) async {
    if (_busy) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove models.ini preset?',
      message: 'Remove [$id] from models.ini? Downloaded model files are kept.',
      confirmLabel: 'Remove',
      destructive: true,
    );
    if (!confirmed || !mounted) return;

    final currentIdx = _presets.indexWhere((p) => p.id == id);
    String? fallbackId;
    if (_editingOriginalId == id && _presets.length > 1) {
      final nextIdx = currentIdx >= 0 && currentIdx + 1 < _presets.length
          ? currentIdx + 1
          : 0;
      fallbackId = _presets[nextIdx].id;
    } else if (_editingOriginalId != id) {
      fallbackId = _editingOriginalId;
    }

    setState(() {
      _busy = true;
      _error = null;
      _notice = null;
    });
    try {
      final removeCb = widget.onRemoveModel;
      final cfg = removeCb != null
          ? await removeCb(id)
          : await widget.onSaveConfig(
              removeLlamaIniSection(_lastLoadedIni, id),
            );
      if (!mounted) return;
      setState(() {
        _applyConfig(cfg, openPresetId: fallbackId, preserveEmptyForm: true);
        _notice = 'Removed [$id] from models.ini.${_restartSuffix()}';
      });
      widget.onConfigReloaded?.call();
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
    return DialogShell(
      title: 'llama-server models.ini',
      icon: Icons.tune,
      maxWidth: 940,
      maxHeight: 740,
      footer: Row(
        children: [
          if (_path.isNotEmpty) ...[
            Expanded(
              child: Text(
                _path,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: AppTypography.monoStyle(
                  12.5,
                  color: colors.mutedForeground,
                ),
              ),
            ),
            const SizedBox(width: 4),
            CopyButton(text: _path, tooltip: 'Copy models.ini path'),
          ] else
            const Spacer(),
          const SizedBox(width: 8),
          OutlinedButton(
            key: const Key('llama-server-dialog-close-button'),
            onPressed: _busy ? null : () => Navigator.of(context).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
      child: _loading
          ? const Center(child: CircularProgressIndicator())
          : Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Padding(
                  padding: const EdgeInsets.fromLTRB(20, 12, 20, 12),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      SegmentedControl<_ConfigTab>(
                        options: [
                          SegmentOption(
                            value: _ConfigTab.models,
                            label: 'Models (${_presets.length})',
                            icon: Icons.layers_outlined,
                            optionKey: const Key('llama-config-tab-models'),
                          ),
                          const SegmentOption(
                            value: _ConfigTab.defaults,
                            label: 'Defaults & Cache',
                            icon: Icons.tune,
                            optionKey: Key('llama-config-tab-defaults'),
                          ),
                          const SegmentOption(
                            value: _ConfigTab.raw,
                            label: 'Raw INI',
                            icon: Icons.code,
                            optionKey: Key('llama-config-tab-raw'),
                          ),
                        ],
                        value: _tab,
                        onChanged: (next) => unawaited(_switchTab(next)),
                      ),
                      if (_error != null) ...[
                        const SizedBox(height: 10),
                        AppBanner(tone: AppTone.destructive, message: _error!),
                      ],
                      if (_notice != null) ...[
                        const SizedBox(height: 10),
                        AppBanner(tone: AppTone.success, message: _notice!),
                      ],
                    ],
                  ),
                ),
                const AppDivider(),
                Expanded(
                  child: switch (_tab) {
                    _ConfigTab.models => _buildModelsTab(colors),
                    _ConfigTab.defaults => _buildDefaultsTab(colors),
                    _ConfigTab.raw => _buildRawTab(colors),
                  },
                ),
              ],
            ),
    );
  }

  Widget _buildModelsTab(AppColors colors) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final wide = constraints.maxWidth >= 660;
        if (wide) {
          return Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SizedBox(width: 296, child: _buildPresetListPane(colors)),
              const VerticalDivider(width: 1, thickness: 1),
              Expanded(child: _buildPresetEditorPane(colors)),
            ],
          );
        }
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SizedBox(height: 220, child: _buildPresetListPane(colors)),
            const AppDivider(),
            Expanded(child: _buildPresetEditorPane(colors)),
          ],
        );
      },
    );
  }

  Widget _buildPresetListPane(AppColors colors) {
    final query = _searchCtrl.text.trim().toLowerCase();
    final filtered = query.isEmpty
        ? _presets
        : _presets
              .where((preset) => preset.id.toLowerCase().contains(query))
              .toList();
    final presetIds = _presets.map((p) => p.id).toSet();

    return Container(
      color: colors.sidebar.withValues(alpha: 0.45),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 12, 8),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    'Available models (${_presets.length})',
                    style: AppTypography.controlLabel(colors.mutedForeground),
                  ),
                ),
                FilledButton.icon(
                  key: const Key('llama-preset-add-button'),
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: _busy ? null : () => unawaited(_startNewPreset()),
                  icon: const Icon(Icons.add, size: 14),
                  label: const Text('Add'),
                ),
              ],
            ),
          ),
          if (_presets.length >= 6)
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
              child: SearchField(
                controller: _searchCtrl,
                hintText: 'Filter presets…',
                onClear: _searchCtrl.clear,
              ),
            ),
          Expanded(
            child: filtered.isEmpty
                ? Center(
                    child: Padding(
                      padding: const EdgeInsets.all(16),
                      child: Text(
                        _presets.isEmpty
                            ? 'No model presets yet.'
                            : 'No matching presets.',
                        style: AppTypography.caption(colors.mutedForeground),
                        textAlign: TextAlign.center,
                      ),
                    ),
                  )
                : ListView.separated(
                    padding: const EdgeInsets.fromLTRB(10, 0, 10, 10),
                    itemCount: filtered.length,
                    separatorBuilder: (_, _) => const SizedBox(height: 4),
                    itemBuilder: (context, index) {
                      final preset = filtered[index];
                      final isOpenInEditor =
                          !_creatingNew && _editingOriginalId == preset.id;
                      return _buildPresetRow(colors, preset, isOpenInEditor);
                    },
                  ),
          ),
          if (widget.loadHfModels != null || widget.onOpenHfModels != null) ...[
            const AppDivider(),
            _buildHfDiscoveryStrip(colors, presetIds),
          ],
        ],
      ),
    );
  }

  Widget _buildPresetRow(
    AppColors colors,
    LlamaServerPresetModel preset,
    bool isOpenInEditor,
  ) {
    final hasLocal = preset.model != null && preset.model!.isNotEmpty;
    final hasHf = preset.hfRepo != null && preset.hfRepo!.isNotEmpty;
    final hasVision = preset.mmproj != null || preset.imageMaxTokens != null;
    final hasDraft = preset.modelDraft != null && preset.modelDraft!.isNotEmpty;

    return TapSurface(
      borderRadius: AppRadii.radiusMd,
      selected: isOpenInEditor,
      selectedColor: colors.sidebarAccent,
      onTap: _busy ? null : () => unawaited(_openPreset(preset)),
      child: Container(
        key: Key('llama-preset-item-${preset.id}'),
        padding: const EdgeInsets.fromLTRB(10, 8, 6, 8),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Text(
                    preset.id,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: isOpenInEditor
                          ? colors.foregroundStrong
                          : colors.foreground,
                      fontWeight: isOpenInEditor
                          ? FontWeight.w600
                          : FontWeight.w500,
                    ),
                  ),
                ),
                const SizedBox(width: 4),
                Icon(
                  Icons.chevron_right,
                  size: 16,
                  color: isOpenInEditor
                      ? colors.foreground
                      : colors.mutedForeground.withValues(alpha: 0.6),
                ),
              ],
            ),
            const SizedBox(height: 6),
            Row(
              children: [
                Expanded(
                  child: Wrap(
                    spacing: 4,
                    runSpacing: 4,
                    children: [
                      if (hasLocal)
                        const StatusBadge(
                          label: 'local',
                          tone: AppTone.neutral,
                        )
                      else if (hasHf)
                        const StatusBadge(
                          label: 'hf-repo',
                          tone: AppTone.neutral,
                        ),
                      if (preset.loadOnStartup == true)
                        const StatusBadge(
                          label: 'startup',
                          tone: AppTone.neutral,
                        ),
                      if (preset.ctxSize != null)
                        StatusBadge(
                          label: formatLlamaCtxBadge(preset.ctxSize!),
                          tone: AppTone.neutral,
                        ),
                      if (hasVision)
                        const StatusBadge(
                          label: 'vision',
                          tone: AppTone.neutral,
                        ),
                      if (hasDraft)
                        const StatusBadge(
                          label: 'draft',
                          tone: AppTone.neutral,
                        ),
                    ],
                  ),
                ),
                IconButton(
                  key: Key('llama-preset-remove-${preset.id}'),
                  tooltip: 'Remove preset',
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                  onPressed: _busy
                      ? null
                      : () => unawaited(_removePreset(preset.id)),
                  icon: Icon(
                    Icons.delete_outline,
                    size: 14,
                    color: colors.destructiveText,
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildHfDiscoveryStrip(AppColors colors, Set<String> presetIds) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 10, 12, 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(
                  'Local HF models (${_hfLibrary.models.length})',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.caption(colors.mutedForeground),
                ),
              ),
              if (widget.loadHfModels != null)
                TextButton(
                  key: const Key('llama-hf-discover-toggle-button'),
                  style: AppButtonStyles.compactText(context),
                  onPressed: () =>
                      setState(() => _showHfDiscover = !_showHfDiscover),
                  child: Text(_showHfDiscover ? 'Hide' : 'Discover'),
                ),
            ],
          ),
          if (widget.onOpenHfModels != null) ...[
            const SizedBox(height: 4),
            OutlinedButton.icon(
              key: const Key('llama-dialog-open-hf-button'),
              style: AppButtonStyles.compactOutlined(context),
              onPressed: _busy ? null : () => unawaited(_openHfModels()),
              icon: const Icon(Icons.downloading_outlined, size: 14),
              label: const Text('Open Hugging Face'),
            ),
          ],
          if (_showHfDiscover) ...[
            const SizedBox(height: 8),
            ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 150),
              child: _hfLibrary.models.isEmpty
                  ? Text(
                      'No local GGUF models found.',
                      style: AppTypography.caption(colors.mutedForeground),
                    )
                  : ListView.separated(
                      shrinkWrap: true,
                      itemCount: _hfLibrary.models.length,
                      separatorBuilder: (_, _) => const SizedBox(height: 4),
                      itemBuilder: (context, index) {
                        final model = _hfLibrary.models[index];
                        final exists = presetIds.contains(model.id);
                        return Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 6,
                          ),
                          decoration: BoxDecoration(
                            color: colors.card,
                            borderRadius: AppRadii.radiusMd,
                            border: Border.all(color: colors.border),
                          ),
                          child: Row(
                            children: [
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    Text(
                                      model.id,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: AppTypography.monoStyle(
                                        11.5,
                                        color: colors.foreground,
                                      ),
                                    ),
                                    Text(
                                      formatHfBytes(model.sizeBytes),
                                      style: AppTypography.monoStyle(
                                        11.0,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                              const SizedBox(width: 6),
                              exists
                                  ? const StatusBadge(
                                      label: 'Added',
                                      tone: AppTone.neutral,
                                    )
                                  : FilledButton(
                                      key: Key(
                                        'llama-discover-add-${model.id}',
                                      ),
                                      style: AppButtonStyles.compactFilled(
                                        context,
                                      ),
                                      onPressed: _busy
                                          ? null
                                          : () => unawaited(
                                              _addHfModelPreset(model),
                                            ),
                                      child: const Text('+ Add'),
                                    ),
                            ],
                          ),
                        );
                      },
                    ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildPresetEditorPane(AppColors colors) {
    if (!_hasPresetForm) {
      return EmptyState(
        icon: Icons.layers_outlined,
        title: 'No model presets configured',
        description: 'Add a model section to configure local GGUF paths, Hugging Face repos, context size, and sampling overrides.',
        actions: [
          FilledButton.icon(
            style: AppButtonStyles.toolbarFilled(context),
            onPressed: _busy ? null : () => unawaited(_startNewPreset()),
            icon: const Icon(Icons.add, size: 15),
            label: const Text('Add model'),
          ),
          if (widget.onOpenHfModels != null)
            OutlinedButton.icon(
              style: AppButtonStyles.toolbarOutlined(context),
              onPressed: _busy ? null : () => unawaited(_openHfModels()),
              icon: const Icon(Icons.downloading_outlined, size: 15),
              label: const Text('Open Hugging Face'),
            ),
        ],
      );
    }

    final title = _creatingNew ? 'New model preset' : 'Edit model preset';
    final saveLabel = _creatingNew ? 'Add preset' : 'Save preset';

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 14, 20, 10),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Row(
                      children: [
                        Flexible(
                          child: Text(
                            title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: AppTypography.rowTitle(colors.foreground),
                          ),
                        ),
                        if (_presetDirty) ...[
                          const SizedBox(width: 8),
                          const StatusBadge(
                            label: 'Unsaved',
                            tone: AppTone.warning,
                          ),
                        ],
                      ],
                    ),
                    if (!_creatingNew && _editingOriginalId != null)
                      Text(
                        '[$_editingOriginalId]',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          12.0,
                          color: colors.mutedForeground,
                        ),
                      ),
                  ],
                ),
              ),
              if (_presetDirty) ...[
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: _busy ? null : _resetPresetForm,
                  child: const Text('Reset'),
                ),
                const SizedBox(width: 8),
              ],
              FilledButton(
                key: const Key('llama-preset-save-button'),
                style: AppButtonStyles.compactFilled(context),
                onPressed: _busy ? null : () => unawaited(_savePreset()),
                child: Text(saveLabel),
              ),
            ],
          ),
        ),
        const AppDivider(),
        Expanded(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(20),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Field(
                  label: 'Model ID',
                  helperText: 'Written as the [model-id] section header.',
                  child: TextField(
                    key: const Key('llama-preset-id-input'),
                    controller: _modelIdCtrl,
                    style: AppTypography.monoStyle(
                      13.0,
                      color: colors.foreground,
                    ),
                    decoration: const InputDecoration(
                      hintText: 'org/model-GGUF:Q4_K_M',
                    ),
                  ),
                ),
                const SizedBox(height: AppSpacing.lg),
                Text(
                  'Source',
                  style: TextStyle(
                    fontSize: 14.5,
                    fontWeight: FontWeight.w500,
                    color: colors.mutedForeground,
                  ),
                ),
                const SizedBox(height: 6),
                Align(
                  alignment: Alignment.centerLeft,
                  child: SegmentedControl<LlamaPresetSource>(
                    options: const [
                      SegmentOption(
                        value: LlamaPresetSource.local,
                        label: 'Local file',
                        icon: Icons.folder_outlined,
                      ),
                      SegmentOption(
                        value: LlamaPresetSource.hfRepo,
                        label: 'Hugging Face repo',
                        icon: Icons.cloud_download_outlined,
                      ),
                    ],
                    value: _presetSource,
                    onChanged: (source) =>
                        setState(() => _presetSource = source),
                  ),
                ),
                const SizedBox(height: AppSpacing.md),
                if (_presetSource == LlamaPresetSource.local)
                  Field(
                    label: 'Model GGUF path',
                    trailing: OutlinedButton(
                      style: AppButtonStyles.fieldOutlined(context),
                      onPressed: _busy
                          ? null
                          : () => unawaited(_pickFileInto(_modelPathCtrl)),
                      child: const Text('Browse…'),
                    ),
                    child: TextField(
                      controller: _modelPathCtrl,
                      style: AppTypography.monoStyle(
                        13.0,
                        color: colors.foreground,
                      ),
                      decoration: const InputDecoration(
                        hintText: '/path/to/model.gguf',
                      ),
                    ),
                  )
                else
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Expanded(
                        flex: 2,
                        child: Field(
                          label: 'Hugging Face repo',
                          child: TextField(
                            controller: _hfRepoCtrl,
                            style: AppTypography.monoStyle(
                              13.0,
                              color: colors.foreground,
                            ),
                            decoration: const InputDecoration(
                              hintText: 'org/repo-GGUF:Q4_K_M',
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                      Expanded(
                        child: Field(
                          label: 'HF file (optional)',
                          child: TextField(
                            controller: _hfFileCtrl,
                            style: AppTypography.monoStyle(
                              13.0,
                              color: colors.foreground,
                            ),
                            decoration: const InputDecoration(
                              hintText: 'model.gguf',
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                const SizedBox(height: AppSpacing.lg),
                Field(
                  label: 'Vision projector (mmproj, optional)',
                  trailing: OutlinedButton(
                    style: AppButtonStyles.fieldOutlined(context),
                    onPressed: _busy
                        ? null
                        : () => unawaited(_pickFileInto(_mmprojCtrl)),
                    child: const Text('Browse…'),
                  ),
                  child: TextField(
                    controller: _mmprojCtrl,
                    style: AppTypography.monoStyle(
                      13.0,
                      color: colors.foreground,
                    ),
                    decoration: const InputDecoration(
                      hintText: '/path/to/mmproj.gguf',
                    ),
                  ),
                ),
                const SizedBox(height: AppSpacing.lg),
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(
                      flex: 2,
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          ContextWindowField(
                            controller: _ctxCtrl,
                            label: 'Context window (ctx-size)',
                            hintText: 'Inherit default',
                          ),
                          const SizedBox(height: 6),
                          Wrap(
                            spacing: 6,
                            runSpacing: 4,
                            children: [
                              for (final preset in const [
                                '32K',
                                '64K',
                                '128K',
                                '256K',
                              ])
                                OutlinedButton(
                                  style: AppButtonStyles.compactOutlined(
                                    context,
                                  ),
                                  onPressed: _busy
                                      ? null
                                      : () => _ctxCtrl.text = preset,
                                  child: Text(preset),
                                ),
                            ],
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(width: AppSpacing.md),
                    Expanded(
                      child: Field(
                        label: 'Max image tokens',
                        helperText: 'Optional image-max-tokens.',
                        child: TextField(
                          controller: _imgTokensCtrl,
                          style: AppTypography.monoStyle(
                            13.0,
                            color: colors.foreground,
                          ),
                          decoration: const InputDecoration(
                            hintText: 'Default',
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: AppSpacing.md),
                const AppDivider(),
                SwitchRow(
                  title: 'Load on startup',
                  subtitle: 'Clears load-on-startup = true from other model sections.',
                  value: _loadOnStartup,
                  onChanged: _busy
                      ? null
                      : (value) => setState(() => _loadOnStartup = value),
                ),
                const AppDivider(),
                const SizedBox(height: AppSpacing.lg),
                Text(
                  'Sampling overrides',
                  style: TextStyle(
                    fontSize: 14.5,
                    fontWeight: FontWeight.w500,
                    color: colors.mutedForeground,
                  ),
                ),
                const SizedBox(height: 8),
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(
                      child: Field(
                        label: 'Temperature',
                        helperText: '0.0–2.0',
                        child: TextField(
                          controller: _tempCtrl,
                          style: AppTypography.monoStyle(
                            13.0,
                            color: colors.foreground,
                          ),
                          decoration: const InputDecoration(
                            hintText: 'Default',
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: AppSpacing.sm),
                    Expanded(
                      child: Field(
                        label: 'Top-P',
                        helperText: '0.0–1.0',
                        child: TextField(
                          controller: _topPCtrl,
                          style: AppTypography.monoStyle(
                            13.0,
                            color: colors.foreground,
                          ),
                          decoration: const InputDecoration(
                            hintText: 'Default',
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: AppSpacing.sm),
                    Expanded(
                      child: Field(
                        label: 'Top-K',
                        helperText: 'Integer ≥ 0',
                        child: TextField(
                          controller: _topKCtrl,
                          style: AppTypography.monoStyle(
                            13.0,
                            color: colors.foreground,
                          ),
                          decoration: const InputDecoration(
                            hintText: 'Default',
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: AppSpacing.lg),
                _buildAdvancedSection(colors),
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildAdvancedSection(AppColors colors) {
    return Container(
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          TapSurface(
            borderRadius: _showAdvanced
                ? const BorderRadius.vertical(top: Radius.circular(12))
                : AppRadii.radiusLg,
            onTap: () => setState(() => _showAdvanced = !_showAdvanced),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              child: Row(
                children: [
                  Icon(
                    _showAdvanced ? Icons.expand_less : Icons.expand_more,
                    size: 18,
                    color: colors.mutedForeground,
                  ),
                  const SizedBox(width: 6),
                  Text(
                    'Advanced',
                    style: AppTypography.controlLabel(colors.foreground),
                  ),
                  const Spacer(),
                  if (_presetExtraCtrls.isNotEmpty)
                    StatusBadge(
                      label: '${_presetExtraCtrls.length} custom',
                      tone: AppTone.neutral,
                    ),
                ],
              ),
            ),
          ),
          if (_showAdvanced) ...[
            const AppDivider(),
            Padding(
              padding: const EdgeInsets.all(14),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Field(
                    label: 'Draft model (model-draft)',
                    trailing: OutlinedButton(
                      style: AppButtonStyles.fieldOutlined(context),
                      onPressed: _busy
                          ? null
                          : () => unawaited(_pickFileInto(_draftCtrl)),
                      child: const Text('Browse…'),
                    ),
                    child: TextField(
                      controller: _draftCtrl,
                      style: AppTypography.monoStyle(
                        13.0,
                        color: colors.foreground,
                      ),
                      decoration: const InputDecoration(
                        hintText: '/path/to/draft.gguf',
                      ),
                    ),
                  ),
                  const SizedBox(height: AppSpacing.md),
                  Field(
                    label: 'Shards (shard)',
                    helperText: 'Comma-separated shard paths.',
                    child: TextField(
                      controller: _shardCtrl,
                      style: AppTypography.monoStyle(
                        13.0,
                        color: colors.foreground,
                      ),
                      decoration: const InputDecoration(
                        hintText: '/path/to/part-00002.gguf',
                      ),
                    ),
                  ),
                  const SizedBox(height: AppSpacing.lg),
                  _buildExtraKvEditor(
                    colors,
                    title: 'Extra INI flags',
                    addLabel: '+ Add flag',
                    rows: _presetExtraCtrls,
                  ),
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildExtraKvEditor(
    AppColors colors, {
    required String title,
    required String addLabel,
    required List<_KvControllers> rows,
  }) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                title,
                style: AppTypography.controlLabel(colors.mutedForeground),
              ),
            ),
            OutlinedButton(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: _busy ? null : () => _addKvRow(rows),
              child: Text(addLabel),
            ),
          ],
        ),
        if (rows.isEmpty) ...[
          const SizedBox(height: 6),
          Text(
            'No custom key = value entries.',
            style: AppTypography.caption(colors.mutedForeground),
          ),
        ] else
          for (var i = 0; i < rows.length; i++) ...[
            const SizedBox(height: 8),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: rows[i].keyCtrl,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.foreground,
                    ),
                    decoration: const InputDecoration(hintText: 'key'),
                  ),
                ),
                const SizedBox(width: 6),
                Expanded(
                  flex: 2,
                  child: TextField(
                    controller: rows[i].valueCtrl,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.foreground,
                    ),
                    decoration: const InputDecoration(hintText: 'value'),
                  ),
                ),
                const SizedBox(width: 4),
                IconButton(
                  tooltip: 'Remove entry',
                  constraints: const BoxConstraints.tightFor(
                    width: 28,
                    height: 28,
                  ),
                  padding: EdgeInsets.zero,
                  onPressed: _busy ? null : () => _removeKvRow(rows, i),
                  icon: Icon(
                    Icons.delete_outline,
                    size: 15,
                    color: colors.destructiveText,
                  ),
                ),
              ],
            ),
          ],
      ],
    );
  }

  Widget _buildDefaultsTab(AppColors colors) {
    return ListView(
      padding: const EdgeInsets.all(20),
      children: [
        AppCard(
          title: 'Global defaults ([*])',
          subtitle: 'Shared settings inherited by every [model-id] section.',
          trailing: _defaultsDirty
              ? const StatusBadge(label: 'Unsaved', tone: AppTone.warning)
              : null,
          footer: Row(
            mainAxisAlignment: MainAxisAlignment.end,
            children: [
              if (_defaultsDirty) ...[
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: _busy
                      ? null
                      : () => setState(
                          () => _loadDefaultsIntoControllers(_lastLoadedIni),
                        ),
                  child: const Text('Reset'),
                ),
                const SizedBox(width: 8),
              ],
              FilledButton(
                key: const Key('llama-defaults-save-button'),
                style: AppButtonStyles.compactFilled(context),
                onPressed: _busy ? null : () => unawaited(_saveDefaults()),
                child: const Text('Save defaults'),
              ),
            ],
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Field(
                      label: 'GPU layers (ngl)',
                      child: TextField(
                        key: const Key('llama-defaults-ngl-input'),
                        controller: _defNglCtrl,
                        style: AppTypography.monoStyle(
                          13.0,
                          color: colors.foreground,
                        ),
                        decoration: const InputDecoration(hintText: '99'),
                      ),
                    ),
                  ),
                  const SizedBox(width: AppSpacing.md),
                  Expanded(
                    child: Field(
                      label: 'Parallel slots (np)',
                      child: TextField(
                        controller: _defNpCtrl,
                        style: AppTypography.monoStyle(
                          13.0,
                          color: colors.foreground,
                        ),
                        decoration: const InputDecoration(hintText: '1'),
                      ),
                    ),
                  ),
                  const SizedBox(width: AppSpacing.md),
                  Expanded(
                    child: Field(
                      label: 'Flash attention (fa)',
                      child: Select<String>(
                        value: _defFa,
                        options: const [
                          SelectOption(value: '', label: 'default'),
                          SelectOption(value: 'on', label: 'on'),
                          SelectOption(value: 'off', label: 'off'),
                          SelectOption(value: 'auto', label: 'auto'),
                        ],
                        onChanged: _busy
                            ? null
                            : (val) => setState(() => _defFa = val ?? ''),
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: AppSpacing.md),
              Row(
                children: [
                  Expanded(
                    child: Field(
                      label: 'KV cache K (ctk)',
                      child: TextField(
                        controller: _defCtkCtrl,
                        style: AppTypography.monoStyle(
                          13.0,
                          color: colors.foreground,
                        ),
                        decoration: const InputDecoration(hintText: 'q8_0'),
                      ),
                    ),
                  ),
                  const SizedBox(width: AppSpacing.md),
                  Expanded(
                    child: Field(
                      label: 'KV cache V (ctv)',
                      child: TextField(
                        controller: _defCtvCtrl,
                        style: AppTypography.monoStyle(
                          13.0,
                          color: colors.foreground,
                        ),
                        decoration: const InputDecoration(hintText: 'q8_0'),
                      ),
                    ),
                  ),
                  const SizedBox(width: AppSpacing.md),
                  Expanded(
                    child: Field(
                      label: 'Fit target (fit-target)',
                      child: TextField(
                        controller: _defFitTargetCtrl,
                        style: AppTypography.monoStyle(
                          13.0,
                          color: colors.foreground,
                        ),
                        decoration: const InputDecoration(hintText: '3072'),
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: AppSpacing.lg),
              const AppDivider(),
              const SizedBox(height: AppSpacing.md),
              _buildExtraKvEditor(
                colors,
                title: 'Custom defaults',
                addLabel: '+ Add default',
                rows: _defaultExtraCtrls,
              ),
            ],
          ),
        ),
        if (_status != null || widget.onSaveCacheDir != null) ...[
          const SizedBox(height: AppSpacing.lg),
          AppCard(
            title: 'Model cache (LLAMA_CACHE)',
            trailing: _status?.cacheDir != null && _status!.cacheDir!.isNotEmpty
                ? StatusBadge(
                    label: formatCacheSourceLabel(_status!.cacheSource),
                    tone: AppTone.neutral,
                  )
                : null,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (_status?.cacheDir != null &&
                    _status!.cacheDir!.isNotEmpty) ...[
                  Text(
                    _status!.cacheDir!,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: AppSpacing.md),
                ],
                if (widget.onSaveCacheDir != null) ...[
                  Field(
                    label: 'Override cache directory',
                    helperText: 'Leave blank to inherit env/default.',
                    trailing: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        OutlinedButton(
                          style: AppButtonStyles.fieldOutlined(context),
                          onPressed: _busy ? null : _browseCacheDir,
                          child: const Text('Browse'),
                        ),
                        const SizedBox(width: 6),
                        FilledButton(
                          key: const Key('llama-server-cache-save-button'),
                          style: AppButtonStyles.fieldFilled(context),
                          onPressed: _busy ? null : _saveCacheDir,
                          child: const Text('Save'),
                        ),
                      ],
                    ),
                    child: TextField(
                      key: const Key('llama-server-cache-override-input'),
                      controller: _cacheCtrl,
                      style: AppTypography.monoStyle(
                        13.0,
                        color: colors.foreground,
                      ),
                      decoration: const InputDecoration(
                        hintText: 'Blank = inherit env/default',
                      ),
                    ),
                  ),
                  const SizedBox(height: AppSpacing.md),
                ],
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    if (_status?.cacheDir != null &&
                        _status!.cacheDir!.isNotEmpty)
                      OutlinedButton.icon(
                        key: const Key('llama-server-dialog-open-cache-button'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: _busy ? null : _openCacheDir,
                        icon: const Icon(Icons.folder_open_outlined, size: 14),
                        label: const Text('Open'),
                      ),
                    if (widget.onCleanCache != null)
                      OutlinedButton.icon(
                        key: const Key(
                          'llama-server-dialog-clean-cache-button',
                        ),
                        style: AppButtonStyles.compactDestructive(context),
                        onPressed: _busy ? null : _cleanCacheDir,
                        icon: const Icon(
                          Icons.cleaning_services_outlined,
                          size: 14,
                        ),
                        label: const Text('Clean'),
                      ),
                  ],
                ),
              ],
            ),
          ),
        ],
        if (widget.recentLogs.isNotEmpty) ...[
          const SizedBox(height: AppSpacing.lg),
          ResizableLogPanel(
            title: 'Recent server logs',
            lines: widget.recentLogs,
            initialHeight: 180,
            minHeight: 120,
            maxHeight: 360,
          ),
        ],
      ],
    );
  }

  Widget _buildRawTab(AppColors colors) {
    return Padding(
      padding: const EdgeInsets.all(20),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Flexible(
                child: Text(
                  'Raw models.ini',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.controlLabel(colors.mutedForeground),
                ),
              ),
              if (_rawDirty) ...[
                const SizedBox(width: 8),
                const StatusBadge(label: 'Unsaved', tone: AppTone.warning),
              ],
              const Spacer(),
              if (_rawDirty) ...[
                OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: _busy
                      ? null
                      : () => setState(() => _iniCtrl.text = _lastLoadedIni),
                  child: const Text('Revert'),
                ),
                const SizedBox(width: 8),
              ],
              FilledButton(
                key: const Key('llama-server-save-ini-button'),
                style: AppButtonStyles.compactFilled(context),
                onPressed: _busy || _loading ? null : _saveRaw,
                child: const Text('Save INI'),
              ),
            ],
          ),
          const SizedBox(height: 10),
          Expanded(
            child: TextField(
              key: const Key('llama-server-raw-ini-input'),
              controller: _iniCtrl,
              maxLines: null,
              expands: true,
              textAlignVertical: TextAlignVertical.top,
              style: AppTypography.monoStyle(13.5, color: colors.foreground),
              decoration: const InputDecoration(hintText: '[*]\nngl = 99\n'),
            ),
          ),
        ],
      ),
    );
  }
}
