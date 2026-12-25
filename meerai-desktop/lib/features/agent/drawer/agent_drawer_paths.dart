import 'dart:io';

import 'package:path/path.dart' as p;

import '../../../api/protocol_models.dart';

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

bool isValidSessionDirName(String? raw) {
  final trimmed = raw?.trim() ?? '';
  return trimmed.isNotEmpty &&
      trimmed != '.' &&
      trimmed != '..' &&
      !trimmed.contains('/') &&
      !trimmed.contains('\\');
}

bool belongsToOtherSessionArtifact(String relPath, String? sessionId) {
  final normalized = relPath.trim().replaceAll('\\', '/');
  final clean = normalized.startsWith('./')
      ? normalized.substring(2)
      : normalized;
  const marker = '.meerai/artifacts/';
  if (!clean.startsWith(marker)) return false;
  final rest = clean.substring(marker.length);
  final slash = rest.indexOf('/');
  if (slash <= 0) return false;
  final ownerDir = rest.substring(0, slash);
  if (!isValidSessionDirName(sessionId)) return true;
  return ownerDir != sessionId!.trim();
}

Future<List<String>> discoverWorkspaceArtifactsAsync(
  String rootRaw,
  List<AgentFileChange> fileChanges, {
  String? sessionId,
}) async {
  final root = rootRaw.trim();
  final sid = isValidSessionDirName(sessionId) ? sessionId!.trim() : null;
  final result = <String>[];
  final seen = <String>{};

  void addRel(String raw) {
    final normalized = raw.trim().replaceAll('\\', '/');
    if (normalized.isEmpty) return;
    final clean =
        normalized.startsWith('./') ? normalized.substring(2) : normalized;
    if (seen.add(clean)) {
      result.add(clean);
    }
  }

  if (root.isNotEmpty && sid != null) {
    try {
      final rootDir = Directory(root);
      final canonicalRoot = await rootDir.exists()
          ? await rootDir.resolveSymbolicLinks()
          : p.normalize(p.absolute(root));
      final artifactsDir = Directory(
        p.join(canonicalRoot, '.meerai', 'artifacts', sid),
      );
      if (await artifactsDir.exists()) {
        final resolvedDir = await artifactsDir.resolveSymbolicLinks();
        if (p.isWithin(canonicalRoot, resolvedDir)) {
          final found = <({String rel, DateTime modified})>[];
          await for (final entity in artifactsDir.list(
            recursive: true,
            followLinks: false,
          )) {
            if (entity is! File) continue;
            if (!entity.path.toLowerCase().endsWith('.md')) continue;
            final safe = resolveSafeWorkspacePath(canonicalRoot, entity.path);
            if (safe == null) continue;
            final rel = p
                .relative(safe, from: canonicalRoot)
                .replaceAll('\\', '/');
            var modified = DateTime.fromMillisecondsSinceEpoch(0);
            try {
              modified = await File(safe).lastModified();
            } catch (_) {}
            found.add((rel: rel, modified: modified));
            if (found.length >= 200) break;
          }
          found.sort((a, b) {
            final byTime = b.modified.compareTo(a.modified);
            return byTime != 0 ? byTime : a.rel.compareTo(b.rel);
          });
          for (final item in found) {
            addRel(item.rel);
          }
        }
      }
    } catch (_) {}
  }

  for (final change in fileChanges) {
    if (!change.path.toLowerCase().endsWith('.md')) continue;
    if (belongsToOtherSessionArtifact(change.path, sid)) continue;
    addRel(change.path);
  }

  return result;
}
