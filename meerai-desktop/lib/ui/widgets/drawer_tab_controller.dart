import 'package:flutter/widgets.dart';

import '../shared/workspace_files_panel.dart';

class DrawerTabInstance<K extends Enum> {
  const DrawerTabInstance({
    required this.id,
    required this.kind,
    required this.title,
    this.extraPath,
    this.extraContent,
  });

  final String id;
  final K kind;
  final String title;
  final String? extraPath;
  final String? extraContent;
}

class DrawerTabController<K extends Enum> extends ChangeNotifier {
  DrawerTabController({
    this._idPrefix = 'tab',
    List<DrawerTabInstance<K>> initialTabs = const [],
    String? initialActiveTabId,
  }) : _tabs = List<DrawerTabInstance<K>>.of(initialTabs),
       _activeTabId = initialActiveTabId,
       _seq = initialTabs.length;

  final String _idPrefix;
  final List<DrawerTabInstance<K>> _tabs;
  final Map<String, GlobalKey> terminalKeys = {};
  String? _activeTabId;
  int _seq;
  int _fileOpenSeq = 0;
  WorkspaceFileOpenRequest? _fileOpenRequest;

  List<DrawerTabInstance<K>> get tabs => List.unmodifiable(_tabs);
  String? get activeTabId => _activeTabId;
  WorkspaceFileOpenRequest? get fileOpenRequest => _fileOpenRequest;

  DrawerTabInstance<K>? get activeTab {
    final id = _activeTabId;
    if (id == null) return null;
    for (final tab in _tabs) {
      if (tab.id == id) return tab;
    }
    return null;
  }

  DrawerTabInstance<K> openKind(
    K kind, {
    required String Function(K kind, int existingCount) titleBuilder,
    bool allowDuplicate = false,
    String? extraPath,
    String? extraContent,
  }) {
    if (!allowDuplicate) {
      for (final existing in _tabs) {
        if (existing.kind == kind &&
            (extraPath == null || existing.extraPath == extraPath)) {
          _activeTabId = existing.id;
          notifyListeners();
          return existing;
        }
      }
    }
    final count = _tabs.where((t) => t.kind == kind).length;
    _seq++;
    final tab = DrawerTabInstance<K>(
      id: '$_idPrefix-$_seq',
      kind: kind,
      title: titleBuilder(kind, count),
      extraPath: extraPath,
      extraContent: extraContent,
    );
    _tabs.add(tab);
    _activeTabId = tab.id;
    notifyListeners();
    return tab;
  }

  void selectTab(String id) {
    if (_activeTabId == id) return;
    _activeTabId = id;
    notifyListeners();
  }

  void openLauncher() {
    _activeTabId = null;
    notifyListeners();
  }

  bool closeTab(String id) {
    final idx = _tabs.indexWhere((t) => t.id == id);
    if (idx == -1) return _tabs.isEmpty;
    _tabs.removeAt(idx);
    terminalKeys.remove(id);
    if (_tabs.isEmpty) {
      _activeTabId = null;
      notifyListeners();
      return true;
    }
    if (_activeTabId == id) {
      final nextIdx = idx.clamp(0, _tabs.length - 1);
      _activeTabId = _tabs[nextIdx].id;
    }
    notifyListeners();
    return false;
  }

  void openFileAtLine(
    String path,
    int? line, {
    required K filesKind,
    required String filesTitle,
  }) {
    final clean = path.trim();
    if (clean.isEmpty) return;
    _fileOpenRequest = WorkspaceFileOpenRequest(
      requestId: ++_fileOpenSeq,
      path: clean,
      line: line,
    );
    for (final existing in _tabs) {
      if (existing.kind == filesKind) {
        _activeTabId = existing.id;
        notifyListeners();
        return;
      }
    }
    _seq++;
    final tab = DrawerTabInstance<K>(
      id: '$_idPrefix-$_seq',
      kind: filesKind,
      title: filesTitle,
    );
    _tabs.add(tab);
    _activeTabId = tab.id;
    notifyListeners();
  }
}
