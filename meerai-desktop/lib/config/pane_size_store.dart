import 'dart:async';

import 'desktop_config.dart';

class PaneSizeStore {
  PaneSizeStore({
    Map<String, double> initialWidths = const <String, double>{},
    this._repository,
    this._debounce = const Duration(milliseconds: 300),
  }) : _widths = Map<String, double>.from(initialWidths);

  final DesktopConfigRepository? _repository;
  final Duration _debounce;
  final Map<String, double> _widths;
  Timer? _saveTimer;
  bool _dirty = false;
  bool _disposed = false;

  double read(String key, double fallback) {
    final stored = _widths[key];
    if (stored == null || !stored.isFinite || stored <= 0) return fallback;
    return stored;
  }

  void write(String key, double value) {
    if (_disposed || !value.isFinite || value <= 0) return;
    final rounded = (value * 10).roundToDouble() / 10.0;
    if (_widths[key] == rounded) return;
    _widths[key] = rounded;
    _dirty = true;
    if (_repository == null) return;
    _saveTimer?.cancel();
    _saveTimer = Timer(_debounce, () => unawaited(flush()));
  }

  Future<void> reload() async {
    final repo = _repository;
    if (repo == null || _disposed) return;
    try {
      final cfg = await repo.load();
      if (_disposed || cfg == null) return;
      for (final entry in cfg.paneWidths.entries) {
        _widths.putIfAbsent(entry.key, () => entry.value);
      }
    } catch (_) {}
  }

  Future<void> flush() async {
    final repo = _repository;
    if (repo == null || !_dirty) return;
    _saveTimer?.cancel();
    _saveTimer = null;
    _dirty = false;
    final snapshot = Map<String, double>.unmodifiable(_widths);
    try {
      await repo.update((cfg) => cfg.copyWith(paneWidths: snapshot));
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
}
