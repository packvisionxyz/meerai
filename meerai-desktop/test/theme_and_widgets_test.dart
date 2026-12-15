import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_plugin.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_token_store.dart';
import 'package:meerai_desktop/plugins/plugin_manager.dart';
import 'package:meerai_desktop/daemon/secret_store.dart';
import 'package:meerai_desktop/theme/meerai_theme.dart';
import 'package:meerai_desktop/ui/settings_window.dart';
import 'package:meerai_desktop/ui/widgets/meerai_banner.dart';
import 'package:meerai_desktop/ui/widgets/meerai_brand_mark.dart';
import 'package:meerai_desktop/ui/widgets/meerai_card.dart';
import 'package:meerai_desktop/ui/widgets/meerai_code_box.dart';
import 'package:meerai_desktop/ui/widgets/meerai_field.dart';
import 'package:meerai_desktop/ui/widgets/meerai_key_value_row.dart';
import 'package:meerai_desktop/ui/widgets/meerai_section_header.dart';
import 'package:meerai_desktop/ui/widgets/meerai_segmented_control.dart';
import 'package:meerai_desktop/ui/widgets/meerai_stat_strip.dart';
import 'package:meerai_desktop/ui/widgets/meerai_status_badge.dart';
import 'package:meerai_desktop/ui/widgets/meerai_switch.dart';
import 'package:meerai_desktop/ui/widgets/meerai_switch_row.dart';

import 'daemon_controller_test.dart';

class _TestTokenStore implements PluginSecretStore {
  @override
  Future<void> clearSecret() async {}

  @override
  Future<String?> readSecret() async => null;

  @override
  Future<SecretStoreStatus> status() async =>
      const SecretStoreStatus(keychainAvailable: true, configured: false);

  @override
  Future<void> storeSecret(String secret) async {}
}

void main() {
  test('MeeraiColors light and dark match docs/design-tokens.md', () {
    expect(MeeraiColors.light.background, const Color(0xFFFFFFFF));
    expect(MeeraiColors.light.card, const Color(0xFFFFFFFF));
    expect(MeeraiColors.light.sidebar, const Color(0xFFFAFAFA));
    expect(MeeraiColors.light.foreground, const Color(0xFF0A0A0A));
    expect(MeeraiColors.light.primary, const Color(0xFF0D9488));
    expect(MeeraiColors.light.success, const Color(0xFF16A34A));
    expect(MeeraiColors.light.warning, const Color(0xFFD99000));
    expect(MeeraiColors.light.destructive, const Color(0xFFDC2626));
    expect(MeeraiColors.light.info, const Color(0xFF155DFC));
    expect(MeeraiColors.light.codeStage, const Color(0xFF080808));

    expect(MeeraiColors.dark.background, const Color(0xFF090909));
    expect(MeeraiColors.dark.card, const Color(0xFF111111));
    expect(MeeraiColors.dark.sidebar, const Color(0xFF050505));
    expect(MeeraiColors.dark.foreground, const Color(0xFFF5F5F5));
    expect(MeeraiColors.dark.primary, const Color(0xFF2DD4BF));
    expect(MeeraiColors.dark.success, const Color(0xFF4ADE80));
    expect(MeeraiColors.dark.warning, const Color(0xFFFBBF24));
    expect(MeeraiColors.dark.destructive, const Color(0xFFFF6467));
    expect(MeeraiColors.dark.info, const Color(0xFF51A2FF));
    expect(MeeraiColors.dark.codeStage, const Color(0xFF080808));
  });

  test('buildMeeraiTheme attaches MeeraiColors, desktop scale, and 0 elevation',
      () {
    for (final brightness in Brightness.values) {
      final theme = buildMeeraiTheme(brightness);
      final colors = theme.extension<MeeraiColors>();
      expect(colors, isNotNull);
      expect(colors!.brightness, brightness);
      expect(theme.cardTheme.elevation, 0);
      expect(theme.textTheme.bodyMedium?.fontSize, 13.0);
      expect(theme.textTheme.bodyLarge?.fontSize, 13.0);
      expect(
        theme.scaffoldBackgroundColor,
        brightness == Brightness.dark
            ? const Color(0xFF090909)
            : const Color(0xFFFFFFFF),
      );
    }
  });

  for (final brightness in Brightness.values) {
    testWidgets('shared widgets render cleanly in ${brightness.name} theme',
        (tester) async {
      await tester.binding.setSurfaceSize(const Size(900, 720));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      var switched = false;
      var selectedMode = 'a';

      await tester.pumpWidget(
        MaterialApp(
          theme: buildMeeraiTheme(brightness),
          home: Scaffold(
            body: ListView(
              padding: const EdgeInsets.all(20),
              children: [
                const Row(
                  children: [
                    MeeraiBrandMark(size: 26),
                    SizedBox(width: 12),
                    Expanded(
                      child: MeeraiSectionHeader(
                        title: 'Telemetry Overview',
                        description: 'Shared studio widgets',
                        icon: Icons.analytics_outlined,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                const MeeraiStatStrip(
                  items: [
                    MeeraiStatItem(
                      label: 'Status',
                      value: 'running',
                      tone: MeeraiTone.success,
                    ),
                    MeeraiStatItem(
                      label: 'Port',
                      value: ':28860',
                      tone: MeeraiTone.info,
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                const MeeraiBanner(
                  tone: MeeraiTone.warning,
                  title: 'Attention',
                  message: 'Verify public HTTPS origins.',
                  bullets: ['Add one https:// origin'],
                ),
                const SizedBox(height: 12),
                MeeraiCard(
                  title: 'Runtime',
                  subtitle: 'Active worker state',
                  trailing: const MeeraiStatusBadge(
                    label: 'Running',
                    tone: MeeraiTone.success,
                    pulse: true,
                  ),
                  footer: const Text('Updated just now'),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      const MeeraiKeyValueRow(
                        label: 'Version',
                        value: '0.4.1',
                        monospace: true,
                      ),
                      const SizedBox(height: 8),
                      const MeeraiField(
                        label: 'Listen port',
                        helperText: 'Default is 28860.',
                        child: TextField(),
                      ),
                      const SizedBox(height: 8),
                      MeeraiSwitchRow(
                        title: 'Auto-start',
                        subtitle: 'Start daemon automatically.',
                        value: switched,
                        onChanged: (v) => switched = v,
                      ),
                      const SizedBox(height: 8),
                      MeeraiSegmentedControl<String>(
                        value: selectedMode,
                        onChanged: (v) => selectedMode = v,
                        options: const [
                          MeeraiSegmentOption(value: 'a', label: 'Alpha'),
                          MeeraiSegmentOption(value: 'b', label: 'Beta'),
                        ],
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: 12),
                const MeeraiLogBox(
                  lines: ['[info] server listening on :28860'],
                  maxHeight: 90,
                ),
                const SizedBox(height: 12),
                MeeraiSnippetCard(
                  title: 'Snippet',
                  code: 'meerai daemon status',
                  onCopy: () {},
                ),
              ],
            ),
          ),
        ),
      );
      await tester.pump();

      expect(find.byType(MeeraiBrandMark), findsOneWidget);
      expect(tester.getSize(find.byType(MeeraiBrandMark)), const Size(26, 26));
      expect(tester.getSize(find.byType(MeeraiSwitch)), const Size(36, 20));
      await tester.tap(find.byType(MeeraiSwitch));
      expect(switched, isTrue);

      expect(find.text('Telemetry Overview'), findsOneWidget);
      expect(find.text('STATUS'), findsOneWidget);
      expect(find.text('running'), findsOneWidget);
      expect(find.text('Attention'), findsOneWidget);
      expect(find.text('Running'), findsOneWidget);
      expect(find.text('Listen port'), findsOneWidget);
      expect(find.text('Auto-start'), findsOneWidget);
      expect(find.text('Alpha'), findsOneWidget);
      expect(find.text('Updated just now'), findsOneWidget);
      expect(find.text('[info] server listening on :28860'), findsOneWidget);
      expect(find.text('meerai daemon status'), findsOneWidget);
    });
  }

  testWidgets(
      'header theme switcher toggles light and dark theme and persists to DesktopPluginManager',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(1024, 760));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    late Directory tempDir;
    late DaemonController controller;
    late DesktopPluginManager pluginManager;

    await tester.runAsync(() async {
      tempDir = await Directory.systemTemp.createTemp('meerai_theme_test_');
      final paths = MeeraiPaths(
        configDir: '${tempDir.path}/config/meerai',
        dataDir: '${tempDir.path}/data/meerai',
      );
      controller = DaemonController(
        paths: paths,
        apiClient: FakeDaemonApiClient(),
        secretStore: FakeSecretStore(),
        lockReader: FakeWebLockReader(),
        processStarter: FakeProcessStarter(),
        binaryResolver: () async => '/usr/local/bin/meerai',
      );
      await controller.initialize();

      final cloudflaredPlugin = CloudflaredPlugin(
        paths: paths,
        processStarter: FakeProcessStarter(),
        tokenStore: _TestTokenStore(),
        binaryLocator: ({String? configuredPath}) async => null,
      );
      pluginManager = DesktopPluginManager(
        daemon: controller,
        configRepository: DesktopConfigRepository(paths.desktopConfigPath),
        plugins: [cloudflaredPlugin],
      );
      await pluginManager.initialize();
    });

    final requestedTab = ValueNotifier<int>(0);
    addTearDown(() async {
      requestedTab.dispose();
      await tester.runAsync(() async {
        pluginManager.dispose();
        controller.dispose();
        if (await tempDir.exists()) {
          await tempDir.delete(recursive: true);
        }
      });
    });

    await tester.pumpWidget(
      MeeraiDesktopApp(
        controller: controller,
        requestedTabIndex: requestedTab,
        pluginManager: pluginManager,
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('theme-mode-light')));
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 150)),
    );
    await tester.pumpAndSettle();
    expect(pluginManager.themeMode, DesktopThemeMode.light);
    expect(
      Theme.of(tester.element(find.text('Meerai Server'))).brightness,
      Brightness.light,
    );

    await tester.tap(find.byKey(const Key('theme-mode-dark')));
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 150)),
    );
    await tester.pumpAndSettle();
    expect(pluginManager.themeMode, DesktopThemeMode.dark);
    expect(
      Theme.of(tester.element(find.text('Meerai Server'))).brightness,
      Brightness.dark,
    );
  });
}
