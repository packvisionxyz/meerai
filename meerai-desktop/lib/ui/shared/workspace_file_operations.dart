import 'dart:io';

import 'package:flutter/services.dart';
import 'package:path/path.dart' as p;

import '../../shell/file_ops_service.dart';

bool _isInsideRoot(String canonicalRoot, String target) {
  final normRoot = p.normalize(canonicalRoot);
  final normTarget = p.normalize(target);
  return normTarget == normRoot || p.isWithin(normRoot, normTarget);
}

String? validateWorkspaceEntryName(String rawName) {
  final name = rawName.trim();
  if (name.isEmpty) return 'Enter a name.';
  if (name == '.' || name == '..') return 'Name cannot be "." or "..".';
  if (name.contains('/') || name.contains('\\') || name.contains('\x00')) {
    return 'Name cannot contain path separators.';
  }
  return null;
}

({List<String>? segments, String? error}) parseWorkspaceCreateRelativePath(
  String rawPath,
) {
  final trimmed = rawPath.trim();
  if (trimmed.isEmpty) {
    return (segments: null, error: 'Enter a name.');
  }
  if (trimmed.contains('\x00')) {
    return (segments: null, error: 'Path contains an invalid character.');
  }
  final normalized = trimmed.replaceAll('\\', '/');
  if (normalized.startsWith('/') || normalized.endsWith('/')) {
    return (
      segments: null,
      error: 'Path cannot start or end with a slash.',
    );
  }
  if (p.isAbsolute(trimmed)) {
    return (segments: null, error: 'Enter a relative name or path.');
  }
  final parts = normalized.split('/');
  for (final part in parts) {
    if (part.isEmpty) {
      return (segments: null, error: 'Path cannot contain empty segments.');
    }
    if (part == '.' || part == '..') {
      return (segments: null, error: 'Path cannot contain "." or "..".');
    }
  }
  return (segments: parts, error: null);
}

Future<String?> resolveSafeMutationPath(
  String canonicalRoot,
  String relativePath,
) async {
  final trimmed = relativePath.trim().replaceAll('\\', '/');
  if (trimmed.isEmpty || trimmed == '.' || trimmed.contains('\x00')) {
    return null;
  }
  if (p.isAbsolute(trimmed)) return null;
  final segments = trimmed.split('/').where((s) => s.isNotEmpty).toList();
  if (segments.isEmpty || segments.any((s) => s == '.' || s == '..')) {
    return null;
  }
  final parentSegments = segments.sublist(0, segments.length - 1);
  final baseName = segments.last;
  final parentCandidate = parentSegments.isEmpty
      ? canonicalRoot
      : p.normalize(p.join(canonicalRoot, parentSegments.join(p.separator)));
  if (!_isInsideRoot(canonicalRoot, parentCandidate)) return null;
  try {
    final parentResolved = await Directory(parentCandidate).resolveSymbolicLinks();
    if (!_isInsideRoot(canonicalRoot, parentResolved)) return null;
    final full = p.normalize(p.join(parentResolved, baseName));
    if (!_isInsideRoot(canonicalRoot, full) || full == p.normalize(canonicalRoot)) {
      return null;
    }
    return full;
  } catch (_) {
    return null;
  }
}

({String stem, String extension}) _splitCopyNameParts(
  String baseName, {
  required bool isDirectory,
}) {
  if (isDirectory) {
    return (stem: baseName, extension: '');
  }
  final dot = baseName.lastIndexOf('.');
  if (dot <= 0) {
    return (stem: baseName, extension: '');
  }
  return (
    stem: baseName.substring(0, dot),
    extension: baseName.substring(dot),
  );
}

String computeNonCollidingCopyName(
  String targetDirPath,
  String baseName, {
  required bool isDirectory,
}) {
  bool exists(String name) {
    final candidate = p.join(targetDirPath, name);
    return FileSystemEntity.typeSync(candidate, followLinks: false) !=
        FileSystemEntityType.notFound;
  }

  if (!exists(baseName)) return baseName;
  final parts = _splitCopyNameParts(baseName, isDirectory: isDirectory);
  final firstCandidate = '${parts.stem} copy${parts.extension}';
  if (!exists(firstCandidate)) return firstCandidate;
  var index = 2;
  while (true) {
    final candidate = '${parts.stem} copy $index${parts.extension}';
    if (!exists(candidate)) return candidate;
    index++;
  }
}

Future<bool> isSameOrDescendantDir(
  String sourceDirPath,
  String targetDirPath,
) async {
  String normSrc = p.normalize(sourceDirPath);
  String normTarget = p.normalize(targetDirPath);
  try {
    normSrc = p.normalize(await Directory(sourceDirPath).resolveSymbolicLinks());
  } catch (_) {}
  try {
    normTarget = p.normalize(await Directory(targetDirPath).resolveSymbolicLinks());
  } catch (_) {}
  return normTarget == normSrc || p.isWithin(normSrc, normTarget);
}

Future<void> copyEntityRecursively(String sourcePath, String destPath) async {
  final type = await FileSystemEntity.type(sourcePath, followLinks: false);
  switch (type) {
    case FileSystemEntityType.link:
      final target = await Link(sourcePath).target();
      await Link(destPath).create(target);
    case FileSystemEntityType.file:
      await File(sourcePath).copy(destPath);
    case FileSystemEntityType.directory:
      await Directory(destPath).create(recursive: true);
      await for (final child in Directory(sourcePath).list(
        recursive: false,
        followLinks: false,
      )) {
        final name = p.basename(child.path);
        if (name.isEmpty) continue;
        await copyEntityRecursively(child.path, p.join(destPath, name));
      }
    default:
      throw FileSystemException('Source entry does not exist.', sourcePath);
  }
}

Future<void> _deleteRawEntity(String path) async {
  final type = await FileSystemEntity.type(path, followLinks: false);
  switch (type) {
    case FileSystemEntityType.link:
      await Link(path).delete();
    case FileSystemEntityType.directory:
      await Directory(path).delete(recursive: true);
    case FileSystemEntityType.file:
      await File(path).delete();
    default:
      break;
  }
}

Future<void> moveEntity(String sourcePath, String destPath) async {
  final type = await FileSystemEntity.type(sourcePath, followLinks: false);
  if (type == FileSystemEntityType.notFound) {
    throw FileSystemException('Source entry does not exist.', sourcePath);
  }
  try {
    switch (type) {
      case FileSystemEntityType.link:
        await Link(sourcePath).rename(destPath);
      case FileSystemEntityType.directory:
        await Directory(sourcePath).rename(destPath);
      default:
        await File(sourcePath).rename(destPath);
    }
  } on FileSystemException {
    await copyEntityRecursively(sourcePath, destPath);
    await _deleteRawEntity(sourcePath);
  }
}

Future<void> deleteEntitySafely(
  String targetPath, {
  required bool isSymlink,
  required DesktopFileOpsService fileOps,
}) async {
  if (isSymlink) {
    await Link(targetPath).delete();
    return;
  }
  final trashed = await fileOps.moveToTrash(targetPath);
  if (!trashed) {
    await _deleteRawEntity(targetPath);
  }
}

TextSelection renameSelectionForName(
  String name, {
  required bool isDirectory,
}) {
  if (isDirectory) {
    return TextSelection(baseOffset: 0, extentOffset: name.length);
  }
  final dot = name.lastIndexOf('.');
  if (dot <= 0) {
    return TextSelection(baseOffset: 0, extentOffset: name.length);
  }
  return TextSelection(baseOffset: 0, extentOffset: dot);
}
