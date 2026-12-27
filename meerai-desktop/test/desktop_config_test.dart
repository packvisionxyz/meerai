import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/config/desktop_config.dart';

void main() {
  test('DesktopConfig defaults all plugins to disabled', () {
    const cfg = DesktopConfig();
    expect(cfg.themeMode, DesktopThemeMode.system);
    expect(cfg.cloudflared.enabled, isFalse);
    expect(cfg.isPluginEnabled(DesktopPluginId.cloudflared), isFalse);
    expect(cfg.cloudflared.runMode, CloudflaredRunMode.managedToken);
    expect(cfg.cloudflared.autoStartWithDaemon, isFalse);

    final parsedEmpty = DesktopConfig.fromYaml('');
    expect(parsedEmpty, cfg);
  });

  test('DesktopConfig round-trips YAML across run modes and theme modes', () {
    const original = DesktopConfig(
      themeMode: DesktopThemeMode.light,
      cloudflared: CloudflaredPluginConfig(
        enabled: true,
        runMode: CloudflaredRunMode.configFile,
        binaryPath: '/opt/homebrew/bin/cloudflared',
        configFilePath: '/Users/alice/.cloudflared/config.yml',
        tunnelName: 'meerai-hub',
        autoStartWithDaemon: true,
      ),
    );

    final yaml = original.toYaml();
    final reparsed = DesktopConfig.fromYaml(yaml);
    expect(reparsed, original);
    expect(reparsed.themeMode, DesktopThemeMode.light);
    expect(reparsed.isPluginEnabled(DesktopPluginId.cloudflared), isTrue);

    const hostCfg = DesktopConfig(themeMode: DesktopThemeMode.host);
    expect(DesktopConfig.fromYaml(hostCfg.toYaml()), hostCfg);
  });

  test(
    'DesktopConfigRepository persists desktop.yml with private permissions',
    () async {
      final tempDir = await Directory.systemTemp.createTemp(
        'meerai_desktop_cfg_',
      );
      addTearDown(() async {
        if (await tempDir.exists()) {
          await tempDir.delete(recursive: true);
        }
      });

      final repo = DesktopConfigRepository(
        '${tempDir.path}/meerai/desktop.yml',
      );
      expect(await repo.load(), isNull);

      final cfg = const DesktopConfig().setPluginEnabled(
        DesktopPluginId.cloudflared,
        true,
      );
      await repo.save(cfg);

      final loaded = await repo.load();
      expect(loaded, cfg);

      if (!Platform.isWindows) {
        final stat = await File(repo.path).stat();
        expect(stat.mode & 0x1FF, 0x180);
      }
    },
  );

  test('DesktopConfig defaults activeMode to agent', () {
    expect(const DesktopConfig().activeMode, DesktopAppMode.agent);
    expect(DesktopConfig.fromYaml('').activeMode, DesktopAppMode.agent);
    expect(DesktopAppMode.fromWire('unknown'), DesktopAppMode.agent);
    expect(DesktopAppMode.fromWire('hub'), DesktopAppMode.hub);
    expect(DesktopAppMode.fromWire('studio'), DesktopAppMode.studio);
  });
}
