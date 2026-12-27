import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/studio_api_client.dart';
import 'package:meerai_desktop/features/studio/studio_controller.dart';
import 'package:meerai_desktop/features/studio/studio_left_rail.dart';
import 'package:meerai_desktop/features/studio/viewports/studio_file_workspace_view.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/workspace_files_panel.dart';

StudioProjectInfo _testProject(String rootPath) {
  return StudioProjectInfo(
    id: 'proj-1',
    name: 'Demo Studio',
    rootPath: rootPath,
    studioKind: 'design',
    modules: const ['design', 'dev'],
    createdAtMs: 0,
    updatedAtMs: 0,
  );
}

Widget _wrap(Widget child) {
  return MaterialApp(
    theme: buildAppTheme(Brightness.dark),
    home: Scaffold(body: child),
  );
}

Future<void> _flushFileIo(WidgetTester tester) async {
  for (var i = 0; i < 8; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 10)),
    );
    await tester.pump();
    if (i > 0 && find.byType(CircularProgressIndicator).evaluate().isEmpty) {
      break;
    }
  }
}

void main() {
  testWidgets(
    'StudioFileWorkspaceView previews markdown, switches to Edit/Split, and saves to disk',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_ws_md_');
      addTearDown(() => dir.deleteSync(recursive: true));
      final mdFile = File('${dir.path}/README.md')
        ..writeAsStringSync('# Hello Studio\n\nInitial body.\n');

      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      await controller.openFilePreview('README.md');

      await tester.pumpWidget(
        _wrap(
          ListenableBuilder(
            listenable: controller,
            builder: (_, _) => StudioFileWorkspaceView(
              controller: controller,
              project: project,
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      expect(find.byType(WorkspaceFilesPanel), findsNothing);
      expect(
        find.byKey(const Key('studio-file-markdown-preview-README.md')),
        findsOneWidget,
      );
      expect(find.text('Hello Studio'), findsOneWidget);
      expect(find.byKey(const Key('studio-file-mode-source')), findsOneWidget);
      expect(find.byKey(const Key('studio-file-mode-edit')), findsNothing);
      expect(find.byKey(const Key('studio-file-save-btn')), findsNothing);
      expect(find.byKey(const Key('studio-file-unlock-btn')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-file-mode-source')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-file-code-preview-README.md')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('studio-file-editor-README.md')), findsNothing);

      await tester.tap(find.byKey(const Key('studio-file-unlock-btn')));
      await tester.pumpAndSettle();
      expect(controller.isWorkspaceLocked, isFalse);
      expect(find.byKey(const Key('studio-file-mode-edit')), findsOneWidget);
      expect(find.byKey(const Key('studio-file-mode-split')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-file-mode-split')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('studio-file-editor-README.md')), findsOneWidget);
      expect(
        find.byKey(const Key('studio-file-markdown-preview-README.md')),
        findsOneWidget,
      );

      await tester.tap(find.byKey(const Key('studio-file-mode-edit')));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.descendant(
          of: find.byKey(const Key('studio-file-editor-README.md')),
          matching: find.byType(TextField),
        ),
        '# Updated Title\n\nSaved body.\n',
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('studio-file-save-btn')));
      await _flushFileIo(tester);
      await tester.pumpAndSettle();
      expect(mdFile.readAsStringSync(), '# Updated Title\n\nSaved body.\n');

      controller.dispose();
    },
  );

  testWidgets(
    'Workspace lock applies across .rs and .ts files and confirms discarding dirty edits',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_ws_lock_');
      addTearDown(() => dir.deleteSync(recursive: true));
      Directory('${dir.path}/src').createSync(recursive: true);
      File('${dir.path}/src/main.rs')
          .writeAsStringSync('fn main() {\n    println!("hi");\n}\n');
      File('${dir.path}/src/app.ts')
          .writeAsStringSync('export const ok = true;\n');

      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      await controller.openFilePreview('src/main.rs');

      await tester.pumpWidget(
        _wrap(
          ListenableBuilder(
            listenable: controller,
            builder: (_, _) => StudioFileWorkspaceView(
              controller: controller,
              project: project,
              onToggleWorkspaceLock: () async {
                if (controller.isWorkspaceLocked) {
                  controller.setWorkspaceEditMode(
                    StudioWorkspaceEditMode.editing,
                  );
                  return;
                }
                if (controller.hasDirtyFiles) {
                  final discard = await showDialog<bool>(
                    context: tester.element(
                      find.byKey(const Key('studio-file-workspace-view')),
                    ),
                    builder: (ctx) => AlertDialog(
                      title: const Text('Lock workspace?'),
                      actions: [
                        TextButton(
                          onPressed: () => Navigator.pop(ctx, false),
                          child: const Text('Cancel'),
                        ),
                        FilledButton(
                          key: const Key('test-confirm-discard-lock'),
                          onPressed: () => Navigator.pop(ctx, true),
                          child: const Text('Discard & Lock'),
                        ),
                      ],
                    ),
                  );
                  if (discard != true) return;
                }
                controller.setWorkspaceEditMode(
                  StudioWorkspaceEditMode.readOnly,
                );
              },
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      expect(
        find.byKey(const Key('studio-file-code-preview-src/main.rs')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('studio-file-editor-src/main.rs')), findsNothing);
      expect(find.byKey(const Key('studio-file-unlock-btn')), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-file-unlock-btn')));
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-file-editor-src/main.rs')),
        findsOneWidget,
      );

      await controller.openFilePreview('src/app.ts', pin: true);
      await tester.pump();
      await _flushFileIo(tester);
      await tester.pumpAndSettle();
      expect(
        find.byKey(const Key('studio-file-editor-src/app.ts')),
        findsOneWidget,
      );

      await tester.enterText(
        find.descendant(
          of: find.byKey(const Key('studio-file-editor-src/app.ts')),
          matching: find.byType(TextField),
        ),
        'export const ok = false;\n',
      );
      await tester.pumpAndSettle();
      expect(controller.hasDirtyFiles, isTrue);

      controller.setWorkspaceEditMode(StudioWorkspaceEditMode.readOnly);
      await tester.pumpAndSettle();
      expect(controller.isWorkspaceLocked, isTrue);
      expect(controller.hasDirtyFiles, isFalse);
      expect(
        find.byKey(const Key('studio-file-code-preview-src/app.ts')),
        findsOneWidget,
      );
      expect(find.byKey(const Key('studio-file-editor-src/app.ts')), findsNothing);
      expect(find.text('export const ok = true;'), findsOneWidget);

      controller.dispose();
    },
  );

  testWidgets(
    'StudioFileWorkspaceView renders visual swatches for .tokens.json and artboard for .design.json',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_ws_design_');
      addTearDown(() => dir.deleteSync(recursive: true));
      Directory('${dir.path}/assets/design').createSync(recursive: true);
      File('${dir.path}/assets/design/theme.tokens.json').writeAsStringSync(
        '{"color":{"\$type":"color","brand":{"\$value":"#2563EB"},"surface":{"\$value":"#121216"}}}',
      );
      File('${dir.path}/assets/design/home.design.json').writeAsStringSync(
        '{"id":"home","artboards":[{"id":"main","name":"Home Screen","width":1280,"height":720,"background":"#0B0F17","root":{"id":"hero","kind":"container","direction":"column","padding":16,"children":[{"id":"cta","kind":"button","label":"Launch","background":"#2563EB","foreground":"#FFFFFF"}]}}]}',
      );

      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      await controller.openFilePreview('assets/design/theme.tokens.json');

      String? askedContext;
      await tester.pumpWidget(
        _wrap(
          ListenableBuilder(
            listenable: controller,
            builder: (_, _) => StudioFileWorkspaceView(
              controller: controller,
              project: project,
              onAskAiWithContext: (ctx, {prompt, roleId}) => askedContext = ctx,
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('design-tokens-preview-panel')), findsOneWidget);
      expect(
        find.byKey(const Key('design-token-swatch-color.brand')),
        findsOneWidget,
      );
      expect(find.text('Studio'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-file-ask-ai-btn')));
      await tester.pumpAndSettle();
      expect(askedContext, 'File · assets/design/theme.tokens.json');

      await controller.openFilePreview('assets/design/home.design.json', pin: true);
      await _flushFileIo(tester);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('design-canvas-preview-panel')), findsOneWidget);
      expect(find.text('Home Screen'), findsOneWidget);
      expect(find.text('Launch'), findsOneWidget);

      controller.dispose();
    },
  );

  testWidgets(
    'StudioLeftRail groups assets by category and opens asset in unified file workspace',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_rail_assets_');
      addTearDown(() => dir.deleteSync(recursive: true));
      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      controller.assets = const [
        StudioAssetInfo(
          id: 'a1',
          projectId: 'proj-1',
          relPath: 'assets/design/palette.tokens.json',
          kind: 'design_tokens',
          contentSha256: 'abc',
          sizeBytes: 120,
          metadataJson: '{}',
          diagnosticsJson: '[]',
          parseState: 'ok',
          updatedAtMs: 0,
        ),
        StudioAssetInfo(
          id: 'a2',
          projectId: 'proj-1',
          relPath: 'assets/models/ship.glb',
          kind: 'model_3d',
          contentSha256: 'def',
          sizeBytes: 2048,
          metadataJson: '{}',
          diagnosticsJson: '[]',
          parseState: 'warning',
          updatedAtMs: 0,
        ),
      ];
      final searchCtrl = TextEditingController();
      addTearDown(searchCtrl.dispose);

      await tester.pumpWidget(
        _wrap(
          SizedBox(
            width: 260,
            height: 760,
            child: StudioLeftRail(
              controller: controller,
              project: project,
              assetSearchController: searchCtrl,
              explorerTab: 1,
              onExplorerTabChanged: (_) {},
              threadsForScope: (_) => const [],
              activeThreadByScope: const {},
              chatSidebarOpen: false,
              onNewProject: () {},
              onOpenExistingProject: () {},
              onRevealFolder: (_) {},
              onRenameProject: (_) {},
              onConfirmRemoveProject: (_) {},
              onCreateSession: (_) {},
              onSelectSession: (_, _) {},
              onDeleteSession: (_, _) {},
              onOpenProjectSettings: () {},
              categoryIconFor: (_) => Icons.widgets_outlined,
              onCreateStudioFile: (_) {},
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(const Key('studio-asset-group-Design & UI')), findsOneWidget);
      expect(find.byKey(const Key('studio-asset-group-3D & Spatial')), findsOneWidget);
      expect(find.text('Tokens'), findsOneWidget);
      expect(find.text('3D'), findsOneWidget);

      await tester.tap(find.byKey(const Key('studio-asset-row-a1')));
      await tester.pump(const Duration(milliseconds: 350));
      await tester.pumpAndSettle();
      expect(controller.activeTab, 'files');
      expect(controller.activeFilePath, 'assets/design/palette.tokens.json');

      controller.dispose();
    },
  );

  testWidgets(
    'StudioFileWorkspaceView uses light background with dark foreground in light mode',
    (tester) async {
      final dir = Directory.systemTemp.createTempSync('studio_ws_light_');
      addTearDown(() => dir.deleteSync(recursive: true));
      File('${dir.path}/main.rs')
          .writeAsStringSync('fn main() {\n    println!("hello");\n}\n');

      final project = _testProject(dir.path);
      final controller = StudioController();
      controller.projects = [project];
      controller.activeProjectId = project.id;
      await controller.openFilePreview('main.rs');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.light),
          home: Scaffold(
            body: ListenableBuilder(
              listenable: controller,
              builder: (_, _) => StudioFileWorkspaceView(
                controller: controller,
                project: project,
              ),
            ),
          ),
        ),
      );
      await _flushFileIo(tester);
      await tester.pumpAndSettle();

      final previewContainer = tester.widget<Container>(
        find.byKey(const Key('studio-file-code-preview-main.rs')),
      );
      expect(previewContainer.color, AppColors.light.background);
      expect(previewContainer.color, isNot(AppColors.light.codeStage));

      await tester.tap(find.byKey(const Key('studio-file-unlock-btn')));
      await tester.pumpAndSettle();

      final editorContainer = tester.widget<Container>(
        find.byKey(const Key('studio-file-editor-main.rs')),
      );
      expect(editorContainer.color, AppColors.light.background);
      expect(editorContainer.color, isNot(AppColors.light.codeStage));

      final editorField = tester.widget<TextField>(
        find.descendant(
          of: find.byKey(const Key('studio-file-editor-main.rs')),
          matching: find.byType(TextField),
        ),
      );
      expect(editorField.style?.color, AppColors.light.foreground);

      controller.dispose();
    },
  );
}
