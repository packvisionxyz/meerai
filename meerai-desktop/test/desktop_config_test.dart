import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/config/desktop_config.dart';

void main() {
  test(
    'DesktopConfig defaults, YAML round-trip, pane_widths filtering, and private persistence',
    () async {
      const cfg = DesktopConfig();
      expect(cfg.themeMode, DesktopThemeMode.system);
      expect(cfg.activeMode, DesktopAppMode.agent);
      expect(cfg.cloudflared.enabled, isFalse);
      expect(cfg.isPluginEnabled(DesktopPluginId.cloudflared), isFalse);
      expect(cfg.cloudflared.runMode, CloudflaredRunMode.managedToken);
      expect(cfg.cloudflared.autoStartWithDaemon, isFalse);
      expect(DesktopConfig.fromYaml(''), cfg);
      expect(DesktopAppMode.fromWire('unknown'), DesktopAppMode.agent);
      expect(DesktopAppMode.fromWire('hub'), DesktopAppMode.hub);
      expect(DesktopAppMode.fromWire('studio'), DesktopAppMode.studio);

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
      final reparsed = DesktopConfig.fromYaml(original.toYaml());
      expect(reparsed, original);
      expect(reparsed.themeMode, DesktopThemeMode.light);
      expect(reparsed.isPluginEnabled(DesktopPluginId.cloudflared), isTrue);

      const hostCfg = DesktopConfig(themeMode: DesktopThemeMode.host);
      expect(DesktopConfig.fromYaml(hostCfg.toYaml()), hostCfg);

      const rawWidths = '''
theme: dark
active_mode: agent
pane_widths:
  "agent.left": 276.5
  "diff.files": 240
  "zero": 0
  "neg": -12
  "bad": not-a-number
  "": 120
''';
      final parsedWidths = DesktopConfig.fromYaml(rawWidths);
      expect(parsedWidths.paneWidths, {
        'agent.left': 276.5,
        'diff.files': 240.0,
      });
      final encodedWidths = parsedWidths.toYaml();
      expect(DesktopConfig.fromYaml(encodedWidths).paneWidths, {
        'agent.left': 276.5,
        'diff.files': 240.0,
      });
      expect(encodedWidths, contains('"agent.left": 276.5'));
      expect(encodedWidths, contains('"diff.files": 240'));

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
      final saved = const DesktopConfig().setPluginEnabled(
        DesktopPluginId.cloudflared,
        true,
      );
      await repo.save(saved);
      expect(await repo.load(), saved);
      if (!Platform.isWindows) {
        final stat = await File(repo.path).stat();
        expect(stat.mode & 0x1FF, 0x180);
      }
    },
  );
}
