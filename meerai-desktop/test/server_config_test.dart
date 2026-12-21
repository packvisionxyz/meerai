import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/config/server_config.dart';

void main() {
  group('MeeraiPaths', () {
    test('respects XDG_CONFIG_HOME and XDG_DATA_HOME precedence', () {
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
    });

    test('falls back to HOME when XDG vars are unset or blank', () {
      final paths = MeeraiPaths.resolve({
        'HOME': '/Users/alice',
        'XDG_CONFIG_HOME': '',
        'XDG_DATA_HOME': '   ',
      });
      expect(paths.configDir, '/Users/alice/.config/meerai');
      expect(paths.dataDir, '/Users/alice/.local/share/meerai');
    });
  });

  group('ServerConfig', () {
    test('round-trips YAML without writing secrets', () {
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
    });

    test('defaults quit_behavior to stop_server when omitted', () {
      final parsed = ServerConfig.fromYaml('''
port: 28860
exposure: local_only
''');
      expect(parsed.quitBehavior, QuitBehavior.stopServer);
      expect(parsed.autostartServer, isFalse);
      expect(parsed.launchAtLogin, isFalse);
    });

    test('enforces exposure and origin invariants', () {
      const badLocalOrigins = ServerConfig(
        exposure: ExposureMode.localOnly,
        publicOrigins: ['https://hub.example.com'],
      );
      expect(badLocalOrigins.validate(), isNotEmpty);

      const badLocalBind = ServerConfig(
        exposure: ExposureMode.localOnly,
        bindAddr: '0.0.0.0',
      );
      expect(badLocalBind.validate(), isNotEmpty);

      const badTunnelHttp = ServerConfig(
        exposure: ExposureMode.localTunnel,
        publicOrigins: ['http://hub.example.com'],
      );
      expect(badTunnelHttp.validate(), isNotEmpty);

      const badTunnelNonLoopback = ServerConfig(
        exposure: ExposureMode.localTunnel,
        bindAddr: '0.0.0.0',
        publicOrigins: ['https://hub.example.com'],
      );
      expect(badTunnelNonLoopback.validate(), isNotEmpty);

      const badRemoteMissingOrigin = ServerConfig(
        exposure: ExposureMode.remoteServer,
        bindAddr: '0.0.0.0',
      );
      expect(badRemoteMissingOrigin.validate(), isNotEmpty);

      const missingCfConfig = ServerConfig(
        exposure: ExposureMode.localTunnel,
        publicOrigins: ['https://hub.example.com'],
        auth: ServerAuthConfig(mode: ServerAuthMode.cloudflareAccess),
      );
      expect(missingCfConfig.validate(), isNotEmpty);
    });
  });
}
