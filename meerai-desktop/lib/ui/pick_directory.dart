import 'package:file_selector/file_selector.dart';

typedef PickDirectoryCallback = Future<String?> Function({
  String? initialDirectory,
});

Future<String?> defaultPickDirectory({String? initialDirectory}) {
  return getDirectoryPath(initialDirectory: initialDirectory);
}

PickDirectoryCallback resolvePickDirectory(PickDirectoryCallback? custom) =>
    custom ?? defaultPickDirectory;
