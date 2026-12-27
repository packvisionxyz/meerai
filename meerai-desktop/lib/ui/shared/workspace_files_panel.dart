import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/protocol_models.dart';
import '../../api/workspace_vcs_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../shell/file_ops_service.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_icons.dart';
import '../widgets/confirm_dialog.dart';
import '../widgets/copy_button.dart';
import '../widgets/empty_state.dart';
import '../widgets/fade_menu.dart';
import '../widgets/file_language_icon.dart';
import '../widgets/form_dialog.dart';
import '../widgets/markdown_view.dart';
import '../widgets/open_ide_button.dart';
import '../widgets/popup_menu.dart';
import '../widgets/resizable_pane.dart';
import '../widgets/search_field.dart';
import '../widgets/segmented_control.dart';
import '../widgets/tap_surface.dart';
import 'workspace_bundles.dart';
import 'workspace_file_operations.dart';

const int _maxPreviewBytes = 512 * 1024;
const int _maxGitIgnoreBytes = 128 * 1024;
const int _binaryProbeBytes = 8 * 1024;
const Set<String> _imageExtensions = <String>{
  '.png',
  '.jpg',
  '.jpeg',
  '.webp',
  '.gif',
  '.bmp',
};
const Set<String> _markdownExtensions = <String>{'.md', '.mdx'};
const Set<String> _svgExtensions = <String>{'.svg'};
const List<String> _monthAbbr = <String>[
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
];

enum WorkspaceEntryKind { directory, file, symlink }

enum WorkspaceFilesDisplayMode { splitViewer, treeOnly }

enum WorkspaceGitStatus {
  untracked,
  added,
  modified,
  deleted,
  renamed,
  conflicted,
}

enum WorkspaceGitStage { none, staged, unstaged, both }

WorkspaceGitStage _mergeGitStage(
  WorkspaceGitStage existing, {
  required bool staged,
  required bool unstaged,
}) {
  final hasStaged =
      staged ||
      existing == WorkspaceGitStage.staged ||
      existing == WorkspaceGitStage.both;
  final hasUnstaged =
      unstaged ||
      existing == WorkspaceGitStage.unstaged ||
      existing == WorkspaceGitStage.both;
  return switch ((hasStaged, hasUnstaged)) {
    (true, true) => WorkspaceGitStage.both,
    (true, false) => WorkspaceGitStage.staged,
    (false, true) => WorkspaceGitStage.unstaged,
    (false, false) => WorkspaceGitStage.none,
  };
}

class WorkspaceFileGitInfo {
  const WorkspaceFileGitInfo({required this.status, required this.stage});

  final WorkspaceGitStatus status;
  final WorkspaceGitStage stage;

  String get badge => switch (status) {
    WorkspaceGitStatus.untracked => 'U',
    WorkspaceGitStatus.added => 'A',
    WorkspaceGitStatus.modified => 'M',
    WorkspaceGitStatus.deleted => 'D',
    WorkspaceGitStatus.renamed => 'R',
    WorkspaceGitStatus.conflicted => '!',
  };

  String get label => switch (status) {
    WorkspaceGitStatus.untracked => 'Untracked',
    WorkspaceGitStatus.added => 'Added',
    WorkspaceGitStatus.modified => 'Modified',
    WorkspaceGitStatus.deleted => 'Deleted',
    WorkspaceGitStatus.renamed => 'Renamed',
    WorkspaceGitStatus.conflicted => 'Conflicted',
  };

  String get stageLabel => switch (stage) {
    WorkspaceGitStage.both => 'staged & unstaged',
    WorkspaceGitStage.staged => 'staged',
    WorkspaceGitStage.unstaged => 'unstaged',
    WorkspaceGitStage.none => '',
  };
}

int _gitStatusPriority(WorkspaceGitStatus status) => switch (status) {
  WorkspaceGitStatus.untracked => 1,
  WorkspaceGitStatus.added => 2,
  WorkspaceGitStatus.renamed => 3,
  WorkspaceGitStatus.modified => 4,
  WorkspaceGitStatus.deleted => 5,
  WorkspaceGitStatus.conflicted => 6,
};

WorkspaceGitStatus _parseGitStatus(String raw) {
  final code = raw.trim().toUpperCase();
  return switch (code) {
    '??' || 'U' => WorkspaceGitStatus.untracked,
    'A' => WorkspaceGitStatus.added,
    'D' => WorkspaceGitStatus.deleted,
    'R' => WorkspaceGitStatus.renamed,
    'C' || '!' => WorkspaceGitStatus.conflicted,
    _ => WorkspaceGitStatus.modified,
  };
}

String _normalizeGitRelPath(String rawPath) {
  var path = rawPath.trim();
  const arrow = ' -> ';
  final idx = path.indexOf(arrow);
  if (idx >= 0) {
    path = path.substring(idx + arrow.length).trim();
  }
  path = path.replaceAll('\\', '/');
  while (path.startsWith('./')) {
    path = path.substring(2);
  }
  return path;
}

({
  Map<String, WorkspaceFileGitInfo> files,
  Map<String, WorkspaceGitStatus> dirs,
})
buildWorkspaceGitStatusMap(List<AgentFileChange> changes) {
  final files = <String, WorkspaceFileGitInfo>{};
  final dirs = <String, WorkspaceGitStatus>{};

  for (final change in changes) {
    final normalized = _normalizeGitRelPath(change.path);
    if (normalized.isEmpty || normalized == '.') continue;
    final status = _parseGitStatus(change.status);
    final prev = files[normalized];
    if (prev == null ||
        _gitStatusPriority(status) >= _gitStatusPriority(prev.status)) {
      files[normalized] = WorkspaceFileGitInfo(
        status: status,
        stage: _mergeGitStage(
          prev?.stage ?? WorkspaceGitStage.none,
          staged: change.staged,
          unstaged: change.unstaged,
        ),
      );
    }

    var current = normalized;
    while (true) {
      final parent = p.posix.dirname(current);
      if (parent == '.' || parent.isEmpty || parent == current) break;
      final prevDir = dirs[parent];
      if (prevDir == null ||
          _gitStatusPriority(status) > _gitStatusPriority(prevDir)) {
        dirs[parent] = status;
      }
      current = parent;
    }
  }

  return (files: files, dirs: dirs);
}

Color _gitStatusColor(WorkspaceGitStatus status, AppColors colors) =>
    switch (status) {
      WorkspaceGitStatus.untracked ||
      WorkspaceGitStatus.added => colors.successText,
      WorkspaceGitStatus.deleted ||
      WorkspaceGitStatus.conflicted => colors.destructiveText,
      WorkspaceGitStatus.modified ||
      WorkspaceGitStatus.renamed => colors.warningText,
    };

enum FileSortField { name, modified, size }

enum FileSortDirection { ascending, descending }

enum _FileViewMode { preview, source }

enum _TextContentKind { plain, markdown, svg }

enum _IgnoreScope { any, directoryOnly }

enum _IgnoreAnchor { basename, relativePath }

enum _IgnoreEffect { ignore, unignore }

enum _TreeRowState { leaf, collapsed, loading, expanded }

enum _FileMenuAction {
  newFile,
  newFolder,
  openInDiff,
  reveal,
  openInIde,
  cut,
  copy,
  paste,
  copyPath,
  copyRelativePath,
  rename,
  delete,
  refresh,
}

class WorkspaceFsEntry {
  const WorkspaceFsEntry({
    required this.name,
    required this.relativePath,
    required this.kind,
    this.isIgnored = false,
    this.symlinkTarget,
    required this.sizeBytes,
    required this.modifiedAt,
    required this.modeString,
  });

  final String name;
  final String relativePath;
  final WorkspaceEntryKind kind;
  final bool isIgnored;
  final String? symlinkTarget;
  final int sizeBytes;
  final DateTime modifiedAt;
  final String modeString;

  bool get isHidden => name.startsWith('.');
  bool get isDirectory => kind == WorkspaceEntryKind.directory;
  bool get isSymlink =>
      symlinkTarget != null || kind == WorkspaceEntryKind.symlink;
}

class _GitIgnoreRule {
  const _GitIgnoreRule({
    required this.baseDir,
    required this.regex,
    required this.scope,
    required this.anchor,
    required this.effect,
  });

  final String baseDir;
  final RegExp regex;
  final _IgnoreScope scope;
  final _IgnoreAnchor anchor;
  final _IgnoreEffect effect;
}

class GitIgnoreMatcher {
  GitIgnoreMatcher._(this._rules);

  final List<_GitIgnoreRule> _rules;

  static final GitIgnoreMatcher empty = GitIgnoreMatcher._(const []);

  factory GitIgnoreMatcher.parse(
    List<({String baseDir, String content})> sources,
  ) {
    final rules = <_GitIgnoreRule>[];
    for (final source in sources) {
      final base = _normalizeBaseDir(source.baseDir);
      final lines = source.content.replaceAll('\r\n', '\n').split('\n');
      for (final rawLine in lines) {
        final rule = _parseLine(base, rawLine);
        if (rule != null) rules.add(rule);
      }
    }
    return GitIgnoreMatcher._(rules);
  }

  static String _normalizeBaseDir(String raw) {
    var base = raw.trim().replaceAll('\\', '/');
    while (base.startsWith('./')) {
      base = base.substring(2);
    }
    while (base.endsWith('/')) {
      base = base.substring(0, base.length - 1);
    }
    return base == '.' ? '' : base;
  }

  static String _stripTrailingSpaces(String line) {
    var end = line.length;
    while (end > 0 && (line[end - 1] == ' ' || line[end - 1] == '\t')) {
      var backslashes = 0;
      var i = end - 2;
      while (i >= 0 && line[i] == '\\') {
        backslashes++;
        i--;
      }
      if (backslashes.isOdd) break;
      end--;
    }
    return line.substring(0, end);
  }

  static _GitIgnoreRule? _parseLine(String baseDir, String rawLine) {
    var line = _stripTrailingSpaces(rawLine);
    if (line.isEmpty) return null;
    if (line.startsWith('#')) return null;

    var effect = _IgnoreEffect.ignore;
    if (line.startsWith('!')) {
      effect = _IgnoreEffect.unignore;
      line = line.substring(1);
    }
    if (line.isEmpty) return null;

    var scope = _IgnoreScope.any;
    if (line.endsWith('/')) {
      scope = _IgnoreScope.directoryOnly;
      while (line.endsWith('/')) {
        line = line.substring(0, line.length - 1);
      }
    }
    if (line.isEmpty) return null;

    var anchor = _IgnoreAnchor.basename;
    if (line.startsWith('/')) {
      anchor = _IgnoreAnchor.relativePath;
      line = line.substring(1);
    } else if (line.contains('/')) {
      anchor = _IgnoreAnchor.relativePath;
    }
    if (line.isEmpty) return null;

    final regex = _compileGlob(line);
    if (regex == null) return null;
    return _GitIgnoreRule(
      baseDir: baseDir,
      regex: regex,
      scope: scope,
      anchor: anchor,
      effect: effect,
    );
  }

  static RegExp? _compileGlob(String pattern) {
    final buf = StringBuffer('^');
    var i = 0;
    while (i < pattern.length) {
      final ch = pattern[i];
      if (ch == '\\') {
        if (i + 1 < pattern.length) {
          buf.write(RegExp.escape(pattern[i + 1]));
          i += 2;
        } else {
          buf.write(r'\\');
          i++;
        }
      } else if (ch == '*') {
        if (i + 1 < pattern.length && pattern[i + 1] == '*') {
          final isAfterSlash = i == 0 || pattern[i - 1] == '/';
          final hasSlashAfter = i + 2 < pattern.length && pattern[i + 2] == '/';
          if (isAfterSlash && hasSlashAfter) {
            buf.write('(?:.*/)?');
            i += 3;
          } else {
            buf.write('.*');
            i += 2;
          }
        } else {
          buf.write('[^/]*');
          i++;
        }
      } else if (ch == '?') {
        buf.write('[^/]');
        i++;
      } else if (ch == '[') {
        final closeIdx = _findCharClassEnd(pattern, i);
        if (closeIdx == -1) {
          buf.write(r'\[');
          i++;
        } else {
          var content = pattern.substring(i + 1, closeIdx);
          if (content.startsWith('!')) {
            content = '^${content.substring(1)}';
          }
          buf.write('[$content]');
          i = closeIdx + 1;
        }
      } else {
        buf.write(RegExp.escape(ch));
        i++;
      }
    }
    buf.write(r'$');
    try {
      return RegExp(buf.toString());
    } on FormatException {
      return null;
    }
  }

  static int _findCharClassEnd(String pattern, int start) {
    var i = start + 1;
    if (i < pattern.length && (pattern[i] == '!' || pattern[i] == '^')) {
      i++;
    }
    if (i < pattern.length && pattern[i] == ']') {
      i++;
    }
    while (i < pattern.length) {
      if (pattern[i] == '\\' && i + 1 < pattern.length) {
        i += 2;
        continue;
      }
      if (pattern[i] == ']') return i;
      i++;
    }
    return -1;
  }

  bool isIgnored(String relativePath, {required bool isDirectory}) {
    if (_rules.isEmpty) return false;
    var path = relativePath.trim().replaceAll('\\', '/');
    while (path.startsWith('./')) {
      path = path.substring(2);
    }
    while (path.endsWith('/')) {
      path = path.substring(0, path.length - 1);
    }
    if (path.isEmpty || path == '.') return false;

    var ignored = false;
    for (final rule in _rules) {
      if (rule.scope == _IgnoreScope.directoryOnly && !isDirectory) continue;
      final String subPath;
      if (rule.baseDir.isEmpty) {
        subPath = path;
      } else {
        final prefix = '${rule.baseDir}/';
        if (!path.startsWith(prefix)) continue;
        subPath = path.substring(prefix.length);
      }
      final target = rule.anchor == _IgnoreAnchor.relativePath
          ? subPath
          : p.posix.basename(subPath);
      if (rule.regex.hasMatch(target)) {
        ignored = rule.effect == _IgnoreEffect.ignore;
      }
    }
    return ignored;
  }
}

Future<String?> _readBoundedTextFile(String path, int maxBytes) async {
  RandomAccessFile? raf;
  try {
    final file = File(path);
    if (!await file.exists()) return null;
    raf = await file.open(mode: FileMode.read);
    final length = await raf.length();
    final readLen = length > maxBytes ? maxBytes : length;
    final bytes = await raf.read(readLen);
    return utf8.decode(bytes, allowMalformed: true);
  } catch (_) {
    return null;
  } finally {
    await raf?.close();
  }
}

Future<GitIgnoreMatcher> _loadIgnoreMatcher(
  String canonicalRoot,
  String relativeDir,
) async {
  final sources = <({String baseDir, String content})>[];
  final excludePath = p.join(canonicalRoot, '.git', 'info', 'exclude');
  final excludeContent = await _readBoundedTextFile(
    excludePath,
    _maxGitIgnoreBytes,
  );
  if (excludeContent != null && excludeContent.isNotEmpty) {
    sources.add((baseDir: '', content: excludeContent));
  }

  final dirs = <String>[''];
  if (relativeDir.isNotEmpty) {
    final segments = relativeDir.split('/').where((s) => s.isNotEmpty);
    var acc = '';
    for (final seg in segments) {
      acc = acc.isEmpty ? seg : '$acc/$seg';
      dirs.add(acc);
    }
  }
  for (final dir in dirs) {
    final ignorePath = dir.isEmpty
        ? p.join(canonicalRoot, '.gitignore')
        : p.join(canonicalRoot, dir.replaceAll('/', p.separator), '.gitignore');
    final content = await _readBoundedTextFile(ignorePath, _maxGitIgnoreBytes);
    if (content != null && content.isNotEmpty) {
      sources.add((baseDir: dir, content: content));
    }
  }
  if (sources.isEmpty) return GitIgnoreMatcher.empty;
  return GitIgnoreMatcher.parse(sources);
}

sealed class _LoadedFile {
  const _LoadedFile({required this.entry, required this.absolutePath});

  final WorkspaceFsEntry entry;
  final String absolutePath;
}

final class _LoadedTextFile extends _LoadedFile {
  const _LoadedTextFile({
    required super.entry,
    required super.absolutePath,
    required this.kind,
    required this.lines,
    required this.isTruncated,
  });

  final _TextContentKind kind;
  final List<String> lines;
  final bool isTruncated;

  String get content => lines.join('\n');
}

final class _LoadedImageFile extends _LoadedFile {
  const _LoadedImageFile({required super.entry, required super.absolutePath});
}

final class _LoadedBinaryFile extends _LoadedFile {
  const _LoadedBinaryFile({
    required super.entry,
    required super.absolutePath,
    required this.isTruncated,
  });

  final bool isTruncated;
}

final class _LoadedErrorFile extends _LoadedFile {
  const _LoadedErrorFile({
    required super.entry,
    super.absolutePath = '',
    required this.message,
  });

  final String message;
}

String formatWorkspaceFileSize(int bytes) {
  if (bytes < 0) return '0 B';
  if (bytes < 1024) return '$bytes B';
  final kb = bytes / 1024;
  if (kb < 1024) {
    return kb >= 100
        ? '${kb.toStringAsFixed(0)} KB'
        : '${kb.toStringAsFixed(1)} KB';
  }
  final mb = kb / 1024;
  if (mb < 1024) {
    return mb >= 100
        ? '${mb.toStringAsFixed(0)} MB'
        : '${mb.toStringAsFixed(1)} MB';
  }
  final gb = mb / 1024;
  return '${gb.toStringAsFixed(1)} GB';
}

String formatWorkspaceDateCompact(DateTime date, {DateTime? now}) {
  final local = date.toLocal();
  final ref = (now ?? DateTime.now()).toLocal();
  final hh = local.hour.toString().padLeft(2, '0');
  final mm = local.minute.toString().padLeft(2, '0');
  if (local.year == ref.year &&
      local.month == ref.month &&
      local.day == ref.day) {
    return 'Today $hh:$mm';
  }
  if (local.year == ref.year) {
    return '${_monthAbbr[local.month - 1]} ${local.day}, $hh:$mm';
  }
  final m = local.month.toString().padLeft(2, '0');
  final d = local.day.toString().padLeft(2, '0');
  return '${local.year}-$m-$d';
}

String formatWorkspaceDateFull(DateTime date) {
  final local = date.toLocal();
  final y = local.year.toString().padLeft(4, '0');
  final m = local.month.toString().padLeft(2, '0');
  final d = local.day.toString().padLeft(2, '0');
  final hh = local.hour.toString().padLeft(2, '0');
  final mm = local.minute.toString().padLeft(2, '0');
  final ss = local.second.toString().padLeft(2, '0');
  return '$y-$m-$d $hh:$mm:$ss';
}

bool _isPathInsideRoot(String canonicalRoot, String target) {
  final normRoot = p.normalize(canonicalRoot);
  final normTarget = p.normalize(target);
  return normTarget == normRoot || p.isWithin(normRoot, normTarget);
}

Future<String?> _resolveCanonicalRoot(String rootRaw) async {
  final trimmed = rootRaw.trim();
  if (trimmed.isEmpty || trimmed.contains('\x00')) return null;
  try {
    final dir = Directory(trimmed);
    if (!await dir.exists()) return null;
    return await dir.resolveSymbolicLinks();
  } catch (_) {
    return null;
  }
}

Future<String?> _resolveSafeChild(
  String canonicalRoot,
  String relativePath,
) async {
  final trimmed = relativePath.trim().replaceAll('\\', '/');
  if (trimmed.contains('\x00')) return null;
  if (trimmed.isEmpty || trimmed == '.') return canonicalRoot;
  if (p.isAbsolute(trimmed)) return null;
  final segments = trimmed.split('/').where((s) => s.isNotEmpty).toList();
  if (segments.any((s) => s == '..')) return null;
  final candidate = p.normalize(
    p.join(canonicalRoot, segments.join(p.separator)),
  );
  if (!_isPathInsideRoot(canonicalRoot, candidate)) return null;
  try {
    final entityType = await FileSystemEntity.type(
      candidate,
      followLinks: false,
    );
    if (entityType == FileSystemEntityType.notFound) return null;
    final resolved = entityType == FileSystemEntityType.directory
        ? await Directory(candidate).resolveSymbolicLinks()
        : entityType == FileSystemEntityType.link
        ? await Link(candidate).resolveSymbolicLinks()
        : await File(candidate).resolveSymbolicLinks();
    if (!_isPathInsideRoot(canonicalRoot, resolved)) return null;
    return resolved;
  } catch (_) {
    return null;
  }
}

Future<List<WorkspaceFsEntry>> _listDirectoryEntries(
  String canonicalRoot,
  String relativeDir, {
  bool parentIgnored = false,
}) async {
  final targetDirPath = await _resolveSafeChild(canonicalRoot, relativeDir);
  if (targetDirPath == null) {
    throw const FileSystemException(
      'Directory is outside the workspace root or missing.',
    );
  }
  final matcher = parentIgnored
      ? GitIgnoreMatcher.empty
      : await _loadIgnoreMatcher(canonicalRoot, relativeDir);
  final dir = Directory(targetDirPath);
  final entries = <WorkspaceFsEntry>[];
  await for (final entity in dir.list(recursive: false, followLinks: false)) {
    final name = p.basename(entity.path);
    if (name.isEmpty) continue;
    final rel = relativeDir.isEmpty ? name : '$relativeDir/$name';
    try {
      final linkStat = await FileStat.stat(entity.path);
      String? symlinkTarget;
      var kind = WorkspaceEntryKind.file;
      var sizeBytes = linkStat.size;
      var modifiedAt = linkStat.modified;
      var modeString = linkStat.modeString();

      if (entity is Link) {
        try {
          symlinkTarget = await entity.target();
        } catch (_) {
          symlinkTarget = '';
        }
        try {
          final targetType = await FileSystemEntity.type(
            entity.path,
            followLinks: true,
          );
          if (targetType == FileSystemEntityType.directory) {
            kind = WorkspaceEntryKind.directory;
          } else if (targetType == FileSystemEntityType.file) {
            kind = WorkspaceEntryKind.file;
            final targetStat = await File(entity.path).stat();
            sizeBytes = targetStat.size;
            modifiedAt = targetStat.modified;
            modeString = targetStat.modeString();
          } else {
            kind = WorkspaceEntryKind.symlink;
          }
        } catch (_) {
          kind = WorkspaceEntryKind.symlink;
        }
      } else if (entity is Directory) {
        kind = WorkspaceEntryKind.directory;
      } else if (entity is File) {
        kind = WorkspaceEntryKind.file;
      } else {
        kind = WorkspaceEntryKind.symlink;
      }

      final isIgnored =
          parentIgnored ||
          (relativeDir.isEmpty && name == '.git') ||
          matcher.isIgnored(
            rel,
            isDirectory: kind == WorkspaceEntryKind.directory,
          );

      entries.add(
        WorkspaceFsEntry(
          name: name,
          relativePath: rel,
          kind: kind,
          isIgnored: isIgnored,
          symlinkTarget: symlinkTarget,
          sizeBytes: sizeBytes,
          modifiedAt: modifiedAt,
          modeString: modeString,
        ),
      );
    } catch (_) {
      continue;
    }
  }
  return entries;
}

bool _looksBinary(List<int> bytes) {
  final limit = bytes.length < _binaryProbeBytes
      ? bytes.length
      : _binaryProbeBytes;
  for (var i = 0; i < limit; i++) {
    if (bytes[i] == 0) return true;
  }
  return false;
}

Future<_LoadedFile> _loadFileForPreview(
  String canonicalRoot,
  WorkspaceFsEntry entry,
) async {
  final safePath = await _resolveSafeChild(canonicalRoot, entry.relativePath);
  if (safePath == null) {
    return _LoadedErrorFile(
      entry: entry,
      message: 'Cannot open file outside the workspace root.',
    );
  }
  final ext = p.extension(entry.name).toLowerCase();
  if (_imageExtensions.contains(ext)) {
    return _LoadedImageFile(entry: entry, absolutePath: safePath);
  }

  RandomAccessFile? raf;
  try {
    final file = File(safePath);
    raf = await file.open(mode: FileMode.read);
    final totalLength = await raf.length();
    final readLength = totalLength > _maxPreviewBytes
        ? _maxPreviewBytes
        : totalLength;
    final bytes = await raf.read(readLength);
    final isTruncated = totalLength > _maxPreviewBytes;

    if (_looksBinary(bytes)) {
      return _LoadedBinaryFile(
        entry: entry,
        absolutePath: safePath,
        isTruncated: isTruncated,
      );
    }

    String decoded;
    try {
      decoded = utf8.decode(bytes, allowMalformed: isTruncated);
    } on FormatException {
      return _LoadedBinaryFile(
        entry: entry,
        absolutePath: safePath,
        isTruncated: isTruncated,
      );
    }

    final normalized = decoded.replaceAll('\r\n', '\n');
    final lines = normalized.split('\n');
    final kind = _markdownExtensions.contains(ext)
        ? _TextContentKind.markdown
        : _svgExtensions.contains(ext)
        ? _TextContentKind.svg
        : _TextContentKind.plain;

    return _LoadedTextFile(
      entry: entry,
      absolutePath: safePath,
      kind: kind,
      lines: lines,
      isTruncated: isTruncated,
    );
  } catch (e) {
    return _LoadedErrorFile(
      entry: entry,
      absolutePath: safePath,
      message: 'Could not read file: $e',
    );
  } finally {
    await raf?.close();
  }
}

class WorkspaceFileOpenRequest {
  const WorkspaceFileOpenRequest({
    required this.requestId,
    required this.path,
    this.line,
  });

  final int requestId;
  final String path;
  final int? line;
}

List<AgentFileChange> workspaceGitChangesToAgentChanges(
  WorkspaceGitChangesInfo info,
) {
  return info.entries
      .map(
        (entry) => AgentFileChange(
          status: entry.status,
          path: entry.path,
          staged: entry.staged,
          unstaged: entry.unstaged,
        ),
      )
      .toList(growable: false);
}

const Set<String> _searchSkipDirs = <String>{
  '.git',
  'target',
  'node_modules',
  '.dart_tool',
  'build',
};

const int _maxSearchVisitedEntries = 5000;

({String path, int? line}) _normalizeOpenTarget(String rawPath, int? rawLine) {
  var value = rawPath.trim();
  int? line = rawLine;
  if (value.startsWith('@')) {
    value = value.substring(1).trim();
  }
  if (value.toLowerCase().startsWith('file://')) {
    final uri = Uri.tryParse(value);
    if (uri != null && uri.scheme.toLowerCase() == 'file') {
      final fragment = uri.fragment;
      if (line == null && fragment.isNotEmpty) {
        final fragMatch = RegExp(r'^L?(\d+)(?:-L?\d+)?$').firstMatch(fragment);
        if (fragMatch != null) {
          line = int.tryParse(fragMatch.group(1)!);
        }
      }
      try {
        value = uri.toFilePath();
      } catch (_) {
        value = Uri.decodeFull(uri.path);
      }
    }
  }
  final hashMatch = RegExp(r'#L?(\d+)(?:-L?\d+)?$').firstMatch(value);
  if (hashMatch != null) {
    line ??= int.tryParse(hashMatch.group(1)!);
    value = value.substring(0, hashMatch.start);
  }
  final colonMatch = RegExp(r':(\d+)(?:-\d+)?$').firstMatch(value);
  if (colonMatch != null) {
    line ??= int.tryParse(colonMatch.group(1)!);
    value = value.substring(0, colonMatch.start);
  }
  return (path: value.replaceAll('\\', '/'), line: line);
}

Future<String?> _findMatchingRelativePath(
  String canonicalRoot,
  String needle,
) async {
  final cleanNeedle = needle
      .replaceAll('\\', '/')
      .replaceAll(RegExp(r'^/+'), '');
  if (cleanNeedle.isEmpty) return null;
  final stack = <String>[''];
  var visited = 0;
  String? best;
  while (stack.isNotEmpty && visited < _maxSearchVisitedEntries) {
    final relDir = stack.removeLast();
    final dirPath = relDir.isEmpty
        ? canonicalRoot
        : p.join(canonicalRoot, relDir.replaceAll('/', p.separator));
    final dir = Directory(dirPath);
    List<FileSystemEntity> children;
    try {
      children = await dir.list(recursive: false, followLinks: false).toList();
    } catch (_) {
      continue;
    }
    for (final entity in children) {
      if (visited >= _maxSearchVisitedEntries) break;
      visited++;
      if (entity is Link) continue;
      final name = p.basename(entity.path);
      if (name.isEmpty) continue;
      final rel = relDir.isEmpty ? name : '$relDir/$name';
      if (rel == cleanNeedle || rel.endsWith('/$cleanNeedle')) {
        if (best == null || rel.length < best.length) {
          best = rel;
          if (rel == cleanNeedle) return best;
        }
      }
      if (entity is Directory && !_searchSkipDirs.contains(name)) {
        stack.add(rel);
      }
    }
  }
  return best;
}

Future<WorkspaceFsEntry?> _statWorkspaceEntry(
  String canonicalRoot,
  String relativePath,
  String absolutePath,
) async {
  try {
    final stat = await FileStat.stat(absolutePath);
    if (stat.type == FileSystemEntityType.notFound) return null;
    final kind = switch (stat.type) {
      FileSystemEntityType.directory => WorkspaceEntryKind.directory,
      FileSystemEntityType.link => WorkspaceEntryKind.symlink,
      _ => WorkspaceEntryKind.file,
    };
    return WorkspaceFsEntry(
      name: p.posix.basename(relativePath),
      relativePath: relativePath,
      kind: kind,
      isIgnored: false,
      sizeBytes: stat.size,
      modifiedAt: stat.modified,
      modeString: stat.modeString(),
    );
  } catch (_) {
    return null;
  }
}

class WorkspaceFilesPanel extends StatefulWidget {
  const WorkspaceFilesPanel({
    super.key,
    required this.workspaceRoot,
    this.displayMode = WorkspaceFilesDisplayMode.splitViewer,
    this.selectedFilePath,
    this.onFileSelected,
    this.gitChanges = const <AgentFileChange>[],
    this.openRequest,
    this.onOpenInDiff,
    this.onRefreshGit,
    this.bridge,
    this.ideLauncher,
    this.fileOps,
    this.watchDirectory,
    this.enableAssetBundles = false,
    this.initialBundlesEnabled = true,
  });

  final String workspaceRoot;
  final WorkspaceFilesDisplayMode displayMode;
  final String? selectedFilePath;
  final ValueChanged<String>? onFileSelected;
  final List<AgentFileChange> gitChanges;
  final WorkspaceFileOpenRequest? openRequest;
  final ValueChanged<String>? onOpenInDiff;
  final VoidCallback? onRefreshGit;
  final MeeraiRustBridge? bridge;
  final IdeLauncher? ideLauncher;
  final DesktopFileOpsService? fileOps;
  final Stream<FileSystemEvent> Function(String directoryPath)? watchDirectory;
  final bool enableAssetBundles;
  final bool initialBundlesEnabled;

  @override
  State<WorkspaceFilesPanel> createState() => _WorkspaceFilesPanelState();
}

class _TreeRow {
  const _TreeRow({
    required this.entry,
    required this.depth,
    required this.state,
    this.bundle,
    this.isBundlePackageDir = false,
  });

  final WorkspaceFsEntry entry;
  final int depth;
  final _TreeRowState state;
  final WorkspaceAssetBundle? bundle;
  final bool isBundlePackageDir;

  bool get expanded => state == _TreeRowState.expanded;
  bool get loading => state == _TreeRowState.loading;
}

class _WorkspaceFilesPanelState extends State<WorkspaceFilesPanel> {
  final TextEditingController _filterCtrl = TextEditingController();
  final ScrollController _viewerScrollCtrl = ScrollController();
  final FocusNode _treeFocusNode = FocusNode(
    debugLabel: 'workspace-files-tree',
  );
  final Map<int, List<({String kind, String text})>> _highlightCache = {};
  final Map<String, List<WorkspaceFsEntry>> _childrenByDir =
      <String, List<WorkspaceFsEntry>>{};
  final Set<String> _expandedDirs = <String>{};
  final Set<String> _expandedBundles = <String>{};
  final Set<String> _loadingDirs = <String>{};
  late bool _bundlesEnabled;
  final Map<String, int> _dirSeqByPath = <String, int>{};
  final Map<String, StreamSubscription<FileSystemEvent>> _watchersByDir =
      <String, StreamSubscription<FileSystemEvent>>{};
  final Set<String> _pendingWatchedDirs = <String>{};
  final Set<String> _pendingIgnoreReloadDirs = <String>{};
  Timer? _watchDebounceTimer;
  bool _pendingSelectedFileReload = false;
  bool _pendingGitRefresh = false;

  Map<String, WorkspaceFileGitInfo> _gitFiles = const {};
  Map<String, WorkspaceGitStatus> _gitDirs = const {};

  String? _canonicalRoot;
  String? _dirError;

  bool _showHidden = false;
  FileSortField _sortField = FileSortField.name;
  FileSortDirection _sortDirection = FileSortDirection.ascending;
  bool _dirPaneVisible = true;

  WorkspaceFsEntry? _selectedEntry;
  _LoadedFile? _loadedFile;
  bool _loadingFile = false;
  int? _highlightedLine;
  _FileViewMode _markdownMode = _FileViewMode.preview;

  String? _focusedPath;
  String? _menuOpenPath;
  Set<String> _cutPaths = <String>{};
  int? _cutChangeCount;

  int _fileSeq = 0;

  DesktopFileOpsService get _fileOps =>
      widget.fileOps ?? DesktopFileOpsService.instance;

  void _rebuildGitMap() {
    if (widget.gitChanges.isEmpty) {
      _gitFiles = const {};
      _gitDirs = const {};
      return;
    }
    final mapped = buildWorkspaceGitStatusMap(widget.gitChanges);
    _gitFiles = mapped.files;
    _gitDirs = mapped.dirs;
  }

  @override
  void initState() {
    super.initState();
    _bundlesEnabled = widget.initialBundlesEnabled;
    _rebuildGitMap();
    unawaited(_loadDirectory(''));
    final initialOpen = widget.openRequest;
    if (initialOpen != null) {
      unawaited(_handleOpenRequest(initialOpen));
    }
  }

  @override
  void didUpdateWidget(covariant WorkspaceFilesPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.gitChanges, widget.gitChanges)) {
      _rebuildGitMap();
    }
    if (oldWidget.workspaceRoot != widget.workspaceRoot) {
      _disposeWatchers();
      _childrenByDir.clear();
      _expandedDirs.clear();
      _expandedBundles.clear();
      _loadingDirs.clear();
      _dirSeqByPath.clear();
      _canonicalRoot = null;
      _selectedEntry = null;
      _loadedFile = null;
      _highlightedLine = null;
      _focusedPath = null;
      _menuOpenPath = null;
      _cutPaths = <String>{};
      _cutChangeCount = null;
      _highlightCache.clear();
      _filterCtrl.clear();
      unawaited(_loadDirectory(''));
    } else if (oldWidget.watchDirectory != widget.watchDirectory) {
      _disposeWatchers();
      _syncWatchers();
    } else if (oldWidget.selectedFilePath != widget.selectedFilePath) {
      _syncWatchers();
    }
    final req = widget.openRequest;
    if (req != null && req.requestId != oldWidget.openRequest?.requestId) {
      unawaited(_handleOpenRequest(req));
    }
  }

  @override
  void dispose() {
    _disposeWatchers();
    _filterCtrl.dispose();
    _viewerScrollCtrl.dispose();
    _treeFocusNode.dispose();
    super.dispose();
  }

  Stream<FileSystemEvent> _defaultWatchDirectory(String directoryPath) =>
      Directory(directoryPath).watch(recursive: false);

  String? get _activeSelectedRelPath =>
      widget.displayMode == WorkspaceFilesDisplayMode.treeOnly
      ? widget.selectedFilePath
      : _selectedEntry?.relativePath;

  Set<String> _desiredWatchDirs() {
    if (_canonicalRoot == null) return const <String>{};
    final desired = <String>{'', ..._expandedDirs};
    final selected = _activeSelectedRelPath;
    if (selected != null && selected.isNotEmpty) {
      desired.add(_parentDirOf(selected));
    }
    return desired;
  }

  void _dropWatcher(String relDir) {
    final sub = _watchersByDir.remove(relDir);
    if (sub != null) {
      unawaited(sub.cancel());
    }
  }

  void _disposeWatchers() {
    _watchDebounceTimer?.cancel();
    _watchDebounceTimer = null;
    for (final sub in _watchersByDir.values) {
      unawaited(sub.cancel());
    }
    _watchersByDir.clear();
    _pendingWatchedDirs.clear();
    _pendingIgnoreReloadDirs.clear();
    _pendingSelectedFileReload = false;
    _pendingGitRefresh = false;
  }

  void _syncWatchers() {
    final root = _canonicalRoot;
    if (!mounted || root == null) {
      _disposeWatchers();
      return;
    }
    final desired = _desiredWatchDirs();
    final toRemove = _watchersByDir.keys
        .where((dir) => !desired.contains(dir))
        .toList(growable: false);
    for (final dir in toRemove) {
      _dropWatcher(dir);
    }
    final watchFn = widget.watchDirectory ?? _defaultWatchDirectory;
    for (final relDir in desired) {
      if (_watchersByDir.containsKey(relDir)) continue;
      final absDir = _fullPathForRelative(root, relDir);
      if (!_isPathInsideRoot(root, absDir)) continue;
      try {
        final stream = watchFn(absDir);
        _watchersByDir[relDir] = stream.listen(
          (event) => _onWatchEvent(relDir, event),
          onError: (_) => _dropWatcher(relDir),
          onDone: () => _dropWatcher(relDir),
          cancelOnError: true,
        );
      } catch (_) {}
    }
  }

  void _onWatchEvent(String watchedRelDir, FileSystemEvent event) {
    final root = _canonicalRoot;
    if (!mounted || root == null) return;
    _pendingWatchedDirs.add(watchedRelDir);
    final baseName = p.basename(event.path);
    if (baseName == '.gitignore') {
      _pendingIgnoreReloadDirs.add(watchedRelDir);
    }
    if (watchedRelDir != '.git' &&
        !watchedRelDir.startsWith('.git/') &&
        baseName != '.git') {
      _pendingGitRefresh = true;
    }
    final selected = _selectedEntry;
    if (selected != null &&
        widget.displayMode != WorkspaceFilesDisplayMode.treeOnly) {
      final eventRel = _relativePathInsideRoot(root, event.path);
      final moveDestRel =
          event is FileSystemMoveEvent && event.destination != null
          ? _relativePathInsideRoot(root, event.destination!)
          : null;
      if (eventRel == selected.relativePath ||
          moveDestRel == selected.relativePath) {
        _pendingSelectedFileReload = true;
      }
    }
    _watchDebounceTimer?.cancel();
    _watchDebounceTimer = Timer(
      const Duration(milliseconds: 220),
      () => unawaited(_flushPendingWatchEvents()),
    );
  }

  Future<void> _flushPendingWatchEvents() async {
    _watchDebounceTimer = null;
    final root = _canonicalRoot;
    if (!mounted || root == null) return;

    final dirsToRefresh = Set<String>.from(_pendingWatchedDirs);
    final ignoreDirs = Set<String>.from(_pendingIgnoreReloadDirs);
    final reloadSelected = _pendingSelectedFileReload;
    final refreshGit = _pendingGitRefresh;
    _pendingWatchedDirs.clear();
    _pendingIgnoreReloadDirs.clear();
    _pendingSelectedFileReload = false;
    _pendingGitRefresh = false;

    for (final ignoreDir in ignoreDirs) {
      if (ignoreDir.isEmpty) {
        dirsToRefresh.addAll(_expandedDirs);
      } else {
        for (final dir in _expandedDirs) {
          if (dir.startsWith('$ignoreDir/')) {
            dirsToRefresh.add(dir);
          }
        }
      }
    }

    final selectedParent = _activeSelectedRelPath == null
        ? null
        : _parentDirOf(_activeSelectedRelPath!);
    final ordered = dirsToRefresh.toList()
      ..sort((a, b) => a.split('/').length.compareTo(b.split('/').length));
    final prunedParents = <String>{};
    for (final dir in ordered) {
      if (!mounted) return;
      if (dir.isNotEmpty &&
          !_expandedDirs.contains(dir) &&
          dir != selectedParent) {
        continue;
      }
      final safe = await _resolveSafeChild(root, dir);
      if (!mounted) return;
      if (safe == null && dir.isNotEmpty) {
        setState(() {
          _pruneDeletedPaths(dir, isDirectory: true);
        });
        _dropWatcher(dir);
        prunedParents.add(_parentDirOf(dir));
        continue;
      }
      await _loadDirectory(dir, background: true);
    }
    for (final parent in prunedParents) {
      if (!mounted) return;
      if (parent.isEmpty || _expandedDirs.contains(parent)) {
        await _loadDirectory(parent, background: true);
      }
    }
    if (reloadSelected && mounted) {
      await _reloadSelectedFile();
    }
    if (refreshGit && mounted) {
      widget.onRefreshGit?.call();
    }
    if (mounted) {
      _syncWatchers();
    }
  }

  Future<void> _reloadSelectedFile() async {
    final root = _canonicalRoot;
    final current = _selectedEntry;
    if (!mounted ||
        root == null ||
        current == null ||
        widget.displayMode == WorkspaceFilesDisplayMode.treeOnly) {
      return;
    }
    final safePath = await _resolveSafeChild(root, current.relativePath);
    if (!mounted || _selectedEntry?.relativePath != current.relativePath) {
      return;
    }
    if (safePath == null) {
      setState(() {
        _selectedEntry = null;
        _loadedFile = null;
        _highlightedLine = null;
        _highlightCache.clear();
      });
      _syncWatchers();
      return;
    }
    final updatedEntry =
        _findEntryByRelativePath(current.relativePath) ??
        await _statWorkspaceEntry(root, current.relativePath, safePath) ??
        current;
    final seq = ++_fileSeq;
    final loaded = await _loadFileForPreview(root, updatedEntry);
    if (!mounted ||
        seq != _fileSeq ||
        _selectedEntry?.relativePath != current.relativePath) {
      return;
    }
    setState(() {
      _selectedEntry = updatedEntry;
      _loadedFile = loaded;
      _highlightCache.clear();
    });
  }

  bool _isParentIgnored(String relDir) {
    if (relDir.isEmpty) return false;
    final parentDir = p.posix.dirname(relDir);
    final key = parentDir == '.' ? '' : parentDir;
    final siblings = _childrenByDir[key];
    if (siblings == null) return false;
    for (final entry in siblings) {
      if (entry.relativePath == relDir) return entry.isIgnored;
    }
    return false;
  }

  Future<void> _loadDirectory(
    String relDir, {
    bool? parentIgnoredOverride,
    bool background = false,
  }) async {
    final seq = (_dirSeqByPath[relDir] ?? 0) + 1;
    _dirSeqByPath[relDir] = seq;
    if (!background) {
      setState(() {
        _loadingDirs.add(relDir);
        if (relDir.isEmpty) _dirError = null;
      });
    }
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || _dirSeqByPath[relDir] != seq) return;
    if (root == null) {
      _disposeWatchers();
      setState(() {
        _canonicalRoot = null;
        _childrenByDir.clear();
        _loadingDirs.remove(relDir);
        _dirError = widget.workspaceRoot.trim().isEmpty
            ? null
            : 'Workspace folder is unavailable.';
      });
      return;
    }
    try {
      final parentIgnored = parentIgnoredOverride ?? _isParentIgnored(relDir);
      final list = await _listDirectoryEntries(
        root,
        relDir,
        parentIgnored: parentIgnored,
      );
      if (!mounted || _dirSeqByPath[relDir] != seq) return;
      setState(() {
        _canonicalRoot = root;
        _childrenByDir[relDir] = list;
        _loadingDirs.remove(relDir);
        if (relDir.isEmpty) _dirError = null;
      });
      _syncWatchers();
    } catch (e) {
      if (!mounted || _dirSeqByPath[relDir] != seq) return;
      setState(() {
        _canonicalRoot = root;
        _loadingDirs.remove(relDir);
        _dirError = '$e';
      });
    }
  }

  Future<void> _toggleDirectory(WorkspaceFsEntry entry) async {
    final rel = entry.relativePath;
    if (_expandedDirs.contains(rel)) {
      setState(() => _expandedDirs.remove(rel));
      _syncWatchers();
      return;
    }
    final root = _canonicalRoot;
    if (root == null) return;
    final safe = await _resolveSafeChild(root, rel);
    if (!mounted) return;
    if (safe == null) {
      setState(() {
        _dirError =
            'Cannot open "${entry.name}": target is outside the workspace.';
      });
      return;
    }
    setState(() {
      _dirError = null;
      _expandedDirs.add(rel);
    });
    _syncWatchers();
    await _loadDirectory(
      rel,
      parentIgnoredOverride: entry.isIgnored,
      background: _childrenByDir.containsKey(rel),
    );
  }

  Future<void> _handleOpenRequest(WorkspaceFileOpenRequest req) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || root == null) return;
    _canonicalRoot = root;

    final normalized = _normalizeOpenTarget(req.path, req.line);
    var rel = normalized.path;
    final effectiveLine = normalized.line;
    if (rel.isEmpty) return;

    if (p.isAbsolute(rel)) {
      final absNorm = p.normalize(rel);
      if (!_isPathInsideRoot(root, absNorm)) {
        setState(() {
          _dirError = 'Could not find "$rel" in workspace.';
        });
        return;
      }
      rel = p.relative(absNorm, from: root).replaceAll('\\', '/');
    } else {
      rel = p.posix.normalize(rel);
    }
    while (rel.startsWith('./')) {
      rel = rel.substring(2);
    }
    while (rel.startsWith('/')) {
      rel = rel.substring(1);
    }
    while (rel.endsWith('/')) {
      rel = rel.substring(0, rel.length - 1);
    }
    if (rel == '.') rel = '';
    if (rel.split('/').any((s) => s == '..')) {
      setState(() {
        _dirError = 'Could not find "$rel" in workspace.';
      });
      return;
    }

    var resolvedRel = rel;
    var safePath = await _resolveSafeChild(root, resolvedRel);
    if (safePath == null && resolvedRel.isNotEmpty) {
      final found = await _findMatchingRelativePath(root, resolvedRel);
      if (found != null) {
        resolvedRel = found;
        safePath = await _resolveSafeChild(root, resolvedRel);
      }
    }
    if (!mounted) return;
    if (safePath == null) {
      setState(() {
        _dirError = 'Could not find "$rel" in workspace.';
      });
      return;
    }

    final segments = resolvedRel.isEmpty
        ? const <String>[]
        : resolvedRel.split('/').where((s) => s.isNotEmpty).toList();
    if (segments.any((s) => s.startsWith('.'))) {
      setState(() => _showHidden = true);
    }

    if (!_childrenByDir.containsKey('')) {
      await _loadDirectory('');
      if (!mounted) return;
    }

    final entityType = await FileSystemEntity.type(
      safePath,
      followLinks: false,
    );
    if (!mounted) return;
    if (entityType == FileSystemEntityType.directory) {
      var acc = '';
      for (final seg in segments) {
        acc = acc.isEmpty ? seg : '$acc/$seg';
        setState(() => _expandedDirs.add(acc));
        await _loadDirectory(acc);
        if (!mounted) return;
      }
      setState(() {
        _dirError = null;
        _dirPaneVisible = true;
        _selectedEntry = null;
        _loadedFile = null;
        _highlightedLine = null;
      });
      return;
    }

    var acc = '';
    for (var i = 0; i < segments.length - 1; i++) {
      acc = acc.isEmpty ? segments[i] : '$acc/${segments[i]}';
      setState(() => _expandedDirs.add(acc));
      if (!_childrenByDir.containsKey(acc)) {
        await _loadDirectory(acc);
        if (!mounted) return;
      }
    }

    final parentDir = p.posix.dirname(resolvedRel);
    final parentKey = parentDir == '.' ? '' : parentDir;
    WorkspaceFsEntry? entry;
    final siblings = _childrenByDir[parentKey];
    if (siblings != null) {
      for (final candidate in siblings) {
        if (candidate.relativePath == resolvedRel) {
          entry = candidate;
          break;
        }
      }
    }
    entry ??= await _statWorkspaceEntry(root, resolvedRel, safePath);
    if (!mounted || entry == null) return;
    setState(() => _dirError = null);
    await _openEntry(entry, highlightedLine: effectiveLine);
  }

  Future<void> _openEntry(
    WorkspaceFsEntry entry, {
    int? highlightedLine,
  }) async {
    final root = _canonicalRoot;
    if (root == null) return;
    if (entry.isDirectory) {
      await _toggleDirectory(entry);
      return;
    }
    if (entry.kind == WorkspaceEntryKind.symlink) {
      setState(() {
        _dirError = 'Cannot follow symlink "${entry.name}".';
      });
      return;
    }

    if (widget.displayMode == WorkspaceFilesDisplayMode.treeOnly) {
      setState(() {
        _focusedPath = entry.relativePath;
        _dirError = null;
      });
      _syncWatchers();
      widget.onFileSelected?.call(entry.relativePath);
      return;
    }

    final seq = ++_fileSeq;
    setState(() {
      _selectedEntry = entry;
      _focusedPath = entry.relativePath;
      _loadingFile = true;
      _loadedFile = null;
      _highlightedLine = highlightedLine;
      _highlightCache.clear();
      _markdownMode = highlightedLine != null
          ? _FileViewMode.source
          : _FileViewMode.preview;
    });
    _syncWatchers();
    final loaded = await _loadFileForPreview(root, entry);
    if (!mounted || seq != _fileSeq) return;
    setState(() {
      _loadedFile = loaded;
      _loadingFile = false;
    });
    if (highlightedLine != null && loaded is _LoadedTextFile) {
      final lineCount = loaded.lines.length;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted || _viewerScrollCtrl.positions.length != 1) return;
        final target = ((highlightedLine - 4).clamp(0, lineCount - 1)) * 20.0;
        final maxExtent = _viewerScrollCtrl.position.maxScrollExtent;
        _viewerScrollCtrl.jumpTo(target.clamp(0.0, maxExtent));
      });
    }
  }

  void _showFeedback(String message) {
    final messenger = ScaffoldMessenger.maybeOf(context);
    if (messenger == null) return;
    messenger
      ..hideCurrentSnackBar()
      ..showSnackBar(
        SnackBar(
          content: Text(message),
          duration: const Duration(milliseconds: 1600),
        ),
      );
  }

  String _fullPathForRelative(String canonicalRoot, String relativePath) {
    if (relativePath.isEmpty || relativePath == '.') return canonicalRoot;
    return p.join(canonicalRoot, relativePath.replaceAll('/', p.separator));
  }

  String? _relativePathInsideRoot(String canonicalRoot, String absPath) {
    final normRoot = p.normalize(canonicalRoot);
    final normTarget = p.normalize(absPath);
    if (normTarget == normRoot) return '';
    if (!p.isWithin(normRoot, normTarget)) return null;
    return p.relative(normTarget, from: normRoot).replaceAll('\\', '/');
  }

  String _parentDirOf(String relativePath) {
    final parent = p.posix.dirname(relativePath);
    return parent == '.' ? '' : parent;
  }

  String _revealLabel() {
    if (Platform.isMacOS) return 'Reveal in Finder';
    if (Platform.isWindows) return 'Reveal in File Explorer';
    return 'Open Containing Folder';
  }

  WorkspaceFsEntry? _findEntryByRelativePath(String relativePath) {
    final parentKey = _parentDirOf(relativePath);
    final siblings = _childrenByDir[parentKey];
    if (siblings == null) return null;
    for (final entry in siblings) {
      if (entry.relativePath == relativePath) return entry;
    }
    return null;
  }

  bool _isPathCut(String relativePath) {
    if (_cutPaths.isEmpty) return false;
    if (_cutPaths.contains(relativePath)) return true;
    for (final cutPath in _cutPaths) {
      if (relativePath.startsWith('$cutPath/')) return true;
    }
    return false;
  }

  void _syncCutState(FileClipboardPayload clipboard) {
    if (_cutPaths.isEmpty) return;
    final unchanged =
        clipboard.operation == FileClipboardOperation.cut &&
        clipboard.changeCount == _cutChangeCount;
    if (!unchanged && mounted) {
      setState(() {
        _cutPaths = <String>{};
        _cutChangeCount = null;
      });
    }
  }

  void _remapExpandedAndSelection({
    required String oldRel,
    required String newRel,
    required bool isDirectory,
  }) {
    final nextExpanded = <String>{};
    for (final dir in _expandedDirs) {
      if (dir == oldRel) {
        nextExpanded.add(newRel);
      } else if (isDirectory && dir.startsWith('$oldRel/')) {
        nextExpanded.add('$newRel${dir.substring(oldRel.length)}');
      } else {
        nextExpanded.add(dir);
      }
    }
    _expandedDirs
      ..clear()
      ..addAll(nextExpanded);

    final nextChildren = <String, List<WorkspaceFsEntry>>{};
    _childrenByDir.forEach((key, value) {
      if (key == oldRel || (isDirectory && key.startsWith('$oldRel/'))) {
        return;
      }
      nextChildren[key] = value;
    });
    _childrenByDir
      ..clear()
      ..addAll(nextChildren);

    if (_focusedPath == oldRel) {
      _focusedPath = newRel;
    } else if (isDirectory &&
        _focusedPath != null &&
        _focusedPath!.startsWith('$oldRel/')) {
      _focusedPath = '$newRel${_focusedPath!.substring(oldRel.length)}';
    }

    if (_cutPaths.isNotEmpty) {
      final nextCut = <String>{};
      for (final item in _cutPaths) {
        if (item == oldRel) {
          nextCut.add(newRel);
        } else if (isDirectory && item.startsWith('$oldRel/')) {
          nextCut.add('$newRel${item.substring(oldRel.length)}');
        } else {
          nextCut.add(item);
        }
      }
      _cutPaths = nextCut;
    }
    _syncWatchers();
  }

  void _pruneDeletedPaths(String deletedRel, {required bool isDirectory}) {
    _expandedDirs.removeWhere(
      (dir) =>
          dir == deletedRel || (isDirectory && dir.startsWith('$deletedRel/')),
    );
    _childrenByDir.removeWhere(
      (key, _) =>
          key == deletedRel || (isDirectory && key.startsWith('$deletedRel/')),
    );
    _cutPaths.removeWhere(
      (item) =>
          item == deletedRel ||
          (isDirectory && item.startsWith('$deletedRel/')),
    );
    if (_focusedPath == deletedRel ||
        (isDirectory &&
            _focusedPath != null &&
            _focusedPath!.startsWith('$deletedRel/'))) {
      _focusedPath = null;
    }
    final sel = _selectedEntry?.relativePath;
    if (sel == deletedRel ||
        (isDirectory && sel != null && sel.startsWith('$deletedRel/'))) {
      _selectedEntry = null;
      _loadedFile = null;
      _highlightedLine = null;
      _highlightCache.clear();
    }
    _syncWatchers();
  }

  Future<void> _refreshDirsAndExpanded(Iterable<String> dirs) async {
    final ordered = dirs.toSet().toList()
      ..sort((a, b) => a.split('/').length.compareTo(b.split('/').length));
    for (final dir in ordered) {
      if (!mounted) return;
      await _loadDirectory(dir);
    }
  }

  Future<void> _copyEntryPath(WorkspaceFsEntry? entry) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (root == null) return;
    final fullPath = entry == null
        ? root
        : _fullPathForRelative(root, entry.relativePath);
    await Clipboard.setData(ClipboardData(text: fullPath));
    if (mounted) _showFeedback('Copied path.');
  }

  Future<void> _copyEntryRelativePath(WorkspaceFsEntry entry) async {
    await Clipboard.setData(ClipboardData(text: entry.relativePath));
    if (mounted) _showFeedback('Copied relative path.');
  }

  Future<void> _writeEntryToFileClipboard(
    WorkspaceFsEntry entry,
    FileClipboardOperation operation,
  ) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || root == null) return;
    final targetPath = await resolveSafeMutationPath(root, entry.relativePath);
    if (!mounted) return;
    if (targetPath == null) {
      setState(() {
        _dirError = 'Cannot access "${entry.name}" outside the workspace.';
      });
      return;
    }
    final result = await _fileOps.writeFileClipboard(
      paths: <String>[targetPath],
      operation: operation,
    );
    if (!mounted) return;
    if (!result.ok) {
      setState(() {
        _dirError = 'Could not update the clipboard.';
      });
      return;
    }
    setState(() {
      _focusedPath = entry.relativePath;
      if (operation == FileClipboardOperation.cut) {
        _cutPaths = <String>{entry.relativePath};
        _cutChangeCount = result.changeCount;
      } else {
        _cutPaths = <String>{};
        _cutChangeCount = null;
      }
      _dirError = null;
    });
    _showFeedback(
      operation == FileClipboardOperation.cut
          ? 'Cut "${entry.name}".'
          : 'Copied "${entry.name}".',
    );
  }

  Future<void> _pasteInto(String targetRelDir) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || root == null) return;
    final clipboard = await _fileOps.readFileClipboard();
    if (!mounted) return;
    _syncCutState(clipboard);
    if (clipboard.isEmpty) return;

    final targetDirPath = await _resolveSafeChild(root, targetRelDir);
    if (!mounted) return;
    if (targetDirPath == null ||
        await FileSystemEntity.type(targetDirPath, followLinks: false) !=
            FileSystemEntityType.directory) {
      if (!mounted) return;
      setState(() {
        _dirError =
            'Destination folder is unavailable or outside the workspace.';
      });
      return;
    }

    final affectedDirs = <String>{targetRelDir};
    final movedRemaps = <({String oldRel, String newRel, bool isDirectory})>[];
    String? errorMessage;
    var anyCutMoved = false;
    var anyCopied = false;

    for (final sourcePath in clipboard.paths) {
      final srcType = await FileSystemEntity.type(
        sourcePath,
        followLinks: false,
      );
      if (srcType == FileSystemEntityType.notFound) {
        errorMessage = 'Source "${p.basename(sourcePath)}" no longer exists.';
        continue;
      }
      final baseName = p.basename(sourcePath);
      final srcIsDir = srcType == FileSystemEntityType.directory;
      if (srcIsDir && await isSameOrDescendantDir(sourcePath, targetDirPath)) {
        errorMessage = 'Cannot paste "$baseName" into itself.';
        continue;
      }

      if (clipboard.operation == FileClipboardOperation.copy) {
        final destName = computeNonCollidingCopyName(
          targetDirPath,
          baseName,
          isDirectory: srcIsDir,
        );
        final destPath = p.join(targetDirPath, destName);
        try {
          await copyEntityRecursively(sourcePath, destPath);
          anyCopied = true;
        } catch (e) {
          errorMessage = 'Could not paste "$baseName": $e';
        }
      } else {
        if (p.normalize(p.dirname(sourcePath)) == p.normalize(targetDirPath)) {
          continue;
        }
        final destPath = p.join(targetDirPath, baseName);
        final destType = await FileSystemEntity.type(
          destPath,
          followLinks: false,
        );
        if (destType != FileSystemEntityType.notFound) {
          if (!mounted) return;
          final replace = await showConfirmDialog(
            context,
            title: 'Replace "$baseName"?',
            message:
                '"$baseName" already exists in this folder. Replace it with the moved item?',
            confirmLabel: 'Replace',
            destructive: true,
            confirmKey: const Key('files-paste-replace-confirm'),
          );
          if (!replace) continue;
          try {
            await deleteEntitySafely(
              destPath,
              isSymlink: destType == FileSystemEntityType.link,
              fileOps: _fileOps,
            );
          } catch (e) {
            errorMessage = 'Could not replace "$baseName": $e';
            continue;
          }
        }
        final oldRel = _relativePathInsideRoot(root, sourcePath);
        final newRel = targetRelDir.isEmpty
            ? baseName
            : '$targetRelDir/$baseName';
        try {
          await moveEntity(sourcePath, destPath);
          anyCutMoved = true;
          if (oldRel != null && oldRel.isNotEmpty) {
            affectedDirs.add(_parentDirOf(oldRel));
            movedRemaps.add((
              oldRel: oldRel,
              newRel: newRel,
              isDirectory: srcIsDir,
            ));
          }
        } catch (e) {
          errorMessage = 'Could not move "$baseName": $e';
        }
      }
    }

    if (!mounted) return;

    String? reloadRel;
    if (movedRemaps.isNotEmpty) {
      final selectedRel =
          widget.displayMode == WorkspaceFilesDisplayMode.treeOnly
          ? widget.selectedFilePath
          : _selectedEntry?.relativePath;
      for (final remap in movedRemaps) {
        _remapExpandedAndSelection(
          oldRel: remap.oldRel,
          newRel: remap.newRel,
          isDirectory: remap.isDirectory,
        );
        if (selectedRel == remap.oldRel) {
          reloadRel = remap.newRel;
        } else if (remap.isDirectory &&
            selectedRel != null &&
            selectedRel.startsWith('${remap.oldRel}/')) {
          reloadRel =
              '${remap.newRel}${selectedRel.substring(remap.oldRel.length)}';
        }
      }
    }

    if (clipboard.operation == FileClipboardOperation.cut) {
      setState(() {
        _cutPaths = <String>{};
        _cutChangeCount = null;
      });
      if (anyCutMoved) {
        unawaited(
          _fileOps.clearFileClipboardIfUnchanged(clipboard.changeCount),
        );
      }
    }

    setState(() {
      _dirError = errorMessage;
      if (targetRelDir.isNotEmpty && (anyCopied || anyCutMoved)) {
        _expandedDirs.add(targetRelDir);
      }
    });

    if (anyCopied || anyCutMoved) {
      widget.onRefreshGit?.call();
      await _refreshDirsAndExpanded(affectedDirs);
      if (reloadRel != null && mounted) {
        if (widget.displayMode == WorkspaceFilesDisplayMode.treeOnly) {
          widget.onFileSelected?.call(reloadRel);
        } else {
          final refreshedEntry = _findEntryByRelativePath(reloadRel);
          if (refreshedEntry != null) {
            await _openEntry(refreshedEntry, highlightedLine: _highlightedLine);
          }
        }
      }
    }
  }

  Future<void> _createEntry(
    String parentRelDir, {
    required bool isDirectory,
  }) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || root == null) return;
    final parentAbs = await _resolveSafeChild(root, parentRelDir);
    if (!mounted || parentAbs == null) {
      setState(() {
        _dirError = 'Parent folder is unavailable or outside the workspace.';
      });
      return;
    }

    final input = await showTextPromptDialog(
      context,
      title: isDirectory ? 'New Folder' : 'New File',
      label: isDirectory
          ? 'Folder name or relative path'
          : 'File name or relative path',
      hintText: isDirectory ? 'components/buttons' : 'notes.md',
      confirmLabel: 'Create',
      icon: isDirectory
          ? Icons.create_new_folder_outlined
          : Icons.note_add_outlined,
      inputKey: const Key('files-create-input'),
      confirmKey: const Key('files-create-confirm'),
      validator: (value) {
        final parsed = parseWorkspaceCreateRelativePath(value);
        if (parsed.error != null) return parsed.error;
        final candidate = p.join(parentAbs, parsed.segments!.join(p.separator));
        final existing = FileSystemEntity.typeSync(
          candidate,
          followLinks: false,
        );
        if (existing != FileSystemEntityType.notFound) {
          return 'An item with that name already exists.';
        }
        return null;
      },
    );
    if (!mounted || input == null) return;

    final parsed = parseWorkspaceCreateRelativePath(input);
    final segments = parsed.segments;
    if (segments == null || segments.isEmpty) return;

    final targetRel = parentRelDir.isEmpty
        ? segments.join('/')
        : '$parentRelDir/${segments.join('/')}';
    final safeTarget = p.join(parentAbs, segments.join(p.separator));
    if (!_isPathInsideRoot(root, safeTarget)) {
      setState(() {
        _dirError = 'Target path is outside the workspace.';
      });
      return;
    }

    final dirsToExpand = <String>[];
    if (parentRelDir.isNotEmpty) {
      dirsToExpand.add(parentRelDir);
    }
    var acc = parentRelDir;
    for (var i = 0; i < segments.length - 1; i++) {
      acc = acc.isEmpty ? segments[i] : '$acc/${segments[i]}';
      dirsToExpand.add(acc);
    }

    try {
      if (isDirectory) {
        await Directory(safeTarget).create(recursive: true);
      } else {
        final file = File(safeTarget);
        await file.parent.create(recursive: true);
        await file.create(exclusive: true);
      }
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _dirError = 'Could not create "${segments.last}": $e';
      });
      return;
    }

    if (!mounted) return;
    setState(() {
      _dirError = null;
      _expandedDirs.addAll(dirsToExpand);
      _focusedPath = targetRel;
    });
    widget.onRefreshGit?.call();
    final dirsToRefresh = <String>{parentRelDir, ...dirsToExpand};
    await _refreshDirsAndExpanded(dirsToRefresh);
    if (!mounted) return;
    if (!isDirectory) {
      if (widget.displayMode == WorkspaceFilesDisplayMode.treeOnly) {
        widget.onFileSelected?.call(targetRel);
      } else {
        final created = _findEntryByRelativePath(targetRel);
        if (created != null) {
          await _openEntry(created);
        }
      }
    }
  }

  Future<void> _renameEntry(WorkspaceFsEntry entry) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || root == null) return;
    final parentRel = _parentDirOf(entry.relativePath);
    final oldPath = await resolveSafeMutationPath(root, entry.relativePath);
    if (!mounted || oldPath == null) {
      setState(() {
        _dirError = 'Cannot rename "${entry.name}" outside the workspace.';
      });
      return;
    }
    final parentAbs = p.dirname(oldPath);

    final nextRaw = await showTextPromptDialog(
      context,
      title: 'Rename',
      label: 'New name',
      initialValue: entry.name,
      initialSelection: renameSelectionForName(
        entry.name,
        isDirectory: entry.isDirectory,
      ),
      confirmLabel: 'Rename',
      icon: Icons.drive_file_rename_outline,
      inputKey: const Key('files-rename-input'),
      confirmKey: const Key('files-rename-confirm'),
      validator: (value) {
        final err = validateWorkspaceEntryName(value);
        if (err != null) return err;
        final trimmed = value.trim();
        if (trimmed == entry.name) return null;
        if (trimmed.toLowerCase() == entry.name.toLowerCase()) return null;
        final candidate = p.join(parentAbs, trimmed);
        if (FileSystemEntity.typeSync(candidate, followLinks: false) !=
            FileSystemEntityType.notFound) {
          return 'An item named "$trimmed" already exists.';
        }
        return null;
      },
    );
    if (!mounted || nextRaw == null) return;
    final newName = nextRaw.trim();
    if (newName == entry.name) return;

    final newPath = p.join(parentAbs, newName);
    final newRel = parentRel.isEmpty ? newName : '$parentRel/$newName';
    if (!_isPathInsideRoot(root, newPath)) {
      setState(() {
        _dirError = 'Cannot rename outside the workspace.';
      });
      return;
    }

    try {
      final type = await FileSystemEntity.type(oldPath, followLinks: false);
      switch (type) {
        case FileSystemEntityType.link:
          await Link(oldPath).rename(newPath);
        case FileSystemEntityType.directory:
          await Directory(oldPath).rename(newPath);
        default:
          await File(oldPath).rename(newPath);
      }
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _dirError = 'Could not rename "${entry.name}": $e';
      });
      return;
    }

    if (!mounted) return;
    final prevSelected =
        widget.displayMode == WorkspaceFilesDisplayMode.treeOnly
        ? widget.selectedFilePath
        : _selectedEntry?.relativePath;
    String? reloadRel;
    if (prevSelected == entry.relativePath) {
      reloadRel = newRel;
    } else if (entry.isDirectory &&
        prevSelected != null &&
        prevSelected.startsWith('${entry.relativePath}/')) {
      reloadRel = '$newRel${prevSelected.substring(entry.relativePath.length)}';
    }

    final expandedToReload = _expandedDirs
        .where(
          (d) =>
              d == entry.relativePath || d.startsWith('${entry.relativePath}/'),
        )
        .map(
          (d) => d == entry.relativePath
              ? newRel
              : '$newRel${d.substring(entry.relativePath.length)}',
        )
        .toList();

    setState(() {
      _dirError = null;
      _remapExpandedAndSelection(
        oldRel: entry.relativePath,
        newRel: newRel,
        isDirectory: entry.isDirectory,
      );
    });
    widget.onRefreshGit?.call();
    await _refreshDirsAndExpanded(<String>{parentRel, ...expandedToReload});
    if (reloadRel != null && mounted) {
      if (widget.displayMode == WorkspaceFilesDisplayMode.treeOnly) {
        widget.onFileSelected?.call(reloadRel);
      } else {
        final updated = _findEntryByRelativePath(reloadRel);
        if (updated != null) {
          await _openEntry(updated, highlightedLine: _highlightedLine);
        }
      }
    }
  }

  Future<void> _deleteEntry(WorkspaceFsEntry entry) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || root == null) return;
    final targetPath = await resolveSafeMutationPath(root, entry.relativePath);
    if (!mounted || targetPath == null) {
      setState(() {
        _dirError = 'Cannot delete "${entry.name}" outside the workspace.';
      });
      return;
    }

    final label = entry.isSymlink
        ? 'Delete'
        : (Platform.isMacOS ? 'Move to Trash' : 'Delete');
    final message = entry.isSymlink
        ? 'Delete the symlink "${entry.name}"? Its target will not be affected.'
        : entry.isDirectory
        ? 'Remove the folder "${entry.name}" and all of its contents?'
        : 'Remove "${entry.name}"?';

    final confirmed = await showConfirmDialog(
      context,
      title: entry.isSymlink
          ? 'Delete symlink "${entry.name}"?'
          : 'Delete "${entry.name}"?',
      message: message,
      confirmLabel: label,
      destructive: true,
      confirmKey: const Key('files-delete-confirm'),
    );
    if (!mounted || !confirmed) return;

    try {
      await deleteEntitySafely(
        targetPath,
        isSymlink: entry.isSymlink,
        fileOps: _fileOps,
      );
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _dirError = 'Could not delete "${entry.name}": $e';
      });
      return;
    }

    if (!mounted) return;
    final parentRel = _parentDirOf(entry.relativePath);
    setState(() {
      _dirError = null;
      _pruneDeletedPaths(entry.relativePath, isDirectory: entry.isDirectory);
    });
    widget.onRefreshGit?.call();
    await _loadDirectory(parentRel);
  }

  Future<void> _revealPath(String targetPath) async {
    final ok = await _fileOps.revealInFileManager(targetPath);
    if (!ok && mounted) {
      _showFeedback('Could not open file manager.');
    }
  }

  Future<void> _openPathInIde(String targetPath) async {
    final launcher = widget.ideLauncher ?? IdeLauncher.instance;
    final ok = await launcher.openPath(targetPath);
    if (!ok && mounted) {
      _showFeedback('No supported editor found.');
    }
  }

  List<MenuItem<_FileMenuAction>> _buildEntryMenuItems(
    WorkspaceFsEntry entry, {
    required bool canPaste,
  }) {
    final isMac = Platform.isMacOS;
    final hasDiff =
        !entry.isDirectory &&
        _gitFiles.containsKey(entry.relativePath) &&
        widget.onOpenInDiff != null;
    final hasIde = (widget.ideLauncher ?? IdeLauncher.instance).hasInstalledIde;

    return <MenuItem<_FileMenuAction>>[
      if (entry.isDirectory) ...[
        const MenuItem(
          itemKey: Key('files-menu-new-file'),
          value: _FileMenuAction.newFile,
          label: 'New File…',
          icon: Icons.note_add_outlined,
        ),
        const MenuItem(
          itemKey: Key('files-menu-new-folder'),
          value: _FileMenuAction.newFolder,
          label: 'New Folder…',
          icon: Icons.create_new_folder_outlined,
        ),
      ],
      if (hasDiff)
        const MenuItem(
          itemKey: Key('files-menu-open-diff'),
          value: _FileMenuAction.openInDiff,
          label: 'Open Changes',
          icon: Icons.difference_outlined,
        ),
      MenuItem(
        itemKey: const Key('files-menu-reveal'),
        value: _FileMenuAction.reveal,
        label: _revealLabel(),
        icon: Icons.folder_open_outlined,
        dividerBefore: entry.isDirectory || hasDiff,
      ),
      if (hasIde)
        const MenuItem(
          itemKey: Key('files-menu-open-ide'),
          value: _FileMenuAction.openInIde,
          label: 'Open in Editor',
          icon: Icons.open_in_new,
        ),
      MenuItem(
        itemKey: const Key('files-menu-cut'),
        value: _FileMenuAction.cut,
        label: 'Cut',
        shortcut: isMac ? '⌘X' : 'Ctrl+X',
        icon: Icons.content_cut,
        dividerBefore: true,
      ),
      MenuItem(
        itemKey: const Key('files-menu-copy'),
        value: _FileMenuAction.copy,
        label: 'Copy',
        shortcut: isMac ? '⌘C' : 'Ctrl+C',
        icon: Icons.copy_outlined,
      ),
      MenuItem(
        itemKey: const Key('files-menu-paste'),
        value: _FileMenuAction.paste,
        label: 'Paste',
        shortcut: isMac ? '⌘V' : 'Ctrl+V',
        icon: Icons.content_paste_outlined,
        enabled: canPaste,
      ),
      MenuItem(
        itemKey: const Key('files-menu-copy-path'),
        value: _FileMenuAction.copyPath,
        label: 'Copy Path',
        shortcut: isMac ? '⌥⌘C' : 'Shift+Alt+C',
        icon: Icons.link,
        dividerBefore: true,
      ),
      MenuItem(
        itemKey: const Key('files-menu-copy-relative-path'),
        value: _FileMenuAction.copyRelativePath,
        label: 'Copy Relative Path',
        shortcut: isMac ? '⇧⌥⌘C' : 'Ctrl+Shift+Alt+C',
        icon: Icons.alt_route,
      ),
      const MenuItem(
        itemKey: Key('files-menu-rename'),
        value: _FileMenuAction.rename,
        label: 'Rename…',
        shortcut: 'F2',
        icon: Icons.drive_file_rename_outline,
        dividerBefore: true,
      ),
      MenuItem(
        itemKey: const Key('files-menu-delete'),
        value: _FileMenuAction.delete,
        label: entry.isSymlink
            ? 'Delete'
            : (isMac ? 'Move to Trash' : 'Delete'),
        shortcut: isMac ? '⌘⌫' : 'Del',
        icon: Icons.delete_outline,
        destructive: true,
      ),
    ];
  }

  List<MenuItem<_FileMenuAction>> _buildRootMenuItems({
    required bool canPaste,
  }) {
    final isMac = Platform.isMacOS;
    return <MenuItem<_FileMenuAction>>[
      const MenuItem(
        itemKey: Key('files-menu-new-file'),
        value: _FileMenuAction.newFile,
        label: 'New File…',
        icon: Icons.note_add_outlined,
      ),
      const MenuItem(
        itemKey: Key('files-menu-new-folder'),
        value: _FileMenuAction.newFolder,
        label: 'New Folder…',
        icon: Icons.create_new_folder_outlined,
      ),
      MenuItem(
        itemKey: const Key('files-menu-paste'),
        value: _FileMenuAction.paste,
        label: 'Paste',
        shortcut: isMac ? '⌘V' : 'Ctrl+V',
        icon: Icons.content_paste_outlined,
        enabled: canPaste,
        dividerBefore: true,
      ),
      MenuItem(
        itemKey: const Key('files-menu-copy-path'),
        value: _FileMenuAction.copyPath,
        label: 'Copy Path',
        shortcut: isMac ? '⌥⌘C' : 'Shift+Alt+C',
        icon: Icons.link,
        dividerBefore: true,
      ),
      MenuItem(
        itemKey: const Key('files-menu-reveal'),
        value: _FileMenuAction.reveal,
        label: _revealLabel(),
        icon: Icons.folder_open_outlined,
      ),
      const MenuItem(
        itemKey: Key('files-menu-refresh'),
        value: _FileMenuAction.refresh,
        label: 'Refresh',
        icon: Icons.refresh,
        dividerBefore: true,
      ),
    ];
  }

  Future<void> _showEntryMenu(
    BuildContext context,
    WorkspaceFsEntry entry,
    Rect anchorRect, {
    Offset offset = const Offset(0, 4),
  }) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || !context.mounted || root == null) return;
    setState(() {
      _focusedPath = entry.relativePath;
      _menuOpenPath = entry.relativePath;
    });
    final clipboard = await _fileOps.readFileClipboard();
    if (!mounted || !context.mounted) {
      if (mounted) setState(() => _menuOpenPath = null);
      return;
    }
    _syncCutState(clipboard);
    _FileMenuAction? action;
    try {
      action = await showPopupMenuAt<_FileMenuAction>(
        context: context,
        anchorRect: anchorRect,
        offset: offset,
        minWidth: 224,
        maxHeight: 540,
        items: _buildEntryMenuItems(entry, canPaste: clipboard.isNotEmpty),
      );
    } finally {
      if (mounted) setState(() => _menuOpenPath = null);
    }
    if (!mounted || action == null) return;

    final targetDirRel = entry.isDirectory
        ? entry.relativePath
        : _parentDirOf(entry.relativePath);
    final absPath = _fullPathForRelative(root, entry.relativePath);

    switch (action) {
      case _FileMenuAction.newFile:
        await _createEntry(targetDirRel, isDirectory: false);
      case _FileMenuAction.newFolder:
        await _createEntry(targetDirRel, isDirectory: true);
      case _FileMenuAction.openInDiff:
        widget.onOpenInDiff?.call(entry.relativePath);
      case _FileMenuAction.reveal:
        await _revealPath(absPath);
      case _FileMenuAction.openInIde:
        await _openPathInIde(absPath);
      case _FileMenuAction.cut:
        await _writeEntryToFileClipboard(entry, FileClipboardOperation.cut);
      case _FileMenuAction.copy:
        await _writeEntryToFileClipboard(entry, FileClipboardOperation.copy);
      case _FileMenuAction.paste:
        await _pasteInto(targetDirRel);
      case _FileMenuAction.copyPath:
        await _copyEntryPath(entry);
      case _FileMenuAction.copyRelativePath:
        await _copyEntryRelativePath(entry);
      case _FileMenuAction.rename:
        await _renameEntry(entry);
      case _FileMenuAction.delete:
        await _deleteEntry(entry);
      case _FileMenuAction.refresh:
        await _refreshTreeAsync();
    }
  }

  Future<void> _showRootMenu(
    BuildContext context,
    Rect anchorRect, {
    Offset offset = const Offset(0, 4),
  }) async {
    final root =
        _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || !context.mounted || root == null) return;
    setState(() => _menuOpenPath = '');
    final clipboard = await _fileOps.readFileClipboard();
    if (!mounted || !context.mounted) {
      if (mounted) setState(() => _menuOpenPath = null);
      return;
    }
    _syncCutState(clipboard);
    _FileMenuAction? action;
    try {
      action = await showPopupMenuAt<_FileMenuAction>(
        context: context,
        anchorRect: anchorRect,
        offset: offset,
        minWidth: 224,
        maxHeight: 480,
        items: _buildRootMenuItems(canPaste: clipboard.isNotEmpty),
      );
    } finally {
      if (mounted) setState(() => _menuOpenPath = null);
    }
    if (!mounted || action == null) return;
    switch (action) {
      case _FileMenuAction.newFile:
        await _createEntry('', isDirectory: false);
      case _FileMenuAction.newFolder:
        await _createEntry('', isDirectory: true);
      case _FileMenuAction.paste:
        await _pasteInto('');
      case _FileMenuAction.copyPath:
        await _copyEntryPath(null);
      case _FileMenuAction.reveal:
        await _revealPath(root);
      case _FileMenuAction.refresh:
        await _refreshTreeAsync();
      default:
        break;
    }
  }

  Map<ShortcutActivator, VoidCallback> _buildTreeShortcuts() {
    final isMac = Platform.isMacOS;
    WorkspaceFsEntry? focusedEntry() {
      final rel = _focusedPath ?? _selectedEntry?.relativePath;
      if (rel == null || rel.isEmpty) return null;
      return _findEntryByRelativePath(rel);
    }

    String pasteTargetDir() {
      final entry = focusedEntry();
      if (entry == null) return '';
      return entry.isDirectory
          ? entry.relativePath
          : _parentDirOf(entry.relativePath);
    }

    return <ShortcutActivator, VoidCallback>{
      SingleActivator(
        LogicalKeyboardKey.keyC,
        meta: isMac,
        control: !isMac,
      ): () {
        final entry = focusedEntry();
        if (entry != null) {
          unawaited(
            _writeEntryToFileClipboard(entry, FileClipboardOperation.copy),
          );
        }
      },
      SingleActivator(
        LogicalKeyboardKey.keyX,
        meta: isMac,
        control: !isMac,
      ): () {
        final entry = focusedEntry();
        if (entry != null) {
          unawaited(
            _writeEntryToFileClipboard(entry, FileClipboardOperation.cut),
          );
        }
      },
      SingleActivator(
        LogicalKeyboardKey.keyV,
        meta: isMac,
        control: !isMac,
      ): () =>
          unawaited(_pasteInto(pasteTargetDir())),
      if (isMac) ...{
        const SingleActivator(
          LogicalKeyboardKey.keyC,
          meta: true,
          alt: true,
        ): () {
          final entry = focusedEntry();
          if (entry != null) unawaited(_copyEntryPath(entry));
        },
        const SingleActivator(
          LogicalKeyboardKey.keyC,
          meta: true,
          alt: true,
          shift: true,
        ): () {
          final entry = focusedEntry();
          if (entry != null) unawaited(_copyEntryRelativePath(entry));
        },
        const SingleActivator(LogicalKeyboardKey.backspace, meta: true): () {
          final entry = focusedEntry();
          if (entry != null) unawaited(_deleteEntry(entry));
        },
      } else ...{
        const SingleActivator(
          LogicalKeyboardKey.keyC,
          alt: true,
          shift: true,
        ): () {
          final entry = focusedEntry();
          if (entry != null) unawaited(_copyEntryPath(entry));
        },
        const SingleActivator(
          LogicalKeyboardKey.keyC,
          control: true,
          alt: true,
          shift: true,
        ): () {
          final entry = focusedEntry();
          if (entry != null) unawaited(_copyEntryRelativePath(entry));
        },
        const SingleActivator(LogicalKeyboardKey.delete): () {
          final entry = focusedEntry();
          if (entry != null) unawaited(_deleteEntry(entry));
        },
      },
      const SingleActivator(LogicalKeyboardKey.f2): () {
        final entry = focusedEntry();
        if (entry != null) unawaited(_renameEntry(entry));
      },
    };
  }

  Future<void> _refreshTreeAsync() async {
    widget.onRefreshGit?.call();
    setState(() => _dirError = null);
    await _loadDirectory('', parentIgnoredOverride: false);
    if (!mounted) return;
    final expanded = _expandedDirs.toList()
      ..sort((a, b) => a.split('/').length.compareTo(b.split('/').length));
    for (final dir in expanded) {
      if (!mounted) return;
      await _loadDirectory(dir);
    }
  }

  void _refreshTree() {
    unawaited(_refreshTreeAsync());
  }

  void _collapseAll() {
    if (_expandedDirs.isEmpty && _expandedBundles.isEmpty) return;
    setState(() {
      _expandedDirs.clear();
      _expandedBundles.clear();
    });
    _syncWatchers();
  }

  void _onSortSelected(FileSortField field) {
    setState(() {
      if (_sortField == field) {
        _sortDirection = _sortDirection == FileSortDirection.ascending
            ? FileSortDirection.descending
            : FileSortDirection.ascending;
      } else {
        _sortField = field;
        _sortDirection = field == FileSortField.name
            ? FileSortDirection.ascending
            : FileSortDirection.descending;
      }
    });
  }

  List<WorkspaceFsEntry> _sortedChildren(String relDir) {
    final raw = _childrenByDir[relDir];
    if (raw == null || raw.isEmpty) return const [];
    final filtered = _showHidden
        ? raw.toList()
        : raw.where((e) => !e.isHidden).toList();
    final dirSign = _sortDirection == FileSortDirection.ascending ? 1 : -1;
    filtered.sort((a, b) {
      if (a.isDirectory != b.isDirectory) {
        return a.isDirectory ? -1 : 1;
      }
      final cmp = switch (_sortField) {
        FileSortField.name => a.name.toLowerCase().compareTo(
          b.name.toLowerCase(),
        ),
        FileSortField.modified => a.modifiedAt.compareTo(b.modifiedAt),
        FileSortField.size => a.sizeBytes.compareTo(b.sizeBytes),
      };
      if (cmp != 0) return cmp * dirSign;
      return a.name.toLowerCase().compareTo(b.name.toLowerCase());
    });
    return filtered;
  }

  String? _readBundleMetaSync(String relPath) {
    final root = _canonicalRoot;
    if (root == null) return null;
    final full = p.normalize(p.join(root, relPath));
    if (!_isPathInsideRoot(root, full)) return null;
    try {
      final type = FileSystemEntity.typeSync(full, followLinks: false);
      if (type != FileSystemEntityType.file) return null;
      final file = File(full);
      final stat = file.statSync();
      if (stat.size <= 0 || stat.size > maxBundleMetaReadBytes) return null;
      return file.readAsStringSync();
    } catch (_) {
      return null;
    }
  }

  WorkspaceAssetBundle? _packageBundleForDir(WorkspaceFsEntry dirEntry) {
    final cached = _childrenByDir[dirEntry.relativePath];
    final files = <String>[];
    if (cached != null) {
      for (final child in cached) {
        if (child.isDirectory) continue;
        if (!_showHidden && child.isHidden) continue;
        files.add(child.relativePath);
      }
    } else {
      final root = _canonicalRoot;
      if (root == null) return null;
      final full = p.normalize(p.join(root, dirEntry.relativePath));
      if (!_isPathInsideRoot(root, full)) return null;
      try {
        final entities = Directory(full)
            .listSync(recursive: false, followLinks: false);
        for (final entity in entities) {
          if (entity is! File) continue;
          final name = p.basename(entity.path);
          if (!_showHidden && name.startsWith('.')) continue;
          files.add('${dirEntry.relativePath}/$name');
        }
      } catch (_) {
        return null;
      }
    }
    if (files.isEmpty) return null;
    final primary = pickBundlePackageEntry(files);
    if (primary == null) return null;
    final rest = files.where((f) => f != primary).toList()
      ..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
    return WorkspaceAssetBundle(
      id: dirEntry.relativePath,
      displayName: dirEntry.name,
      kind: WorkspaceBundleKind.package,
      primaryRelPath: primary,
      packageDirRelPath: dirEntry.relativePath,
      memberRelPaths: List.unmodifiable([primary, ...rest]),
    );
  }

  void _toggleBundle(WorkspaceAssetBundle bundle) {
    setState(() {
      if (_expandedBundles.contains(bundle.id)) {
        _expandedBundles.remove(bundle.id);
      } else {
        _expandedBundles.add(bundle.id);
      }
    });
    if (bundle.isPackage &&
        _expandedBundles.contains(bundle.id) &&
        !_childrenByDir.containsKey(bundle.packageDirRelPath)) {
      unawaited(_loadDirectory(bundle.packageDirRelPath!));
    }
  }

  void _openBundlePrimary(
    WorkspaceAssetBundle bundle,
    WorkspaceFsEntry fallback,
  ) {
    final target = bundle.primaryRelPath;
    if (widget.displayMode == WorkspaceFilesDisplayMode.treeOnly &&
        widget.onFileSelected != null) {
      widget.onFileSelected!(target);
      return;
    }
    final parent = _parentDirOf(target);
    final match = _childrenByDir[parent]
        ?.where((e) => e.relativePath == target)
        .firstOrNull;
    if (match != null) {
      unawaited(_openEntry(match));
      return;
    }
    unawaited(_openEntry(fallback));
  }

  WorkspaceGitStatus? _bundleGitStatus(WorkspaceAssetBundle bundle) {
    WorkspaceGitStatus? best;
    for (final member in bundle.memberRelPaths) {
      final info = _gitFiles[member];
      if (info == null) continue;
      if (best == null ||
          _gitStatusPriority(info.status) > _gitStatusPriority(best)) {
        best = info.status;
      }
    }
    return best;
  }

  _TreeRowState _rowStateFor(
    WorkspaceFsEntry entry, {
    bool forceExpanded = false,
  }) {
    if (!entry.isDirectory) return _TreeRowState.leaf;
    if (_loadingDirs.contains(entry.relativePath)) return _TreeRowState.loading;
    if (forceExpanded || _expandedDirs.contains(entry.relativePath)) {
      return _TreeRowState.expanded;
    }
    return _TreeRowState.collapsed;
  }

  void _collectNormalRows(String relDir, int depth, List<_TreeRow> out) {
    final children = _sortedChildren(relDir);
    if (!widget.enableAssetBundles || !_bundlesEnabled) {
      for (final entry in children) {
        final state = _rowStateFor(entry);
        out.add(_TreeRow(entry: entry, depth: depth, state: state));
        if (state == _TreeRowState.expanded) {
          _collectNormalRows(entry.relativePath, depth + 1, out);
        }
      }
      return;
    }

    final fileEntries = <String, WorkspaceFsEntry>{
      for (final entry in children)
        if (!entry.isDirectory) entry.relativePath: entry,
    };
    final detected = detectSiblingBundles(
      fileEntries.keys.toList(growable: false),
      readSmallTextSync: _readBundleMetaSync,
    );
    final bundleByPrimary = <String, WorkspaceAssetBundle>{
      for (final b in detected.bundles) b.primaryRelPath: b,
    };

    for (final entry in children) {
      if (entry.isDirectory && entry.name.toLowerCase().endsWith('.bundle')) {
        final pkgBundle = _packageBundleForDir(entry);
        if (pkgBundle != null) {
          final isExpanded = _expandedBundles.contains(pkgBundle.id);
          final state = _loadingDirs.contains(entry.relativePath)
              ? _TreeRowState.loading
              : (isExpanded ? _TreeRowState.expanded : _TreeRowState.collapsed);
          out.add(
            _TreeRow(
              entry: entry,
              depth: depth,
              state: state,
              bundle: pkgBundle,
              isBundlePackageDir: true,
            ),
          );
          if (isExpanded) {
            _collectNormalRows(entry.relativePath, depth + 1, out);
          }
          continue;
        }
      }

      if (!entry.isDirectory &&
          detected.bundledPaths.contains(entry.relativePath)) {
        final bundle = bundleByPrimary[entry.relativePath];
        if (bundle == null) continue;
        final isExpanded = _expandedBundles.contains(bundle.id);
        out.add(
          _TreeRow(
            entry: entry,
            depth: depth,
            state: isExpanded
                ? _TreeRowState.expanded
                : _TreeRowState.collapsed,
            bundle: bundle,
          ),
        );
        if (isExpanded) {
          for (final memberPath in bundle.memberRelPaths) {
            final memberEntry = fileEntries[memberPath];
            if (memberEntry != null) {
              out.add(
                _TreeRow(
                  entry: memberEntry,
                  depth: depth + 1,
                  state: _TreeRowState.leaf,
                ),
              );
            }
          }
        }
        continue;
      }

      final state = _rowStateFor(entry);
      out.add(_TreeRow(entry: entry, depth: depth, state: state));
      if (state == _TreeRowState.expanded) {
        _collectNormalRows(entry.relativePath, depth + 1, out);
      }
    }
  }

  bool _collectFilteredRows(
    String relDir,
    int depth,
    String query,
    List<_TreeRow> out,
  ) {
    final children = _sortedChildren(relDir);
    if (!widget.enableAssetBundles || !_bundlesEnabled) {
      var anyMatch = false;
      for (final entry in children) {
        final selfMatches = entry.name.toLowerCase().contains(query);
        if (entry.isDirectory) {
          final childRows = <_TreeRow>[];
          final hasChildMatch = _collectFilteredRows(
            entry.relativePath,
            depth + 1,
            query,
            childRows,
          );
          if (selfMatches || hasChildMatch) {
            anyMatch = true;
            out.add(
              _TreeRow(
                entry: entry,
                depth: depth,
                state: _rowStateFor(entry, forceExpanded: hasChildMatch),
              ),
            );
            if (hasChildMatch) {
              out.addAll(childRows);
            }
          }
        } else if (selfMatches) {
          anyMatch = true;
          out.add(
            _TreeRow(entry: entry, depth: depth, state: _TreeRowState.leaf),
          );
        }
      }
      return anyMatch;
    }

    final fileEntries = <String, WorkspaceFsEntry>{
      for (final entry in children)
        if (!entry.isDirectory) entry.relativePath: entry,
    };
    final detected = detectSiblingBundles(
      fileEntries.keys.toList(growable: false),
      readSmallTextSync: _readBundleMetaSync,
    );
    final bundleByPrimary = <String, WorkspaceAssetBundle>{
      for (final b in detected.bundles) b.primaryRelPath: b,
    };

    var anyMatch = false;
    for (final entry in children) {
      if (!entry.isDirectory &&
          detected.bundledPaths.contains(entry.relativePath)) {
        final bundle = bundleByPrimary[entry.relativePath];
        if (bundle == null) continue;
        final headerMatches = bundle.displayName.toLowerCase().contains(query);
        final matchedMembers = bundle.memberRelPaths
            .where((m) => p.posix.basename(m).toLowerCase().contains(query))
            .toList(growable: false);
        if (headerMatches || matchedMembers.isNotEmpty) {
          anyMatch = true;
          final expanded = matchedMembers.isNotEmpty;
          out.add(
            _TreeRow(
              entry: entry,
              depth: depth,
              state: expanded
                  ? _TreeRowState.expanded
                  : _TreeRowState.collapsed,
              bundle: bundle,
            ),
          );
          if (expanded) {
            for (final memberPath in matchedMembers) {
              final memberEntry = fileEntries[memberPath];
              if (memberEntry != null) {
                out.add(
                  _TreeRow(
                    entry: memberEntry,
                    depth: depth + 1,
                    state: _TreeRowState.leaf,
                  ),
                );
              }
            }
          }
        }
        continue;
      }

      final selfMatches = entry.name.toLowerCase().contains(query);
      if (entry.isDirectory) {
        final pkgBundle = entry.name.toLowerCase().endsWith('.bundle')
            ? _packageBundleForDir(entry)
            : null;
        final childRows = <_TreeRow>[];
        final hasChildMatch = _collectFilteredRows(
          entry.relativePath,
          depth + 1,
          query,
          childRows,
        );
        if (selfMatches || hasChildMatch) {
          anyMatch = true;
          out.add(
            _TreeRow(
              entry: entry,
              depth: depth,
              state: pkgBundle != null
                  ? (hasChildMatch
                        ? _TreeRowState.expanded
                        : _TreeRowState.collapsed)
                  : _rowStateFor(entry, forceExpanded: hasChildMatch),
              bundle: pkgBundle,
              isBundlePackageDir: pkgBundle != null,
            ),
          );
          if (hasChildMatch) {
            out.addAll(childRows);
          }
        }
      } else if (selfMatches) {
        anyMatch = true;
        out.add(
          _TreeRow(entry: entry, depth: depth, state: _TreeRowState.leaf),
        );
      }
    }
    return anyMatch;
  }

  List<_TreeRow> _buildVisibleTreeRows() {
    final query = _filterCtrl.text.trim().toLowerCase();
    final rows = <_TreeRow>[];
    if (query.isEmpty) {
      _collectNormalRows('', 0, rows);
    } else {
      _collectFilteredRows('', 0, query, rows);
    }
    return rows;
  }

  List<TextSpan> _highlightLine(
    int lineIndex,
    String line,
    String lang,
    Color baseColor,
    bool isDark,
  ) {
    final activeBridge = widget.bridge ?? MeeraiRustBridge.instance;
    if (!activeBridge.isNativeLoaded || line.isEmpty || lang.isEmpty) {
      return [
        TextSpan(
          text: line,
          style: TextStyle(color: baseColor),
        ),
      ];
    }
    var cached = _highlightCache[lineIndex];
    if (cached == null) {
      try {
        final raw = activeBridge.highlightCode(lang, line);
        final tokens = raw is List && raw.isNotEmpty
            ? (raw.first is List ? raw.first as List : raw)
            : const [];
        final parsed = <({String kind, String text})>[];
        for (final token in tokens) {
          if (token is! Map) continue;
          parsed.add((
            kind: token['kind']?.toString() ?? 'plain',
            text: token['text']?.toString() ?? '',
          ));
        }
        cached = parsed;
      } catch (_) {
        cached = const [];
      }
      _highlightCache[lineIndex] = cached;
    }
    if (cached.isEmpty) {
      return [
        TextSpan(
          text: line,
          style: TextStyle(color: baseColor),
        ),
      ];
    }
    return [
      for (final token in cached)
        TextSpan(
          text: token.text,
          style: TextStyle(
            color: token.kind == 'plain'
                ? baseColor
                : AppSyntaxColors.forKind(token.kind, dark: isDark),
          ),
        ),
    ];
  }

  Widget _buildExplorerHeader(AppColors colors) {
    final rootLabel = widget.workspaceRoot.trim().isEmpty
        ? 'Workspace'
        : p.basename(widget.workspaceRoot);
    final sortLabel = switch (_sortField) {
      FileSortField.name => 'Name',
      FileSortField.modified => 'Modified',
      FileSortField.size => 'Size',
    };
    final dirArrow = _sortDirection == FileSortDirection.ascending ? '↑' : '↓';
    final hasExpanded = _expandedDirs.isNotEmpty || _expandedBundles.isNotEmpty;
    final compactIconStyle = IconButton.styleFrom(
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      minimumSize: const Size.square(26),
      fixedSize: const Size.square(26),
      padding: EdgeInsets.zero,
    );

    return Container(
      height: 38,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(
        color: Colors.transparent,
        border: Border(bottom: BorderSide(color: colors.hairline)),
      ),
      child: Row(
        children: [
          FolderIcon(size: 14, color: colors.mutedForeground),
          const SizedBox(width: 6),
          Expanded(
            child: Tooltip(
              message: widget.workspaceRoot,
              waitDuration: const Duration(milliseconds: 400),
              child: Text(
                rootLabel.isEmpty ? '/' : rootLabel,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foreground,
                ),
              ),
            ),
          ),
          const SizedBox(width: 6),
          if (widget.enableAssetBundles)
            IconButton(
              key: const Key('files-bundle-toggle'),
              tooltip: _bundlesEnabled
                  ? 'Show raw files'
                  : 'Group asset bundles',
              onPressed: () =>
                  setState(() => _bundlesEnabled = !_bundlesEnabled),
              icon: Icon(
                Icons.inventory_2_outlined,
                size: 14.5,
                color: _bundlesEnabled
                    ? colors.primary
                    : colors.mutedForeground,
              ),
              style: compactIconStyle,
              constraints: const BoxConstraints.tightFor(width: 26, height: 26),
              padding: EdgeInsets.zero,
            ),
          if (widget.displayMode == WorkspaceFilesDisplayMode.treeOnly)
            IconButton(
              key: const Key('files-toggle-hidden'),
              tooltip: _showHidden ? 'Hide hidden files' : 'Show hidden files',
              onPressed: () => setState(() => _showHidden = !_showHidden),
              icon: Icon(
                _showHidden
                    ? Icons.visibility_outlined
                    : Icons.visibility_off_outlined,
                size: 14.5,
                color: _showHidden ? colors.foreground : colors.mutedForeground,
              ),
              style: compactIconStyle,
              constraints: const BoxConstraints.tightFor(width: 26, height: 26),
              padding: EdgeInsets.zero,
            )
          else
            KeyedSubtree(
              key: const Key('files-toggle-hidden'),
              child: TapSurface(
                borderRadius: AppRadii.radiusMd,
                selected: _showHidden,
                selectedColor: colors.sidebarAccent,
                color: colors.secondary.withValues(alpha: 0.6),
                tooltip: _showHidden
                    ? 'Hide hidden files'
                    : 'Show hidden files',
                onTap: () => setState(() => _showHidden = !_showHidden),
                child: Container(
                  height: 24,
                  padding: const EdgeInsets.symmetric(horizontal: 7),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        _showHidden
                            ? Icons.visibility_outlined
                            : Icons.visibility_off_outlined,
                        size: 12.5,
                        color: _showHidden
                            ? colors.foreground
                            : colors.mutedForeground,
                      ),
                      const SizedBox(width: 4),
                      Text(
                        'Hidden',
                        style: TextStyle(
                          fontSize: 12.5,
                          fontWeight: _showHidden
                              ? FontWeight.w500
                              : FontWeight.w400,
                          color: _showHidden
                              ? colors.foreground
                              : colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          const SizedBox(width: 4),
          PopupMenu<FileSortField>(
            key: const Key('files-sort-menu'),
            tooltip: 'Sort files ($sortLabel $dirArrow)',
            onSelected: _onSortSelected,
            items: [
              MenuItem(
                itemKey: const Key('files-sort-name'),
                value: FileSortField.name,
                label: _sortField == FileSortField.name
                    ? 'Name ($dirArrow)'
                    : 'Name',
                selected: _sortField == FileSortField.name,
              ),
              MenuItem(
                itemKey: const Key('files-sort-modified'),
                value: FileSortField.modified,
                label: _sortField == FileSortField.modified
                    ? 'Modified ($dirArrow)'
                    : 'Modified',
                selected: _sortField == FileSortField.modified,
              ),
              MenuItem(
                itemKey: const Key('files-sort-size'),
                value: FileSortField.size,
                label: _sortField == FileSortField.size
                    ? 'Size ($dirArrow)'
                    : 'Size',
                selected: _sortField == FileSortField.size,
              ),
            ],
            child: SizedBox(
              width: 26,
              height: 26,
              child: Icon(Icons.sort, size: 15, color: colors.mutedForeground),
            ),
          ),
          IconButton(
            key: const Key('files-collapse-all-button'),
            tooltip: 'Collapse all folders',
            onPressed: hasExpanded ? _collapseAll : null,
            icon: Icon(
              Icons.unfold_less,
              size: 15.5,
              color: hasExpanded
                  ? colors.mutedForeground
                  : colors.mutedForeground.withValues(alpha: 0.35),
            ),
            style: compactIconStyle,
            constraints: const BoxConstraints.tightFor(width: 26, height: 26),
            padding: EdgeInsets.zero,
          ),
          IconButton(
            key: const Key('files-refresh-button'),
            tooltip: 'Refresh',
            onPressed: _refreshTree,
            icon: Icon(
              Icons.refresh,
              size: 14.5,
              color: colors.mutedForeground,
            ),
            style: compactIconStyle,
            constraints: const BoxConstraints.tightFor(width: 26, height: 26),
            padding: EdgeInsets.zero,
          ),
          Builder(
            builder: (btnContext) => IconButton(
              key: const Key('files-root-menu'),
              tooltip: 'More actions',
              onPressed: () {
                final rect = anchorRectForContext(btnContext);
                if (rect == null) return;
                unawaited(_showRootMenu(btnContext, rect));
              },
              icon: Icon(
                Icons.more_horiz,
                size: 15,
                color: colors.mutedForeground,
              ),
              style: compactIconStyle,
              constraints: const BoxConstraints.tightFor(width: 26, height: 26),
              padding: EdgeInsets.zero,
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildDirectoryTree(AppColors colors, List<_TreeRow> rows) {
    final rootEntries = _childrenByDir[''] ?? const <WorkspaceFsEntry>[];
    final hiddenCount = rootEntries.where((e) => e.isHidden).length;
    final rootLoading = _loadingDirs.contains('') && rootEntries.isEmpty;
    var folderCount = 0;
    var fileCount = 0;
    var totalFileBytes = 0;
    for (final row in rows) {
      if (row.entry.isDirectory) {
        folderCount++;
      } else {
        fileCount++;
        totalFileBytes += row.entry.sizeBytes;
      }
    }
    final changedCount = _gitFiles.length;
    final summaryParts = <String>[
      if (folderCount > 0)
        '$folderCount ${folderCount == 1 ? "folder" : "folders"}',
      '$fileCount ${fileCount == 1 ? "file" : "files"}',
      if (fileCount > 0) formatWorkspaceFileSize(totalFileBytes),
      if (changedCount > 0) '$changedCount changed',
      if (!_showHidden && hiddenCount > 0) '$hiddenCount hidden',
    ];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(8, 8, 8, 4),
          child: SearchField(
            compact: true,
            fieldKey: const Key('files-filter-input'),
            controller: _filterCtrl,
            hintText: 'Filter files…',
            onChanged: (_) => setState(() {}),
          ),
        ),
        Padding(
          key: const Key('files-summary-bar'),
          padding: const EdgeInsets.fromLTRB(12, 2, 12, 4),
          child: Text(
            summaryParts.join(' · '),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: AppTypography.monoStyle(
              12.0,
              color: colors.mutedForeground,
              height: 1.2,
            ),
          ),
        ),
        if (_dirError != null)
          Padding(
            padding: const EdgeInsets.fromLTRB(10, 2, 10, 6),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              decoration: BoxDecoration(
                color: colors.tintFill(colors.destructive),
                borderRadius: AppRadii.radiusMd,
              ),
              child: Row(
                children: [
                  Icon(
                    Icons.error_outline,
                    size: 13.5,
                    color: colors.destructive,
                  ),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Text(
                      _dirError!,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12.5,
                        color: colors.destructiveText,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        Expanded(
          child: CallbackShortcuts(
            bindings: _buildTreeShortcuts(),
            child: Focus(
              focusNode: _treeFocusNode,
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onSecondaryTapUp: (details) {
                  _treeFocusNode.requestFocus();
                  final rect = anchorRectForGlobalPosition(
                    context,
                    details.globalPosition,
                  );
                  unawaited(_showRootMenu(context, rect, offset: Offset.zero));
                },
                child: rootLoading
                    ? const Center(
                        child: SizedBox(
                          width: 18,
                          height: 18,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        ),
                      )
                    : rows.isEmpty
                    ? SidebarEmptyState(
                        icon: Icons.folder_open_outlined,
                        title: _filterCtrl.text.trim().isNotEmpty
                            ? 'No matching items'
                            : 'Empty folder',
                        description: !_showHidden && hiddenCount > 0
                            ? '$hiddenCount hidden item(s) excluded.'
                            : 'Files in this workspace appear here.',
                      )
                    : ListView.builder(
                        padding: const EdgeInsets.fromLTRB(6, 2, 6, 10),
                        itemCount: rows.length,
                        itemBuilder: (context, index) =>
                            _buildTreeRow(colors, rows[index]),
                      ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildTreeRow(AppColors colors, _TreeRow row) {
    final entry = row.entry;
    final bundle = row.bundle;
    final selectedPath =
        widget.displayMode == WorkspaceFilesDisplayMode.treeOnly
        ? widget.selectedFilePath
        : _selectedEntry?.relativePath;
    final selected = bundle != null
        ? selectedPath == bundle.primaryRelPath
        : selectedPath == entry.relativePath;
    final menuOpen = _menuOpenPath == entry.relativePath;
    final isCut = _isPathCut(entry.relativePath);
    final fileGit = (entry.isDirectory || bundle != null)
        ? null
        : _gitFiles[entry.relativePath];
    final bundleGit = bundle != null ? _bundleGitStatus(bundle) : null;
    final dirGit = bundle != null
        ? bundleGit
        : (entry.isDirectory ? _gitDirs[entry.relativePath] : null);
    final effectivelyIgnored =
        entry.isIgnored &&
        (fileGit == null || fileGit.status == WorkspaceGitStatus.untracked);
    final baseOpacity = effectivelyIgnored
        ? (selected ? 0.85 : 0.46)
        : (entry.isHidden ? (selected ? 1.0 : 0.72) : 1.0);
    final gitColor = fileGit != null
        ? _gitStatusColor(fileGit.status, colors)
        : (dirGit != null ? _gitStatusColor(dirGit, colors) : null);

    return _FileTreeRow(
      row: row,
      colors: colors,
      selected: selected,
      menuOpen: menuOpen,
      rowOpacity: baseOpacity * (isCut ? 0.5 : 1.0),
      fileGit: fileGit,
      hasDirGit: dirGit != null,
      gitColor: gitColor,
      effectivelyIgnored: effectivelyIgnored,
      onToggleExpand: bundle != null ? () => _toggleBundle(bundle) : null,
      onTap: () {
        _treeFocusNode.requestFocus();
        setState(() => _focusedPath = entry.relativePath);
        if (bundle != null) {
          _openBundlePrimary(bundle, entry);
        } else {
          unawaited(_openEntry(entry));
        }
      },
      onOpenMenuAt: (rect, offset) {
        _treeFocusNode.requestFocus();
        unawaited(_showEntryMenu(context, entry, rect, offset: offset));
      },
    );
  }

  Widget _buildViewer(AppColors colors, {required bool sideBySide}) {
    final entry = _selectedEntry;
    if (entry == null) {
      return const SidebarEmptyState(
        icon: Icons.description_outlined,
        title: 'Select a file',
        description: 'Choose a file from the folder list to inspect its contents and metadata.',
      );
    }

    final loaded = _loadedFile;
    final textFile = loaded is _LoadedTextFile ? loaded : null;
    final fileGit = _gitFiles[entry.relativePath];
    final parentRel = p.dirname(entry.relativePath);
    final ext = p.extension(entry.name).replaceFirst('.', '');
    final kindLabel = ext.isNotEmpty ? ext.toUpperCase() : 'FILE';
    final isMarkdown = textFile?.kind == _TextContentKind.markdown;
    final isSvg = textFile?.kind == _TextContentKind.svg;
    final hasPreviewToggle = isMarkdown || isSvg;
    final isDark = colors.brightness == Brightness.dark;
    final isTruncated = switch (loaded) {
      _LoadedTextFile(:final isTruncated) => isTruncated,
      _LoadedBinaryFile(:final isTruncated) => isTruncated,
      _ => false,
    };

    final metaItems = <String>[
      formatWorkspaceFileSize(entry.sizeBytes),
      if (textFile != null)
        '${textFile.lines.length} ${textFile.lines.length == 1 ? "line" : "lines"}',
      formatWorkspaceDateFull(entry.modifiedAt),
      if (entry.modeString.isNotEmpty) entry.modeString,
      kindLabel,
      if (fileGit != null)
        'Git: ${fileGit.label}${fileGit.stageLabel.isNotEmpty ? " (${fileGit.stageLabel})" : ""}'
      else if (entry.isIgnored)
        'Git: Ignored',
      if (entry.isSymlink &&
          entry.symlinkTarget != null &&
          entry.symlinkTarget!.isNotEmpty)
        '→ ${entry.symlinkTarget}',
    ];

    Widget body;
    if (_loadingFile) {
      body = const Center(
        child: SizedBox(
          width: 18,
          height: 18,
          child: CircularProgressIndicator(strokeWidth: 2),
        ),
      );
    } else {
      body = switch (loaded) {
        null => const SidebarEmptyState(
          icon: Icons.error_outline,
          title: 'Unable to open file',
          description: 'File could not be read.',
        ),
        _LoadedErrorFile(:final message) => SidebarEmptyState(
          icon: Icons.error_outline,
          title: 'Unable to open file',
          description: message,
        ),
        _LoadedBinaryFile() => SidebarEmptyState(
          icon: Icons.insert_drive_file_outlined,
          title: 'Binary file',
          description:
              '${formatWorkspaceFileSize(entry.sizeBytes)} · ${formatWorkspaceDateFull(entry.modifiedAt)}'
              '${entry.modeString.isNotEmpty ? " · ${entry.modeString}" : ""}\n'
              'Preview is not available for binary files.',
        ),
        _LoadedImageFile(:final absolutePath) => InteractiveViewer(
          minScale: 0.25,
          maxScale: 4.0,
          child: Center(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Image.file(
                File(absolutePath),
                fit: BoxFit.contain,
                errorBuilder: (_, _, _) => const SidebarEmptyState(
                  expand: false,
                  icon: Icons.broken_image_outlined,
                  title: 'Image preview unavailable',
                  description: 'The image could not be decoded.',
                ),
              ),
            ),
          ),
        ),
        _LoadedTextFile(kind: _TextContentKind.markdown, :final content)
            when _markdownMode == _FileViewMode.preview =>
          SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(20, 16, 20, 24),
            child: MarkdownView(
              source: content,
              bridge: widget.bridge,
              textStyle: AppTypography.proseStyle(colors.foreground),
              onFileLinkTap: (path, line) => unawaited(
                _handleOpenRequest(
                  WorkspaceFileOpenRequest(
                    requestId: -1,
                    path: path,
                    line: line,
                  ),
                ),
              ),
            ),
          ),
        _LoadedTextFile(kind: _TextContentKind.svg, :final content)
            when _markdownMode == _FileViewMode.preview =>
          InteractiveViewer(
            minScale: 0.25,
            maxScale: 4.0,
            child: Center(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: SvgPicture.string(content, fit: BoxFit.contain),
              ),
            ),
          ),
        _LoadedTextFile(:final lines) => () {
          final lineNoWidth = '${lines.length}'.length * 8.5 + 14;
          return SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: SizedBox(
              width: 1200,
              child: ListView.builder(
                controller: _viewerScrollCtrl,
                padding: const EdgeInsets.symmetric(vertical: 8),
                itemCount: lines.length,
                itemBuilder: (context, index) {
                  final text = lines[index];
                  final isHighlighted = _highlightedLine == index + 1;
                  return Container(
                    color: isHighlighted ? colors.tintFill(colors.info) : null,
                    padding: const EdgeInsets.symmetric(
                      horizontal: 10,
                      vertical: 1,
                    ),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        SizedBox(
                          width: lineNoWidth,
                          child: Text(
                            '${index + 1}',
                            textAlign: TextAlign.right,
                            style: AppTypography.monoStyle(
                              12.5,
                              color: isHighlighted
                                  ? colors.infoText
                                  : colors.mutedForeground.withValues(
                                      alpha: 0.65,
                                    ),
                              fontWeight: isHighlighted
                                  ? FontWeight.w700
                                  : FontWeight.w400,
                            ),
                          ),
                        ),
                        const SizedBox(width: 12),
                        Expanded(
                          child: SelectableText.rich(
                            TextSpan(
                              style: AppTypography.monoStyle(
                                13.5,
                                color: colors.foreground,
                              ),
                              children: _highlightLine(
                                index,
                                text,
                                ext,
                                colors.foreground,
                                isDark,
                              ),
                            ),
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
            ),
          );
        }(),
      };
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        LayoutBuilder(
          builder: (context, headerConstraints) {
            final compactHeader = headerConstraints.maxWidth < 560;
            final showInlineMode = hasPreviewToggle && !compactHeader;
            final showInlineIde =
                loaded != null &&
                loaded.absolutePath.isNotEmpty &&
                !compactHeader;
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Container(
                  height: 36,
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                  decoration: BoxDecoration(
                    color: Colors.transparent,
                    border: Border(bottom: BorderSide(color: colors.hairline)),
                  ),
                  child: Row(
                    children: [
                      if (!sideBySide)
                        IconButton(
                          key: const Key('files-viewer-back'),
                          tooltip: 'Back to folder',
                          onPressed: () => setState(() {
                            _selectedEntry = null;
                            _loadedFile = null;
                          }),
                          icon: Icon(
                            Icons.arrow_back,
                            size: 15,
                            color: colors.foreground,
                          ),
                          constraints: const BoxConstraints.tightFor(
                            width: 26,
                            height: 26,
                          ),
                          padding: EdgeInsets.zero,
                        )
                      else
                        IconButton(
                          key: const Key('files-toggle-tree'),
                          tooltip: _dirPaneVisible
                              ? 'Hide folder list'
                              : 'Show folder list',
                          onPressed: () => setState(
                            () => _dirPaneVisible = !_dirPaneVisible,
                          ),
                          icon: Icon(
                            _dirPaneVisible
                                ? Icons.view_sidebar_outlined
                                : Icons.view_sidebar,
                            size: 15,
                            color: colors.mutedForeground,
                          ),
                          constraints: const BoxConstraints.tightFor(
                            width: 26,
                            height: 26,
                          ),
                          padding: EdgeInsets.zero,
                        ),
                      const SizedBox(width: 4),
                      FileLanguageIcon(path: entry.relativePath, size: 13.5),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Tooltip(
                          message: entry.relativePath,
                          waitDuration: const Duration(milliseconds: 400),
                          child: Row(
                            children: [
                              if (parentRel != '.' && parentRel.isNotEmpty)
                                Flexible(
                                  child: Text(
                                    '$parentRel/',
                                    overflow: TextOverflow.ellipsis,
                                    style: AppTypography.monoStyle(
                                      12.5,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                ),
                              Flexible(
                                child: Text(
                                  entry.name,
                                  overflow: TextOverflow.ellipsis,
                                  style: AppTypography.monoStyle(
                                    13.0,
                                    color: colors.foreground,
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                      if (showInlineMode) ...[
                        const SizedBox(width: 6),
                        SegmentedControl<_FileViewMode>(
                          key: const Key('files-md-mode-toggle'),
                          value: _markdownMode,
                          onChanged: (next) =>
                              setState(() => _markdownMode = next),
                          options: const [
                            SegmentOption(
                              value: _FileViewMode.preview,
                              label: 'Preview',
                            ),
                            SegmentOption(
                              value: _FileViewMode.source,
                              label: 'Source',
                            ),
                          ],
                        ),
                      ],
                      if (fileGit != null && widget.onOpenInDiff != null) ...[
                        const SizedBox(width: 4),
                        IconButton(
                          key: const Key('files-open-diff-button'),
                          tooltip: 'View diff in Changes',
                          onPressed: () =>
                              widget.onOpenInDiff!(entry.relativePath),
                          icon: Icon(
                            Icons.difference_outlined,
                            size: 14.5,
                            color: _gitStatusColor(fileGit.status, colors),
                          ),
                          constraints: const BoxConstraints.tightFor(
                            width: 26,
                            height: 26,
                          ),
                          padding: EdgeInsets.zero,
                        ),
                      ],
                      if (showInlineIde) ...[
                        const SizedBox(width: 6),
                        OpenIdeButton(
                          compact: true,
                          targetPath: loaded.absolutePath,
                          launcher: widget.ideLauncher,
                        ),
                      ],
                      const SizedBox(width: 4),
                      CopyButton(
                        buttonKey: const Key('files-copy-path-button'),
                        text: entry.relativePath,
                        tooltip: 'Copy relative path',
                        iconSize: 13.5,
                      ),
                      if (textFile != null)
                        CopyButton(
                          buttonKey: const Key('files-copy-content-button'),
                          text: textFile.content,
                          tooltip: 'Copy file contents',
                          iconSize: 13.5,
                        ),
                      Builder(
                        builder: (btnContext) => IconButton(
                          key: const Key('files-viewer-menu'),
                          tooltip: 'More actions',
                          onPressed: () {
                            final rect = anchorRectForContext(btnContext);
                            if (rect == null) return;
                            unawaited(_showEntryMenu(btnContext, entry, rect));
                          },
                          icon: Icon(
                            Icons.more_horiz,
                            size: 14.5,
                            color: colors.mutedForeground,
                          ),
                          constraints: const BoxConstraints.tightFor(
                            width: 26,
                            height: 26,
                          ),
                          padding: EdgeInsets.zero,
                        ),
                      ),
                    ],
                  ),
                ),
                Container(
                  key: const Key('files-viewer-metadata'),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 12,
                    vertical: 5,
                  ),
                  decoration: BoxDecoration(
                    color: Colors.transparent,
                    border: Border(bottom: BorderSide(color: colors.hairline)),
                  ),
                  child: SingleChildScrollView(
                    scrollDirection: Axis.horizontal,
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(
                          metaItems.join(' · '),
                          style: AppTypography.monoStyle(
                            12.0,
                            color: colors.mutedForeground,
                            height: 1.2,
                          ),
                        ),
                        if (compactHeader && hasPreviewToggle) ...[
                          const SizedBox(width: 10),
                          SegmentedControl<_FileViewMode>(
                            key: const Key('files-md-mode-toggle'),
                            value: _markdownMode,
                            onChanged: (next) =>
                                setState(() => _markdownMode = next),
                            options: const [
                              SegmentOption(
                                value: _FileViewMode.preview,
                                label: 'Preview',
                              ),
                              SegmentOption(
                                value: _FileViewMode.source,
                                label: 'Source',
                              ),
                            ],
                          ),
                        ],
                        if (compactHeader &&
                            loaded != null &&
                            loaded.absolutePath.isNotEmpty) ...[
                          const SizedBox(width: 8),
                          OpenIdeButton(
                            compact: true,
                            targetPath: loaded.absolutePath,
                            launcher: widget.ideLauncher,
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
              ],
            );
          },
        ),
        if (isTruncated)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
            color: colors.tintFill(colors.warning),
            child: Text(
              'Showing first 512 KB of ${formatWorkspaceFileSize(entry.sizeBytes)}',
              style: TextStyle(fontSize: 12.5, color: colors.warningText),
            ),
          ),
        Expanded(child: body),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    if (widget.workspaceRoot.trim().isEmpty) {
      return const SidebarEmptyState(
        icon: Icons.folder_open_outlined,
        title: 'No workspace selected',
        description: 'Open a folder to browse files and directories.',
      );
    }

    final rows = _buildVisibleTreeRows();

    return ColoredBox(
      key: const Key('workspace-files-panel'),
      color: Colors.transparent,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _buildExplorerHeader(colors),
          Expanded(
            child: widget.displayMode == WorkspaceFilesDisplayMode.treeOnly
                ? _buildDirectoryTree(colors, rows)
                : LayoutBuilder(
                    builder: (context, constraints) {
                      final sideBySide = constraints.maxWidth >= 700;
                      if (sideBySide) {
                        return Row(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            if (_dirPaneVisible)
                              ResizablePane(
                                key: const Key('files-tree-resizable'),
                                persistenceKey: 'explorer.tree',
                                handleKey: const Key(
                                  'files-tree-resize-handle',
                                ),
                                minWidth: 180,
                                maxWidth: (constraints.maxWidth - 280).clamp(
                                  180.0,
                                  640.0,
                                ),
                                defaultWidth: 280,
                                edge: PaneEdge.left,
                                showDivider: true,
                                child: _buildDirectoryTree(colors, rows),
                              ),
                            Expanded(
                              child: _buildViewer(colors, sideBySide: true),
                            ),
                          ],
                        );
                      }
                      if (_selectedEntry != null) {
                        return _buildViewer(colors, sideBySide: false);
                      }
                      return _buildDirectoryTree(colors, rows);
                    },
                  ),
          ),
        ],
      ),
    );
  }
}

class _FileTreeRow extends StatefulWidget {
  const _FileTreeRow({
    required this.row,
    required this.colors,
    required this.selected,
    required this.menuOpen,
    required this.rowOpacity,
    required this.fileGit,
    required this.hasDirGit,
    required this.gitColor,
    required this.effectivelyIgnored,
    required this.onTap,
    required this.onOpenMenuAt,
    this.onToggleExpand,
  });

  final _TreeRow row;
  final AppColors colors;
  final bool selected;
  final bool menuOpen;
  final double rowOpacity;
  final WorkspaceFileGitInfo? fileGit;
  final bool hasDirGit;
  final Color? gitColor;
  final bool effectivelyIgnored;
  final VoidCallback onTap;
  final VoidCallback? onToggleExpand;
  final void Function(Rect anchorRect, Offset offset) onOpenMenuAt;

  @override
  State<_FileTreeRow> createState() => _FileTreeRowState();
}

class _FileTreeRowState extends State<_FileTreeRow> {
  bool _hovered = false;

  Widget _buildMenuButton(AppColors colors, String relativePath) {
    return Builder(
      builder: (btnContext) => TapSurface(
        key: Key('files-entry-menu-$relativePath'),
        borderRadius: AppRadii.radiusSm,
        tooltip: 'More actions',
        onTap: () {
          final rect = anchorRectForContext(btnContext);
          if (rect == null) return;
          widget.onOpenMenuAt(rect, const Offset(0, 4));
        },
        child: SizedBox(
          width: 22,
          height: 22,
          child: Icon(
            Icons.more_horiz,
            size: 14,
            color: colors.mutedForeground,
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = widget.colors;
    final row = widget.row;
    final entry = row.entry;
    final selected = widget.selected;
    final fileGit = widget.fileGit;
    final gitColor = widget.gitColor;
    final showMenuButton = _hovered || widget.menuOpen;
    const indentStep = 14.0;
    final sizeLabel = entry.isDirectory
        ? ''
        : formatWorkspaceFileSize(entry.sizeBytes);
    final dateLabel = formatWorkspaceDateCompact(entry.modifiedAt);
    final tooltipLines = <String>[
      entry.relativePath,
      'Size: ${entry.isDirectory ? "Folder" : formatWorkspaceFileSize(entry.sizeBytes)}',
      'Modified: ${formatWorkspaceDateFull(entry.modifiedAt)}',
      if (entry.modeString.isNotEmpty) 'Mode: ${entry.modeString}',
      if (fileGit != null)
        'Git: ${fileGit.label}${fileGit.stageLabel.isNotEmpty ? " (${fileGit.stageLabel})" : ""}',
      if (widget.hasDirGit) 'Git: contains changes',
      if (widget.effectivelyIgnored) 'Git: Ignored',
      if (entry.isSymlink &&
          entry.symlinkTarget != null &&
          entry.symlinkTarget!.isNotEmpty)
        'Target: ${entry.symlinkTarget}',
    ];

    final bundle = row.bundle;
    final rowKey = bundle != null
        ? Key('files-bundle-${bundle.id}')
        : Key('files-entry-${entry.relativePath}');
    final labelText = bundle != null ? bundle.displayName : entry.name;
    return Padding(
      padding: const EdgeInsets.only(bottom: 1),
      child: KeyedSubtree(
        key: rowKey,
        child: TapSurface(
          borderRadius: AppRadii.radiusSm,
          selected: selected || widget.menuOpen,
          selectedColor: colors.sidebarAccent,
          tooltip: tooltipLines.join('\n'),
          semanticLabel: labelText,
          onHoverChanged: (hovered) {
            if (_hovered != hovered) setState(() => _hovered = hovered);
          },
          onTap: widget.onTap,
          onSecondaryTapUp: (details) {
            final rect = anchorRectForGlobalPosition(
              context,
              details.globalPosition,
            );
            widget.onOpenMenuAt(rect, Offset.zero);
          },
          child: Container(
            height: 29,
            padding: const EdgeInsets.only(left: 4, right: 6),
            child: Opacity(
              opacity: widget.rowOpacity,
              child: LayoutBuilder(
                builder: (context, rowConstraints) {
                  final showSize =
                      sizeLabel.isNotEmpty && rowConstraints.maxWidth >= 240;
                  final showDate = rowConstraints.maxWidth >= 300;
                  final hasTrailingMeta = showSize || showDate;
                  final metaRow = hasTrailingMeta
                      ? Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            if (showSize)
                              SizedBox(
                                width: 52,
                                child: Text(
                                  sizeLabel,
                                  textAlign: TextAlign.right,
                                  maxLines: 1,
                                  style: AppTypography.monoStyle(
                                    12.0,
                                    color: colors.mutedForeground,
                                    height: 1.1,
                                  ),
                                ),
                              ),
                            if (showDate) ...[
                              const SizedBox(width: 8),
                              Text(
                                dateLabel,
                                maxLines: 1,
                                style: AppTypography.monoStyle(
                                  12.0,
                                  color: colors.mutedForeground,
                                  height: 1.1,
                                ),
                              ),
                            ],
                          ],
                        )
                      : null;

                  return Row(
                    children: [
                      for (var d = 0; d < row.depth; d++)
                        SizedBox(
                          width: indentStep,
                          height: double.infinity,
                          child: Align(
                            alignment: Alignment.center,
                            child: Container(
                              width: 1,
                              height: double.infinity,
                              color: colors.hairline,
                            ),
                          ),
                        ),
                      SizedBox(
                        width: 16,
                        child: bundle != null
                            ? (row.loading
                                  ? const Center(
                                      child: SizedBox(
                                        width: 11,
                                        height: 11,
                                        child: CircularProgressIndicator(
                                          strokeWidth: 1.5,
                                        ),
                                      ),
                                    )
                                  : TapSurface(
                                      key: Key(
                                        'files-bundle-chevron-${bundle.id}',
                                      ),
                                      borderRadius: AppRadii.radiusXs,
                                      tooltip: row.expanded
                                          ? 'Collapse bundle'
                                          : 'Expand bundle',
                                      onTap: widget.onToggleExpand,
                                      child: Center(
                                        child: ChevronIcon.disclosure(
                                          expanded: row.expanded,
                                          size: 13,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ))
                            : (entry.isDirectory
                                  ? (row.loading
                                        ? const Center(
                                            child: SizedBox(
                                              width: 11,
                                              height: 11,
                                              child: CircularProgressIndicator(
                                                strokeWidth: 1.5,
                                              ),
                                            ),
                                          )
                                        : Center(
                                            child: ChevronIcon.disclosure(
                                              expanded: row.expanded,
                                              size: 13,
                                              color: colors.mutedForeground,
                                            ),
                                          ))
                                  : const SizedBox.shrink()),
                      ),
                      const SizedBox(width: 2),
                      if (bundle != null)
                        Icon(
                          Icons.inventory_2_outlined,
                          size: 13.5,
                          color: selected ? colors.foreground : colors.primary,
                        )
                      else if (entry.isDirectory)
                        row.expanded
                            ? Icon(
                                Icons.folder_open_outlined,
                                size: 14,
                                color: selected
                                    ? colors.foreground
                                    : colors.mutedForeground,
                              )
                            : FolderIcon(
                                size: 14,
                                color: selected
                                    ? colors.foreground
                                    : colors.mutedForeground,
                              )
                      else
                        FileLanguageIcon(path: entry.relativePath, size: 14),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Row(
                          children: [
                            Flexible(
                              child: Text(
                                labelText,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 13.5,
                                  fontWeight:
                                      (entry.isDirectory || bundle != null)
                                      ? FontWeight.w500
                                      : FontWeight.w400,
                                  color: selected
                                      ? colors.foregroundStrong
                                      : (fileGit != null
                                            ? gitColor!
                                            : colors.foreground),
                                ),
                              ),
                            ),
                            if (bundle != null) ...[
                              const SizedBox(width: 5),
                              Text(
                                '${workspaceBundleKindLabel(bundle.kind)} · ${bundle.fileCount}',
                                maxLines: 1,
                                style: AppTypography.monoStyle(
                                  11.5,
                                  color: colors.mutedForeground,
                                  height: 1.1,
                                ),
                              ),
                            ],
                            if (entry.isSymlink) ...[
                              const SizedBox(width: 4),
                              Icon(
                                Icons.link,
                                size: 11.5,
                                color: colors.mutedForeground,
                              ),
                            ],
                          ],
                        ),
                      ),
                      if (widget.hasDirGit) ...[
                        const SizedBox(width: 6),
                        Container(
                          key: Key('files-git-dir-${entry.relativePath}'),
                          width: 6,
                          height: 6,
                          decoration: BoxDecoration(
                            color: gitColor,
                            shape: BoxShape.circle,
                          ),
                        ),
                      ] else if (fileGit != null) ...[
                        const SizedBox(width: 6),
                        SizedBox(
                          width: 16,
                          child: Text(
                            fileGit.badge,
                            key: Key('files-git-status-${entry.relativePath}'),
                            textAlign: TextAlign.right,
                            style: AppTypography.monoStyle(
                              12.0,
                              color: gitColor,
                              fontWeight: FontWeight.w700,
                              height: 1.1,
                            ),
                          ),
                        ),
                      ],
                      if (metaRow != null) ...[
                        const SizedBox(width: 8),
                        Stack(
                          alignment: Alignment.centerRight,
                          children: [
                            AnimatedOpacity(
                              opacity: showMenuButton ? 0.0 : 1.0,
                              duration: const Duration(milliseconds: 110),
                              child: IgnorePointer(
                                ignoring: showMenuButton,
                                child: metaRow,
                              ),
                            ),
                            AnimatedOpacity(
                              opacity: showMenuButton ? 1.0 : 0.0,
                              duration: const Duration(milliseconds: 110),
                              child: IgnorePointer(
                                ignoring: !showMenuButton,
                                child: _buildMenuButton(
                                  colors,
                                  entry.relativePath,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ] else if (showMenuButton) ...[
                        const SizedBox(width: 4),
                        _buildMenuButton(colors, entry.relativePath),
                      ],
                    ],
                  );
                },
              ),
            ),
          ),
        ),
      ),
    );
  }
}
