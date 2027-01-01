import 'dart:io';

import 'package:path/path.dart' as p;

class MeeraiPaths {
  const MeeraiPaths({required this.configDir, required this.dataDir});

  final String configDir;
  final String dataDir;

  String get hubDataDir => p.join(dataDir, 'hub');
  String get serverConfigPath => p.join(configDir, 'server.yml');
  String get desktopConfigPath => p.join(configDir, 'desktop.yml');
  String get composerDraftsPath => p.join(dataDir, 'composer_drafts.json');
  String get daemonLockPath => p.join(dataDir, 'daemon.lock');
  String get logsDir => p.join(dataDir, 'logs');
  String get daemonLogPath => p.join(logsDir, 'daemon.log');
  String get cloudflaredLogPath => p.join(logsDir, 'cloudflared.log');

  static MeeraiPaths resolve([Map<String, String>? env]) {
    final source = env ?? Platform.environment;
    final home = _nonEmpty(source['HOME']) ?? _nonEmpty(source['USERPROFILE']);

    final xdgConfig = _nonEmpty(source['XDG_CONFIG_HOME']);
    final configDir = xdgConfig != null
        ? p.join(xdgConfig, 'meerai')
        : (home != null
              ? p.join(home, '.config', 'meerai')
              : p.join('.config', 'meerai'));

    final xdgData = _nonEmpty(source['XDG_DATA_HOME']);
    final dataDir = xdgData != null
        ? p.join(xdgData, 'meerai')
        : (home != null
              ? p.join(home, '.local', 'share', 'meerai')
              : p.join('.local', 'share', 'meerai'));

    return MeeraiPaths(configDir: configDir, dataDir: dataDir);
  }

  static String? _nonEmpty(String? raw) {
    if (raw == null) return null;
    final trimmed = raw.trim();
    return trimmed.isEmpty ? null : trimmed;
  }
}
