import 'dart:convert';
import 'dart:io';

class DaemonLockInfo {
  const DaemonLockInfo({
    required this.pid,
    required this.port,
    required this.startedAtMs,
  });

  final int pid;
  final int port;
  final int startedAtMs;

  factory DaemonLockInfo.fromJson(Map<String, dynamic> json) {
    return DaemonLockInfo(
      pid: (json['pid'] as num).toInt(),
      port: (json['port'] as num).toInt(),
      startedAtMs: (json['started_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

abstract class DaemonLockReader {
  Future<DaemonLockInfo?> read(String path);
}

class FileDaemonLockReader implements DaemonLockReader {
  const FileDaemonLockReader();

  @override
  Future<DaemonLockInfo?> read(String path) async {
    final file = File(path);
    if (!await file.exists()) return null;
    try {
      final raw = await file.readAsString();
      if (raw.trim().isEmpty) return null;
      final decoded = jsonDecode(raw);
      if (decoded is! Map<String, dynamic>) return null;
      final info = DaemonLockInfo.fromJson(decoded);
      if (info.pid <= 0 || info.port <= 0) return null;
      return info;
    } catch (_) {
      return null;
    }
  }
}
