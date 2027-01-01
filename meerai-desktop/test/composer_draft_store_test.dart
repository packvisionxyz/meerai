import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/ui/widgets/composer_draft_store.dart';
import 'package:path/path.dart' as p;

void main() {
  test(
    'ComposerDraftStore persists drafts, attachments, and queues across reload',
    () async {
      final tempDir = await Directory.systemTemp.createTemp(
        'meerai_draft_store_',
      );
      addTearDown(() async {
        if (await tempDir.exists()) {
          await tempDir.delete(recursive: true);
        }
      });
      final path = p.join(tempDir.path, 'composer_drafts.json');

      final writer = ComposerDraftStore(
        storagePath: path,
        saveDebounce: const Duration(milliseconds: 10),
      );
      writer.saveValue(
        'agent:session:1',
        const TextEditingValue(
          text: 'hello world',
          selection: TextSelection.collapsed(offset: 5),
        ),
      );
      writer.saveAttachments('agent:session:1', const <String>['/tmp/a.png']);
      writer.enqueue('agent:session:1', 'queued next');
      await writer.flush();

      final reader = ComposerDraftStore(storagePath: path);
      await reader.load();
      final restored = reader.valueFor('agent:session:1');
      expect(restored.text, 'hello world');
      expect(restored.selection, const TextSelection.collapsed(offset: 5));
      expect(reader.attachmentsFor('agent:session:1'), const <String>[
        '/tmp/a.png',
      ]);
      expect(reader.queueFor('agent:session:1'), const <String>['queued next']);

      reader.clear('agent:session:1');
      reader.removeQueuedAt('agent:session:1', 0);
      await reader.flush();

      final afterClear = ComposerDraftStore(storagePath: path);
      await afterClear.load();
      expect(afterClear.valueFor('agent:session:1'), TextEditingValue.empty);
      expect(afterClear.attachmentsFor('agent:session:1'), isEmpty);
      expect(afterClear.queueFor('agent:session:1'), isEmpty);

      await File(path).writeAsString('{not valid json');
      final corrupt = ComposerDraftStore(storagePath: path);
      await corrupt.load();
      expect(corrupt.valueFor('agent:session:1'), TextEditingValue.empty);
    },
  );
}
