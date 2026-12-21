import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/features/agent/workspace_files_panel.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:path/path.dart' as p;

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
}
