import 'package:flutter_test/flutter_test.dart';
import 'package:meerai_desktop/api/workspace_vcs_models.dart';
import 'package:meerai_desktop/config/desktop_config.dart';
import 'package:meerai_desktop/ui/shared/workspace_diff_view.dart';

void main() {
  test(
    'DesktopConfig round-trips valid pane_widths and skips invalid entries',
    () {
      const raw = '''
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
      final parsed = DesktopConfig.fromYaml(raw);
      expect(parsed.paneWidths, {'agent.left': 276.5, 'diff.files': 240.0});

      final encoded = parsed.toYaml();
      final reparsed = DesktopConfig.fromYaml(encoded);
      expect(reparsed.paneWidths, {'agent.left': 276.5, 'diff.files': 240.0});
      expect(encoded, contains('"agent.left": 276.5'));
      expect(encoded, contains('"diff.files": 240'));
    },
  );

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
