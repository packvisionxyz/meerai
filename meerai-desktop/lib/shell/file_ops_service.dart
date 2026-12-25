import 'dart:io';

import 'package:flutter/services.dart';
import 'package:path/path.dart' as p;

enum FileClipboardOperation { copy, cut }

class FileClipboardPayload {
  const FileClipboardPayload({
    required this.paths,
    required this.operation,
    this.changeCount,
  });

  static const FileClipboardPayload empty = FileClipboardPayload(
    paths: <String>[],
    operation: FileClipboardOperation.copy,
  );

  final List<String> paths;
  final FileClipboardOperation operation;
  final int? changeCount;

  bool get isEmpty => paths.isEmpty;
  bool get isNotEmpty => paths.isNotEmpty;
}

class FileClipboardWriteResult {
  const FileClipboardWriteResult({
    required this.ok,
    this.changeCount,
  });

  final bool ok;
  final int? changeCount;
}

class DesktopFileOpsService {
  DesktopFileOpsService();

  static final DesktopFileOpsService instance = DesktopFileOpsService();

  static const MethodChannel _channel = MethodChannel('meerai/file_ops');

  List<String> _fallbackPaths = const <String>[];
  FileClipboardOperation _fallbackOperation = FileClipboardOperation.copy;
  int _fallbackChangeCount = 0;

  Future<FileClipboardWriteResult> writeFileClipboard({
    required List<String> paths,
    required FileClipboardOperation operation,
  }) async {
    final cleaned = _cleanPaths(paths);
    if (cleaned.isEmpty) {
      return const FileClipboardWriteResult(ok: false);
    }
    try {
      final raw = await _channel.invokeMapMethod<Object?, Object?>(
        'writeFileClipboard',
        <String, Object>{
          'paths': cleaned,
          'operation': operation.name,
        },
      );
      if (raw != null) {
        final ok = raw['ok'] == true;
        final count = _asInt(raw['changeCount']);
        return FileClipboardWriteResult(ok: ok, changeCount: count);
      }
      return const FileClipboardWriteResult(ok: false);
    } on MissingPluginException {
      return _writeFallback(cleaned, operation);
    } on PlatformException {
      return _writeFallback(cleaned, operation);
    }
  }

  Future<FileClipboardPayload> readFileClipboard() async {
    try {
      final raw = await _channel.invokeMapMethod<Object?, Object?>(
        'readFileClipboard',
      );
      if (raw == null) return FileClipboardPayload.empty;
      final rawPaths = raw['paths'];
      final paths = rawPaths is List
          ? _cleanPaths(rawPaths.whereType<String>().toList(growable: false))
          : const <String>[];
      final operation = raw['operation'] == 'cut'
          ? FileClipboardOperation.cut
          : FileClipboardOperation.copy;
      final changeCount = _asInt(raw['changeCount']);
      return FileClipboardPayload(
        paths: paths,
        operation: operation,
        changeCount: changeCount,
      );
    } on MissingPluginException {
      return _readFallback();
    } on PlatformException {
      return _readFallback();
    }
  }

  Future<bool> clearFileClipboardIfUnchanged(int? changeCount) async {
    if (changeCount == null) return false;
    try {
      final cleared = await _channel.invokeMethod<bool>(
        'clearFileClipboardIfUnchanged',
        <String, Object>{'changeCount': changeCount},
      );
      return cleared == true;
    } on MissingPluginException {
      if (_fallbackChangeCount == changeCount) {
        _fallbackPaths = const <String>[];
        _fallbackOperation = FileClipboardOperation.copy;
        _fallbackChangeCount++;
        return true;
      }
      return false;
    } on PlatformException {
      return false;
    }
  }

  Future<bool> revealInFileManager(String path) async {
    final trimmed = path.trim();
    if (trimmed.isEmpty) return false;
    try {
      final ok = await _channel.invokeMethod<bool>(
        'revealInFileManager',
        <String, Object>{'path': trimmed},
      );
      return ok == true;
    } on MissingPluginException {
      return _revealFallback(trimmed);
    } on PlatformException {
      return _revealFallback(trimmed);
    }
  }

  Future<bool> moveToTrash(String path) async {
    final trimmed = path.trim();
    if (trimmed.isEmpty) return false;
    try {
      final ok = await _channel.invokeMethod<bool>(
        'moveToTrash',
        <String, Object>{'path': trimmed},
      );
      return ok == true;
    } on MissingPluginException {
      return false;
    } on PlatformException {
      return false;
    }
  }

  FileClipboardWriteResult _writeFallback(
    List<String> paths,
    FileClipboardOperation operation,
  ) {
    _fallbackPaths = List<String>.unmodifiable(paths);
    _fallbackOperation = operation;
    _fallbackChangeCount++;
    return FileClipboardWriteResult(
      ok: true,
      changeCount: _fallbackChangeCount,
    );
  }

  FileClipboardPayload _readFallback() {
    if (_fallbackPaths.isEmpty) return FileClipboardPayload.empty;
    return FileClipboardPayload(
      paths: _fallbackPaths,
      operation: _fallbackOperation,
      changeCount: _fallbackChangeCount,
    );
  }

  Future<bool> _revealFallback(String path) async {
    if (Platform.environment.containsKey('FLUTTER_TEST')) {
      return false;
    }
    try {
      if (Platform.isMacOS) {
        await Process.start('open', <String>['-R', path]);
        return true;
      }
      if (Platform.isWindows) {
        await Process.start('explorer', <String>['/select,$path']);
        return true;
      }
      final isDir = await FileSystemEntity.isDirectory(path);
      final target = isDir ? path : p.dirname(path);
      await Process.start('xdg-open', <String>[target]);
      return true;
    } catch (_) {
      return false;
    }
  }

  static List<String> _cleanPaths(List<String> paths) {
    final seen = <String>{};
    final result = <String>[];
    for (final raw in paths) {
      final trimmed = raw.trim();
      if (trimmed.isEmpty || !seen.add(trimmed)) continue;
      result.add(trimmed);
    }
    return result;
  }

  static int? _asInt(Object? raw) {
    if (raw is int) return raw;
    if (raw is num && raw.isFinite) return raw.toInt();
    return null;
  }
}
