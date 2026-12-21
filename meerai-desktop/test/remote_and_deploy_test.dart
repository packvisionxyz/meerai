import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/api/server_target.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/config/server_config.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/shell/notification_service.dart';

void main() {
  group('remote server targeting', () {
    test('serverTarget falls back to local when no remote URL is set', () {
      final controller = DaemonController(
        paths: const MeeraiPaths(configDir: '/tmp/cfg', dataDir: '/tmp/data'),
      );
      addTearDown(controller.dispose);
      expect(controller.hasRemoteTarget, isFalse);
      expect(controller.serverTarget.isLocal, isTrue);
    });

    test('serverTarget uses Bearer token for remote URL', () {
      final controller = DaemonController(
        paths: const MeeraiPaths(configDir: '/tmp/cfg', dataDir: '/tmp/data'),
      );
      addTearDown(controller.dispose);
      controller.setRemoteTarget(
        url: 'https://hub.example.com',
        bearerToken: 'test-token-123',
      );
      expect(controller.hasRemoteTarget, isTrue);
      expect(
        controller.serverTarget.baseUri.toString(),
        'https://hub.example.com',
      );
      expect(controller.serverTarget.authKind, ServerAuthKind.bearer);
      expect(
        controller.serverTarget.authorizationHeader,
        'Bearer test-token-123',
      );
    });

    test('clearing remote URL returns to local target', () {
      final controller = DaemonController(
        paths: const MeeraiPaths(configDir: '/tmp/cfg', dataDir: '/tmp/data'),
      );
      addTearDown(controller.dispose);
      controller.setRemoteTarget(url: 'https://hub.example.com');
      expect(controller.hasRemoteTarget, isTrue);
      controller.setRemoteTarget(url: null);
      expect(controller.hasRemoteTarget, isFalse);
      expect(controller.serverTarget.isLocal, isTrue);
    });
  });

  group('CORS origins validation', () {
    test('rejects wildcard CORS origin', () {
      const cfg = ServerConfig(
        exposure: ExposureMode.localTunnel,
        publicOrigins: ['https://hub.example.com'],
        corsAllowedOrigins: ['https://*.example.com'],
      );
      expect(cfg.validate().join(' '), contains('wildcard'));
    });

    test('rejects http CORS origin', () {
      const cfg = ServerConfig(
        exposure: ExposureMode.localTunnel,
        publicOrigins: ['https://hub.example.com'],
        corsAllowedOrigins: ['http://app.example.com'],
      );
      expect(cfg.validate().join(' '), contains('CORS'));
    });

    test('accepts exact https CORS origin and round-trips YAML', () {
      const cfg = ServerConfig(
        exposure: ExposureMode.localTunnel,
        publicOrigins: ['https://hub.example.com'],
        corsAllowedOrigins: ['https://app.example.com'],
      );
      expect(cfg.validate(), isEmpty);
      final parsed = ServerConfig.fromYaml(cfg.toYaml());
      expect(parsed.corsAllowedOrigins, ['https://app.example.com']);
    });

    test('rejects CORS origins under LocalOnly', () {
      const cfg = ServerConfig(corsAllowedOrigins: ['https://app.example.com']);
      expect(cfg.validate().join(' '), contains('CORS'));
    });
  });

  group('Windows toast script', () {
    test('escapes quotes and newlines', () {
      final script = windowsToastScript("It's ready", 'line1\nline2');
      expect(script, contains("It''s ready"));
      expect(script, contains('line1 line2'));
      expect(script, contains('ToastNotificationManager'));
      expect(script, contains('CreateToastNotifier'));
    });
  });

  group('deploy templates', () {
    final root = Directory('../deploy');
    final altRoot = Directory('deploy');

    Directory deployDir() => root.existsSync() ? root : altRoot;

    test('all templates exist and bind loopback', () {
      final dir = deployDir();
      expect(dir.existsSync(), isTrue, reason: 'deploy/ directory must exist');
      for (final name in [
        'meerai.service',
        'meerai.env.example',
        'com.meerai.daemon.plist',
        'docker-compose.yml',
        'Caddyfile',
        'nginx.conf',
        'cloudflared-config.yml',
        'README.md',
      ]) {
        expect(
          File('${dir.path}/$name').existsSync(),
          isTrue,
          reason: 'missing deploy/$name',
        );
      }
      final service = File('${dir.path}/meerai.service').readAsStringSync();
      expect(service, contains('meerai daemon start'));
      expect(service, contains('127.0.0.1'));
      final compose = File('${dir.path}/docker-compose.yml').readAsStringSync();
      expect(compose, contains('127.0.0.1:28860:28860'));
      expect(compose, contains('MEERAI_SERVE_SECRET'));
      final caddy = File('${dir.path}/Caddyfile').readAsStringSync();
      expect(caddy, contains('reverse_proxy 127.0.0.1:28860'));
      final nginx = File('${dir.path}/nginx.conf').readAsStringSync();
      expect(nginx, contains('proxy_pass http://127.0.0.1:28860'));
      expect(nginx, contains('proxy_buffering off'));
      final tunnel = File('${dir.path}/cloudflared-config.yml')
          .readAsStringSync();
      expect(tunnel, contains('http://127.0.0.1:28860'));
    });
  });
}
