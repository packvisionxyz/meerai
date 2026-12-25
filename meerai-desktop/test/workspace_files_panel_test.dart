import 'dart:async';
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/features/agent/workspace_files_panel.dart';
import 'package:meerai_desktop/shell/file_ops_service.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/workspace_file_operations.dart';
import 'package:path/path.dart' as p;

class FakeDesktopFileOpsService extends DesktopFileOpsService {
  List<String> clipboardPaths = <String>[];
  FileClipboardOperation clipboardOperation = FileClipboardOperation.copy;
  int changeCount = 0;
  final List<String> revealedPaths = <String>[];
  final List<String> trashedPaths = <String>[];
  bool trashSucceeds = true;

  void seedExternalClipboard({
    required List<String> paths,
    FileClipboardOperation operation = FileClipboardOperation.copy,
  }) {
    clipboardPaths = List<String>.from(paths);
    clipboardOperation = operation;
    changeCount++;
  }

  @override
  Future<FileClipboardWriteResult> writeFileClipboard({
    required List<String> paths,
    required FileClipboardOperation operation,
  }) async {
    clipboardPaths = List<String>.from(paths);
    clipboardOperation = operation;
    changeCount++;
    return FileClipboardWriteResult(ok: true, changeCount: changeCount);
  }

  @override
  Future<FileClipboardPayload> readFileClipboard() async {
    return FileClipboardPayload(
      paths: List<String>.from(clipboardPaths),
      operation: clipboardOperation,
      changeCount: changeCount,
    );
  }

  @override
  Future<bool> clearFileClipboardIfUnchanged(int? expected) async {
    if (expected != null && expected == changeCount) {
      clipboardPaths = <String>[];
      clipboardOperation = FileClipboardOperation.copy;
      changeCount++;
      return true;
    }
    return false;
  }

  @override
  Future<bool> revealInFileManager(String path) async {
    revealedPaths.add(path);
    return true;
  }

  @override
  Future<bool> moveToTrash(String path) async {
    if (!trashSucceeds) return false;
    trashedPaths.add(path);
    final type = FileSystemEntity.typeSync(path, followLinks: false);
    if (type == FileSystemEntityType.directory) {
      await Directory(path).delete(recursive: true);
    } else if (type == FileSystemEntityType.file) {
      await File(path).delete();
    } else if (type == FileSystemEntityType.link) {
      await Link(path).delete();
    }
    return true;
  }
}

Future<void> _pumpUntilFound(WidgetTester tester, Finder finder) async {
  for (var i = 0; i < 40; i++) {
    await tester.pump(const Duration(milliseconds: 20));
    if (finder.evaluate().isNotEmpty) return;
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 20)),
    );
  }
}

void main() {
  test('formatWorkspaceFileSize and date helpers format values cleanly', () {
    expect(formatWorkspaceFileSize(0), '0 B');
    expect(formatWorkspaceFileSize(512), '512 B');
    expect(formatWorkspaceFileSize(2048), '2.0 KB');
    expect(formatWorkspaceFileSize(200 * 1024), '200 KB');
    expect(formatWorkspaceFileSize(3 * 1024 * 1024), '3.0 MB');

    final now = DateTime(2026, 12, 25, 14, 30);
    expect(
      formatWorkspaceDateCompact(DateTime(2026, 12, 25, 9, 5), now: now),
      'Today 09:05',
    );
    expect(
      formatWorkspaceDateCompact(DateTime(2026, 11, 4, 18, 22), now: now),
      'Nov 4, 18:22',
    );
    expect(
      formatWorkspaceDateCompact(DateTime(2025, 1, 2, 10, 0), now: now),
      '2025-01-02',
    );
    expect(
      formatWorkspaceDateFull(DateTime(2026, 12, 25, 9, 5, 7)),
      '2026-12-25 09:05:07',
    );
  });

  testWidgets(
    'WorkspaceFilesPanel navigates directories, toggles hidden files, shows metadata, filters, sorts, and blocks escaping symlinks',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1000, 700));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory rootDir;
      late Directory outsideDir;
      await tester.runAsync(() async {
        rootDir = await Directory.systemTemp.createTemp('meerai_files_ws_');
        outsideDir = await Directory.systemTemp.createTemp('meerai_files_out_');
        await Directory(p.join(rootDir.path, 'src')).create();
        await Directory(p.join(rootDir.path, '.hidden_dir')).create();
        await File(p.join(rootDir.path, '.env')).writeAsString('SECRET=1\n');
        await File(p.join(rootDir.path, 'README.md')).writeAsString(
          '# Workspace Title\n\nHello markdown.\n',
        );
        await File(p.join(rootDir.path, 'big.txt')).writeAsString('a' * 2048);
        await File(p.join(rootDir.path, 'small.txt')).writeAsString('hi\n');
        await File(p.join(rootDir.path, 'blob.bin')).writeAsBytes([
          0x00,
          0x01,
          0x02,
          0x03,
        ]);
        await File(p.join(rootDir.path, 'src', 'main.dart')).writeAsString(
          'void main() {\n  print("ok");\n}\n',
        );
        await File(p.join(outsideDir.path, 'secret.txt')).writeAsString('nope');
        if (!Platform.isWindows) {
          await Link(
            p.join(rootDir.path, 'escape_dir'),
          ).create(outsideDir.path);
          await Link(
            p.join(rootDir.path, 'escape.txt'),
          ).create(p.join(outsideDir.path, 'secret.txt'));
        }
      });
      addTearDown(() async {
        await tester.runAsync(() async {
          if (await rootDir.exists()) await rootDir.delete(recursive: true);
          if (await outsideDir.exists()) {
            await outsideDir.delete(recursive: true);
          }
        });
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(workspaceRoot: rootDir.path),
          ),
        ),
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-entry-src')));

      expect(find.byKey(const Key('files-entry-src')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-README.md')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-.env')), findsNothing);
      expect(find.byKey(const Key('files-entry-.hidden_dir')), findsNothing);
      expect(find.textContaining('2 hidden'), findsOneWidget);
      expect(find.text('2.0 KB'), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-toggle-hidden')));
      await tester.pump();
      expect(find.byKey(const Key('files-entry-.env')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-.hidden_dir')), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-entry-README.md')));
      await _pumpUntilFound(tester, find.text('Workspace Title'));
      expect(find.byKey(const Key('files-viewer-metadata')), findsOneWidget);
      expect(find.textContaining('4 lines'), findsOneWidget);
      expect(find.byKey(const Key('files-md-mode-toggle')), findsOneWidget);
      expect(find.text('Workspace Title'), findsOneWidget);

      await tester.tap(find.text('Source'));
      await tester.pump();
      expect(find.text('# Workspace Title', findRichText: true), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-entry-blob.bin')));
      await _pumpUntilFound(tester, find.text('Binary file'));
      expect(find.text('Binary file'), findsOneWidget);

      await tester.enterText(find.byKey(const Key('files-filter-input')), 'big');
      await tester.pump();
      expect(find.byKey(const Key('files-entry-big.txt')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-small.txt')), findsNothing);

      await tester.enterText(find.byKey(const Key('files-filter-input')), '');
      await tester.pump();

      await tester.tap(find.byKey(const Key('files-sort-menu')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('files-sort-size')));
      await tester.pumpAndSettle();
      final bigTop = tester.getTopLeft(find.byKey(const Key('files-entry-big.txt'))).dy;
      final smallTop = tester.getTopLeft(find.byKey(const Key('files-entry-small.txt'))).dy;
      expect(bigTop, lessThan(smallTop));

      if (!Platform.isWindows) {
        await tester.tap(find.byKey(const Key('files-entry-escape_dir')));
        await _pumpUntilFound(
          tester,
          find.textContaining('outside the workspace'),
        );
        expect(find.textContaining('outside the workspace'), findsOneWidget);

        await tester.tap(find.byKey(const Key('files-entry-escape.txt')));
        await _pumpUntilFound(
          tester,
          find.textContaining('outside the workspace root'),
        );
        expect(
          find.textContaining('outside the workspace root'),
          findsOneWidget,
        );
      }

      await tester.tap(find.byKey(const Key('files-entry-src')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-src/main.dart')),
      );
      expect(find.byKey(const Key('files-entry-src/main.dart')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-README.md')), findsOneWidget);

      final srcNameLeft = tester
          .getTopLeft(
            find.descendant(
              of: find.byKey(const Key('files-entry-src')),
              matching: find.text('src'),
            ),
          )
          .dx;
      final childNameLeft = tester
          .getTopLeft(
            find.descendant(
              of: find.byKey(const Key('files-entry-src/main.dart')),
              matching: find.text('main.dart'),
            ),
          )
          .dx;
      expect(childNameLeft, greaterThan(srcNameLeft));

      await tester.enterText(find.byKey(const Key('files-filter-input')), 'main');
      await tester.pump();
      expect(find.byKey(const Key('files-entry-src')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-src/main.dart')), findsOneWidget);
      expect(find.byKey(const Key('files-entry-small.txt')), findsNothing);
      await tester.enterText(find.byKey(const Key('files-filter-input')), '');
      await tester.pump();

      await tester.tap(find.byKey(const Key('files-entry-src')));
      await tester.pump();
      expect(find.byKey(const Key('files-entry-src/main.dart')), findsNothing);

      await tester.tap(find.byKey(const Key('files-entry-src')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-src/main.dart')),
      );
      await tester.tap(find.byKey(const Key('files-collapse-all-button')));
      await tester.pump();
      expect(find.byKey(const Key('files-entry-src/main.dart')), findsNothing);
    },
  );

  test('buildWorkspaceGitStatusMap normalizes renames and rolls up folder priority', () {
    final map = buildWorkspaceGitStatusMap(const [
      AgentFileChange(status: '??', path: './lib/new.dart', unstaged: true),
      AgentFileChange(status: 'M', path: 'lib/a/mod.dart', unstaged: true),
      AgentFileChange(status: 'D', path: 'lib/b/del.dart', staged: true),
      AgentFileChange(
        status: 'R',
        path: 'old/file.dart -> moved/file.dart',
        staged: true,
      ),
    ]);

    expect(map.files['lib/new.dart']?.badge, 'U');
    expect(map.files['lib/a/mod.dart']?.badge, 'M');
    expect(map.files['lib/b/del.dart']?.badge, 'D');
    expect(map.files['moved/file.dart']?.badge, 'R');
    expect(map.files.containsKey('old/file.dart'), isFalse);
    expect(map.dirs['lib/a'], WorkspaceGitStatus.modified);
    expect(map.dirs['lib/b'], WorkspaceGitStatus.deleted);
    expect(map.dirs['lib'], WorkspaceGitStatus.deleted);
    expect(map.dirs['moved'], WorkspaceGitStatus.renamed);
  });

  testWidgets(
    'WorkspaceFilesPanel shows git status badges, folder dot, metadata, and diff action',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1000, 700));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory rootDir;
      await tester.runAsync(() async {
        rootDir = await Directory.systemTemp.createTemp('meerai_files_git_');
        await Directory(p.join(rootDir.path, 'src')).create();
        await File(p.join(rootDir.path, 'README.md')).writeAsString('# Title\n');
        await File(p.join(rootDir.path, 'small.txt')).writeAsString('hi\n');
        await File(p.join(rootDir.path, 'src', 'main.dart')).writeAsString(
          'void main() {}\n',
        );
      });
      addTearDown(() async {
        await tester.runAsync(() async {
          if (await rootDir.exists()) await rootDir.delete(recursive: true);
        });
      });

      String? openedDiff;
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(
              workspaceRoot: rootDir.path,
              gitChanges: const [
                AgentFileChange(status: 'A', path: 'README.md', staged: true),
                AgentFileChange(
                  status: '??',
                  path: 'small.txt',
                  unstaged: true,
                ),
                AgentFileChange(
                  status: 'M',
                  path: 'src/main.dart',
                  unstaged: true,
                ),
              ],
              onOpenInDiff: (path) => openedDiff = path,
            ),
          ),
        ),
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-entry-src')));

      expect(find.byKey(const Key('files-git-dir-src')), findsOneWidget);
      expect(
        tester
            .widget<Text>(find.byKey(const Key('files-git-status-README.md')))
            .data,
        'A',
      );
      expect(
        tester
            .widget<Text>(find.byKey(const Key('files-git-status-small.txt')))
            .data,
        'U',
      );
      expect(find.textContaining('3 changed'), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-entry-README.md')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-open-diff-button')));
      expect(find.textContaining('Git: Added (staged)'), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-open-diff-button')));
      await tester.pump();
      expect(openedDiff, 'README.md');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(
              workspaceRoot: rootDir.path,
              gitChanges: const [],
              onOpenInDiff: (path) => openedDiff = path,
            ),
          ),
        ),
      );
      await tester.pump();
      expect(find.byKey(const Key('files-git-dir-src')), findsNothing);
      expect(find.byKey(const Key('files-git-status-README.md')), findsNothing);
      expect(find.byKey(const Key('files-open-diff-button')), findsNothing);
    },
  );

  test('GitIgnoreMatcher handles wildcards, negation, dir-only, anchoring, double-star, and nested rules', () {
    final matcher = GitIgnoreMatcher.parse(const [
      (
        baseDir: '',
        content: '''
# comment line

*.log
!keep.log
build/
/dist
**/*.tmp
''',
      ),
      (
        baseDir: 'src',
        content: '*.gen.dart\n',
      ),
    ]);

    expect(matcher.isIgnored('debug.log', isDirectory: false), isTrue);
    expect(matcher.isIgnored('src/app.log', isDirectory: false), isTrue);
    expect(matcher.isIgnored('keep.log', isDirectory: false), isFalse);
    expect(matcher.isIgnored('build', isDirectory: true), isTrue);
    expect(matcher.isIgnored('build', isDirectory: false), isFalse);
    expect(matcher.isIgnored('dist', isDirectory: true), isTrue);
    expect(matcher.isIgnored('src/dist', isDirectory: true), isFalse);
    expect(matcher.isIgnored('a.tmp', isDirectory: false), isTrue);
    expect(matcher.isIgnored('a/b/c.tmp', isDirectory: false), isTrue);
    expect(matcher.isIgnored('src/foo.gen.dart', isDirectory: false), isTrue);
    expect(matcher.isIgnored('lib/foo.gen.dart', isDirectory: false), isFalse);
  });

  testWidgets(
    'WorkspaceFilesPanel fades gitignored files, folders, and expanded children',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1000, 700));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory rootDir;
      await tester.runAsync(() async {
        rootDir = await Directory.systemTemp.createTemp('meerai_gitignore_');
        await Directory(p.join(rootDir.path, 'build')).create();
        await Directory(p.join(rootDir.path, 'src')).create();
        await File(p.join(rootDir.path, '.gitignore')).writeAsString(
          'build/\n*.log\n!keep.log\n',
        );
        await File(p.join(rootDir.path, 'src', '.gitignore')).writeAsString(
          '*.gen.dart\n',
        );
        await File(p.join(rootDir.path, 'build', 'out.txt')).writeAsString('x');
        await File(p.join(rootDir.path, 'debug.log')).writeAsString('log');
        await File(p.join(rootDir.path, 'keep.log')).writeAsString('keep');
        await File(p.join(rootDir.path, 'README.md')).writeAsString('# Hi\n');
        await File(p.join(rootDir.path, 'src', 'main.dart')).writeAsString('');
        await File(p.join(rootDir.path, 'src', 'foo.gen.dart')).writeAsString('');
      });
      addTearDown(() async {
        await tester.runAsync(() async {
          if (await rootDir.exists()) await rootDir.delete(recursive: true);
        });
      });

      double opacityFor(String rel) => tester
          .widget<Opacity>(
            find.descendant(
              of: find.byKey(Key('files-entry-$rel')),
              matching: find.byType(Opacity),
            ),
          )
          .opacity;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(workspaceRoot: rootDir.path),
          ),
        ),
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-entry-build')));

      expect(opacityFor('build'), lessThan(0.6));
      expect(opacityFor('debug.log'), lessThan(0.6));
      expect(opacityFor('keep.log'), 1.0);
      expect(opacityFor('README.md'), 1.0);

      await tester.tap(find.byKey(const Key('files-entry-build')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-build/out.txt')),
      );
      expect(opacityFor('build/out.txt'), lessThan(0.6));

      await tester.tap(find.byKey(const Key('files-entry-src')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-src/foo.gen.dart')),
      );
      expect(opacityFor('src/foo.gen.dart'), lessThan(0.6));
      expect(opacityFor('src/main.dart'), 1.0);

      await tester.tap(find.byKey(const Key('files-entry-debug.log')));
      await _pumpUntilFound(tester, find.textContaining('Git: Ignored'));
      expect(find.textContaining('Git: Ignored'), findsOneWidget);
    },
  );

  testWidgets(
    'WorkspaceFilesPanel openRequest opens nested file with line highlight, opens directory, and rejects escape',
    (tester) async {
      final rootDir = Directory.systemTemp.createTempSync('meerai_open_req_');
      addTearDown(() => rootDir.deleteSync(recursive: true));
      final nestedDir = Directory('${rootDir.path}/.hidden/sub')
        ..createSync(recursive: true);
      final targetFile = File('${nestedDir.path}/notes.md')
        ..writeAsStringSync('line 1\nline 2\nline 3 target\nline 4\n');
      expect(targetFile.existsSync(), isTrue);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(
              workspaceRoot: rootDir.path,
              openRequest: const WorkspaceFileOpenRequest(
                requestId: 1,
                path: '.hidden/sub/notes.md',
                line: 3,
              ),
            ),
          ),
        ),
      );
      await _pumpUntilFound(tester, find.textContaining('line 3 target'));
      expect(find.textContaining('line 3 target'), findsOneWidget);
      expect(find.byKey(const Key('files-viewer-metadata')), findsOneWidget);

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(
              workspaceRoot: rootDir.path,
              openRequest: const WorkspaceFileOpenRequest(
                requestId: 2,
                path: '.hidden/sub/',
              ),
            ),
          ),
        ),
      );
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-.hidden/sub/notes.md')),
      );
      expect(
        find.byKey(const Key('files-entry-.hidden/sub/notes.md')),
        findsOneWidget,
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(
              workspaceRoot: rootDir.path,
              openRequest: const WorkspaceFileOpenRequest(
                requestId: 3,
                path: '../outside.txt',
              ),
            ),
          ),
        ),
      );
      await _pumpUntilFound(
        tester,
        find.textContaining('Could not find "../outside.txt" in workspace.'),
      );
      expect(
        find.textContaining('Could not find "../outside.txt" in workspace.'),
        findsOneWidget,
      );
    },
  );

  testWidgets(
    'WorkspaceFilesPanel directory tree resizes by drag and resets on double tap',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1100, 700));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      final rootDir = Directory.systemTemp.createTempSync('meerai_resize_tree_');
      addTearDown(() => rootDir.deleteSync(recursive: true));
      File('${rootDir.path}/README.md').writeAsStringSync('# Resize\n');

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(workspaceRoot: rootDir.path),
          ),
        ),
      );
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-README.md')),
      );

      final initialWidth = tester
          .getSize(find.byKey(const Key('files-tree-resizable')))
          .width;
      expect(initialWidth, 280);

      await tester.drag(
        find.byKey(const Key('files-tree-resize-handle')),
        const Offset(80, 0),
      );
      await tester.pump();
      final resizedWidth = tester
          .getSize(find.byKey(const Key('files-tree-resizable')))
          .width;
      expect(resizedWidth, greaterThan(initialWidth));

      await tester.tap(find.byKey(const Key('files-tree-resize-handle')));
      await tester.pump(const Duration(milliseconds: 40));
      await tester.tap(find.byKey(const Key('files-tree-resize-handle')));
      await tester.pump(const Duration(milliseconds: 200));
      final resetWidth = tester
          .getSize(find.byKey(const Key('files-tree-resizable')))
          .width;
      expect(resetWidth, 280);
    },
  );

  test('workspace_file_operations helpers validate names, compute copy names, and guard descendants', () async {
    expect(validateWorkspaceEntryName('valid.dart'), isNull);
    expect(validateWorkspaceEntryName(''), isNotNull);
    expect(validateWorkspaceEntryName('   '), isNotNull);
    expect(validateWorkspaceEntryName('.'), isNotNull);
    expect(validateWorkspaceEntryName('..'), isNotNull);
    expect(validateWorkspaceEntryName('a/b'), isNotNull);
    expect(validateWorkspaceEntryName(r'a\b'), isNotNull);

    expect(parseWorkspaceCreateRelativePath('a/b/c.dart').segments, ['a', 'b', 'c.dart']);
    expect(parseWorkspaceCreateRelativePath('/abs').error, isNotNull);
    expect(parseWorkspaceCreateRelativePath('a/').error, isNotNull);
    expect(parseWorkspaceCreateRelativePath('a/../b').error, isNotNull);
    expect(parseWorkspaceCreateRelativePath('a//b').error, isNotNull);

    expect(
      renameSelectionForName('README.md', isDirectory: false),
      const TextSelection(baseOffset: 0, extentOffset: 6),
    );
    expect(
      renameSelectionForName('.env', isDirectory: false),
      const TextSelection(baseOffset: 0, extentOffset: 4),
    );
    expect(
      renameSelectionForName('src.v2', isDirectory: true),
      const TextSelection(baseOffset: 0, extentOffset: 6),
    );

    final tmp = Directory.systemTemp.createTempSync('meerai_file_ops_unit_');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final sub = Directory(p.join(tmp.path, 'sub'))..createSync();
    expect(await isSameOrDescendantDir(tmp.path, tmp.path), isTrue);
    expect(await isSameOrDescendantDir(tmp.path, sub.path), isTrue);
    expect(await isSameOrDescendantDir(sub.path, tmp.path), isFalse);

    File(p.join(tmp.path, 'foo.dart')).writeAsStringSync('a');
    expect(
      computeNonCollidingCopyName(tmp.path, 'foo.dart', isDirectory: false),
      'foo copy.dart',
    );
    File(p.join(tmp.path, 'foo copy.dart')).writeAsStringSync('b');
    expect(
      computeNonCollidingCopyName(tmp.path, 'foo.dart', isDirectory: false),
      'foo copy 2.dart',
    );
    File(p.join(tmp.path, '.env')).writeAsStringSync('x');
    expect(
      computeNonCollidingCopyName(tmp.path, '.env', isDirectory: false),
      '.env copy',
    );
    expect(
      computeNonCollidingCopyName(tmp.path, 'sub', isDirectory: true),
      'sub copy',
    );
  });

  testWidgets(
    'WorkspaceFilesPanel hover button and right-click menu support copy paths, reveal, create, rename, and delete',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1100, 700));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final copiedTexts = <String>[];
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (call) async {
          if (call.method == 'Clipboard.setData') {
            final args = call.arguments as Map<Object?, Object?>;
            copiedTexts.add(args['text']?.toString() ?? '');
          }
          return null;
        },
      );
      addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          null,
        ),
      );

      late Directory rootDir;
      late Directory outsideDir;
      await tester.runAsync(() async {
        rootDir = await Directory.systemTemp.createTemp('meerai_ctx_menu_');
        outsideDir = await Directory.systemTemp.createTemp('meerai_ctx_out_');
        await Directory(p.join(rootDir.path, 'src')).create();
        await File(p.join(rootDir.path, 'alpha.txt')).writeAsString('alpha\n');
        await File(p.join(rootDir.path, 'src', 'index.dart')).writeAsString('// idx\n');
        await File(p.join(outsideDir.path, 'keep.txt')).writeAsString('keep\n');
        if (!Platform.isWindows) {
          await Link(p.join(rootDir.path, 'sym.txt'))
              .create(p.join(outsideDir.path, 'keep.txt'));
        }
      });
      addTearDown(() async {
        await tester.runAsync(() async {
          if (await rootDir.exists()) await rootDir.delete(recursive: true);
          if (await outsideDir.exists()) await outsideDir.delete(recursive: true);
        });
      });

      final fileOps = FakeDesktopFileOpsService();
      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(
              workspaceRoot: rootDir.path,
              fileOps: fileOps,
            ),
          ),
        ),
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-entry-alpha.txt')));

      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: Offset.zero);
      addTearDown(mouse.removePointer);
      await mouse.moveTo(
        tester.getCenter(find.byKey(const Key('files-entry-alpha.txt'))),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('files-entry-menu-alpha.txt')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-copy-path')));
      expect(find.byKey(const Key('files-menu-copy-path')), findsOneWidget);
      expect(find.byKey(const Key('files-menu-copy-relative-path')), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-menu-copy-relative-path')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump();
      expect(copiedTexts.last, 'alpha.txt');

      final canonicalRoot = await tester.runAsync(
        () => rootDir.resolveSymbolicLinks(),
      );
      await tester.tap(
        find.byKey(const Key('files-entry-alpha.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-copy-path')));
      await tester.tap(find.byKey(const Key('files-menu-copy-path')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump();
      expect(copiedTexts.last, p.join(canonicalRoot!, 'alpha.txt'));

      await tester.tap(
        find.byKey(const Key('files-entry-alpha.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-reveal')));
      await tester.tap(find.byKey(const Key('files-menu-reveal')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump();
      expect(fileOps.revealedPaths, [p.join(canonicalRoot, 'alpha.txt')]);

      await tester.tap(find.byKey(const Key('files-root-menu')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-new-file')));
      await tester.tap(find.byKey(const Key('files-menu-new-file')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-create-input')));
      await tester.enterText(
        find.byKey(const Key('files-create-input')),
        'nested/created.txt',
      );
      await tester.tap(find.byKey(const Key('files-create-confirm')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-nested/created.txt')),
      );
      expect(
        File(p.join(rootDir.path, 'nested', 'created.txt')).existsSync(),
        isTrue,
      );

      await tester.tap(find.byKey(const Key('files-root-menu')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-new-folder')));
      await tester.tap(find.byKey(const Key('files-menu-new-folder')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-create-input')));
      await tester.enterText(
        find.byKey(const Key('files-create-input')),
        'docs',
      );
      await tester.tap(find.byKey(const Key('files-create-confirm')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-entry-docs')));
      expect(Directory(p.join(rootDir.path, 'docs')).existsSync(), isTrue);

      await tester.tap(
        find.byKey(const Key('files-entry-alpha.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-rename')));
      await tester.tap(find.byKey(const Key('files-menu-rename')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-rename-input')));
      await tester.enterText(
        find.byKey(const Key('files-rename-input')),
        'beta.txt',
      );
      await tester.tap(find.byKey(const Key('files-rename-confirm')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-entry-beta.txt')));
      expect(File(p.join(rootDir.path, 'beta.txt')).existsSync(), isTrue);
      expect(File(p.join(rootDir.path, 'alpha.txt')).existsSync(), isFalse);

      await tester.tap(
        find.byKey(const Key('files-entry-beta.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-delete')));
      await tester.tap(find.byKey(const Key('files-menu-delete')));
      await _pumpUntilFound(tester, find.text('Cancel'));
      await tester.tap(find.text('Cancel'));
      await tester.pump(const Duration(milliseconds: 200));
      expect(File(p.join(rootDir.path, 'beta.txt')).existsSync(), isTrue);

      await tester.tap(
        find.byKey(const Key('files-entry-beta.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-delete')));
      await tester.tap(find.byKey(const Key('files-menu-delete')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-delete-confirm')));
      await tester.tap(find.byKey(const Key('files-delete-confirm')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 60)),
      );
      await tester.pump(const Duration(milliseconds: 200));
      expect(File(p.join(rootDir.path, 'beta.txt')).existsSync(), isFalse);
      expect(fileOps.trashedPaths, [p.join(canonicalRoot, 'beta.txt')]);

      if (!Platform.isWindows) {
        await tester.tap(
          find.byKey(const Key('files-entry-sym.txt')),
          buttons: kSecondaryMouseButton,
        );
        await _pumpUntilFound(tester, find.byKey(const Key('files-menu-delete')));
        await tester.tap(find.byKey(const Key('files-menu-delete')));
        await _pumpUntilFound(tester, find.byKey(const Key('files-delete-confirm')));
        await tester.tap(find.byKey(const Key('files-delete-confirm')));
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 60)),
        );
        await tester.pump(const Duration(milliseconds: 200));
        expect(
          FileSystemEntity.typeSync(
            p.join(rootDir.path, 'sym.txt'),
            followLinks: false,
          ),
          FileSystemEntityType.notFound,
        );
        expect(File(p.join(outsideDir.path, 'keep.txt')).existsSync(), isTrue);
      }
    },
  );

  testWidgets(
    'WorkspaceFilesPanel supports OS-compatible copy, cut, paste, dimming, overwrite confirmation, and external paste',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(1100, 700));
      addTearDown(() => tester.binding.setSurfaceSize(null));

      late Directory rootDir;
      late Directory externalDir;
      await tester.runAsync(() async {
        rootDir = await Directory.systemTemp.createTemp('meerai_ccp_ws_');
        externalDir = await Directory.systemTemp.createTemp('meerai_ccp_ext_');
        await Directory(p.join(rootDir.path, 'src')).create();
        await Directory(p.join(rootDir.path, 'dest')).create();
        await File(p.join(rootDir.path, 'note.txt')).writeAsString('hello\n');
        await File(p.join(rootDir.path, 'dest', 'collide.txt'))
            .writeAsString('old\n');
        await File(p.join(rootDir.path, 'collide.txt')).writeAsString('new\n');
        await File(p.join(externalDir.path, 'from_finder.txt'))
            .writeAsString('finder\n');
      });
      addTearDown(() async {
        await tester.runAsync(() async {
          if (await rootDir.exists()) await rootDir.delete(recursive: true);
          if (await externalDir.exists()) {
            await externalDir.delete(recursive: true);
          }
        });
      });

      final fileOps = FakeDesktopFileOpsService();
      double opacityFor(String rel) => tester
          .widget<Opacity>(
            find.descendant(
              of: find.byKey(Key('files-entry-$rel')),
              matching: find.byType(Opacity),
            ),
          )
          .opacity;

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: WorkspaceFilesPanel(
              workspaceRoot: rootDir.path,
              fileOps: fileOps,
            ),
          ),
        ),
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-entry-note.txt')));

      await tester.tap(
        find.byKey(const Key('files-entry-note.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-copy')));
      await tester.tap(find.byKey(const Key('files-menu-copy')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(fileOps.clipboardOperation, FileClipboardOperation.copy);

      await tester.tap(find.byKey(const Key('files-root-menu')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-paste')));
      await tester.tap(find.byKey(const Key('files-menu-paste')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-note copy.txt')),
      );
      expect(
        File(p.join(rootDir.path, 'note copy.txt')).readAsStringSync(),
        'hello\n',
      );

      await tester.tap(
        find.byKey(const Key('files-entry-note copy.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-cut')));
      await tester.tap(find.byKey(const Key('files-menu-cut')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(opacityFor('note copy.txt'), lessThan(0.6));

      await tester.tap(
        find.byKey(const Key('files-entry-src')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-paste')));
      await tester.tap(find.byKey(const Key('files-menu-paste')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-src/note copy.txt')),
      );
      expect(File(p.join(rootDir.path, 'note copy.txt')).existsSync(), isFalse);
      expect(
        File(p.join(rootDir.path, 'src', 'note copy.txt')).existsSync(),
        isTrue,
      );
      expect(opacityFor('src/note copy.txt'), 1.0);

      await tester.tap(
        find.byKey(const Key('files-entry-note.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-cut')));
      await tester.tap(find.byKey(const Key('files-menu-cut')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(opacityFor('note.txt'), lessThan(0.6));

      fileOps.seedExternalClipboard(
        paths: [p.join(externalDir.path, 'from_finder.txt')],
        operation: FileClipboardOperation.copy,
      );
      await tester.tap(find.byKey(const Key('files-root-menu')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-paste')));
      expect(opacityFor('note.txt'), 1.0);
      await tester.tap(find.byKey(const Key('files-menu-paste')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-from_finder.txt')),
      );
      expect(
        File(p.join(rootDir.path, 'from_finder.txt')).readAsStringSync(),
        'finder\n',
      );

      await tester.tap(
        find.byKey(const Key('files-entry-collide.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-cut')));
      await tester.tap(find.byKey(const Key('files-menu-cut')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump(const Duration(milliseconds: 120));

      await tester.tap(
        find.byKey(const Key('files-entry-dest')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-paste')));
      await tester.tap(find.byKey(const Key('files-menu-paste')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-paste-replace-confirm')),
      );
      await tester.tap(find.byKey(const Key('files-paste-replace-confirm')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-dest/collide.txt')),
      );
      expect(
        File(p.join(rootDir.path, 'dest', 'collide.txt')).readAsStringSync(),
        'new\n',
      );
      expect(File(p.join(rootDir.path, 'collide.txt')).existsSync(), isFalse);

      await tester.tap(
        find.byKey(const Key('files-entry-src')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-cut')));
      await tester.tap(find.byKey(const Key('files-menu-cut')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump(const Duration(milliseconds: 120));
      await tester.tap(
        find.byKey(const Key('files-entry-src')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-paste')));
      await tester.tap(find.byKey(const Key('files-menu-paste')));
      await _pumpUntilFound(
        tester,
        find.textContaining('Cannot paste "src" into itself.'),
      );
      expect(Directory(p.join(rootDir.path, 'src')).existsSync(), isTrue);
    },
  );

  testWidgets(
    'WorkspaceFilesPanel treeOnly mode renders at 240px with zero overflow and supports file menu actions',
    (tester) async {
      final rootDir = Directory.systemTemp.createTempSync('meerai_tree_only_');
      addTearDown(() {
        if (rootDir.existsSync()) rootDir.deleteSync(recursive: true);
      });
      final noteFile = File(p.join(rootDir.path, 'note.txt'))
        ..writeAsStringSync('hello');
      final fileOps = FakeDesktopFileOpsService();
      final selectedPaths = <String>[];
      String? copiedText;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (call) async {
          if (call.method == 'Clipboard.setData') {
            final args = call.arguments as Map<dynamic, dynamic>;
            copiedText = args['text'] as String?;
          }
          return null;
        },
      );
      addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          null,
        ),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 240,
              height: 680,
              child: WorkspaceFilesPanel(
                workspaceRoot: rootDir.path,
                displayMode: WorkspaceFilesDisplayMode.treeOnly,
                onFileSelected: selectedPaths.add,
                fileOps: fileOps,
              ),
            ),
          ),
        ),
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-entry-note.txt')));
      expect(tester.takeException(), isNull);

      await tester.tap(find.byKey(const Key('files-entry-note.txt')));
      await tester.pump(const Duration(milliseconds: 100));
      expect(selectedPaths, ['note.txt']);
      expect(find.byKey(const Key('files-entry-note.txt')), findsOneWidget);

      final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await gesture.addPointer(location: Offset.zero);
      addTearDown(gesture.removePointer);
      await gesture.moveTo(
        tester.getCenter(find.byKey(const Key('files-entry-note.txt'))),
      );
      await tester.pump(const Duration(milliseconds: 160));
      await tester.tap(find.byKey(const Key('files-entry-menu-note.txt')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-copy-path')));
      expect(find.byKey(const Key('files-menu-copy-relative-path')), findsOneWidget);
      expect(find.byKey(const Key('files-menu-copy')), findsOneWidget);
      expect(find.byKey(const Key('files-menu-cut')), findsOneWidget);
      expect(find.byKey(const Key('files-menu-paste')), findsOneWidget);
      expect(find.byKey(const Key('files-menu-rename')), findsOneWidget);
      expect(find.byKey(const Key('files-menu-delete')), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-menu-copy-path')));
      await tester.pump(const Duration(milliseconds: 160));
      expect(copiedText, isNotNull);
      expect(
        p.normalize(copiedText!),
        p.normalize(noteFile.resolveSymbolicLinksSync()),
      );

      await tester.tap(
        find.byKey(const Key('files-entry-note.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-copy')));
      await tester.tap(find.byKey(const Key('files-menu-copy')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      await tester.pump(const Duration(milliseconds: 160));
      await tester.tap(find.byKey(const Key('files-root-menu')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-paste')));
      await tester.tap(find.byKey(const Key('files-menu-paste')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-note copy.txt')),
      );

      await tester.tap(
        find.byKey(const Key('files-entry-note copy.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-rename')));
      await tester.tap(find.byKey(const Key('files-menu-rename')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-rename-input')));
      await tester.enterText(
        find.byKey(const Key('files-rename-input')),
        'renamed.txt',
      );
      await tester.tap(find.byKey(const Key('files-rename-confirm')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-renamed.txt')),
      );

      await tester.tap(
        find.byKey(const Key('files-entry-renamed.txt')),
        buttons: kSecondaryMouseButton,
      );
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-delete')));
      await tester.tap(find.byKey(const Key('files-menu-delete')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-delete-confirm')),
      );
      await tester.tap(find.byKey(const Key('files-delete-confirm')));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 50)),
      );
      await tester.pump(const Duration(milliseconds: 120));
      expect(File(p.join(rootDir.path, 'renamed.txt')).existsSync(), isFalse);
    },
  );

  testWidgets(
    'WorkspaceFilesPanel viewer header menu opens actions for the active file',
    (tester) async {
      final rootDir = Directory.systemTemp.createTempSync('meerai_viewer_menu_');
      addTearDown(() {
        if (rootDir.existsSync()) rootDir.deleteSync(recursive: true);
      });
      final targetFile = File(p.join(rootDir.path, 'readme.txt'))
        ..writeAsStringSync('hello viewer');
      final fileOps = FakeDesktopFileOpsService();
      String? copiedText;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (call) async {
          if (call.method == 'Clipboard.setData') {
            final args = call.arguments as Map<dynamic, dynamic>;
            copiedText = args['text'] as String?;
          }
          return null;
        },
      );
      addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          null,
        ),
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 960,
              height: 680,
              child: WorkspaceFilesPanel(
                workspaceRoot: rootDir.path,
                fileOps: fileOps,
              ),
            ),
          ),
        ),
      );
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-readme.txt')),
      );
      await tester.tap(find.byKey(const Key('files-entry-readme.txt')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-viewer-menu')));

      await tester.tap(find.byKey(const Key('files-viewer-menu')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-copy-path')));
      await tester.tap(find.byKey(const Key('files-menu-copy-path')));
      await tester.pump(const Duration(milliseconds: 120));
      expect(
        p.normalize(copiedText!),
        p.normalize(targetFile.resolveSymbolicLinksSync()),
      );

      await tester.tap(find.byKey(const Key('files-viewer-menu')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-menu-rename')));
      await tester.tap(find.byKey(const Key('files-menu-rename')));
      await _pumpUntilFound(tester, find.byKey(const Key('files-rename-input')));
      await tester.enterText(
        find.byKey(const Key('files-rename-input')),
        'guide.txt',
      );
      await tester.tap(find.byKey(const Key('files-rename-confirm')));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-guide.txt')),
      );
      expect(File(p.join(rootDir.path, 'guide.txt')).existsSync(), isTrue);
    },
  );

  testWidgets(
    'WorkspaceFilesPanel watches root and expanded dirs, reloads active file, cancels on collapse, and ignores .git for git refresh',
    (tester) async {
      final rootDir = Directory.systemTemp.createTempSync('meerai_watch_');
      addTearDown(() {
        if (rootDir.existsSync()) rootDir.deleteSync(recursive: true);
      });
      final subDir = Directory(p.join(rootDir.path, 'src'))..createSync();
      final readme = File(p.join(rootDir.path, 'README.md'))
        ..writeAsStringSync('v1 content');
      final canonicalRoot = rootDir.resolveSymbolicLinksSync();
      final canonicalSub = subDir.resolveSymbolicLinksSync();

      final controllers = <String, StreamController<FileSystemEvent>>{};
      final canceledPaths = <String>[];
      var gitRefreshCount = 0;

      Stream<FileSystemEvent> spyWatch(String dirPath) {
        final norm = p.normalize(dirPath);
        final ctrl = StreamController<FileSystemEvent>(
          onCancel: () => canceledPaths.add(norm),
        );
        controllers[norm] = ctrl;
        return ctrl.stream;
      }

      addTearDown(() async {
        for (final ctrl in controllers.values) {
          if (!ctrl.isClosed) await ctrl.close();
        }
      });

      await tester.pumpWidget(
        MaterialApp(
          theme: buildAppTheme(Brightness.dark),
          home: Scaffold(
            body: SizedBox(
              width: 960,
              height: 680,
              child: WorkspaceFilesPanel(
                workspaceRoot: rootDir.path,
                onRefreshGit: () => gitRefreshCount++,
                watchDirectory: spyWatch,
              ),
            ),
          ),
        ),
      );
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-README.md')),
      );
      expect(controllers.containsKey(p.normalize(canonicalRoot)), isTrue);
      expect(controllers.containsKey(p.normalize(canonicalSub)), isFalse);

      await tester.tap(find.byKey(const Key('files-entry-README.md')));
      await _pumpUntilFound(tester, find.text('v1 content'));

      readme.writeAsStringSync('v2 updated');
      controllers[p.normalize(canonicalRoot)]!.add(
        FileSystemModifyEvent(
          p.join(canonicalRoot, 'README.md'),
          false,
          true,
        ),
      );
      await tester.pump(const Duration(milliseconds: 260));
      await _pumpUntilFound(tester, find.text('v2 updated'));
      expect(find.text('v2 updated'), findsOneWidget);
      expect(gitRefreshCount, 1);

      controllers[p.normalize(canonicalRoot)]!.add(
        FileSystemModifyEvent(
          p.join(canonicalRoot, '.git'),
          true,
          false,
        ),
      );
      await tester.pump(const Duration(milliseconds: 260));
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 30)),
      );
      expect(gitRefreshCount, 1);

      final addedFile = File(p.join(rootDir.path, 'live.txt'))
        ..writeAsStringSync('hello live');
      controllers[p.normalize(canonicalRoot)]!.add(
        FileSystemCreateEvent(
          p.join(canonicalRoot, 'live.txt'),
          false,
        ),
      );
      await tester.pump(const Duration(milliseconds: 260));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-live.txt')),
      );
      expect(find.byKey(const Key('files-entry-live.txt')), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-entry-src')));
      for (var i = 0;
          i < 40 && !controllers.containsKey(p.normalize(canonicalSub));
          i++) {
        await tester.pump(const Duration(milliseconds: 20));
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)),
        );
      }
      expect(controllers.containsKey(p.normalize(canonicalSub)), isTrue);

      File(p.join(subDir.path, 'nested.dart')).writeAsStringSync('// nested');
      controllers[p.normalize(canonicalSub)]!.add(
        FileSystemCreateEvent(
          p.join(canonicalSub, 'nested.dart'),
          false,
        ),
      );
      await tester.pump(const Duration(milliseconds: 260));
      await _pumpUntilFound(
        tester,
        find.byKey(const Key('files-entry-src/nested.dart')),
      );
      expect(find.byKey(const Key('files-entry-src/nested.dart')), findsOneWidget);

      await tester.tap(find.byKey(const Key('files-entry-src')));
      await tester.pump(const Duration(milliseconds: 60));
      expect(canceledPaths, contains(p.normalize(canonicalSub)));

      addedFile.deleteSync();
      controllers[p.normalize(canonicalRoot)]!.add(
        FileSystemDeleteEvent(
          p.join(canonicalRoot, 'live.txt'),
          false,
        ),
      );
      await tester.pump(const Duration(milliseconds: 260));
      for (var i = 0;
          i < 40 &&
              find.byKey(const Key('files-entry-live.txt')).evaluate().isNotEmpty;
          i++) {
        await tester.pump(const Duration(milliseconds: 20));
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)),
        );
      }
      expect(find.byKey(const Key('files-entry-live.txt')), findsNothing);

      readme.deleteSync();
      controllers[p.normalize(canonicalRoot)]!.add(
        FileSystemDeleteEvent(
          p.join(canonicalRoot, 'README.md'),
          false,
        ),
      );
      await tester.pump(const Duration(milliseconds: 260));
      await _pumpUntilFound(tester, find.text('Select a file'));
      expect(find.text('Select a file'), findsOneWidget);

      controllers[p.normalize(canonicalRoot)]!.addError(
        const FileSystemException('Watcher dropped'),
      );
      await tester.pump(const Duration(milliseconds: 60));
      expect(tester.takeException(), isNull);
    },
  );
}
