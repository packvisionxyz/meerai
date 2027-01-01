import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

enum DraftTextInsertMode { replace, appendLine }

class ComposerDraft {
  const ComposerDraft({
    this.value = TextEditingValue.empty,
    this.attachments = const <String>[],
  });

  final TextEditingValue value;
  final List<String> attachments;

  bool get isEmpty => value.text.isEmpty && attachments.isEmpty;

  ComposerDraft copyWith({TextEditingValue? value, List<String>? attachments}) {
    return ComposerDraft(
      value: value ?? this.value,
      attachments: attachments ?? this.attachments,
    );
  }
}

class ComposerDraftStore {
  ComposerDraftStore({
    this.storagePath,
    this._saveDebounce = const Duration(milliseconds: 300),
  });

  static final ComposerDraftStore instance = ComposerDraftStore();

  static const int _schemaVersion = 1;
  static int _tempCounter = 0;
  static final Map<String, Future<void>> _writeQueues =
      <String, Future<void>>{};

  final String? storagePath;
  final Duration _saveDebounce;

  final Map<String, ComposerDraft> _drafts = <String, ComposerDraft>{};
  final Map<String, List<String>> _queues = <String, List<String>>{};
  Timer? _saveTimer;
  bool _dirty = false;
  bool _disposed = false;

  TextEditingValue valueFor(String key) {
    return _drafts[key]?.value ?? TextEditingValue.empty;
  }

  List<String> attachmentsFor(String key) {
    final list = _drafts[key]?.attachments;
    if (list == null || list.isEmpty) return const <String>[];
    return List<String>.from(list);
  }

  void saveValue(String key, TextEditingValue value) {
    final current = _drafts[key] ?? const ComposerDraft();
    final textChanged = current.value.text != value.text;
    final next = current.copyWith(value: value);
    if (next.isEmpty) {
      if (_drafts.remove(key) != null) {
        _markDirty();
      }
    } else {
      _drafts[key] = next;
      if (textChanged) {
        _markDirty();
      }
    }
  }

  void saveAttachments(String key, List<String> attachments) {
    final current = _drafts[key] ?? const ComposerDraft();
    final normalized = List<String>.unmodifiable(attachments);
    if (_listEquals(current.attachments, normalized)) return;
    final next = current.copyWith(attachments: normalized);
    if (next.isEmpty) {
      _drafts.remove(key);
    } else {
      _drafts[key] = next;
    }
    _markDirty();
  }

  void clear(String key) {
    if (_drafts.remove(key) != null) {
      _markDirty();
    }
  }

  List<String> queueFor(String key) {
    final list = _queues[key];
    if (list == null || list.isEmpty) return const <String>[];
    return List<String>.unmodifiable(list);
  }

  void enqueue(String key, String prompt) {
    _queues.putIfAbsent(key, () => <String>[]).add(prompt);
    _markDirty();
  }

  String? removeQueuedAt(String key, int index) {
    final list = _queues[key];
    if (list == null || index < 0 || index >= list.length) return null;
    final removed = list.removeAt(index);
    if (list.isEmpty) _queues.remove(key);
    _markDirty();
    return removed;
  }

  String? popNextQueued(String key) => removeQueuedAt(key, 0);

  void clearAll() {
    final changed = _drafts.isNotEmpty || _queues.isNotEmpty;
    _drafts.clear();
    _queues.clear();
    if (changed) {
      _markDirty();
    }
  }

  Future<void> load() async {
    final path = storagePath;
    if (path == null || _disposed) return;
    final file = File(path);
    if (!await file.exists()) return;
    try {
      final raw = await file.readAsString();
      final decoded = jsonDecode(raw);
      if (decoded is! Map<String, dynamic>) return;
      final rawDrafts = decoded['drafts'];
      if (rawDrafts is Map) {
        for (final entry in rawDrafts.entries) {
          final key = entry.key;
          final payload = entry.value;
          if (key is! String || key.isEmpty || payload is! Map) continue;
          final text = payload['text'] is String
              ? payload['text'] as String
              : '';
          final attachments = <String>[];
          final rawAttachments = payload['attachments'];
          if (rawAttachments is List) {
            for (final item in rawAttachments) {
              if (item is String && item.isNotEmpty) {
                attachments.add(item);
              }
            }
          }
          if (text.isEmpty && attachments.isEmpty) continue;
          final baseOffset = _clampOffset(payload['baseOffset'], text.length);
          final extentOffset = _clampOffset(
            payload['extentOffset'],
            text.length,
          );
          _drafts.putIfAbsent(
            key,
            () => ComposerDraft(
              value: TextEditingValue(
                text: text,
                selection: TextSelection(
                  baseOffset: baseOffset,
                  extentOffset: extentOffset,
                ),
              ),
              attachments: List<String>.unmodifiable(attachments),
            ),
          );
        }
      }
      final rawQueues = decoded['queues'];
      if (rawQueues is Map) {
        for (final entry in rawQueues.entries) {
          final key = entry.key;
          final payload = entry.value;
          if (key is! String || key.isEmpty || payload is! List) continue;
          final items = <String>[];
          for (final item in payload) {
            if (item is String && item.isNotEmpty) {
              items.add(item);
            }
          }
          if (items.isNotEmpty) {
            _queues.putIfAbsent(key, () => items);
          }
        }
      }
    } catch (_) {}
  }

  Future<void> flush() async {
    final path = storagePath;
    if (path == null) return;
    _saveTimer?.cancel();
    _saveTimer = null;
    if (!_dirty) {
      await _writeQueues[_queueKey(path)];
      return;
    }
    _dirty = false;
    final payload = _encodeSnapshot();
    try {
      await _enqueueWrite(path, () => _writeAtomic(path, payload));
    } catch (_) {}
  }

  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _saveTimer?.cancel();
    _saveTimer = null;
    if (_dirty) {
      unawaited(flush());
    }
  }

  void _markDirty() {
    final path = storagePath;
    if (path == null || _disposed) return;
    _dirty = true;
    _saveTimer?.cancel();
    _saveTimer = Timer(_saveDebounce, () => unawaited(flush()));
  }

  String _encodeSnapshot() {
    final draftsJson = <String, Object>{};
    for (final entry in _drafts.entries) {
      final draft = entry.value;
      if (draft.isEmpty) continue;
      final text = draft.value.text;
      draftsJson[entry.key] = <String, Object>{
        'text': text,
        'baseOffset': _clampOffset(
          draft.value.selection.baseOffset,
          text.length,
        ),
        'extentOffset': _clampOffset(
          draft.value.selection.extentOffset,
          text.length,
        ),
        if (draft.attachments.isNotEmpty) 'attachments': draft.attachments,
      };
    }
    final queuesJson = <String, Object>{};
    for (final entry in _queues.entries) {
      if (entry.value.isNotEmpty) {
        queuesJson[entry.key] = List<String>.from(entry.value);
      }
    }
    return jsonEncode(<String, Object>{
      'version': _schemaVersion,
      'drafts': draftsJson,
      'queues': queuesJson,
    });
  }

  static int _clampOffset(Object? raw, int maxLength) {
    if (raw is! num) return maxLength;
    final value = raw.toInt();
    if (value < 0) return maxLength;
    return value.clamp(0, maxLength);
  }

  static bool _listEquals(List<String> a, List<String> b) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }

  static String _queueKey(String path) => p.normalize(p.absolute(path));

  static Future<void> _enqueueWrite(
    String path,
    Future<void> Function() action,
  ) {
    final key = _queueKey(path);
    final previous = _writeQueues[key] ?? Future<void>.value();
    final next = previous.catchError((Object _) {}).then((_) => action());
    final done = next.then((_) {}, onError: (Object _) {});
    _writeQueues[key] = done;
    done.whenComplete(() {
      if (identical(_writeQueues[key], done)) {
        _writeQueues.remove(key);
      }
    });
    return next;
  }

  static Future<void> _writeAtomic(String path, String contents) async {
    final dir = Directory(p.dirname(path));
    await dir.create(recursive: true);
    final tempPath =
        '$path.$pid.${DateTime.now().microsecondsSinceEpoch}.${_tempCounter++}.tmp';
    final tempFile = File(tempPath);
    try {
      await tempFile.writeAsString(contents, flush: true);
      await _ensurePrivateMode(tempFile);
      await tempFile.rename(path);
      await _ensurePrivateMode(File(path));
    } catch (_) {
      if (await tempFile.exists()) {
        try {
          await tempFile.delete();
        } catch (_) {}
      }
      rethrow;
    }
  }

  static Future<void> _ensurePrivateMode(File file) async {
    if (Platform.isWindows) return;
    final stat = await file.stat();
    if ((stat.mode & 0x1FF) != 0x180) {
      await Process.run('chmod', ['600', file.path]);
    }
  }
}

class ComposerDraftBinding {
  ComposerDraftBinding({
    required this.controller,
    ComposerDraftStore? store,
    this.bootstrapKey,
    this.shouldMigrateDraft,
    this.trackAttachments = false,
    this.onKeySwitched,
    this.onChanged,
  }) : _store = store ?? ComposerDraftStore.instance;

  final TextEditingController controller;
  final String? bootstrapKey;
  final bool Function(String prevKey, String nextKey)? shouldMigrateDraft;
  final bool trackAttachments;
  final VoidCallback? onKeySwitched;
  final VoidCallback? onChanged;

  ComposerDraftStore _store;
  String _activeKey = '';
  bool _restoring = false;
  bool _attached = false;
  final List<String> _attachments = <String>[];

  ComposerDraftStore get store => _store;
  String get activeKey => _activeKey;
  List<String> get attachments => List<String>.unmodifiable(_attachments);
  List<String> get queuedPrompts => _store.queueFor(_activeKey);

  void attach(String initialKey) {
    _activeKey = initialKey;
    _restoreFromStore(initialKey);
    if (!_attached) {
      controller.addListener(_handleControllerChanged);
      _attached = true;
    }
  }

  void detach() {
    if (_attached) {
      controller.removeListener(_handleControllerChanged);
      _attached = false;
    }
  }

  void updateStore(ComposerDraftStore nextStore, String currentKey) {
    if (identical(_store, nextStore)) return;
    if (_activeKey.isNotEmpty) {
      _saveToStore(_activeKey);
    }
    _store = nextStore;
    _activeKey = currentKey;
    _restoreFromStore(currentKey);
  }

  bool syncKey(String nextKey) {
    if (nextKey == _activeKey) return false;
    final prevKey = _activeKey;
    final prevValue = controller.value;
    final prevAttachments = List<String>.from(_attachments);
    if (prevKey.isNotEmpty) {
      _store.saveValue(prevKey, prevValue);
      if (trackAttachments) {
        _store.saveAttachments(prevKey, prevAttachments);
      }
    }
    final existingNext = _store.valueFor(nextKey);
    final existingAttachments = trackAttachments
        ? _store.attachmentsFor(nextKey)
        : const <String>[];
    _activeKey = nextKey;
    final hasPrev =
        prevValue.text.isNotEmpty ||
        (trackAttachments && prevAttachments.isNotEmpty);
    final hasNext =
        existingNext.text.isNotEmpty ||
        (trackAttachments && existingAttachments.isNotEmpty);
    final canMigrate =
        (bootstrapKey != null && prevKey == bootstrapKey) ||
        (shouldMigrateDraft?.call(prevKey, nextKey) ?? false);
    if (canMigrate && hasPrev && !hasNext) {
      _store.saveValue(nextKey, prevValue);
      if (trackAttachments) {
        _store.saveAttachments(nextKey, prevAttachments);
      }
      _store.clear(prevKey);
      return false;
    }
    _restoring = true;
    controller.value = existingNext;
    _restoring = false;
    if (trackAttachments) {
      _attachments
        ..clear()
        ..addAll(existingAttachments);
    }
    onKeySwitched?.call();
    return true;
  }

  bool addAttachments(Iterable<String> paths) {
    var changed = false;
    for (final raw in paths) {
      final path = raw.trim();
      if (path.isNotEmpty && !_attachments.contains(path)) {
        _attachments.add(path);
        changed = true;
      }
    }
    if (changed && _activeKey.isNotEmpty) {
      _store.saveAttachments(_activeKey, _attachments);
    }
    return changed;
  }

  bool removeAttachment(String path) {
    final removed = _attachments.remove(path);
    if (removed && _activeKey.isNotEmpty) {
      _store.saveAttachments(_activeKey, _attachments);
    }
    return removed;
  }

  void clearIfUnchanged(
    String submittedText, {
    String? draftKey,
    Iterable<String> removeAttachments = const <String>[],
  }) {
    final key = draftKey ?? _activeKey;
    _store.clear(key);
    if (_activeKey == key && controller.text == submittedText) {
      controller.clear();
    }
    if (trackAttachments && removeAttachments.isNotEmpty && _activeKey == key) {
      final toRemove = removeAttachments.toSet();
      _attachments.removeWhere(toRemove.contains);
      _store.saveAttachments(key, _attachments);
    }
  }

  void replaceText(
    String text, {
    FocusNode? focusNode,
    DraftTextInsertMode mode = DraftTextInsertMode.replace,
  }) {
    final next = switch (mode) {
      DraftTextInsertMode.replace => text,
      DraftTextInsertMode.appendLine =>
        controller.text.trim().isEmpty ? text : '${controller.text}\n$text',
    };
    controller.value = TextEditingValue(
      text: next,
      selection: TextSelection.collapsed(offset: next.length),
    );
    focusNode?.requestFocus();
  }

  void enqueue(String prompt) => _store.enqueue(_activeKey, prompt);

  String? removeQueuedAt(int index) => _store.removeQueuedAt(_activeKey, index);

  String? popNextQueued() => _store.popNextQueued(_activeKey);

  void _saveToStore(String key) {
    _store.saveValue(key, controller.value);
    if (trackAttachments) {
      _store.saveAttachments(key, _attachments);
    }
  }

  void _restoreFromStore(String key) {
    _restoring = true;
    controller.value = _store.valueFor(key);
    _restoring = false;
    if (trackAttachments) {
      _attachments
        ..clear()
        ..addAll(_store.attachmentsFor(key));
    }
  }

  void _handleControllerChanged() {
    if (!_restoring && _activeKey.isNotEmpty) {
      _store.saveValue(_activeKey, controller.value);
    }
    onChanged?.call();
  }
}
