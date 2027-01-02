import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/api/workspace_vcs_models.dart';
import 'package:meerai_desktop/ui/shared/workspace_diff_view.dart';

void main() {
  test(
    'parseUnifiedPatch extracts entries, hunk headers, counts, and fallback files',
    () {
      const patch = '''
diff --git a/lib/a.dart b/lib/a.dart
--- a/lib/a.dart
+++ b/lib/a.dart
@@ -10,2 +10,3 @@
 keep
-oldLine
+newLine
+extraLine
diff --git a/lib/b.dart b/lib/b.dart
new file mode 100644
--- /dev/null
+++ b/lib/b.dart
@@ -0,0 +1,1 @@
+hello
''';
      final parsed = parseUnifiedPatch(
        patch,
        fallbackEntries: const [
          WorkspaceGitChangeEntryInfo(
            status: 'M',
            path: 'assets/logo.png',
            unstaged: true,
          ),
        ],
      );
      expect(parsed.entries.map((e) => e.path).toList(), [
        'lib/a.dart',
        'lib/b.dart',
        'assets/logo.png',
      ]);
      final diffA = parsed.diffs['lib/a.dart']!;
      expect(diffA.additions, 2);
      expect(diffA.deletions, 1);
      expect(diffA.rows.first.kind, 'hunk_header');
      expect(diffA.rows[1].left?.lineNo, 10);
      expect(diffA.rows[2].left?.lineNo, 11);
      expect(diffA.rows[3].right?.lineNo, 11);

      final diffB = parsed.diffs['lib/b.dart']!;
      expect(diffB.status, 'A');
      expect(diffB.additions, 1);
      expect(parsed.diffs['assets/logo.png']?.rows, isEmpty);
    },
  );
}
