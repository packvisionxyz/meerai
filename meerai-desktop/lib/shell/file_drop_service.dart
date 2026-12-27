import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

bool isDirectoryDropPath(String path) {
  final trimmed = path.trim();
  if (trimmed.isEmpty) return false;
  if (trimmed.endsWith('/') || trimmed.endsWith('\\')) return true;
  try {
    return FileSystemEntity.isDirectorySync(trimmed);
  } catch (_) {
    return false;
  }
}

class DesktopFileDropPayload {
  DesktopFileDropPayload({required List<String> paths, this.position})
    : paths = List<String>.unmodifiable(paths);

  final List<String> paths;
  final Offset? position;

  bool get hasDirectories => paths.any(isDirectoryDropPath);
  bool get hasFiles => paths.any((path) => !isDirectoryDropPath(path));
}

@immutable
class DesktopFileDropState {
  const DesktopFileDropState({
    this.isDragging = false,
    this.position,
    this.itemCount,
    this.hasDirectories = false,
    this.activeTargetId,
  });

  static const DesktopFileDropState idle = DesktopFileDropState();

  final bool isDragging;
  final Offset? position;
  final int? itemCount;
  final bool hasDirectories;
  final Object? activeTargetId;

  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is DesktopFileDropState &&
        other.isDragging == isDragging &&
        other.position == position &&
        other.itemCount == itemCount &&
        other.hasDirectories == hasDirectories &&
        other.activeTargetId == activeTargetId;
  }

  @override
  int get hashCode => Object.hash(
    isDragging,
    position,
    itemCount,
    hasDirectories,
    activeTargetId,
  );
}

class DesktopFileDropTargetEntry {
  const DesktopFileDropTargetEntry({
    required this.id,
    required this.isActive,
    required this.hitTest,
    required this.onDrop,
    this.priority = 5,
    this.isFallback = true,
    this.canAcceptHover,
    this.canAcceptDrop,
  });

  final Object id;
  final bool Function() isActive;
  final bool Function(Offset globalPosition) hitTest;
  final ValueChanged<DesktopFileDropPayload> onDrop;
  final int priority;
  final bool isFallback;
  final bool Function(int? itemCount, bool hasDirectories)? canAcceptHover;
  final bool Function(DesktopFileDropPayload payload)? canAcceptDrop;

  bool acceptsHover(int? itemCount, bool hasDirectories) {
    return canAcceptHover?.call(itemCount, hasDirectories) ?? true;
  }

  bool acceptsDrop(DesktopFileDropPayload payload) {
    return canAcceptDrop?.call(payload) ?? true;
  }
}

class DesktopFileDropService {
  DesktopFileDropService._();

  static final DesktopFileDropService instance = DesktopFileDropService._();

  static const MethodChannel _channel = MethodChannel('meerai/file_drop');

  final List<DesktopFileDropTargetEntry> _targets = [];
  final ValueNotifier<DesktopFileDropState> _state =
      ValueNotifier<DesktopFileDropState>(DesktopFileDropState.idle);
  bool _handlerInstalled = false;

  ValueListenable<DesktopFileDropState> get state => _state;

  void _ensureHandler() {
    if (_handlerInstalled) return;
    _channel.setMethodCallHandler(handleMethodCall);
    _handlerInstalled = true;
  }

  void register(DesktopFileDropTargetEntry entry) {
    _ensureHandler();
    _targets.removeWhere((item) => item.id == entry.id);
    _targets.add(entry);
  }

  void updateTarget(DesktopFileDropTargetEntry entry) {
    final index = _targets.indexWhere((item) => item.id == entry.id);
    if (index == -1) {
      register(entry);
      return;
    }
    _targets[index] = entry;
  }

  void unregister(Object id) {
    _targets.removeWhere((item) => item.id == id);
    if (_state.value.activeTargetId == id) {
      _state.value = DesktopFileDropState.idle;
    }
  }

  void resetForTest() {
    _targets.clear();
    _state.value = DesktopFileDropState.idle;
  }

  double? _asDouble(Object? raw) {
    if (raw is num && raw.isFinite) return raw.toDouble();
    return null;
  }

  int? _asPositiveInt(Object? raw) {
    if (raw is int && raw > 0) return raw;
    if (raw is num && raw.isFinite && raw.toInt() > 0) return raw.toInt();
    return null;
  }

  Offset? _parsePosition(Map<Object?, Object?> map) {
    final x = _asDouble(map['x']);
    final y = _asDouble(map['y']);
    if (x == null || y == null) return null;
    return Offset(x, y);
  }

  List<String> _cleanPaths(List<Object?> rawList) {
    final seen = <String>{};
    final result = <String>[];
    for (final item in rawList) {
      if (item is! String) continue;
      final trimmed = item.trim();
      if (trimmed.isEmpty || !seen.add(trimmed)) continue;
      result.add(trimmed);
    }
    return result;
  }

  DesktopFileDropTargetEntry? _resolveHoverTarget({
    required Offset? position,
    required int? itemCount,
    required bool hasDirectories,
  }) {
    final candidates = _targets
        .where(
          (entry) =>
              entry.isActive() && entry.acceptsHover(itemCount, hasDirectories),
        )
        .toList(growable: false);
    if (candidates.isEmpty) return null;

    if (position != null) {
      final hits =
          candidates
              .where((entry) => entry.hitTest(position))
              .toList(growable: false)
            ..sort((a, b) => b.priority.compareTo(a.priority));
      if (hits.isNotEmpty) return hits.first;
    }

    final fallbacks =
        candidates.where((entry) => entry.isFallback).toList(growable: false)
          ..sort((a, b) => b.priority.compareTo(a.priority));
    return fallbacks.isEmpty ? null : fallbacks.first;
  }

  DesktopFileDropTargetEntry? _resolveDropTarget(
    DesktopFileDropPayload payload,
  ) {
    final candidates = _targets
        .where((entry) => entry.isActive() && entry.acceptsDrop(payload))
        .toList(growable: false);
    if (candidates.isEmpty) return null;

    final position = payload.position;
    if (position != null) {
      final hits =
          candidates
              .where((entry) => entry.hitTest(position))
              .toList(growable: false)
            ..sort((a, b) => b.priority.compareTo(a.priority));
      if (hits.isNotEmpty) return hits.first;
    }

    final fallbacks =
        candidates.where((entry) => entry.isFallback).toList(growable: false)
          ..sort((a, b) => b.priority.compareTo(a.priority));
    return fallbacks.isEmpty ? null : fallbacks.first;
  }

  Future<dynamic> handleMethodCall(MethodCall call) async {
    switch (call.method) {
      case 'dragEntered':
      case 'dragUpdated':
        Offset? position;
        int? itemCount;
        bool hasDirectories = false;
        final raw = call.arguments;
        if (raw is Map) {
          position = _parsePosition(raw);
          itemCount = _asPositiveInt(raw['count']);
          hasDirectories = raw['hasDirectory'] == true;
        }
        final target = _resolveHoverTarget(
          position: position,
          itemCount: itemCount,
          hasDirectories: hasDirectories,
        );
        if (target == null) {
          _state.value = DesktopFileDropState.idle;
        } else {
          _state.value = DesktopFileDropState(
            isDragging: true,
            position: position,
            itemCount: itemCount,
            hasDirectories: hasDirectories,
            activeTargetId: target.id,
          );
        }
      case 'dragExited':
        if (_state.value.isDragging) {
          _state.value = DesktopFileDropState.idle;
        }
      case 'filesDropped':
        final raw = call.arguments;
        List<String> paths = const [];
        Offset? position;
        if (raw is Map) {
          position = _parsePosition(raw);
          final rawPaths = raw['paths'];
          if (rawPaths is List) {
            paths = _cleanPaths(rawPaths);
          }
        } else if (raw is List) {
          paths = _cleanPaths(raw);
        }
        _state.value = DesktopFileDropState.idle;
        if (paths.isEmpty) return null;
        final payload = DesktopFileDropPayload(
          paths: paths,
          position: position,
        );
        final target = _resolveDropTarget(payload);
        target?.onDrop(payload);
    }
    return null;
  }
}
