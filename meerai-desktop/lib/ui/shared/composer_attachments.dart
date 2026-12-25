import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';

import '../pick_directory.dart';

const int _maxInlineImageBytes = 10 * 1024 * 1024;

Future<List<String>> pickComposerImagePaths() async {
  const group = XTypeGroup(
    label: 'Images',
    extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'svg'],
  );
  final files = await openFiles(acceptedTypeGroups: const [group]);
  return files
      .map((file) => file.path)
      .where((path) => path.isNotEmpty)
      .toList(growable: false);
}

Future<String?> pickComposerFilePath({
  Future<String?> Function()? pickFile,
}) async {
  if (pickFile != null) {
    final picked = await pickFile();
    return (picked != null && picked.isNotEmpty) ? picked : null;
  }
  final file = await openFile();
  if (file != null && file.path.isNotEmpty) {
    return file.path;
  }
  return null;
}

Future<String?> pickComposerFolderPath({
  PickDirectoryCallback? pickDirectory,
  String? initialDirectory,
}) async {
  final picked = await resolvePickDirectory(pickDirectory)(
    initialDirectory: initialDirectory,
  );
  return (picked != null && picked.isNotEmpty) ? picked : null;
}

Future<List<Map<String, dynamic>>> encodeComposerAttachments(
  List<String> paths,
) async {
  final out = <Map<String, dynamic>>[];
  for (final path in paths) {
    if (FileSystemEntity.isDirectorySync(path)) {
      out.add({'path': path, 'kind': 'dir'});
      continue;
    }
    final lower = path.toLowerCase();
    final mime = lower.endsWith('.png')
        ? 'image/png'
        : (lower.endsWith('.jpg') || lower.endsWith('.jpeg'))
        ? 'image/jpeg'
        : lower.endsWith('.webp')
        ? 'image/webp'
        : lower.endsWith('.gif')
        ? 'image/gif'
        : null;
    if (mime != null) {
      try {
        final bytes = await File(path).readAsBytes();
        if (bytes.length <= _maxInlineImageBytes) {
          out.add({
            'path': path,
            'kind': 'file',
            'imageBase64': base64Encode(bytes),
            'mimeType': mime,
          });
          continue;
        }
      } catch (_) {}
    }
    out.add({'path': path, 'kind': 'file'});
  }
  return out;
}
