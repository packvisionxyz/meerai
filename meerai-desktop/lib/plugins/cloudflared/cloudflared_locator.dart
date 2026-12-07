import 'dart:io';

import 'package:path/path.dart' as p;

import '../../daemon/daemon_controller.dart';

class CloudflaredBinaryInfo {
  const CloudflaredBinaryInfo({
    required this.path,
    this.version,
  });

  final String path;
  final String? version;
}

typedef CloudflaredLocator = Future<CloudflaredBinaryInfo?> Function({
  String? configuredPath,
});

class SystemCloudflaredLocator {
  const SystemCloudflaredLocator({
    this.processStarter = const SystemDaemonProcessStarter(),
  });

  final DaemonProcessStarter processStarter;

  static String get binaryName =>
      Platform.isWindows ? 'cloudflared.exe' : 'cloudflared';

  Future<CloudflaredBinaryInfo?> call({
    String? configuredPath,
    Map<String, String>? env,
  }) async {
    final resolvedPath = await _resolvePath(
      configuredPath: configuredPath,
      env: env,
    );
    if (resolvedPath == null) return null;

    String? version;
    try {
      final result = await processStarter.run(resolvedPath, ['--version']);
      final stdoutLine = _firstNonEmptyLine(result.stdout.toString());
      final stderrLine = _firstNonEmptyLine(result.stderr.toString());
      version = stdoutLine ?? stderrLine;
    } catch (_) {}

    return CloudflaredBinaryInfo(path: resolvedPath, version: version);
  }

  Future<String?> _resolvePath({
    String? configuredPath,
    Map<String, String>? env,
  }) async {
    final explicit = configuredPath?.trim();
    if (explicit != null && explicit.isNotEmpty) {
      return await File(explicit).exists() ? explicit : null;
    }

    final envMap = env ?? Platform.environment;
    final candidates = <String>[];

    final pathEnv = envMap['PATH'];
    if (pathEnv != null && pathEnv.isNotEmpty) {
      final sep = Platform.isWindows ? ';' : ':';
      for (final dir in pathEnv.split(sep)) {
        final trimmed = dir.trim();
        if (trimmed.isEmpty) continue;
        candidates.add(p.join(trimmed, binaryName));
      }
    }

    if (Platform.isWindows) {
      final pf = envMap['ProgramFiles'];
      if (pf != null && pf.isNotEmpty) {
        candidates.add(p.join(pf, 'cloudflared', binaryName));
      }
      final pf86 = envMap['ProgramFiles(x86)'];
      if (pf86 != null && pf86.isNotEmpty) {
        candidates.add(p.join(pf86, 'cloudflared', binaryName));
      }
    } else {
      candidates.addAll([
        '/opt/homebrew/bin/$binaryName',
        '/usr/local/bin/$binaryName',
        '/usr/bin/$binaryName',
      ]);
      final home = envMap['HOME'];
      if (home != null && home.isNotEmpty) {
        candidates.add(p.join(home, '.local', 'bin', binaryName));
      }
    }

    for (final candidate in candidates) {
      if (await File(candidate).exists()) {
        return candidate;
      }
    }
    return null;
  }

  static String? _firstNonEmptyLine(String raw) {
    for (final line in raw.split(RegExp(r'[\r\n]+'))) {
      final trimmed = line.trim();
      if (trimmed.isNotEmpty) return trimmed;
    }
    return null;
  }
}
