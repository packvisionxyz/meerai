import 'dart:io';

import 'package:path/path.dart' as p;

String? resolveSafeWorkspacePath(String workspaceRoot, String rawPath) {
  final rootRaw = workspaceRoot.trim();
  final targetRaw = rawPath.trim();
  if (rootRaw.isEmpty || targetRaw.isEmpty || targetRaw.contains('\x00')) {
    return null;
  }
  try {
    final canonicalRoot = Directory(rootRaw).existsSync()
        ? Directory(rootRaw).resolveSymbolicLinksSync()
        : p.normalize(p.absolute(rootRaw));
    final candidate = p.isAbsolute(targetRaw)
        ? p.normalize(targetRaw)
        : p.normalize(p.join(canonicalRoot, targetRaw));
    if (candidate != canonicalRoot && !p.isWithin(canonicalRoot, candidate)) {
      return null;
    }
    final file = File(candidate);
    if (file.existsSync()) {
      final resolved = file.resolveSymbolicLinksSync();
      if (resolved != canonicalRoot && !p.isWithin(canonicalRoot, resolved)) {
        return null;
      }
      return resolved;
    }
    return candidate;
  } catch (_) {
    return null;
  }
}
