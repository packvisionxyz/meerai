import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/config/server_config.dart';

void main() {
  test('MeeraiPaths respects XDG precedence and falls back to HOME', () {
    final paths = MeeraiPaths.resolve({
      'HOME': '/Users/alice',
      'XDG_CONFIG_HOME': '/custom/cfg',
      'XDG_DATA_HOME': '/custom/data',
    });
    expect(paths.configDir, '/custom/cfg/meerai');
    expect(paths.dataDir, '/custom/data/meerai');
    expect(paths.hubDataDir, '/custom/data/meerai/hub');
    expect(paths.serverConfigPath, '/custom/cfg/meerai/server.yml');
    expect(paths.daemonLockPath, '/custom/data/meerai/daemon.lock');
    expect(paths.daemonLogPath, '/custom/data/meerai/logs/daemon.log');

    final fallback = MeeraiPaths.resolve({
      'HOME': '/Users/alice',
      'XDG_CONFIG_HOME': '',
      'XDG_DATA_HOME': '   ',
    });
    expect(fallback.configDir, '/Users/alice/.config/meerai');
    expect(fallback.dataDir, '/Users/alice/.local/share/meerai');
  });

  test(
    'ServerConfig round-trips YAML, defaults quit_behavior, and enforces exposure invariants',
    () {
      const cfg = ServerConfig(
        port: 29999,
        exposure: ExposureMode.localTunnel,
        publicOrigins: ['https://hub.example.com'],
        auth: ServerAuthConfig(
          mode: ServerAuthMode.cloudflareAccessOrSecret,
          username: 'operator',
          cloudflareAccess: CloudflareAccessConfig(
            teamDomain: 'myteam.cloudflareaccess.com',
            audience: 'aud-123',
            allowedEmails: ['ops@example.com'],
          ),
        ),
        defaultWorkspace: '/Users/alice/projects/app',
        autostartServer: true,
        launchAtLogin: true,
        quitBehavior: QuitBehavior.detachServer,
      );

      final yaml = cfg.toYaml();
      expect(yaml.contains('password'), isFalse);
      expect(RegExp(r'^\s*secret:', multiLine: true).hasMatch(yaml), isFalse);
      final parsed = ServerConfig.fromYaml(yaml);
      expect(parsed, cfg);
      expect(parsed.validate(), isEmpty);

      final defaults = ServerConfig.fromYaml('''
port: 28860
exposure: local_only
''');
      expect(defaults.quitBehavior, QuitBehavior.stopServer);
      expect(defaults.autostartServer, isFalse);
      expect(defaults.launchAtLogin, isFalse);

      expect(
        const ServerConfig(
          exposure: ExposureMode.localOnly,
          publicOrigins: ['https://hub.example.com'],
        ).validate(),
        isNotEmpty,
      );
      expect(
        const ServerConfig(
          exposure: ExposureMode.localOnly,
          bindAddr: '0.0.0.0',
        ).validate(),
        isNotEmpty,
      );
      expect(
        const ServerConfig(
          exposure: ExposureMode.localTunnel,
          publicOrigins: ['http://hub.example.com'],
        ).validate(),
        isNotEmpty,
      );
      expect(
        const ServerConfig(
          exposure: ExposureMode.localTunnel,
          bindAddr: '0.0.0.0',
          publicOrigins: ['https://hub.example.com'],
        ).validate(),
        isNotEmpty,
      );
      expect(
        const ServerConfig(
          exposure: ExposureMode.remoteServer,
          bindAddr: '0.0.0.0',
        ).validate(),
        isNotEmpty,
      );
      expect(
        const ServerConfig(
          exposure: ExposureMode.localTunnel,
          publicOrigins: ['https://hub.example.com'],
          auth: ServerAuthConfig(mode: ServerAuthMode.cloudflareAccess),
        ).validate(),
        isNotEmpty,
      );
    },
  );
}
