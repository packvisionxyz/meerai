import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/features/studio/studio_controller.dart';
import 'package:meerai_desktop/features/studio/template_gallery_dialog.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

void main() {
  test('studioCategoriesForModules adapts rail dynamically per studio', () {
    final gameCats = studioCategoriesForModules(const ['game'])
        .map((c) => c.id)
        .toSet();
    expect(gameCats, containsAll(['overview', 'constitution', 'game_3d', 'game_spine', 'game_physics']));
    expect(gameCats, isNot(contains('ai_prompt_arena')));

    final aiCats = studioCategoriesForModules(const ['ai_dev'])
        .map((c) => c.id)
        .toSet();
    expect(aiCats, containsAll(['overview', 'ai_prompt_arena', 'ai_eval_matrix', 'ai_agent_flows', 'ai_mcp_lab']));
    expect(aiCats, isNot(contains('game_3d')));

    final hybridCats = studioCategoriesForModules(const ['game', 'video', 'audio'])
        .map((c) => c.id)
        .toSet();
    expect(hybridCats, containsAll(['game_3d', 'video_timeline', 'audio_daw']));
  });

  testWidgets('TemplateGalleryDialog returns selected template and custom modules', (
    tester,
  ) async {
    TemplateGalleryResult? result;
    const templates = [
      StudioTemplateInfo(
        id: 'game',
        name: 'Game Studio',
        tagline: 'Three.js WebGPU & Rapier',
        description: 'Game template',
        studioKind: 'game',
        modules: ['game'],
        targetRuntime: 'threejs_webgpu',
        category: 'flagship',
        assetRoots: ['assets/models'],
      ),
      StudioTemplateInfo(
        id: 'ai_dev',
        name: 'AI Developer Studio',
        tagline: 'Prompt Arena & Evals',
        description: 'AI template',
        studioKind: 'ai_dev',
        modules: ['ai_dev'],
        targetRuntime: 'ai_ts_sdk',
        category: 'flagship',
        assetRoots: ['assets/ai'],
      ),
    ];

    await tester.pumpWidget(
      MaterialApp(
        theme: buildAppTheme(Brightness.dark),
        home: Scaffold(
          body: Builder(
            builder: (context) => ElevatedButton(
              onPressed: () async {
                result = await showDialog<TemplateGalleryResult>(
                  context: context,
                  builder: (_) =>
                      const TemplateGalleryDialog(templates: templates),
                );
              },
              child: const Text('Open'),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.text('Open'));
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const Key('studio-template-card-ai_dev')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('studio-template-module-audio')));
    await tester.pumpAndSettle();

    await tester.enterText(
      find.byKey(const Key('studio-template-name')),
      'Voice Eval Lab',
    );
    await tester.enterText(
      find.byKey(const Key('studio-template-path')),
      '/tmp/voice-eval-lab',
    );
    await tester.tap(find.byKey(const Key('studio-template-create')));
    await tester.pumpAndSettle();

    expect(result, isNotNull);
    expect(result!.templateId, 'ai_dev');
    expect(result!.name, 'Voice Eval Lab');
    expect(result!.rootPath, '/tmp/voice-eval-lab');
    expect(result!.modules, containsAll(['ai_dev', 'audio']));
  });
}
