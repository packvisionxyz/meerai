import 'package:flutter/foundation.dart';

import '../config/desktop_config.dart';

class ShellNavEntry {
  const ShellNavEntry({
    required this.mode,
    this.agentSessionId,
    this.hubWorkspace,
    this.hubAgentId,
    this.hubSessionId,
    this.studioProjectId,
    this.studioAssetId,
    this.studioTab,
  });

  final DesktopAppMode mode;
  final String? agentSessionId;
  final String? hubWorkspace;
  final String? hubAgentId;
  final String? hubSessionId;
  final String? studioProjectId;
  final String? studioAssetId;
  final String? studioTab;

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is ShellNavEntry &&
        other.mode == mode &&
        other.agentSessionId == agentSessionId &&
        other.hubWorkspace == hubWorkspace &&
        other.hubAgentId == hubAgentId &&
        other.hubSessionId == hubSessionId &&
        other.studioProjectId == studioProjectId &&
        other.studioAssetId == studioAssetId &&
        other.studioTab == studioTab;
  }

  @override
  int get hashCode => Object.hash(
    mode,
    agentSessionId,
    hubWorkspace,
    hubAgentId,
    hubSessionId,
    studioProjectId,
    studioAssetId,
    studioTab,
  );
}

class ShellNavigationHistory extends ChangeNotifier {
  static const int maxEntries = 50;

  final List<ShellNavEntry> _entries = [];
  int _index = -1;
  bool _restoring = false;

  bool get canGoBack => _index > 0;
  bool get canGoForward => _index >= 0 && _index < _entries.length - 1;
  int get length => _entries.length;
  int get currentIndex => _index;
  ShellNavEntry? get current =>
      (_index >= 0 && _index < _entries.length) ? _entries[_index] : null;

  void record(ShellNavEntry entry) {
    if (_restoring) return;
    final active = current;
    if (active == entry) return;

    if (active != null && active.mode == entry.mode) {
      final agentBootstrap =
          entry.mode == DesktopAppMode.agent &&
          active.agentSessionId == null &&
          entry.agentSessionId != null;
      final hubBootstrap =
          entry.mode == DesktopAppMode.hub &&
          (active.hubWorkspace == null ||
              (active.hubWorkspace == entry.hubWorkspace &&
                  active.hubSessionId == null &&
                  entry.hubSessionId != null));
      final studioBootstrap =
          entry.mode == DesktopAppMode.studio &&
          active.studioProjectId == null &&
          entry.studioProjectId != null;
      if (agentBootstrap || hubBootstrap || studioBootstrap) {
        _entries[_index] = entry;
        notifyListeners();
        return;
      }
    }

    if (_index < _entries.length - 1) {
      _entries.removeRange(_index + 1, _entries.length);
    }
    _entries.add(entry);
    if (_entries.length > maxEntries) {
      _entries.removeRange(0, _entries.length - maxEntries);
    }
    _index = _entries.length - 1;
    notifyListeners();
  }

  ShellNavEntry? stepBack() {
    if (!canGoBack) return null;
    _index--;
    notifyListeners();
    return _entries[_index];
  }

  ShellNavEntry? stepForward() {
    if (!canGoForward) return null;
    _index++;
    notifyListeners();
    return _entries[_index];
  }

  Future<void> runRestoring(Future<void> Function() action) async {
    _restoring = true;
    try {
      await action();
    } finally {
      _restoring = false;
    }
  }
}
