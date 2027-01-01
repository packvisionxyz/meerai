import 'dart:io';

import 'package:path/path.dart' as p;

class AtomicFileStore {
  AtomicFileStore._();

  static final Map<String, Future<void>> _writeQueues = {};
  static int _tempCounter = 0;

  static Future<void> waitForIdle(String path) async {
    final pending = _writeQueues[p.normalize(p.absolute(path))];
    if (pending != null) {
      await pending;
    }
  }

  static Future<T> enqueue<T>(String path, Future<T> Function() action) {
    final key = p.normalize(p.absolute(path));
    final previous = _writeQueues[key] ?? Future<void>.value();
    final next = previous.catchError((Object _) {}).then((_) => action());
    final done = next.then((_) {}, onError: (Object _) {});
    _writeQueues[key] = done;
    done.whenComplete(() {
      if (identical(_writeQueues[key], done)) {
        _writeQueues.remove(key);
      }
    });
    return next;
  }

  static Future<void> writeAtomicPrivate(String path, String contents) async {
    final dir = Directory(p.dirname(path));
    await dir.create(recursive: true);

    final tempPath =
        '$path.$pid.${DateTime.now().microsecondsSinceEpoch}.${_tempCounter++}.tmp';
    final tempFile = File(tempPath);
    try {
      await tempFile.writeAsString(contents, flush: true);
      await ensurePrivateMode(tempFile);
      await tempFile.rename(path);
      await ensurePrivateMode(File(path));
    } catch (_) {
      if (await tempFile.exists()) {
        try {
          await tempFile.delete();
        } catch (_) {}
      }
      rethrow;
    }
  }

  static Future<void> ensurePrivateMode(File file) async {
    if (Platform.isWindows) return;
    final stat = await file.stat();
    if ((stat.mode & 0x1FF) != 0x180) {
      await Process.run('chmod', ['600', file.path]);
    }
  }
}
