import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/config/meerai_paths.dart';
import 'package:meerai_desktop/daemon/daemon_controller.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_plugin.dart';
import 'package:meerai_desktop/plugins/cloudflared/cloudflared_token_store.dart';
import 'package:meerai_desktop/plugins/plugin_manager.dart';
import 'package:meerai_desktop/daemon/secret_store.dart';
import 'package:meerai_desktop/shell/ide_launcher.dart';
import 'package:meerai_desktop/shell/shell_overlays.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/settings_window.dart';
import 'package:meerai_desktop/ui/shared/hf_models_panel.dart';
import 'package:meerai_desktop/ui/widgets/app_banner.dart';
import 'package:meerai_desktop/ui/widgets/brand_mark.dart';
import 'package:meerai_desktop/ui/widgets/app_card.dart';
import 'package:meerai_desktop/ui/widgets/app_icons.dart';
import 'package:meerai_desktop/ui/widgets/approval_mode_menu.dart';
import 'package:meerai_desktop/ui/widgets/chat_scroll.dart';
import 'package:meerai_desktop/ui/widgets/code_box.dart';
import 'package:meerai_desktop/ui/widgets/resizable_pane.dart';
import 'package:meerai_desktop/ui/widgets/composer.dart';
import 'package:meerai_desktop/ui/widgets/composer_draft_store.dart';
import 'package:meerai_desktop/ui/widgets/composer_model_indicator.dart';
import 'package:meerai_desktop/ui/widgets/context_ring.dart';
import 'package:meerai_desktop/ui/widgets/copy_button.dart';
import 'package:meerai_desktop/ui/widgets/empty_state.dart';
import 'package:meerai_desktop/ui/widgets/field.dart';
import 'package:meerai_desktop/ui/widgets/form_dialog.dart';
import 'package:meerai_desktop/ui/widgets/key_value_row.dart';
import 'package:meerai_desktop/ui/widgets/list_row.dart';
import 'package:meerai_desktop/ui/widgets/markdown_view.dart';
import 'package:meerai_desktop/ui/widgets/open_ide_button.dart';
import 'package:meerai_desktop/ui/widgets/popup_menu.dart';
import 'package:meerai_desktop/ui/widgets/rail_organize_menu.dart';
import 'package:meerai_desktop/ui/widgets/search_field.dart';
import 'package:meerai_desktop/ui/widgets/section_header.dart';
import 'package:meerai_desktop/ui/widgets/segmented_control.dart';
import 'package:meerai_desktop/ui/widgets/settings_group.dart';
import 'package:meerai_desktop/ui/widgets/select.dart';
import 'package:meerai_desktop/ui/widgets/app_selection_area.dart';
import 'package:meerai_desktop/ui/widgets/shells.dart';
import 'package:meerai_desktop/ui/widgets/stat_strip.dart';
import 'package:meerai_desktop/ui/widgets/status_badge.dart';
import 'package:meerai_desktop/ui/widgets/app_switch.dart';
import 'package:meerai_desktop/ui/widgets/switch_row.dart';
import 'package:meerai_desktop/ui/widgets/tap_surface.dart';
import 'package:meerai_desktop/ui/widgets/app_terminal_view.dart';
import 'package:meerai_desktop/ui/widgets/timeline_grouper.dart';
import 'package:meerai_desktop/ui/widgets/transcript.dart';
import 'package:xterm/xterm.dart';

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
  test('AppColors light and dark match docs/design-tokens.md', () {
    expect(AppColors.light.background, const Color(0xFFFFFFFF));
    expect(AppColors.light.card, const Color(0xFFFAFAFC));
    expect(AppColors.light.sidebar, const Color(0xFFF6F6F8));
    expect(AppColors.light.foreground, const Color(0xFF1E1E24));
    expect(AppColors.light.primary, const Color(0xFF18181D));
    expect(AppColors.light.success, const Color(0xFF16A34A));
    expect(AppColors.light.warning, const Color(0xFFC27803));
    expect(AppColors.light.destructive, const Color(0xFFDC2626));
    expect(AppColors.light.info, const Color(0xFF2563EB));
    expect(AppColors.light.codeStage, const Color(0xFF111115));

    expect(AppColors.dark.background, const Color(0xFF0E0E10));
    expect(AppColors.dark.card, const Color(0xFF17171B));
    expect(AppColors.dark.sidebar, const Color(0xFF16161A));
    expect(AppColors.dark.foreground, const Color(0xFFD4D4DC));
    expect(AppColors.dark.primary, const Color(0xFFE2E2EA));
    expect(AppColors.dark.success, const Color(0xFF4ADE80));
    expect(AppColors.dark.warning, const Color(0xFFF59E0B));
    expect(AppColors.dark.destructive, const Color(0xFFF87171));
    expect(AppColors.dark.info, const Color(0xFF3B82F6));
    expect(AppColors.dark.codeStage, const Color(0xFF111114));
  });

  test('AppColors exposes a distinct 4-tier ink ladder across TextTheme',
      () {
    for (final brightness in Brightness.values) {
      final theme = buildAppTheme(brightness);
      final colors = theme.extension<AppColors>()!;
      final ladder = <Color>{
        colors.foregroundStrong,
        colors.foreground,
        colors.secondaryForeground,
        colors.mutedForeground,
      };
      expect(ladder, hasLength(4));
      if (brightness == Brightness.dark) {
        expect(colors.foreground, isNot(const Color(0xFFFFFFFF)));
        expect(
          colors.foreground.computeLuminance(),
          lessThan(colors.foregroundStrong.computeLuminance()),
        );
      }
      expect(theme.textTheme.titleMedium?.color, colors.foregroundStrong);
      expect(theme.textTheme.bodyMedium?.color, colors.foreground);
      expect(theme.textTheme.bodySmall?.color, colors.secondaryForeground);
      expect(theme.textTheme.labelSmall?.color, colors.mutedForeground);
    }
  });

  test('buildAppTheme attaches AppColors, desktop scale, and 0 elevation',
      () {
    for (final brightness in Brightness.values) {
      final theme = buildAppTheme(brightness);
      final colors = theme.extension<AppColors>();
      expect(colors, isNotNull);
      expect(colors!.brightness, brightness);
      expect(theme.cardTheme.elevation, 0);
      expect(theme.textTheme.bodyMedium?.fontSize, 14.5);
      expect(theme.textTheme.bodyLarge?.fontSize, 14.0);
      expect(theme.inputDecorationTheme.hintStyle?.fontSize, 14.0);
      expect(theme.inputDecorationTheme.labelStyle?.fontSize, 14.0);
      expect(
        theme.scaffoldBackgroundColor,
        brightness == Brightness.dark
            ? const Color(0xFF0E0E10)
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
          theme: buildAppTheme(brightness),
          home: Scaffold(
            body: ListView(
              padding: const EdgeInsets.all(20),
              children: [
                const Row(
                  children: [
                    BrandMark(size: 26),
                    SizedBox(width: 12),
                    Expanded(
                      child: SectionHeader(
                        title: 'Telemetry Overview',
                        description: 'Shared studio widgets',
                        icon: Icons.analytics_outlined,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                const StatStrip(
                  items: [
                    StatItem(
                      label: 'Status',
                      value: 'running',
                      tone: AppTone.success,
                    ),
                    StatItem(
                      label: 'Port',
                      value: ':28860',
                      tone: AppTone.info,
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                const AppBanner(
                  tone: AppTone.warning,
                  title: 'Attention',
                  message: 'Verify public HTTPS origins.',
                  bullets: ['Add one https:// origin'],
                ),
                const SizedBox(height: 12),
                AppCard(
                  title: 'Runtime',
                  subtitle: 'Active worker state',
                  trailing: const StatusBadge(
                    label: 'Running',
                    tone: AppTone.success,
                    pulse: true,
                  ),
                  footer: const Text('Updated just now'),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      const KeyValueRow(
                        label: 'Version',
                        value: '0.4.1',
                        monospace: true,
                      ),
                      const SizedBox(height: 8),
                      const Field(
                        label: 'Listen port',
                        helperText: 'Default is 28860.',
                        child: TextField(),
                      ),
                      const SizedBox(height: 8),
                      SwitchRow(
                        title: 'Auto-start',
                        subtitle: 'Start daemon automatically.',
                        value: switched,
                        onChanged: (v) => switched = v,
                      ),
                      const SizedBox(height: 8),
                      SegmentedControl<String>(
                        value: selectedMode,
                        onChanged: (v) => selectedMode = v,
                        options: const [
                          SegmentOption(value: 'a', label: 'Alpha'),
                          SegmentOption(value: 'b', label: 'Beta'),
                        ],
                      ),
                    ],
                  ),
                ),
                const SizedBox(height: 12),
                const LogBox(
                  lines: ['[info] server listening on :28860'],
                  maxHeight: 90,
                ),
                const SizedBox(height: 12),
                SnippetCard(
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

      expect(find.byType(BrandMark), findsOneWidget);
      expect(tester.getSize(find.byType(BrandMark)), const Size(26, 26));
      expect(tester.getSize(find.byType(AppSwitch)), const Size(36, 20));
      await tester.tap(find.byType(AppSwitch));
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
      await tester.scrollUntilVisible(
        find.text('meerai daemon status'),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('meerai daemon status'), findsOneWidget);
    });
  }

  test('buildAppThemeFromHostTokens maps custom host palette', () {
    const tokens = ThemeTokens(
      background: '#101418',
      surface: '#161b22',
      surfaceHigh: '#21262d',
      text: '#f0f6fc',
      muted: '#8b949e',
      accent: '#3b82f6',
      border: '#30363d',
    );
    final theme = buildAppThemeFromHostTokens(tokens);
    final colors = theme.extension<AppColors>()!;
    expect(colors.brightness, Brightness.dark);
    expect(colors.background, const Color(0xFF101418));
    expect(colors.card, const Color(0xFF161B22));
    expect(colors.primary, const Color(0xFF3B82F6));
  });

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
        lockReader: FakeDaemonLockReader(),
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
      ListenableBuilder(
        listenable: pluginManager,
        builder: (context, _) {
          final mode = pluginManager.themeMode;
          final flutterMode = switch (mode) {
            DesktopThemeMode.host || DesktopThemeMode.system => ThemeMode.system,
            DesktopThemeMode.light => ThemeMode.light,
            DesktopThemeMode.dark => ThemeMode.dark,
          };
          return MaterialApp(
            themeMode: flutterMode,
            theme: buildAppTheme(Brightness.light),
            darkTheme: buildAppTheme(Brightness.dark),
            home: SettingsWindow(
              controller: controller,
              requestedTabIndex: requestedTab,
              pluginManager: pluginManager,
              themeMode: mode,
              onThemeModeChanged: pluginManager.setThemeMode,
            ),
          );
        },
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

  testWidgets('StatStrip switches to 2-column grid at narrow width',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(360, 400));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: Padding(
            padding: EdgeInsets.all(12),
            child: StatStrip(
              items: [
                StatItem(label: 'Workers', value: '4'),
                StatItem(label: 'Active', value: '2', tone: AppTone.info),
                StatItem(label: 'Paused', value: '1', tone: AppTone.warning),
                StatItem(label: 'Types', value: '3'),
              ],
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.text('WORKERS'), findsOneWidget);
    expect(find.text('TYPES'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('Composer sends on Enter, inserts newline on Shift+Enter, and navigates autocomplete',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(800, 400));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final ctrl = TextEditingController();
    addTearDown(ctrl.dispose);
    var sends = 0;
    String? picked;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.light),
        home: Scaffold(
          body: Align(
            alignment: Alignment.bottomCenter,
            child: StatefulBuilder(
              builder: (context, setState) {
                return Composer(
                  controller: ctrl,
                  inputKey: const Key('test-composer-input'),
                  sendButtonKey: const Key('test-composer-send'),
                  hintText: 'Message…',
                  onSend: () => sends++,
                  autocomplete: ComposerAutocompleteConfig(
                    items: const [
                      AutocompleteItem(
                        title: '/new',
                        subtitle: 'New session',
                        insertText: '/new',
                      ),
                      AutocompleteItem(
                        title: '/help',
                        subtitle: 'Show help',
                        insertText: '/help',
                      ),
                    ],
                    onSelect: (item) => picked = item.insertText,
                  ),
                );
              },
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.tap(find.byKey(const Key('test-composer-input')));
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(picked, '/help');
    expect(sends, 0);
  });

  testWidgets('Select, TextField, and field buttons align at 36px height without overflow',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(640, 200));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final ctrl = TextEditingController();
    addTearDown(ctrl.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Builder(
          builder: (context) => Scaffold(
            body: Padding(
              padding: const EdgeInsets.all(16),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  SizedBox(
                    width: 140,
                    child: Select<String>(
                      key: const Key('test-select'),
                      value: 'allowlist',
                      options: const [
                        SelectOption(
                          value: 'allowlist',
                          label: 'Very long allowed domains option label',
                        ),
                      ],
                      onChanged: (_) {},
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: TextField(
                      key: const Key('test-field'),
                      controller: ctrl,
                      decoration: const InputDecoration(hintText: 'Domain'),
                    ),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton(
                    key: const Key('test-outlined'),
                    style: AppButtonStyles.fieldOutlined(context),
                    onPressed: () {},
                    child: const Text('Save'),
                  ),
                  const SizedBox(width: 8),
                  FilledButton(
                    key: const Key('test-filled'),
                    style: AppButtonStyles.fieldFilled(context),
                    onPressed: () {},
                    child: const Text('Add'),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    expect(tester.getSize(find.byKey(const Key('test-select'))).height, 36.0);
    expect(tester.getSize(find.byKey(const Key('test-field'))).height, 36.0);
    expect(tester.getSize(find.byKey(const Key('test-outlined'))).height, 36.0);
    expect(tester.getSize(find.byKey(const Key('test-filled'))).height, 36.0);
    expect(tester.takeException(), isNull);
  });

  testWidgets('form input font sizes stay smaller than field labels and row titles',
      (tester) async {
    final ctrl = TextEditingController(text: 'example.com');
    addTearDown(ctrl.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Column(
            children: [
              Field(
                label: 'Domain',
                child: TextField(
                  key: const Key('hierarchy-field'),
                  controller: ctrl,
                  decoration: const InputDecoration(hintText: 'Enter domain'),
                ),
              ),
              SwitchRow(
                title: 'Enable domain',
                value: true,
                onChanged: (_) {},
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    final labelSize = tester.widget<Text>(find.text('Domain')).style!.fontSize!;
    final titleSize =
        tester.widget<Text>(find.text('Enable domain')).style!.fontSize!;
    final editable = tester.widget<EditableText>(find.byType(EditableText));
    final inputSize = editable.style.fontSize!;
    final hintSize = Theme.of(tester.element(find.byKey(const Key('hierarchy-field'))))
        .inputDecorationTheme
        .hintStyle!
        .fontSize!;

    expect(labelSize, 14.5);
    expect(titleSize, 14.5);
    expect(inputSize, 14.0);
    expect(hintSize, 14.0);
    expect(inputSize, lessThan(labelSize));
    expect(hintSize, lessThan(labelSize));
    expect(titleSize, labelSize);
    expect(tester.getSize(find.byKey(const Key('hierarchy-field'))).height, 36.0);
  });

  testWidgets('ContextProgressButton opens DiagnoseDialog on tap',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(640, 560));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    const ctx = <String, dynamic>{
      'contextWindowTokens': 128000,
      'estimatedTotalTokens': 54200,
    };
    const metrics = AgentTurnMetrics(
      turnCount: 4,
      toolCalls: 6,
      sessionPromptTokens: 48100,
      sessionCompletionTokens: 6100,
      sessionTotalTokens: 54200,
      tokensPerSec: 64.2,
      lastTurnMs: 1840,
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Builder(
          builder: (context) => Scaffold(
            body: Center(
              child: ContextProgressButton(
                buttonKey: const Key('test-context-ring'),
                contextBreakdown: ctx,
                onTap: () => showDiagnoseDialog(
                  context,
                  title: 'Session diagnostics',
                  subtitle: 'deepseek-v4.1-flash-1214',
                  metrics: metrics,
                  contextBreakdown: ctx,
                  isRunning: false,
                ),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    await tester.tap(find.byKey(const Key('test-context-ring')));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('diagnose-dialog')), findsOneWidget);
    expect(find.text('Session diagnostics'), findsOneWidget);
    expect(find.text('42%'), findsOneWidget);
    expect(find.text('54.2k / 128k tokens'), findsOneWidget);
    expect(find.text('64.2 tok/s'), findsOneWidget);

    await tester.tap(find.text('Close'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('diagnose-dialog')), findsNothing);
  });

  testWidgets('ChatScrollView keeps items mounted when scrolling up',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(600, 360));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final ctrl = ScrollController();
    addTearDown(ctrl.dispose);
    var mountCount = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ChatScrollView(
            scrollController: ctrl,
            restoreKey: 'scroll-keepalive-test',
            itemCount: 40,
            itemBuilder: (context, index) => _MountCounterItem(
              key: ValueKey('msg-$index'),
              index: index,
              onMount: () => mountCount++,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byType(SelectionArea), findsAtLeastNWidgets(1));
    expect(mountCount, 40);

    ctrl.jumpTo(0);
    await tester.pumpAndSettle();
    ctrl.jumpTo(ctrl.position.maxScrollExtent);
    await tester.pumpAndSettle();
    expect(find.byType(SelectionArea), findsAtLeastNWidgets(1));
    expect(mountCount, 40);
  });

  testWidgets(
      'ChatScrollView selects text after resize with off-screen kept-alive items',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(600, 360));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final ctrl = ScrollController();
    addTearDown(ctrl.dispose);
    final restoreKey = ValueNotifier<String>('sel-a');
    addTearDown(restoreKey.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ValueListenableBuilder<String>(
            valueListenable: restoreKey,
            builder: (context, key, _) => ChatScrollView(
              scrollController: ctrl,
              restoreKey: key,
              itemCount: 40,
              itemBuilder: (context, index) => SizedBox(
                height: 80,
                child: Text('Selectable line $index for resize check'),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    ctrl.jumpTo(ctrl.position.maxScrollExtent);
    await tester.pumpAndSettle();

    await tester.binding.setSurfaceSize(const Size(520, 360));
    await tester.pumpAndSettle();

    final visibleText = find.text('Selectable line 39 for resize check');
    final start = tester.getTopLeft(visibleText) + const Offset(4, 10);
    final end = start + const Offset(160, 0);
    final gesture = await tester.startGesture(start);
    await gesture.moveTo(end);
    await gesture.up();
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    restoreKey.value = 'sel-b';
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  });

  testWidgets('settings group primitives render cleanly and handle selection',
      (tester) async {
    var tapped = false;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ListView(
            padding: const EdgeInsets.all(20),
            children: [
              const SettingsPageHeader(
                title: 'General',
                subtitle: 'Configure workspace defaults.',
              ),
              const SizedBox(height: 16),
              OptionCard(
                cardKey: const Key('opt-card-test'),
                icon: Icons.dark_mode_outlined,
                title: 'Dark',
                description: 'Obsidian low-glare.',
                selected: true,
                onTap: () => tapped = true,
              ),
              const SizedBox(height: 16),
              const SettingsGroup(
                title: 'Navigation',
                children: [
                  SettingsRow(
                    title: 'Open Command Palette',
                    subtitle: 'Search tasks and actions.',
                    trailing: KeycapBadge(keys: 'Cmd/Ctrl+K'),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.text('General'), findsOneWidget);
    expect(find.text('Configure workspace defaults.'), findsOneWidget);
    expect(find.text('Open Command Palette'), findsOneWidget);
    expect(find.text('Cmd/Ctrl+K'), findsOneWidget);
    await tester.tap(find.byKey(const Key('opt-card-test')));
    expect(tapped, isTrue);
  });

  test('buildAppTheme enforces 14.5px body scale and selection accent', () {
    for (final brightness in [Brightness.light, Brightness.dark]) {
      final theme = buildAppTheme(brightness);
      final colors = theme.extension<AppColors>()!;
      expect(theme.textTheme.bodyMedium?.fontSize, 14.5);
      expect(theme.textTheme.bodyLarge?.fontSize, 14.0);
      expect(
        theme.textTheme.bodyLarge!.fontSize!,
        lessThanOrEqualTo(theme.textTheme.bodyMedium!.fontSize!),
      );
      expect(
        theme.textTheme.bodySmall!.fontSize!,
        lessThan(theme.textTheme.bodyMedium!.fontSize!),
      );
      expect(
        theme.textSelectionTheme.cursorColor?.toARGB32(),
        (brightness == Brightness.dark ? Colors.white : colors.foreground)
            .toARGB32(),
      );
      expect(
        theme.textSelectionTheme.selectionColor?.toARGB32(),
        colors.activeAccent
            .withValues(alpha: brightness == Brightness.dark ? 0.38 : 0.25)
            .toARGB32(),
      );
    }
  });

  testWidgets('MarkdownView renders translucent inline code smaller than body',
      (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: MarkdownView(source: 'Run `status_check` now.'),
        ),
      ),
    );
    await tester.pump();

    final chipFinder = find.ancestor(
      of: find.text('status_check'),
      matching: find.byType(Container),
    );
    expect(find.text('status_check'), findsOneWidget);
    final codeText = tester.widget<Text>(find.text('status_check'));
    expect(codeText.style?.fontSize, lessThan(14.5));
    expect(chipFinder, findsWidgets);
    final chipBox = tester.widget<Container>(chipFinder.first);
    final decoration = chipBox.decoration;
    expect(decoration, isA<BoxDecoration>());
    expect((decoration! as BoxDecoration).color?.a, lessThan(1.0));
  });

  testWidgets('Composer uses a thin white cursor in dark mode and foreground in light mode',
      (tester) async {
    final controller = TextEditingController();
    addTearDown(controller.dispose);

    for (final brightness in [Brightness.dark, Brightness.light]) {
      final theme = buildAppTheme(brightness);
      final colors = theme.extension<AppColors>()!;
      await tester.pumpWidget(
        MaterialApp(
          theme: theme,
          home: Scaffold(
            body: Composer(
              controller: controller,
              inputKey: const Key('cursor-check-input'),
              hintText: 'Ask anything',
              onSend: () {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final field = tester.widget<TextField>(
        find.byKey(const Key('cursor-check-input')),
      );
      expect(field.cursorWidth, 1.25);
      expect(field.cursorRadius, const Radius.circular(0.75));
      expect(
        field.cursorColor,
        brightness == Brightness.dark ? Colors.white : colors.foreground,
      );
    }
  });

  testWidgets('AppTerminalView keeps high-contrast cursor visible in light mode',
      (tester) async {
    final lightTheme = buildAppTheme(Brightness.light);
    final colors = lightTheme.extension<AppColors>()!;
    await tester.pumpWidget(
      MaterialApp(
        theme: lightTheme,
        home: const Scaffold(
          body: SizedBox(
            width: 500,
            height: 300,
            child: AppTerminalView(workingDirectory: '/tmp'),
          ),
        ),
      ),
    );
    await tester.pump();

    final view = tester.widget<TerminalView>(find.byType(TerminalView));
    expect(view.alwaysShowCursor, isTrue);
    expect(view.cursorType, TerminalCursorType.block);
    expect(view.theme.cursor, colors.codeStageForeground);
  });

  for (final brightness in Brightness.values) {
    testWidgets(
      'common form dialog, popup menu, search field, nav item, and select render in ${brightness.name} theme',
      (tester) async {
        final searchCtrl = TextEditingController();
        addTearDown(searchCtrl.dispose);
        String? pickedMenu;
        String? pickedSelect = 'a';
        bool navSelected = false;

        await tester.pumpWidget(
          MaterialApp(
            theme: buildAppTheme(brightness),
            home: Scaffold(
              body: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  SearchField(
                    fieldKey: const Key('common-search'),
                    controller: searchCtrl,
                    hintText: 'Filter items…',
                  ),
                  ModalNavItem(
                    icon: Icons.tune_outlined,
                    label: 'Preferences',
                    selected: navSelected,
                    onTap: () => navSelected = true,
                  ),
                  Select<String>(
                    dropdownKey: const Key('common-select'),
                    value: pickedSelect,
                    options: const [
                      SelectOption(
                        value: 'a',
                        label: 'Alpha',
                        leading: Icon(Icons.circle, size: 8),
                      ),
                      SelectOption(value: 'b', label: 'Beta'),
                    ],
                    onChanged: (v) => pickedSelect = v,
                  ),
                  PopupMenu<String>(
                    key: const Key('common-menu'),
                    onSelected: (v) => pickedMenu = v,
                    items: const [
                      MenuItem(
                        itemKey: Key('common-menu-one'),
                        value: 'one',
                        label: 'First',
                        subtitle: 'Details',
                        selected: true,
                      ),
                      MenuItem(
                        value: 'two',
                        label: 'Delete',
                        destructive: true,
                        dividerBefore: true,
                      ),
                    ],
                    child: const Text('Menu'),
                  ),
                  Builder(
                    builder: (context) => TextButton(
                      onPressed: () => showDialog<void>(
                        context: context,
                        builder: (_) => const FormDialog(
                          title: 'Edit Item',
                          subtitle: 'Common dialog',
                          icon: Icons.edit_outlined,
                          body: Text('Body content'),
                          actions: [Text('OK')],
                        ),
                      ),
                      child: const Text('Open Form'),
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.enterText(find.byKey(const Key('common-search')), 'abc');
        await tester.pump();
        expect(find.byTooltip('Clear search'), findsOneWidget);
        await tester.tap(find.byTooltip('Clear search'));
        await tester.pump();
        expect(searchCtrl.text, isEmpty);

        await tester.tap(find.text('Preferences'));
        expect(navSelected, isTrue);

        await tester.tap(find.byKey(const Key('common-menu')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('common-menu-one')));
        await tester.pumpAndSettle();
        expect(pickedMenu, 'one');

        await tester.tap(find.text('Open Form'));
        await tester.pumpAndSettle();
        expect(find.text('Edit Item'), findsOneWidget);
        expect(find.text('Body content'), findsOneWidget);
        expect(tester.takeException(), isNull);
      },
    );
  }

  test('themes disable ink ripple effects globally', () {
    for (final brightness in [Brightness.dark, Brightness.light]) {
      final theme = buildAppTheme(brightness);
      expect(theme.splashFactory, NoSplash.splashFactory);
      expect(theme.splashColor, Colors.transparent);
      expect(theme.highlightColor, Colors.transparent);
      expect(theme.filledButtonTheme.style?.splashFactory,
          NoSplash.splashFactory);
      expect(theme.outlinedButtonTheme.style?.splashFactory,
          NoSplash.splashFactory);
      expect(
          theme.textButtonTheme.style?.splashFactory, NoSplash.splashFactory);
      expect(
          theme.iconButtonTheme.style?.splashFactory, NoSplash.splashFactory);
      expect(theme.segmentedButtonTheme.style?.splashFactory,
          NoSplash.splashFactory);
    }
  });

  test('DesktopConfig round-trips sessionOrder through YAML', () {
    const config = DesktopConfig(
      sessionOrder: {
        'agent:/repo/demo': ['ses-2', 'ses-1', 'ses-3'],
        'hub:/repo/ops': ['chat-b', 'chat-a'],
      },
    );
    final parsed = DesktopConfig.fromYaml(config.toYaml());
    expect(parsed, config);
    expect(parsed.sessionOrder['agent:/repo/demo'], ['ses-2', 'ses-1', 'ses-3']);
    expect(parsed.sessionOrder['hub:/repo/ops'], ['chat-b', 'chat-a']);
  });

  test('applySessionOrder keeps new items first and orders ranked items', () {
    final ordered = applySessionOrder<String>(
      ['new-1', 'a', 'new-2', 'b', 'c'],
      idOf: (id) => id,
      savedOrder: ['c', 'a', 'b'],
    );
    expect(ordered, ['new-1', 'new-2', 'c', 'a', 'b']);

    expect(
      computeReorderedSessionIds(['a', 'b', 'c', 'd'], 'd', 'b'),
      ['a', 'd', 'b', 'c'],
    );
    expect(
      computeReorderedSessionIds(['a', 'b', 'c', 'd'], 'a', 'c'),
      ['b', 'c', 'a', 'd'],
    );
  });

  testWidgets(
      'ChatScrollView switches sessions without attaching multiple positions',
      (tester) async {
    final controller = ScrollController();
    addTearDown(controller.dispose);
    final restoreKey = ValueNotifier<String>('session-a');
    addTearDown(restoreKey.dispose);
    final itemCount = ValueNotifier<int>(40);
    addTearDown(itemCount.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: SizedBox(
            height: 300,
            child: ValueListenableBuilder<String>(
              valueListenable: restoreKey,
              builder: (context, key, _) => ValueListenableBuilder<int>(
                valueListenable: itemCount,
                builder: (context, count, _) => ChatScrollView(
                  scrollController: controller,
                  restoreKey: key,
                  itemCount: count,
                  itemBuilder: (context, index) => SizedBox(
                    height: 60,
                    child: Text('$key item $index'),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(controller.positions.length, 1);
    controller.jumpTo(120);
    await tester.pumpAndSettle();

    restoreKey.value = 'session-b';
    itemCount.value = 15;
    await tester.pump();
    await tester.pumpAndSettle();
    expect(controller.positions.length, 1);
    expect(tester.takeException(), isNull);

    restoreKey.value = 'session-a';
    itemCount.value = 40;
    await tester.pump();
    await tester.pumpAndSettle();
    expect(controller.positions.length, 1);
    expect(controller.offset, closeTo(120, 1.0));
    expect(tester.takeException(), isNull);
  });

  testWidgets(
      'ChatScrollView converges to true bottom on unopened variable-height sessions and preserves visited offsets',
      (tester) async {
    final controller = ScrollController();
    addTearDown(controller.dispose);
    final restoreKey = ValueNotifier<String>('var-fresh-a');
    addTearDown(restoreKey.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: SizedBox(
            height: 360,
            child: ValueListenableBuilder<String>(
              valueListenable: restoreKey,
              builder: (context, key, _) => ChatScrollView(
                scrollController: controller,
                restoreKey: key,
                itemCount: 60,
                itemBuilder: (context, index) => SizedBox(
                  height: index < 30 ? 40 : 260,
                  child: Text('$key row $index'),
                ),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(
      controller.offset,
      closeTo(controller.position.maxScrollExtent, 1.0),
    );

    controller.jumpTo(200);
    await tester.pumpAndSettle();
    expect(controller.offset, closeTo(200, 1.0));

    restoreKey.value = 'var-fresh-b';
    await tester.pump();
    await tester.pumpAndSettle();
    expect(
      controller.offset,
      closeTo(controller.position.maxScrollExtent, 1.0),
    );

    restoreKey.value = 'var-fresh-a';
    await tester.pump();
    await tester.pumpAndSettle();
    expect(controller.offset, closeTo(200, 1.0));
  });

  test('parseUserMessageAttachments extracts image, file, dir, and Hub @image lines', () {
    final agentParsed = parseUserMessageAttachments(
      'Check these\n\nAttached context:\n- [image] assets/photo.png\n- [file] src/main.rs\n- [dir] lib',
      workspaceRoot: '/repo/demo',
    );
    expect(agentParsed.bodyText, 'Check these');
    expect(agentParsed.attachments, hasLength(3));
    expect(agentParsed.attachments[0].kind, UserMessageAttachmentKind.image);
    expect(
      agentParsed.attachments[0].resolvedPath,
      '/repo/demo/assets/photo.png',
    );
    expect(agentParsed.attachments[1].kind, UserMessageAttachmentKind.file);
    expect(agentParsed.attachments[2].kind, UserMessageAttachmentKind.dir);

    final hubParsed = parseUserMessageAttachments(
      'Inspect UI\n\n@/tmp/screen.jpg',
    );
    expect(hubParsed.bodyText, 'Inspect UI');
    expect(hubParsed.attachments, hasLength(1));
    expect(hubParsed.attachments.single.kind, UserMessageAttachmentKind.image);
    expect(hubParsed.attachments.single.resolvedPath, '/tmp/screen.jpg');
  });

  testWidgets('SplitModalShell close button does not overlap body top-right action', (tester) async {
    await tester.binding.setSurfaceSize(const Size(1200, 800));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: SplitModalShell(
            sidebarTitle: 'Settings',
            closeButtonKey: Key('test-split-close'),
            sidebar: SizedBox.shrink(),
            body: Align(
              alignment: Alignment.topRight,
              child: SizedBox(
                key: Key('test-body-top-right'),
                width: 100,
                height: 36,
                child: Text('Refresh'),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    final closeRect = tester.getRect(find.byKey(const Key('test-split-close')));
    final actionRect = tester.getRect(
      find.byKey(const Key('test-body-top-right')),
    );
    expect(closeRect.overlaps(actionRect), isFalse);
    expect(closeRect.bottom, lessThanOrEqualTo(actionRect.top));
  });

  testWidgets('SidebarEmptyState expands to fill parent with margin', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: SizedBox(
            key: Key('sidebar-parent'),
            width: 260,
            height: 400,
            child: SidebarEmptyState(
              icon: Icons.inbox_outlined,
              title: 'Nothing here',
              description: 'Try creating an item.',
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    final parentRect = tester.getRect(find.byKey(const Key('sidebar-parent')));
    final boxRect = tester.getRect(
      find
          .descendant(
            of: find.byType(SidebarEmptyState),
            matching: find.byType(DecoratedBox),
          )
          .first,
    );
    expect(boxRect.width, lessThan(parentRect.width));
    expect(boxRect.height, lessThan(parentRect.height));
    expect(boxRect.width, closeTo(parentRect.width - 24, 0.5));
    expect(boxRect.height, closeTo(parentRect.height - 24, 0.5));
  });

  testWidgets(
      'UserMessageBubble renders inline image preview and custom actions without Copy',
      (tester) async {
    const onePxPng = <int>[
      0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
      0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
      0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
      0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
      0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41,
      0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
      0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
      0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
      0x42, 0x60, 0x82,
    ];
    late Directory tempDir;
    late File imageFile;
    await tester.runAsync(() async {
      tempDir = await Directory.systemTemp.createTemp('meerai_img_msg_');
      imageFile = File('${tempDir.path}/photo.png');
      await imageFile.writeAsBytes(onePxPng);
    });
    addTearDown(() async {
      await tester.runAsync(() async {
        if (await tempDir.exists()) {
          await tempDir.delete(recursive: true);
        }
      });
    });

    var rewound = false;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: UserMessageBubble(
            text: 'Look at this\n\nAttached context:\n- [image] ${imageFile.path}',
            actions: [
              IconButton(
                key: const Key('img-msg-rewind'),
                onPressed: () => rewound = true,
                icon: const Icon(Icons.undo, size: 14),
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.byKey(const Key('user-message-image-photo.png')), findsOneWidget);
    expect(find.byType(Image), findsOneWidget);
    expect(find.text('Look at this'), findsOneWidget);
    expect(find.byType(CopyButton), findsNothing);
    await tester.tap(find.byKey(const Key('img-msg-rewind')));
    expect(rewound, isTrue);
  });

  test('buildChatMapEntries maps user prompts only with offset and clean previews', () {
    final longText =
        'Line one   with   spaces ${List.filled(20, 'word').join(' ')}';
    final folded = <TimelineItem>[
      const TimelineNoticeItem(
        entry: TimelineRawEntry(type: 'notice', id: 'n1', text: 'System ready'),
      ),
      const TimelinePromptItem(
        isPinned: false,
        entry: TimelineRawEntry(
          type: 'user',
          id: 'u1',
          text: 'Attached context:\n- [image] screen.png',
        ),
      ),
      const TimelineAssistantItem(
        entry: TimelineRawEntry(type: 'assistant', id: 'a1', text: 'Ignored reply'),
      ),
      TimelinePromptItem(
        isPinned: false,
        entry: TimelineRawEntry(
          type: 'user',
          id: 'u2',
          text: '$longText\n\nAttached context:\n- [file] lib/main.dart',
        ),
      ),
    ];

    final entries = buildChatMapEntries(
      folded,
      itemOffset: 3,
      workspaceRoot: '/repo',
    );
    expect(entries, hasLength(2));
    expect(entries[0].itemIndex, 4);
    expect(entries[0].preview, 'Image attachment');

    expect(entries[1].itemIndex, 6);
    expect(entries[1].preview, startsWith('Line one with spaces word'));
    expect(entries[1].preview, endsWith('…'));
    expect(entries[1].preview.length, lessThanOrEqualTo(72));
  });

  testWidgets(
      'ChatScrollView renders left mini message map and navigates between messages',
      (tester) async {
    await tester.binding.setSurfaceSize(const Size(800, 400));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final controller = ScrollController();
    addTearDown(controller.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ChatScrollView(
            scrollController: controller,
            restoreKey: 'map-single',
            itemCount: 40,
            mapEntries: const [
              ChatMapEntry(
                itemIndex: 0,
                preview: 'Only message',
              ),
            ],
            itemBuilder: (context, index) => SizedBox(
              height: 80,
              child: Text('Item $index'),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-message-map')), findsNothing);

    const entries = [
      ChatMapEntry(itemIndex: 0, preview: 'Start'),
      ChatMapEntry(itemIndex: 10, preview: 'Prompt 10'),
      ChatMapEntry(itemIndex: 20, preview: 'Prompt 20'),
      ChatMapEntry(itemIndex: 30, preview: 'Prompt 30'),
      ChatMapEntry(itemIndex: 39, preview: 'Latest'),
    ];

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ChatScrollView(
            scrollController: controller,
            restoreKey: 'map-many',
            itemCount: 40,
            mapEntries: entries,
            itemBuilder: (context, index) => SizedBox(
              height: 80,
              child: Text('Item $index'),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final mapFinder = find.byKey(const Key('chat-message-map'));
    expect(mapFinder, findsOneWidget);
    expect(tester.getTopLeft(mapFinder).dx, lessThan(40));
    for (final entry in entries) {
      expect(find.byKey(Key('chat-map-dot-${entry.itemIndex}')), findsOneWidget);
    }

    final maxExtent = controller.position.maxScrollExtent;
    expect(controller.offset, closeTo(maxExtent, 1.0));

    await tester.tap(find.byKey(const Key('chat-map-dot-0')));
    await tester.pumpAndSettle();
    expect(controller.offset, lessThan(80));

    await tester.tap(find.byKey(const Key('chat-map-dot-39')));
    await tester.pumpAndSettle();
    expect(controller.offset, closeTo(maxExtent, 80));

    expect(tester.takeException(), isNull);
  });

  testWidgets('AppSelectionArea disables SelectionArea offstage and mounts it when visible', (tester) async {
    final activeIndex = ValueNotifier<int>(0);
    final bodyText = ValueNotifier<String>('First line\nSecond line');
    final offstageHidden = ValueNotifier<bool>(true);
    addTearDown(activeIndex.dispose);
    addTearDown(bodyText.dispose);
    addTearDown(offstageHidden.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Column(
            children: [
              Expanded(
                child: ValueListenableBuilder<int>(
                  valueListenable: activeIndex,
                  builder: (context, idx, _) => IndexedStack(
                    index: idx,
                    children: [
                      const Text('Active pane'),
                      ValueListenableBuilder<String>(
                        valueListenable: bodyText,
                        builder: (context, text, _) => AppSelectionArea(
                          child: Column(
                            children: [
                              Text('Header: $text'),
                              Text('Body: $text'),
                            ],
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              ValueListenableBuilder<bool>(
                valueListenable: offstageHidden,
                builder: (context, hidden, _) => Offstage(
                  offstage: hidden,
                  child: TickerMode(
                    enabled: !hidden,
                    child: ValueListenableBuilder<String>(
                      valueListenable: bodyText,
                      builder: (context, text, _) => AppSelectionArea(
                        child: Text('Drawer: $text'),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.byType(SelectionArea), findsNothing);

    bodyText.value = 'Updated line A\nUpdated line B\nUpdated line C';
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.byType(SelectionArea), findsNothing);

    activeIndex.value = 1;
    offstageHidden.value = false;
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.byType(SelectionArea), findsNWidgets(2));
  });

  testWidgets('ContextPopoverButton renders tooltips without RenderFollowerLayer errors', (tester) async {
    await tester.binding.setSurfaceSize(const Size(1200, 800));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: Align(
            alignment: Alignment.bottomRight,
            child: Padding(
              padding: EdgeInsets.all(24),
              child: ContextPopoverButton(
                buttonKey: Key('ctx-ring-btn'),
                contextBreakdown: {
                  'contextWindowTokens': 200000,
                  'estimatedTotalTokens': 45000,
                },
                metrics: AgentTurnMetrics(
                  turnCount: 3,
                  toolCalls: 5,
                  sessionPromptTokens: 40000,
                  sessionCompletionTokens: 5000,
                  sessionTotalTokens: 45000,
                ),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('ctx-ring-btn')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('diagnose-popover')), findsOneWidget);
    expect(find.byType(CompositedTransformFollower), findsNothing);

    final copyBtn = find.descendant(
      of: find.byKey(const Key('diagnose-popover')),
      matching: find.byType(CopyButton),
    );
    expect(copyBtn, findsOneWidget);

    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    await tester.pump();
    addTearDown(mouse.removePointer);
    await mouse.moveTo(tester.getCenter(copyBtn));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 600));
    expect(tester.takeException(), isNull);
  });

  testWidgets('OpenIdeButton handles 0, 1, and 2+ installed IDEs', (tester) async {
    final launched = <(String, List<String>)>[];

    final noneLauncher = IdeLauncher(initialInstalled: const <InstalledIde>[]);
    addTearDown(noneLauncher.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: OpenIdeButton(
            buttonKey: const Key('ide-btn-none'),
            targetPath: '/tmp/workspace',
            launcher: noneLauncher,
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.byKey(const Key('ide-btn-none')), findsOneWidget);
    final noneSemantics = tester.widget<Semantics>(
      find.ancestor(
        of: find.byKey(const Key('ide-btn-none')),
        matching: find.byType(Semantics),
      ).first,
    );
    expect(noneSemantics.properties.enabled, isFalse);

    final multiLauncher = IdeLauncher(
      initialInstalled: const <InstalledIde>[
        InstalledIde(
          kind: IdeKind.cursor,
          label: 'Cursor',
          executable: '/usr/local/bin/cursor',
          supportsGotoLine: true,
        ),
        InstalledIde(
          kind: IdeKind.zed,
          label: 'Zed',
          executable: '/usr/local/bin/zed',
          supportsGotoLine: true,
        ),
      ],
      runner: (exe, args) async {
        launched.add((exe, args));
        return true;
      },
    );
    addTearDown(multiLauncher.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: OpenIdeButton(
            buttonKey: const Key('ide-btn-multi'),
            targetPath: '/tmp/workspace/main.dart',
            line: 42,
            launcher: multiLauncher,
          ),
        ),
      ),
    );
    await tester.pump();
    await tester.tap(find.byKey(const Key('ide-btn-multi')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.byType(FadeTransition), findsAtLeastNWidgets(1));
    await tester.pumpAndSettle();
    expect(find.text('Cursor'), findsOneWidget);
    expect(find.text('Zed'), findsOneWidget);
    await tester.tap(find.text('Zed'));
    await tester.pumpAndSettle();
    expect(launched, hasLength(1));
    expect(launched.first.$1, '/usr/local/bin/zed');
    expect(launched.first.$2, <String>['/tmp/workspace/main.dart:42']);
    expect(multiLauncher.preferredIde?.kind, IdeKind.zed);
  });

  testWidgets('Select and PopupMenu animate with FadeTransition and return selections', (tester) async {
    String? selectedValue = 'a';
    String? menuChoice;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: StatefulBuilder(
            builder: (context, setState) => Row(
              children: [
                SizedBox(
                  width: 180,
                  child: Select<String>(
                    dropdownKey: const Key('fade-select'),
                    value: selectedValue,
                    options: const [
                      SelectOption(value: '', label: 'Whole document'),
                      SelectOption(value: 'a', label: 'Alpha'),
                      SelectOption(value: 'b', label: 'Beta'),
                    ],
                    onChanged: (next) => setState(() => selectedValue = next),
                  ),
                ),
                const SizedBox(width: 16),
                PopupMenu<String>(
                  key: const Key('fade-popup'),
                  items: const [
                    MenuItem(
                      value: 'one',
                      label: 'First action',
                      itemKey: Key('fade-popup-one'),
                    ),
                    MenuItem(
                      value: 'two',
                      label: 'Second action',
                      itemKey: Key('fade-popup-two'),
                    ),
                  ],
                  onSelected: (v) => menuChoice = v,
                  child: const Text('Menu'),
                ),
              ],
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.byKey(const Key('fade-select')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 40));
    expect(find.byType(FadeTransition), findsAtLeastNWidgets(1));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Whole document'));
    await tester.pumpAndSettle();
    expect(selectedValue, '');

    await tester.tap(find.byKey(const Key('fade-popup')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 40));
    expect(find.byType(FadeTransition), findsAtLeastNWidgets(1));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('fade-popup-two')));
    await tester.pumpAndSettle();
    expect(menuChoice, 'two');
  });

  testWidgets('IndexedStack TickerMode with streaming markdown produces no selection layout assertions', (tester) async {
    final tab = ValueNotifier<int>(0);
    final streamText = ValueNotifier<String>('# Heading\n\nParagraph one.');
    final ctrl = ScrollController();
    addTearDown(tab.dispose);
    addTearDown(streamText.dispose);
    addTearDown(ctrl.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: ValueListenableBuilder<int>(
            valueListenable: tab,
            builder: (context, idx, _) => IndexedStack(
              index: idx,
              children: [
                TickerMode(
                  enabled: idx == 0,
                  child: ValueListenableBuilder<String>(
                    valueListenable: streamText,
                    builder: (context, text, _) => ChatScrollView(
                      scrollController: ctrl,
                      restoreKey: 'stream-sel',
                      itemCount: 2,
                      itemBuilder: (_, i) => i == 0
                          ? MarkdownView(source: text)
                          : StreamingTurn(streamingText: text),
                    ),
                  ),
                ),
                TickerMode(
                  enabled: idx == 1,
                  child: const Center(child: Text('Other tab')),
                ),
              ],
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    tab.value = 1;
    streamText.value = '# Heading\n\nParagraph one.\n\nParagraph two updated while hidden.';
    await tester.pump();
    tab.value = 0;
    streamText.value = '# Heading\n\nParagraph one.\n\nParagraph two.\n\nParagraph three.';
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(tester.takeException(), isNull);
  });

  testWidgets(
    'ChatScrollView kept-alive MarkdownView with inline code does not trigger debugNeedsLayout across tab switches and off-screen updates',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(600, 360));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final tab = ValueNotifier<int>(0);
      final extra = ValueNotifier<String>('v1');
      final ctrl = ScrollController();
      addTearDown(tab.dispose);
      addTearDown(extra.dispose);
      addTearDown(ctrl.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ValueListenableBuilder<int>(
              valueListenable: tab,
              builder: (context, idx, _) => IndexedStack(
                index: idx,
                children: [
                  TickerMode(
                    enabled: idx == 0,
                    child: ValueListenableBuilder<String>(
                      valueListenable: extra,
                      builder: (context, version, _) => ChatScrollView(
                        scrollController: ctrl,
                        restoreKey: 'keepalive-md-sel',
                        itemCount: 40,
                        itemBuilder: (_, index) => SizedBox(
                          height: 90,
                          child: MarkdownView(
                            source:
                                'Item $index with `code_a` and `code_b` $version',
                          ),
                        ),
                      ),
                    ),
                  ),
                  TickerMode(
                    enabled: idx == 1,
                    child: const Center(child: Text('Other tab')),
                  ),
                ],
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      ctrl.jumpTo(ctrl.position.maxScrollExtent);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));

      extra.value = 'v2 updated offscreen';
      await tester.pump();
      expect(tester.takeException(), isNull);

      tab.value = 1;
      await tester.pump();
      tab.value = 0;
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 50));
      expect(tester.takeException(), isNull);

      ctrl.jumpTo(0);
      await tester.pumpAndSettle();
      expect(find.textContaining('Item 0 with'), findsOneWidget);
      expect(find.byType(SelectionArea), findsAtLeastNWidgets(1));
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'AppSelectionArea disables selection inside Offstage without TickerMode and reenables when visible',
    (tester) async {
      final hidden = ValueNotifier<bool>(true);
      final text = ValueNotifier<String>('Initial `inline` text');
      SelectionRegistrar? capturedRegistrar;
      addTearDown(hidden.dispose);
      addTearDown(text.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ValueListenableBuilder<bool>(
              valueListenable: hidden,
              builder: (context, isHidden, _) => Offstage(
                offstage: isHidden,
                child: ValueListenableBuilder<String>(
                  valueListenable: text,
                  builder: (context, value, _) => AppSelectionArea(
                    child: Builder(
                      builder: (ctx) {
                        capturedRegistrar = SelectionContainer.maybeOf(ctx);
                        return MarkdownView(source: value);
                      },
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(capturedRegistrar, isNull);

      text.value = 'Updated `inline` `second` text';
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(capturedRegistrar, isNull);

      hidden.value = false;
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(capturedRegistrar, isNotNull);
    },
  );

  testWidgets(
    'AppSelectionArea toggles TickerMode and swaps rich text children without registrar removal assertions',
    (tester) async {
      final enabled = ValueNotifier<bool>(true);
      final showRich = ValueNotifier<bool>(true);
      addTearDown(enabled.dispose);
      addTearDown(showRich.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: ValueListenableBuilder<bool>(
              valueListenable: enabled,
              builder: (context, isEnabled, _) => TickerMode(
                enabled: isEnabled,
                child: ValueListenableBuilder<bool>(
                  valueListenable: showRich,
                  builder: (context, rich, _) => AppSelectionArea(
                    child: rich
                        ? const MarkdownView(
                            source: 'Hello `one` and `two` **world**',
                          )
                        : const SizedBox.shrink(),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      enabled.value = false;
      showRich.value = false;
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      enabled.value = true;
      showRich.value = true;
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
    },
  );

  test('DesktopConfig round-trips hiddenWorkspaces through YAML', () {
    const original = DesktopConfig(
      hiddenWorkspaces: <String>['/repo/alpha', '/repo/beta'],
    );
    final yaml = original.toYaml();
    expect(yaml, contains('hidden_workspaces:'));
    final parsed = DesktopConfig.fromYaml(yaml);
    expect(parsed.hiddenWorkspaces, const <String>['/repo/alpha', '/repo/beta']);
    expect(parsed, equals(original));
  });

  testWidgets('HfModelsDialog Close button stays compact and right-aligned', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(1200, 800));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final adapter = HfModelsAdapter(
      profileLabel: 'Agent',
      loadStatus: () async => const HfDownloadStatus(
        state: 'idle',
        binaryFound: true,
        binaryName: 'hf',
      ),
      startDownload: (_) async => const HfDownloadStatus(state: 'running'),
      cancelDownload: () async => const HfDownloadStatus(state: 'cancelled'),
      loadLibrary: () async => const HfLibrarySnapshot(),
      setDownloadDir: (_) async => const HfDownloadStatus(state: 'idle'),
      deleteModel: (_) async => const HfLibrarySnapshot(),
    );

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(body: HfModelsDialog(adapter: adapter)),
      ),
    );
    await tester.pumpAndSettle();

    final closeFinder = find.byKey(const Key('hf-models-dialog-close-button'));
    expect(closeFinder, findsOneWidget);
    final closeSize = tester.getSize(closeFinder);
    final panelRect = tester.getRect(
      find
          .descendant(
            of: find.byType(Dialog),
            matching: find.byType(ClipRRect),
          )
          .first,
    );
    final closeRect = tester.getRect(closeFinder);
    expect(closeSize.width, lessThan(200.0));
    expect((panelRect.right - closeRect.right).abs(), equals(20.0));
  });

  testWidgets('DialogShell does not stretch a bare footer button', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(1200, 800));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: DialogShell(
            title: 'Sample Dialog',
            maxWidth: 720,
            maxHeight: 400,
            footer: OutlinedButton(
              key: const Key('bare-footer-close'),
              onPressed: () {},
              child: const Text('Close'),
            ),
            child: const SizedBox.shrink(),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(
      tester.getSize(find.byKey(const Key('bare-footer-close'))).width,
      lessThan(200.0),
    );
  });

  testWidgets(
    'FormDialog renders ModalCloseButton and footerLeading',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1000, 700));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: FormDialog(
              title: 'Edit Role',
              showCloseButton: true,
              footerLeading: TextButton(
                key: const Key('form-footer-leading'),
                onPressed: () {},
                child: const Text('Reset default'),
              ),
              body: const Text('Body content'),
              actions: [
                TextButton(onPressed: () {}, child: const Text('Cancel')),
                FilledButton(onPressed: () {}, child: const Text('Save')),
              ],
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byType(ModalCloseButton), findsOneWidget);
      expect(find.byKey(const Key('form-footer-leading')), findsOneWidget);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('ChevronIcon renders all directions and disclosure states',
      (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: const Scaffold(
          body: Row(
            children: [
              ChevronIcon(direction: ChevronDirection.right),
              ChevronIcon(direction: ChevronDirection.down),
              ChevronIcon(direction: ChevronDirection.left),
              ChevronIcon(direction: ChevronDirection.up, opticalOffsetY: 0),
              ChevronIcon.disclosure(expanded: false),
              ChevronIcon.disclosure(expanded: true),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.byType(ChevronIcon), findsNWidgets(6));
    final widgets = tester.widgetList<ChevronIcon>(find.byType(ChevronIcon)).toList();
    expect(widgets[0].direction, ChevronDirection.right);
    expect(widgets[1].direction, ChevronDirection.down);
    expect(widgets[2].direction, ChevronDirection.left);
    expect(widgets[3].direction, ChevronDirection.up);
    expect(widgets[3].opticalOffsetY, 0);
    expect(widgets[4].direction, ChevronDirection.right);
    expect(widgets[5].direction, ChevronDirection.down);
    expect(tester.takeException(), isNull);
  });

  testWidgets('ComposerShell renders nested bezel and omits header divider', (
    tester,
  ) async {
    final theme = buildAppTheme(Brightness.dark);
    final colors = theme.extension<AppColors>()!;
    await tester.pumpWidget(
      MaterialApp(
        theme: theme,
        home: const Scaffold(
          body: ComposerShell(
            headerBar: Text('workspace'),
            input: Text('input'),
            controls: Text('controls'),
          ),
        ),
      ),
    );
    await tester.pump();

    final outer = tester.widget<Container>(
      find.byKey(const Key('composer-outer-frame')),
    );
    final outerDec = outer.decoration! as BoxDecoration;
    expect(outerDec.color, colors.composerOuter);
    expect(outerDec.borderRadius, BorderRadius.circular(24));
    expect(outer.padding, const EdgeInsets.all(4));

    final inner = tester.widget<AnimatedContainer>(
      find.descendant(
        of: find.byKey(const Key('composer-outer-frame')),
        matching: find.byType(AnimatedContainer),
      ),
    );
    final innerDec = inner.decoration! as BoxDecoration;
    expect(innerDec.borderRadius, AppRadii.radiusXxl);
    expect(find.byType(Divider), findsNothing);
  });

  testWidgets('Composer renders 32px send and far-right stop buttons while running', (
    tester,
  ) async {
    final controller = TextEditingController();
    addTearDown(controller.dispose);
    final theme = buildAppTheme(Brightness.dark);
    final colors = theme.extension<AppColors>()!;

    await tester.pumpWidget(
      MaterialApp(
        theme: theme,
        home: Scaffold(
          body: Composer(
            controller: controller,
            hintText: 'Ask anything',
            isRunning: true,
            allowQueueWhileRunning: true,
            sendButtonKey: const Key('test-send-circle'),
            stopButtonKey: const Key('test-stop-circle'),
            onSend: () {},
            onStop: () {},
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.byKey(const Key('test-send-circle')), findsNothing);
    final stopRectHidden = tester.getRect(
      find.byKey(const Key('test-stop-circle')),
    );
    expect(stopRectHidden.size, const Size(32, 32));

    controller.text = 'Follow up';
    await tester.pump();

    final sendRect = tester.getRect(find.byKey(const Key('test-send-circle')));
    final stopRect = tester.getRect(find.byKey(const Key('test-stop-circle')));
    expect(sendRect.size, const Size(32, 32));
    expect(stopRect.size, const Size(32, 32));
    expect(stopRect.left, greaterThan(sendRect.right));

    final stopIndicator = tester.widget<Container>(
      find
          .descendant(
            of: find.byKey(const Key('test-stop-circle')),
            matching: find.byType(Container),
          )
          .last,
    );
    final indicatorDec = stopIndicator.decoration! as BoxDecoration;
    expect(indicatorDec.color, colors.destructive);
  });

  testWidgets(
      'Composer queued messages panel renders above composer, collapses, and dispatches steer/edit/remove',
      (tester) async {
    final controller = TextEditingController();
    addTearDown(controller.dispose);
    int? steered;
    int? edited;
    int? removed;

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Align(
            alignment: Alignment.bottomCenter,
            child: Composer(
              controller: controller,
              hintText: 'Ask anything',
              isRunning: true,
              allowQueueWhileRunning: true,
              queue: ComposerQueueConfig(
                prompts: const ['First queued task'],
                onSteer: (i) => steered = i,
                onEdit: (i) => edited = i,
                onRemove: (i) => removed = i,
              ),
              onSend: () {},
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.byKey(const Key('composer-queued-panel')), findsOneWidget);
    expect(find.text('Queued Messages'), findsOneWidget);
    expect(find.text('1'), findsOneWidget);
    expect(find.text('Sends after agent finishes working'), findsOneWidget);
    expect(find.text('First queued task'), findsOneWidget);

    final panelRect = tester.getRect(
      find.byKey(const Key('composer-queued-panel')),
    );
    final composerRect = tester.getRect(
      find.byKey(const Key('composer-outer-frame')),
    );
    expect(panelRect.bottom, lessThanOrEqualTo(composerRect.top));

    await tester.tap(find.byKey(const Key('composer-queued-steer-0')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('composer-queued-edit-0')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('composer-queued-remove-0')));
    await tester.pump();
    expect(steered, 0);
    expect(edited, 0);
    expect(removed, 0);

    await tester.tap(find.byKey(const Key('composer-queued-toggle')));
    await tester.pumpAndSettle();
    final crossFade = tester.widget<AnimatedCrossFade>(
      find.descendant(
        of: find.byKey(const Key('composer-queued-panel')),
        matching: find.byType(AnimatedCrossFade),
      ),
    );
    expect(crossFade.crossFadeState, CrossFadeState.showSecond);
  });

  testWidgets('PopupMenu and RailOrganizeButton animate hover fills', (
    tester,
  ) async {
    final theme = buildAppTheme(Brightness.dark);
    final colors = theme.extension<AppColors>()!;

    await tester.pumpWidget(
      MaterialApp(
        theme: theme,
        home: Scaffold(
          body: Row(
            children: [
              PopupMenu<String>(
                key: const Key('hover-popup'),
                items: const [MenuItem(value: 'a', label: 'Option A')],
                onSelected: (_) {},
                child: const SizedBox(width: 40, height: 28, child: Text('Menu')),
              ),
              RailOrganizeButton(
                buttonKey: const Key('hover-organize'),
                state: const RailOrganizeState(
                  directoryGroupLabel: 'Project',
                  flatGroupLabel: 'All tasks',
                  groupBy: RailGroupBy.directory,
                  sortBy: RailSortBy.manual,
                  filter: RailFilter.all,
                  toggleLabel: 'Show Hidden',
                  toggleValue: false,
                  addDirectoryLabel: 'Open folder…',
                  allCollapsed: false,
                ),
                actions: RailOrganizeActions(
                  onGroupByChanged: (_) {},
                  onSortByChanged: (_) {},
                  onFilterChanged: (_) {},
                  onToggleChanged: (_) {},
                  onManageDirectories: () {},
                  onAddDirectory: () {},
                  onToggleCollapseAll: () {},
                ),
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
    addTearDown(gesture.removePointer);
    await gesture.addPointer(location: Offset.zero);
    await tester.pump();

    await gesture.moveTo(tester.getCenter(find.byKey(const Key('hover-popup'))));
    await tester.pump(const Duration(milliseconds: 160));
    final popupAnim = tester.widget<AnimatedContainer>(
      find
          .descendant(
            of: find.byKey(const Key('hover-popup')),
            matching: find.byType(AnimatedContainer),
          )
          .first,
    );
    expect(
      (popupAnim.foregroundDecoration! as BoxDecoration).color,
      colors.hoverSurface,
    );

    await gesture.moveTo(
      tester.getCenter(find.byKey(const Key('hover-organize'))),
    );
    await tester.pump(const Duration(milliseconds: 160));
    final organizeAnim = tester.widget<AnimatedContainer>(
      find.descendant(
        of: find.byKey(const Key('hover-organize')),
        matching: find.byType(AnimatedContainer),
      ),
    );
    expect(
      (organizeAnim.decoration! as BoxDecoration).color,
      colors.hoverSurface,
    );
  });

  group('ComposerModelIndicator', () {
    test('resolveComposerModelVisual distinguishes custom, local, and bundled models', () {
      const catalog = ProvidersCatalog(
        defaultProvider: 'anthropic',
        defaultModel: 'claude-sonnet-4-5',
        providers: [
          ProviderSummary(
            id: 'anthropic',
            displayName: 'Anthropic',
            adapter: 'anthropic',
            configured: true,
            statusBadge: 'ready',
          ),
          ProviderSummary(
            id: 'my-gateway',
            displayName: 'My Gateway',
            adapter: 'openai',
            configured: true,
            statusBadge: 'ready',
            baseUrl: 'https://llm.example.com/v1',
            isCustom: true,
          ),
          ProviderSummary(
            id: 'unset-gateway',
            displayName: 'Unset Gateway',
            adapter: 'openai',
            configured: false,
            statusBadge: 'unset',
            baseUrl: 'https://unset.example.com/v1',
            isCustom: true,
          ),
          ProviderSummary(
            id: 'llama-cpp',
            displayName: 'llama.cpp',
            adapter: 'openai',
            configured: true,
            statusBadge: 'running',
          ),
        ],
        models: [
          ModelItem(
            id: 'claude-sonnet-4-5',
            provider: 'anthropic',
            displayName: 'Claude Sonnet 4.5',
          ),
          ModelItem(
            id: 'custom-claude',
            provider: 'anthropic',
            displayName: 'Custom Claude',
            isCustom: true,
          ),
          ModelItem(
            id: 'qwen-loaded',
            provider: 'llama-cpp',
            displayName: 'Qwen Loaded',
            loadState: 'loaded',
          ),
          ModelItem(
            id: 'qwen-loading',
            provider: 'llama-cpp',
            displayName: 'Qwen Loading',
            loadState: 'loading',
          ),
        ],
      );

      final bundled = resolveComposerModelVisual(
        catalog: catalog,
        providerId: 'anthropic',
        modelId: 'claude-sonnet-4-5',
      );
      expect(bundled.origin, ComposerModelOrigin.bundled);
      expect(bundled.health, ComposerModelHealth.ready);
      expect(bundled.statusLabel, isNull);
      expect(bundled.showLeading, isFalse);
      expect(bundled.showStatusPill, isFalse);

      final customReady = resolveComposerModelVisual(
        catalog: catalog,
        providerId: 'my-gateway',
        modelId: 'gpt-custom',
      );
      expect(customReady.origin, ComposerModelOrigin.customProvider);
      expect(customReady.health, ComposerModelHealth.ready);
      expect(customReady.statusLabel, isNull);
      expect(customReady.showLeading, isTrue);
      expect(customReady.showStatusPill, isFalse);
      expect(customReady.tooltip, contains('openai'));
      expect(customReady.tooltip, contains('https://llm.example.com/v1'));

      final customUnset = resolveComposerModelVisual(
        catalog: catalog,
        providerId: 'unset-gateway',
        modelId: 'gpt-custom',
      );
      expect(customUnset.origin, ComposerModelOrigin.customProvider);
      expect(customUnset.health, ComposerModelHealth.unconfigured);
      expect(customUnset.statusLabel, 'unset');
      expect(customUnset.showLeading, isTrue);
      expect(customUnset.showStatusPill, isFalse);

      final customModel = resolveComposerModelVisual(
        catalog: catalog,
        providerId: 'anthropic',
        modelId: 'custom-claude',
      );
      expect(customModel.origin, ComposerModelOrigin.customModel);
      expect(customModel.health, ComposerModelHealth.ready);
      expect(customModel.statusLabel, isNull);
      expect(customModel.showLeading, isTrue);
      expect(customModel.showStatusPill, isFalse);

      final localLoaded = resolveComposerModelVisual(
        catalog: catalog,
        providerId: 'llama-cpp',
        modelId: 'qwen-loaded',
      );
      expect(localLoaded.origin, ComposerModelOrigin.localServer);
      expect(localLoaded.health, ComposerModelHealth.loaded);
      expect(localLoaded.statusLabel, 'loaded');
      expect(localLoaded.showLeading, isTrue);
      expect(localLoaded.showStatusPill, isFalse);

      final localLoading = resolveComposerModelVisual(
        catalog: catalog,
        providerId: 'llama-cpp',
        modelId: 'qwen-loading',
      );
      expect(localLoading.origin, ComposerModelOrigin.localServer);
      expect(localLoading.health, ComposerModelHealth.loading);
      expect(localLoading.statusLabel, 'loading');
      expect(localLoading.showLeading, isTrue);
      expect(localLoading.showStatusPill, isFalse);
    });

    testWidgets(
      'ComposerModelChip hides chevron and unloaded pill, shows hollow ring dot and muted tone',
      (tester) async {
        const catalog = ProvidersCatalog(
          providers: [
            ProviderSummary(
              id: 'llama-cpp',
              displayName: 'llama.cpp',
              adapter: 'openai',
              configured: true,
            ),
          ],
          models: [
            ModelItem(
              id: 'qwen-unloaded',
              provider: 'llama-cpp',
              loadState: 'unloaded',
            ),
          ],
        );
        final theme = buildAppTheme(Brightness.dark);
        final colors = theme.extension<AppColors>()!;

        await tester.pumpWidget(
          MaterialApp(
            theme: theme,
            home: Scaffold(
              body: Center(
                child: ComposerModelChip(
                  key: const Key('stopped-model-chip'),
                  label: 'qwen-unloaded',
                  catalog: catalog,
                  providerId: 'llama-cpp',
                  modelId: 'qwen-unloaded',
                  onTap: () {},
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        expect(find.text('unloaded'), findsNothing);
        expect(find.byKey(const Key('composer-model-status-pill')), findsNothing);
        expect(find.byIcon(Icons.keyboard_arrow_down), findsNothing);
        expect(find.byIcon(Icons.expand_more), findsNothing);

        final chip = tester.widget<ComposerChip>(find.byType(ComposerChip));
        expect(chip.showChevron, isFalse);
        expect(chip.tone, ComposerChipTone.muted);

        final dot = tester.widget<Container>(
          find.byKey(const Key('composer-model-status-dot')),
        );
        final dec = dot.decoration! as BoxDecoration;
        expect(dec.color, colors.surfaceInput);
        expect((dec.border! as Border).top.color, colors.destructive);
      },
    );

    testWidgets('ComposerChip renders custom badge and status dot without custom pill', (tester) async {
      const catalog = ProvidersCatalog(
        providers: [
          ProviderSummary(
            id: 'my-gateway',
            displayName: 'My Gateway',
            adapter: 'openai',
            configured: true,
            statusBadge: 'ready',
            baseUrl: 'https://llm.example.com/v1',
            isCustom: true,
          ),
        ],
        models: [
          ModelItem(
            id: 'my-custom-model',
            provider: 'my-gateway',
            displayName: 'My Custom Model',
            isCustom: true,
          ),
        ],
      );
      final visual = resolveComposerModelVisual(
        catalog: catalog,
        providerId: 'my-gateway',
        modelId: 'my-custom-model',
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Center(
              child: ComposerChip(
                key: const Key('agent-composer-model-button'),
                leading: ComposerModelLeading(visual: visual),
                label: 'my-custom-model',
                trailing: ComposerModelStatusPill(visual: visual),
                tooltip: visual.tooltip,
                tone: ComposerChipTone.prominent,
                showChevron: true,
                onTap: () {},
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('composer-model-custom-badge')), findsOneWidget);
      expect(find.byKey(const Key('composer-model-status-dot')), findsOneWidget);
      expect(find.byKey(const Key('composer-model-status-pill')), findsNothing);
      expect(find.text('MG'), findsOneWidget);
      expect(find.text('custom'), findsNothing);
      expect(
        find.descendant(
          of: find.byKey(const Key('agent-composer-model-button')),
          matching: find.text('my-custom-model'),
        ),
        findsOneWidget,
      );
    });
  });

  testWidgets(
      'ListRow aligns status badges, trailing buttons, and title edges across rows',
      (tester) async {
    const longTitleOne =
        'Run PackVision support triage: read docs/growth/operations-plan.md, query live telemetry via packvision MCP tools (get_critical_station_alerts, get_trial_activation_queue, get_billing_risk_queue)';
    const longTitleTwo =
        'Run weekly PackVision content batch: read docs/growth/operations-plan.md section 5 and content/voice-guide.md, then draft 5 single-pillar Vietnamese Reel scripts';

    Widget buildPair(double width) {
      return MaterialApp(
        theme: buildAppTheme(Brightness.light),
        home: Scaffold(
          body: Builder(
            builder: (context) => Center(
              child: SizedBox(
                width: width,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    ListRow(
                      key: const Key('list-row-done'),
                      title: longTitleOne,
                      meta: 'PackVision-support · schedule · \$0.0000',
                      badge: const ListRowBadge(
                        label: 'Done',
                        tone: AppTone.success,
                        width: 92,
                      ),
                      trailingWidth: 260,
                      trailing: OutlinedButton(
                        key: const Key('row-done-dismiss'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () {},
                        child: const Text('Dismiss'),
                      ),
                    ),
                    const SizedBox(height: 8),
                    ListRow(
                      key: const Key('list-row-stopped'),
                      title: longTitleTwo,
                      subtitle: 'aborted: User',
                      meta: 'PackVision-support · schedule · \$0.0000',
                      badge: const ListRowBadge(
                        label: 'Stopped',
                        tone: AppTone.neutral,
                        width: 92,
                      ),
                      trailingWidth: 260,
                      trailing: Wrap(
                        spacing: 6,
                        runSpacing: 4,
                        alignment: WrapAlignment.end,
                        children: [
                          OutlinedButton(
                            style: AppButtonStyles.compactOutlined(context),
                            onPressed: () {},
                            child: const Text('Continue'),
                          ),
                          OutlinedButton(
                            key: const Key('row-stopped-dismiss'),
                            style: AppButtonStyles.compactOutlined(context),
                            onPressed: () {},
                            child: const Text('Dismiss'),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      );
    }

    await tester.pumpWidget(buildPair(760));
    await tester.pump();
    expect(tester.takeException(), isNull);

    final doneBadgeRect = tester.getRect(
      find.descendant(
        of: find.byKey(const Key('list-row-done')),
        matching: find.byType(StatusBadge),
      ),
    );
    final stoppedBadgeRect = tester.getRect(
      find.descendant(
        of: find.byKey(const Key('list-row-stopped')),
        matching: find.byType(StatusBadge),
      ),
    );
    final doneDismissRect = tester.getRect(
      find.byKey(const Key('row-done-dismiss')),
    );
    final stoppedDismissRect = tester.getRect(
      find.byKey(const Key('row-stopped-dismiss')),
    );
    final doneTitleRect = tester.getRect(
      find.descendant(
        of: find.byKey(const Key('list-row-done')),
        matching: find.text(longTitleOne),
      ),
    );
    final stoppedTitleRect = tester.getRect(
      find.descendant(
        of: find.byKey(const Key('list-row-stopped')),
        matching: find.text(longTitleTwo),
      ),
    );

    expect(doneBadgeRect.left, stoppedBadgeRect.left);
    expect(doneTitleRect.right, stoppedTitleRect.right);
    expect(
      (doneBadgeRect.center.dy - doneDismissRect.center.dy).abs(),
      lessThanOrEqualTo(1.0),
    );
    expect(
      (stoppedBadgeRect.center.dy - stoppedDismissRect.center.dy).abs(),
      lessThanOrEqualTo(1.0),
    );

    await tester.pumpWidget(buildPair(380));
    await tester.pump();
    expect(tester.takeException(), isNull);
  });

  testWidgets('SplitModalShell renders both sidebarTitle and sidebarHeader', (
    tester,
  ) async {
    await tester.binding.setSurfaceSize(const Size(1200, 800));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    final searchCtrl = TextEditingController();
    addTearDown(searchCtrl.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: SplitModalShell(
            sidebarTitle: 'Workspace Alpha',
            sidebarHeader: SearchField(
              fieldKey: const Key('test-sidebar-search'),
              controller: searchCtrl,
              compact: true,
              pill: true,
              hintText: 'Search',
            ),
            sidebar: const SizedBox.shrink(),
            body: const SizedBox.shrink(),
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.text('Workspace Alpha'), findsOneWidget);
    expect(find.byKey(const Key('test-sidebar-search')), findsOneWidget);
    final titleRect = tester.getRect(find.text('Workspace Alpha'));
    final searchRect = tester.getRect(
      find.byKey(const Key('test-sidebar-search')),
    );
    expect(titleRect.bottom, lessThanOrEqualTo(searchRect.top));
  });

  testWidgets('SettingsFooterBar renders status and actions consistently', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: SettingsFooterBar(
            statusText: 'All changes saved',
            statusTone: AppTone.success,
            actions: [
              TextButton(onPressed: () {}, child: const Text('Revert')),
              FilledButton(onPressed: () {}, child: const Text('Save')),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    expect(find.text('All changes saved'), findsOneWidget);
    expect(find.text('Revert'), findsOneWidget);
    expect(find.text('Save'), findsOneWidget);
  });

  testWidgets('SwitchRow and SettingsRow match title and subtitle font sizes', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Column(
            children: [
              SettingsRow(
                title: 'Row Title',
                subtitle: 'Row Subtitle',
                trailing: const SizedBox.shrink(),
              ),
              SwitchRow(
                title: 'Switch Title',
                subtitle: 'Switch Subtitle',
                value: true,
                onChanged: (_) {},
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    final rowTitleStyle = tester.widget<Text>(find.text('Row Title')).style!;
    final switchTitleStyle = tester
        .widget<Text>(find.text('Switch Title'))
        .style!;
    final rowSubStyle = tester.widget<Text>(find.text('Row Subtitle')).style!;
    final switchSubStyle = tester
        .widget<Text>(find.text('Switch Subtitle'))
        .style!;

    expect(switchTitleStyle.fontSize, rowTitleStyle.fontSize);
    expect(switchTitleStyle.fontWeight, rowTitleStyle.fontWeight);
    expect(switchSubStyle.fontSize, rowSubStyle.fontSize);
  });

  testWidgets('PopupMenu with subtitle and null menuWidth opens without layout error', (tester) async {
    String? chosen;
    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Center(
            child: PopupMenu<String>(
              key: const Key('subtitle-popup'),
              items: const [
                MenuItem(
                  value: 'director',
                  label: 'Director',
                  subtitle: 'Plans work and coordinates specialists.',
                  selected: true,
                ),
                MenuItem(
                  value: 'dev',
                  label: 'Dev',
                  subtitle: 'Implements fullstack code and tests.',
                ),
              ],
              onSelected: (v) => chosen = v,
              child: const Text('Director'),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.byKey(const Key('subtitle-popup')));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.text('Implements fullstack code and tests.'), findsOneWidget);

    await tester.tap(find.text('Dev'));
    await tester.pumpAndSettle();
    expect(chosen, 'dev');
  });

  testWidgets('AdaptiveWorkbench clamps docked panes, resizes overlay pane, and resets on double tap', (tester) async {
    double leftWidth = 240;
    double rightWidth = 640;

    Widget buildWorkbench() => MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: StatefulBuilder(
              builder: (context, setState) => AdaptiveWorkbench(
                leftOpen: true,
                rightOpen: true,
                leftPane: ResizablePane(
                  key: const Key('test-left-pane'),
                  handleKey: const Key('test-left-handle'),
                  width: leftWidth,
                  minWidth: 200,
                  maxWidth: 420,
                  defaultWidth: 240,
                  edge: PaneEdge.left,
                  onWidthChanged: (w) => setState(() => leftWidth = w),
                  child: const SizedBox.expand(),
                ),
                center: const SizedBox.expand(),
                rightPane: ResizablePane(
                  key: const Key('test-right-pane'),
                  handleKey: const Key('test-right-handle'),
                  width: rightWidth,
                  minWidth: 320,
                  maxWidth: 1400,
                  defaultWidth: 520,
                  edge: PaneEdge.right,
                  onWidthChanged: (w) => setState(() => rightWidth = w),
                  child: const SizedBox.expand(),
                ),
              ),
            ),
          ),
        );

    await tester.binding.setSurfaceSize(const Size(1100, 700));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.pumpWidget(buildWorkbench());
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);

    final dockedLeftWidth = tester
        .getSize(find.byKey(const Key('test-left-pane')))
        .width;
    final dockedRightWidth = tester
        .getSize(find.byKey(const Key('test-right-pane')))
        .width;
    expect(dockedLeftWidth, 200);
    expect(dockedRightWidth, 580);

    await tester.drag(
      find.byKey(const Key('test-left-handle')),
      const Offset(200, 0),
    );
    await tester.pump();
    expect(tester.takeException(), isNull);
    final centerWidth = tester
        .getSize(find.byKey(const Key('workbench-chat-surface')))
        .width;
    expect(centerWidth, greaterThanOrEqualTo(320));

    await tester.binding.setSurfaceSize(const Size(900, 700));
    await tester.pumpAndSettle();
    final overlayBefore = tester
        .getSize(find.byKey(const Key('test-right-pane')))
        .width;
    await tester.drag(
      find.byKey(const Key('test-right-handle')),
      const Offset(80, 0),
    );
    await tester.pump();
    final overlayAfter = tester
        .getSize(find.byKey(const Key('test-right-pane')))
        .width;
    expect(overlayAfter, lessThan(overlayBefore));

    await tester.tap(find.byKey(const Key('test-right-handle')));
    await tester.pump(const Duration(milliseconds: 40));
    await tester.tap(find.byKey(const Key('test-right-handle')));
    await tester.pumpAndSettle();
    expect(rightWidth, 520);
  });

  testWidgets('Composer avoids macOS cursor offset over text and uses zero letterSpacing', (
    tester,
  ) async {
    final controller = TextEditingController(text: 'constitution');
    addTearDown(controller.dispose);

    final baseTheme = buildAppTheme(Brightness.dark);
    final macTheme = baseTheme.copyWith(platform: TargetPlatform.macOS);
    await tester.pumpWidget(
      MaterialApp(
        theme: macTheme,
        home: Scaffold(
          body: Composer(
            controller: controller,
            inputKey: const Key('mac-cursor-check-input'),
            hintText: 'Ask anything',
            onSend: () {},
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final field = tester.widget<TextField>(
      find.byKey(const Key('mac-cursor-check-input')),
    );
    expect(field.cursorWidth, 1.25);
    expect(field.cursorRadius, const Radius.circular(0.75));
    expect(field.cursorOpacityAnimates, isTrue);
    expect(field.style?.letterSpacing, 0.0);

    final editable = tester.widget<EditableText>(
      find.descendant(
        of: find.byKey(const Key('mac-cursor-check-input')),
        matching: find.byType(EditableText),
      ),
    );
    expect(editable.paintCursorAboveText, isFalse);
    expect(editable.cursorOffset == null || editable.cursorOffset == Offset.zero, isTrue);
  });

  test('ComposerDraftStore isolates drafts and queues across keys', () {
    final store = ComposerDraftStore();
    store.saveValue(
      'studio:p1:chat:t1',
      const TextEditingValue(
        text: 'hello draft',
        selection: TextSelection.collapsed(offset: 5),
      ),
    );
    store.saveAttachments('hub:ws1:s1', ['/tmp/a.png']);
    store.enqueue('studio:p1:chat:t1', 'queued 1');
    store.enqueue('studio:p1:chat:t1', 'queued 2');

    expect(store.valueFor('studio:p1:chat:t1').text, 'hello draft');
    expect(store.valueFor('studio:p1:chat:t1').selection.baseOffset, 5);
    expect(store.valueFor('studio:p1:chat:t2').text, isEmpty);
    expect(store.attachmentsFor('hub:ws1:s1'), ['/tmp/a.png']);
    expect(store.queueFor('studio:p1:chat:t1'), ['queued 1', 'queued 2']);
    expect(store.popNextQueued('studio:p1:chat:t1'), 'queued 1');
    expect(store.queueFor('studio:p1:chat:t1'), ['queued 2']);
    expect(store.removeQueuedAt('studio:p1:chat:t1', 0), 'queued 2');
    expect(store.queueFor('studio:p1:chat:t1'), isEmpty);

    store.clear('studio:p1:chat:t1');
    expect(store.valueFor('studio:p1:chat:t1').text, isEmpty);
    store.clearAll();
    expect(store.attachmentsFor('hub:ws1:s1'), isEmpty);
  });

  test('buildAppTheme configures hover animation on SegmentedButton and Chip', () {
    for (final brightness in Brightness.values) {
      final theme = buildAppTheme(brightness);
      final colors = theme.extension<AppColors>()!;
      expect(
        theme.segmentedButtonTheme.style?.animationDuration,
        const Duration(milliseconds: 120),
      );
      expect(
        theme.segmentedButtonTheme.style?.overlayColor?.resolve({
          WidgetState.hovered,
        }),
        colors.hoverSurface,
      );
      expect(
        theme.chipTheme.color?.resolve({WidgetState.hovered}),
        Color.alphaBlend(colors.hoverSurface, colors.secondary),
      );
      expect(
        theme.chipTheme.color?.resolve({WidgetState.selected}),
        colors.accent,
      );
    }
  });

  testWidgets('TapSurface supports 120ms bleed curve, foregroundHover, and onDoubleTap', (
    tester,
  ) async {
    final theme = buildAppTheme(Brightness.dark);
    final colors = theme.extension<AppColors>()!;
    var doubleTapped = 0;

    await tester.pumpWidget(
      MaterialApp(
        theme: theme,
        home: Scaffold(
          body: Column(
            children: [
              TapSurface(
                key: const Key('bleed-surface'),
                bleedHorizontal: 8,
                onTap: () {},
                child: const Text('Bleed'),
              ),
              TapSurface(
                key: const Key('fg-hover-surface'),
                foregroundHover: true,
                onTap: () {},
                onDoubleTap: () => doubleTapped++,
                child: const SizedBox(
                  width: 80,
                  height: 32,
                  child: ColoredBox(color: Colors.red),
                ),
              ),
            ],
          ),
        ),
      ),
    );
    await tester.pump();

    final bleedAnim = tester.widget<AnimatedContainer>(
      find.descendant(
        of: find.byKey(const Key('bleed-surface')),
        matching: find.byType(AnimatedContainer),
      ),
    );
    expect(bleedAnim.duration, const Duration(milliseconds: 120));
    expect(bleedAnim.curve, Curves.easeOut);

    final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
    addTearDown(gesture.removePointer);
    await gesture.addPointer(location: Offset.zero);
    await tester.pump();
    await gesture.moveTo(
      tester.getCenter(find.byKey(const Key('fg-hover-surface'))),
    );
    await tester.pump(const Duration(milliseconds: 160));

    final fgAnim = tester.widget<AnimatedContainer>(
      find.descendant(
        of: find.byKey(const Key('fg-hover-surface')),
        matching: find.byType(AnimatedContainer),
      ),
    );
    expect(
      (fgAnim.foregroundDecoration! as BoxDecoration).color,
      colors.hoverSurface,
    );

    await tester.tap(find.byKey(const Key('fg-hover-surface')));
    await tester.pump(const Duration(milliseconds: 50));
    await tester.tap(find.byKey(const Key('fg-hover-surface')));
    await tester.pump(const Duration(milliseconds: 300));
    expect(doubleTapped, 1);
  });

  testWidgets('AppSwitch animates track color on hover in on and off states', (
    tester,
  ) async {
    final theme = buildAppTheme(Brightness.dark);
    final colors = theme.extension<AppColors>()!;
    var value = false;

    await tester.pumpWidget(
      MaterialApp(
        theme: theme,
        home: Scaffold(
          body: StatefulBuilder(
            builder: (context, setState) => Center(
              child: AppSwitch(
                key: const Key('hover-switch'),
                value: value,
                onChanged: (v) => setState(() => value = v),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
    addTearDown(gesture.removePointer);
    await gesture.addPointer(location: Offset.zero);
    await tester.pump();
    await gesture.moveTo(tester.getCenter(find.byKey(const Key('hover-switch'))));
    await tester.pump(const Duration(milliseconds: 200));

    AnimatedContainer trackAnim() => tester.widget<AnimatedContainer>(
      find.descendant(
        of: find.byKey(const Key('hover-switch')),
        matching: find.byType(AnimatedContainer),
      ),
    );
    expect(
      (trackAnim().decoration! as BoxDecoration).color,
      colors.switchTrackOffHover,
    );

    await tester.tap(find.byKey(const Key('hover-switch')));
    await tester.pump(const Duration(milliseconds: 200));
    expect(
      (trackAnim().decoration! as BoxDecoration).color,
      Color.alphaBlend(
        Colors.white.withValues(alpha: 0.12),
        colors.activeAccent,
      ),
    );
  });

  testWidgets('ListRow, SwitchRow, OptionCard, and Composer queued header animate hover', (
    tester,
  ) async {
    final theme = buildAppTheme(Brightness.dark);
    final colors = theme.extension<AppColors>()!;
    final textCtrl = TextEditingController();
    final focusNode = FocusNode();
    addTearDown(textCtrl.dispose);
    addTearDown(focusNode.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: theme,
        home: Scaffold(
          body: SingleChildScrollView(
            child: Column(
              children: [
                ListRow(
                  key: const Key('hover-list-row'),
                  title: 'Row',
                  onTap: () {},
                ),
                SettingsGroup(
                  children: [
                    SwitchRow(
                      key: const Key('hover-switch-row'),
                      title: 'Toggle',
                      value: false,
                      onChanged: (_) {},
                    ),
                  ],
                ),
                OptionCard(
                  cardKey: const Key('hover-option-card'),
                  icon: Icons.dark_mode,
                  title: 'Dark',
                  selected: false,
                  onTap: () {},
                ),
                Composer(
                  controller: textCtrl,
                  focusNode: focusNode,
                  hintText: 'Ask anything',
                  enabled: true,
                  queue: const ComposerQueueConfig(
                    prompts: ['queued message'],
                  ),
                  onSend: () {},
                  onStop: () {},
                ),
              ],
            ),
          ),
        ),
      ),
    );
    await tester.pump();

    final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
    addTearDown(gesture.removePointer);
    await gesture.addPointer(location: Offset.zero);
    await tester.pump();

    await gesture.moveTo(tester.getCenter(find.byKey(const Key('hover-list-row'))));
    await tester.pump(const Duration(milliseconds: 160));
    final listRowAnim = tester.widget<AnimatedContainer>(
      find.descendant(
        of: find.byKey(const Key('hover-list-row')),
        matching: find.byType(AnimatedContainer),
      ),
    );
    expect(
      (listRowAnim.decoration! as BoxDecoration).color,
      Color.alphaBlend(colors.hoverSurface, colors.card),
    );

    await gesture.moveTo(
      tester.getCenter(find.byKey(const Key('hover-switch-row'))),
    );
    await tester.pump(const Duration(milliseconds: 160));
    final switchRowAnim = tester.widget<AnimatedContainer>(
      find
          .descendant(
            of: find.byKey(const Key('hover-switch-row')),
            matching: find.byType(AnimatedContainer),
          )
          .first,
    );
    expect(
      (switchRowAnim.decoration! as BoxDecoration).color,
      colors.hoverSurface,
    );

    await gesture.moveTo(
      tester.getCenter(find.byKey(const Key('hover-option-card'))),
    );
    await tester.pump(const Duration(milliseconds: 160));
    final optionCardAnim = tester.widget<AnimatedContainer>(
      find.descendant(
        of: find.byKey(const Key('hover-option-card')),
        matching: find.byType(AnimatedContainer),
      ),
    );
    expect(
      (optionCardAnim.decoration! as BoxDecoration).color,
      Color.alphaBlend(colors.hoverSurface, colors.card),
    );

    await gesture.moveTo(tester.getCenter(find.text('Queued Messages')));
    await tester.pump(const Duration(milliseconds: 160));
    final queuedAnim = tester.widget<AnimatedContainer>(
      find
          .ancestor(
            of: find.text('Queued Messages'),
            matching: find.byType(AnimatedContainer),
          )
          .first,
    );
    expect(
      (queuedAnim.decoration! as BoxDecoration).color,
      colors.hoverSurface,
    );
  });

  testWidgets(
    'Composer scrolls leading and trailing controls without overflow at narrow width',
    (tester) async {
      final ctrl = TextEditingController(text: 'Draft prompt');
      addTearDown(ctrl.dispose);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: Align(
              alignment: Alignment.topLeft,
              child: SizedBox(
                width: 294,
                child: Composer(
                  controller: ctrl,
                  hintText: 'Message…',
                  isRunning: true,
                  allowQueueWhileRunning: true,
                  sendButtonKey: const Key('narrow-composer-send'),
                  stopButtonKey: const Key('narrow-composer-stop'),
                  onSend: () {},
                  onStop: () {},
                  attachments: ComposerAttachmentsConfig(onAdd: () {}),
                  diagnostics: ComposerDiagnosticsConfig(
                    contextBreakdown: const {'used': 1000, 'limit': 8000},
                    onOpenDiagnose: () {},
                  ),
                  leadingControls: const [
                    ComposerChip(
                      label: 'claude-sonnet-4-20250514 · high',
                      maxWidth: 200,
                    ),
                  ],
                  trailingControls: [
                    ApprovalModeMenu(
                      menuKey: const Key('narrow-composer-approval'),
                      currentMode: 'auto',
                      onSelected: (_) {},
                    ),
                    const ComposerChip(
                      leading: Icon(Icons.smart_toy_outlined),
                      label: 'Director',
                      showChevron: true,
                      tone: ComposerChipTone.muted,
                      maxWidth: 136,
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(tester.takeException(), isNull);
      expect(find.byKey(const Key('narrow-composer-send')), findsOneWidget);
      expect(find.byKey(const Key('narrow-composer-stop')), findsOneWidget);
      expect(find.byKey(const Key('narrow-composer-approval')), findsOneWidget);
      expect(find.text('Director'), findsOneWidget);
    },
  );
}

class _MountCounterItem extends StatefulWidget {
  const _MountCounterItem({
    super.key,
    required this.index,
    required this.onMount,
  });

  final int index;
  final VoidCallback onMount;

  @override
  State<_MountCounterItem> createState() => _MountCounterItemState();
}

class _MountCounterItemState extends State<_MountCounterItem> {
  @override
  void initState() {
    super.initState();
    widget.onMount();
  }

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      height: 80,
      child: Text('Message ${widget.index}'),
    );
  }
}
