import 'dart:io';

import 'package:path/path.dart' as p;

class MeeraiBinaryLocator {
  static String get binaryName => Platform.isWindows ? 'meerai.exe' : 'meerai';

  static Future<String?> resolve({
    Map<String, String>? env,
    String? resolvedExecutablePath,
    String? currentWorkingDir,
  }) async {
    final envMap = env ?? Platform.environment;
    final explicit = envMap['MEERAI_BIN']?.trim();
    if (explicit != null && explicit.isNotEmpty) {
      if (await File(explicit).exists()) return explicit;
    }

    final exePath = resolvedExecutablePath ?? Platform.resolvedExecutable;
    final exeDir = p.dirname(exePath);
    final candidates = <String>[
      p.join(exeDir, binaryName),
      if (Platform.isMacOS) ...[
        p.normalize(p.join(exeDir, '..', 'Resources', 'bin', binaryName)),
        p.normalize(p.join(exeDir, '..', 'MacOS', binaryName)),
      ],
      if (Platform.isLinux && envMap['APPDIR'] != null)
        p.join(envMap['APPDIR']!, 'usr', 'bin', binaryName),
    ];

    final cwd = currentWorkingDir ?? Directory.current.path;
    for (final repoRoot in _walkParents(cwd, maxDepth: 4)) {
      candidates.add(p.join(repoRoot, 'target', 'release', binaryName));
      candidates.add(p.join(repoRoot, 'target', 'debug', binaryName));
    }

    final home = envMap['HOME'] ?? envMap['USERPROFILE'];
    if (home != null && home.isNotEmpty) {
      candidates.add(p.join(home, '.cargo', 'bin', binaryName));
      candidates.add(p.join(home, '.local', 'bin', binaryName));
    }

    for (final path in candidates) {
      if (await File(path).exists()) {
        return path;
      }
    }

    final pathEnv = envMap['PATH'];
    if (pathEnv != null && pathEnv.isNotEmpty) {
      final sep = Platform.isWindows ? ';' : ':';
      for (final dir in pathEnv.split(sep)) {
        if (dir.trim().isEmpty) continue;
        final candidate = p.join(dir.trim(), binaryName);
        if (await File(candidate).exists()) {
          return candidate;
        }
      }
    }

    if (!Platform.isWindows) {
      for (final dir in const ['/opt/homebrew/bin', '/usr/local/bin']) {
        final candidate = p.join(dir, binaryName);
        if (await File(candidate).exists()) {
          return candidate;
        }
      }
    }

    return null;
  }

  static List<String> _walkParents(String start, {required int maxDepth}) {
    final out = <String>[];
    var current = p.normalize(start);
    for (var i = 0; i <= maxDepth; i++) {
      out.add(current);
      final parent = p.dirname(current);
      if (parent == current) break;
      current = parent;
    }
    return out;
  }
}
