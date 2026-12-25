import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/features/studio/viewports/asset_preview_tabs.dart';
import 'package:meerai_desktop/features/studio/viewports/game_workbench_views.dart';
import 'package:meerai_desktop/features/studio/viewports/model_3d_viewport.dart';
import 'package:meerai_desktop/features/studio/viewports/phase9_views.dart';
import 'package:meerai_desktop/features/studio/viewports/studio_chat_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';

Widget _wrap(Widget child) {
  return MaterialApp(
    theme: buildAppTheme(Brightness.dark),
    home: Scaffold(body: child),
  );
}

StudioAssetInfo _asset({
  required String id,
  required String relPath,
  required String kind,
  String metadataJson = '{}',
}) {
  return StudioAssetInfo(
    id: id,
    projectId: 'proj_1',
    relPath: relPath,
    kind: kind,
    contentSha256: '0123456789abcdef',
    sizeBytes: 128,
    parseState: 'ok',
    metadataJson: metadataJson,
    diagnosticsJson: '[]',
    updatedAtMs: 0,
  );
}

void main() {
  testWidgets('AssetPreviewTabs shows SVG preview toggle and Ask Director', (
    tester,
  ) async {
    final svg = _asset(
      id: 'svg_1',
      relPath: 'assets/icons/badge.svg',
      kind: 'image_2d',
    );
    StudioAssetInfo? asked;
    await tester.pumpWidget(
      _wrap(
        AssetPreviewTabs(
          client: null,
          projectId: 'proj_1',
          tabs: [StudioAssetTab(asset: svg)],
          activeAssetId: svg.id,
          onSelect: (_) {},
          onPin: (_) {},
          onClose: (_) {},
          onAskDirector: (asset) => asked = asset,
          documentLoader: (_) async => const StudioDocumentData(
            projectId: 'proj_1',
            assetId: 'svg_1',
            relPath: 'assets/icons/badge.svg',
            content: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="red"/></svg>',
            sha256: 'abc',
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('studio-asset-svg-mode-toggle')), findsOneWidget);
    expect(find.byKey(const Key('studio-asset-ask-director-btn')), findsOneWidget);
    await tester.tap(find.byKey(const Key('studio-asset-ask-director-btn')));
    expect(asked?.id, 'svg_1');
  });

  testWidgets('Model3DViewport renders asset selector and metadata chips', (
    tester,
  ) async {
    final glb = _asset(
      id: 'glb_1',
      relPath: 'assets/models/hero.glb',
      kind: 'model_3d',
      metadataJson: '{"mesh_count": 3, "material_count": 2}',
    );
    await tester.pumpWidget(
      _wrap(
        Model3DViewport(
          client: null,
          projectId: 'proj_1',
          assets: [glb],
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('model3d-asset-select')), findsOneWidget);
    expect(find.byKey(const Key('model3d-metadata-chips')), findsOneWidget);
    expect(find.text('3 meshes'), findsOneWidget);
    expect(find.text('2 materials'), findsOneWidget);
  });

  testWidgets('CodeWiringView shows editable npm run dev command field', (
    tester,
  ) async {
    await tester.pumpWidget(
      _wrap(
        const CodeWiringView(
          client: null,
          projectId: 'proj_1',
          studioKind: 'game',
        ),
      ),
    );
    await tester.pumpAndSettle();

    final field = find.byKey(const Key('studio-playtest-command-field'));
    expect(field, findsOneWidget);
    expect(find.text('npm run dev'), findsOneWidget);
    expect(find.byKey(const Key('studio-playtest-btn')), findsOneWidget);
  });

  testWidgets('ReviewDiffView shows asset dropdown when assets exist', (
    tester,
  ) async {
    final asset = _asset(
      id: 'ast_hero',
      relPath: 'assets/models/hero.glb',
      kind: 'model_3d',
    );
    await tester.pumpWidget(
      _wrap(
        ReviewDiffView(
          client: null,
          projectId: 'proj_1',
          assets: [asset],
        ),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('review-asset-select')), findsOneWidget);
    expect(find.text('assets/models/hero.glb'), findsOneWidget);
  });

  testWidgets('StudioChatView shows dismissible context chip', (tester) async {
    var dismissed = false;
    const project = StudioProjectInfo(
      id: 'proj_1',
      name: 'Demo Game',
      rootPath: '/tmp/demo',
      studioKind: 'game',
      modules: ['game'],
      createdAtMs: 0,
      updatedAtMs: 0,
    );
    await tester.pumpWidget(
      _wrap(
        StudioChatView(
          client: null,
          project: project,
          surfaceScope: 'game_3d',
          activeContextLabel: '3D Viewport · assets/models/hero.glb',
          onDismissContext: () => dismissed = true,
        ),
      ),
    );
    await tester.pumpAndSettle();

    final chip = find.byKey(const Key('studio-chat-context-chip'));
    expect(chip, findsOneWidget);
    expect(
      find.text('Context: 3D Viewport · assets/models/hero.glb'),
      findsOneWidget,
    );

    final dismissBtn = find.byKey(const Key('studio-chat-context-dismiss'));
    expect(dismissBtn, findsOneWidget);
    await tester.tap(dismissBtn);
    await tester.pumpAndSettle();
    expect(dismissed, isTrue);
    expect(find.byKey(const Key('studio-chat-context-chip')), findsNothing);

    final readdBtn = find.byKey(const Key('studio-chat-context-readd'));
    expect(readdBtn, findsOneWidget);
    await tester.tap(readdBtn);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('studio-chat-context-chip')), findsOneWidget);
    expect(find.byKey(const Key('studio-chat-context-readd')), findsNothing);
  });
}
