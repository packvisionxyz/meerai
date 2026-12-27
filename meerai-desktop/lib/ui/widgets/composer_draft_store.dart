import 'package:material_ui/material_ui.dart';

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
  ComposerDraftStore();

  static final ComposerDraftStore instance = ComposerDraftStore();

  final Map<String, ComposerDraft> _drafts = <String, ComposerDraft>{};
  final Map<String, List<String>> _queues = <String, List<String>>{};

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
    final next = current.copyWith(value: value);
    if (next.isEmpty) {
      _drafts.remove(key);
    } else {
      _drafts[key] = next;
    }
  }

  void saveAttachments(String key, List<String> attachments) {
    final current = _drafts[key] ?? const ComposerDraft();
    final next = current.copyWith(
      attachments: List<String>.unmodifiable(attachments),
    );
    if (next.isEmpty) {
      _drafts.remove(key);
    } else {
      _drafts[key] = next;
    }
  }

  void clear(String key) {
    _drafts.remove(key);
  }

  List<String> queueFor(String key) {
    final list = _queues[key];
    if (list == null || list.isEmpty) return const <String>[];
    return List<String>.unmodifiable(list);
  }

  void enqueue(String key, String prompt) {
    _queues.putIfAbsent(key, () => <String>[]).add(prompt);
  }

  String? removeQueuedAt(String key, int index) {
    final list = _queues[key];
    if (list == null || index < 0 || index >= list.length) return null;
    final removed = list.removeAt(index);
    if (list.isEmpty) _queues.remove(key);
    return removed;
  }

  String? popNextQueued(String key) => removeQueuedAt(key, 0);

  void clearAll() {
    _drafts.clear();
    _queues.clear();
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
