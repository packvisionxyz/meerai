import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/copy_button.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/file_language_icon.dart';
import '../../ui/widgets/markdown_view.dart';
import '../../ui/widgets/open_ide_button.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/segmented_control.dart';
import '../../ui/widgets/tap_surface.dart';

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
  const WorkspaceFileGitInfo({
    required this.status,
    required this.stage,
  });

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

({Map<String, WorkspaceFileGitInfo> files, Map<String, WorkspaceGitStatus> dirs})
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

enum _TextContentKind { plain, markdown }

enum _IgnoreScope { any, directoryOnly }

enum _IgnoreAnchor { basename, relativePath }

enum _IgnoreEffect { ignore, unignore }

enum _TreeRowState { leaf, collapsed, loading, expanded }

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
          final hasSlashAfter =
              i + 2 < pattern.length && pattern[i + 2] == '/';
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
  const _LoadedFile({
    required this.entry,
    required this.absolutePath,
  });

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
  const _LoadedImageFile({
    required super.entry,
    required super.absolutePath,
  });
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
    return kb >= 100 ? '${kb.toStringAsFixed(0)} KB' : '${kb.toStringAsFixed(1)} KB';
  }
  final mb = kb / 1024;
  if (mb < 1024) {
    return mb >= 100 ? '${mb.toStringAsFixed(0)} MB' : '${mb.toStringAsFixed(1)} MB';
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
  final candidate = p.normalize(p.join(canonicalRoot, segments.join(p.separator)));
  if (!_isPathInsideRoot(canonicalRoot, candidate)) return null;
  try {
    final entityType = await FileSystemEntity.type(candidate, followLinks: false);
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
    throw const FileSystemException('Directory is outside the workspace root or missing.');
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

class WorkspaceFilesPanel extends StatefulWidget {
  const WorkspaceFilesPanel({
    super.key,
    required this.workspaceRoot,
    this.gitChanges = const <AgentFileChange>[],
    this.onOpenInDiff,
    this.onRefreshGit,
    this.bridge,
    this.ideLauncher,
  });

  final String workspaceRoot;
  final List<AgentFileChange> gitChanges;
  final ValueChanged<String>? onOpenInDiff;
  final VoidCallback? onRefreshGit;
  final MeeraiRustBridge? bridge;
  final IdeLauncher? ideLauncher;

  @override
  State<WorkspaceFilesPanel> createState() => _WorkspaceFilesPanelState();
}

class _TreeRow {
  const _TreeRow({
    required this.entry,
    required this.depth,
    required this.state,
  });

  final WorkspaceFsEntry entry;
  final int depth;
  final _TreeRowState state;

  bool get expanded => state == _TreeRowState.expanded;
  bool get loading => state == _TreeRowState.loading;
}

class _WorkspaceFilesPanelState extends State<WorkspaceFilesPanel> {
  final TextEditingController _filterCtrl = TextEditingController();
  final Map<int, List<({String kind, String text})>> _highlightCache = {};
  final Map<String, List<WorkspaceFsEntry>> _childrenByDir =
      <String, List<WorkspaceFsEntry>>{};
  final Set<String> _expandedDirs = <String>{};
  final Set<String> _loadingDirs = <String>{};
  final Map<String, int> _dirSeqByPath = <String, int>{};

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
  _FileViewMode _markdownMode = _FileViewMode.preview;

  int _fileSeq = 0;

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
    _rebuildGitMap();
    unawaited(_loadDirectory(''));
  }

  @override
  void didUpdateWidget(covariant WorkspaceFilesPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!identical(oldWidget.gitChanges, widget.gitChanges)) {
      _rebuildGitMap();
    }
    if (oldWidget.workspaceRoot != widget.workspaceRoot) {
      _childrenByDir.clear();
      _expandedDirs.clear();
      _loadingDirs.clear();
      _dirSeqByPath.clear();
      _canonicalRoot = null;
      _selectedEntry = null;
      _loadedFile = null;
      _highlightCache.clear();
      _filterCtrl.clear();
      unawaited(_loadDirectory(''));
    }
  }

  @override
  void dispose() {
    _filterCtrl.dispose();
    super.dispose();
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
  }) async {
    final seq = (_dirSeqByPath[relDir] ?? 0) + 1;
    _dirSeqByPath[relDir] = seq;
    setState(() {
      _loadingDirs.add(relDir);
      if (relDir.isEmpty) _dirError = null;
    });
    final root = _canonicalRoot ?? await _resolveCanonicalRoot(widget.workspaceRoot);
    if (!mounted || _dirSeqByPath[relDir] != seq) return;
    if (root == null) {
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
      return;
    }
    final root = _canonicalRoot;
    if (root == null) return;
    final safe = await _resolveSafeChild(root, rel);
    if (!mounted) return;
    if (safe == null) {
      setState(() {
        _dirError = 'Cannot open "${entry.name}": target is outside the workspace.';
      });
      return;
    }
    setState(() {
      _dirError = null;
      _expandedDirs.add(rel);
    });
    if (!_childrenByDir.containsKey(rel)) {
      await _loadDirectory(rel, parentIgnoredOverride: entry.isIgnored);
    }
  }

  Future<void> _openEntry(WorkspaceFsEntry entry) async {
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

    final seq = ++_fileSeq;
    setState(() {
      _selectedEntry = entry;
      _loadingFile = true;
      _loadedFile = null;
      _highlightCache.clear();
      _markdownMode = _FileViewMode.preview;
    });
    final loaded = await _loadFileForPreview(root, entry);
    if (!mounted || seq != _fileSeq) return;
    setState(() {
      _loadedFile = loaded;
      _loadingFile = false;
    });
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
    if (_expandedDirs.isEmpty) return;
    setState(_expandedDirs.clear);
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
        FileSortField.name =>
          a.name.toLowerCase().compareTo(b.name.toLowerCase()),
        FileSortField.modified => a.modifiedAt.compareTo(b.modifiedAt),
        FileSortField.size => a.sizeBytes.compareTo(b.sizeBytes),
      };
      if (cmp != 0) return cmp * dirSign;
      return a.name.toLowerCase().compareTo(b.name.toLowerCase());
    });
    return filtered;
  }

  _TreeRowState _rowStateFor(WorkspaceFsEntry entry, {bool forceExpanded = false}) {
    if (!entry.isDirectory) return _TreeRowState.leaf;
    if (_loadingDirs.contains(entry.relativePath)) return _TreeRowState.loading;
    if (forceExpanded || _expandedDirs.contains(entry.relativePath)) {
      return _TreeRowState.expanded;
    }
    return _TreeRowState.collapsed;
  }

  void _collectNormalRows(String relDir, int depth, List<_TreeRow> out) {
    for (final entry in _sortedChildren(relDir)) {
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
    var anyMatch = false;
    for (final entry in _sortedChildren(relDir)) {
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
        out.add(_TreeRow(entry: entry, depth: depth, state: _TreeRowState.leaf));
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
      return [TextSpan(text: line, style: TextStyle(color: baseColor))];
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
      return [TextSpan(text: line, style: TextStyle(color: baseColor))];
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
    final hasExpanded = _expandedDirs.isNotEmpty;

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
                  fontSize: 12.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foreground,
                ),
              ),
            ),
          ),
          const SizedBox(width: 6),
          KeyedSubtree(
            key: const Key('files-toggle-hidden'),
            child: TapSurface(
              borderRadius: AppRadii.radiusMd,
              selected: _showHidden,
              selectedColor: colors.sidebarAccent,
              tooltip: _showHidden ? 'Hide hidden files' : 'Show hidden files',
              onTap: () => setState(() => _showHidden = !_showHidden),
              child: Container(
                height: 24,
                padding: const EdgeInsets.symmetric(horizontal: 7),
                decoration: BoxDecoration(
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(
                    color: _showHidden ? colors.border : colors.hairline,
                  ),
                ),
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
                        fontSize: 11.5,
                        fontWeight:
                            _showHidden ? FontWeight.w500 : FontWeight.w400,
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
              child: Icon(
                Icons.sort,
                size: 15,
                color: colors.mutedForeground,
              ),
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
            constraints: const BoxConstraints.tightFor(width: 26, height: 26),
            padding: EdgeInsets.zero,
          ),
        ],
      ),
    );
  }

  Widget _buildDirectoryTree(
    AppColors colors,
    List<_TreeRow> rows,
  ) {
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
      if (folderCount > 0) '$folderCount ${folderCount == 1 ? "folder" : "folders"}',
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
              11,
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
                        fontSize: 11.5,
                        color: colors.destructiveText,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        Expanded(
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
      ],
    );
  }

  Widget _buildTreeRow(AppColors colors, _TreeRow row) {
    final entry = row.entry;
    const indentStep = 14.0;
    final selected = _selectedEntry?.relativePath == entry.relativePath;
    final fileGit = entry.isDirectory ? null : _gitFiles[entry.relativePath];
    final dirGit = entry.isDirectory ? _gitDirs[entry.relativePath] : null;
    final effectivelyIgnored =
        entry.isIgnored &&
        (fileGit == null || fileGit.status == WorkspaceGitStatus.untracked);
    final rowOpacity = effectivelyIgnored
        ? (selected ? 0.85 : 0.46)
        : (entry.isHidden ? (selected ? 1.0 : 0.72) : 1.0);
    final gitColor = fileGit != null
        ? _gitStatusColor(fileGit.status, colors)
        : (dirGit != null ? _gitStatusColor(dirGit, colors) : null);
    final sizeLabel =
        entry.isDirectory ? '' : formatWorkspaceFileSize(entry.sizeBytes);
    final dateLabel = formatWorkspaceDateCompact(entry.modifiedAt);
    final tooltipLines = <String>[
      entry.relativePath,
      'Size: ${entry.isDirectory ? "Folder" : formatWorkspaceFileSize(entry.sizeBytes)}',
      'Modified: ${formatWorkspaceDateFull(entry.modifiedAt)}',
      if (entry.modeString.isNotEmpty) 'Mode: ${entry.modeString}',
      if (fileGit != null)
        'Git: ${fileGit.label}${fileGit.stageLabel.isNotEmpty ? " (${fileGit.stageLabel})" : ""}',
      if (dirGit != null) 'Git: contains changes',
      if (effectivelyIgnored) 'Git: Ignored',
      if (entry.isSymlink &&
          entry.symlinkTarget != null &&
          entry.symlinkTarget!.isNotEmpty)
        'Target: ${entry.symlinkTarget}',
    ];

    return Padding(
      padding: const EdgeInsets.only(bottom: 1),
      child: KeyedSubtree(
        key: Key('files-entry-${entry.relativePath}'),
        child: TapSurface(
          borderRadius: AppRadii.radiusSm,
          selected: selected,
          selectedColor: colors.sidebarAccent,
          tooltip: tooltipLines.join('\n'),
          semanticLabel: entry.name,
          onTap: () => unawaited(_openEntry(entry)),
          child: Container(
            height: 27,
            padding: const EdgeInsets.only(left: 4, right: 8),
            decoration: selected
                ? BoxDecoration(
                    borderRadius: AppRadii.radiusSm,
                    border: Border.all(color: colors.border),
                  )
                : null,
            child: Opacity(
              opacity: rowOpacity,
              child: Row(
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
                    child: entry.isDirectory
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
                        : const SizedBox.shrink(),
                  ),
                  const SizedBox(width: 2),
                  if (entry.isDirectory)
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
                            entry.name,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 12.5,
                              fontWeight: entry.isDirectory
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
                  if (dirGit != null) ...[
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
                          11,
                          color: gitColor,
                          fontWeight: FontWeight.w700,
                          height: 1.1,
                        ),
                      ),
                    ),
                  ],
                  if (sizeLabel.isNotEmpty) ...[
                    const SizedBox(width: 8),
                    SizedBox(
                      width: 52,
                      child: Text(
                        sizeLabel,
                        textAlign: TextAlign.right,
                        maxLines: 1,
                        style: AppTypography.monoStyle(
                          11,
                          color: colors.mutedForeground,
                          height: 1.1,
                        ),
                      ),
                    ),
                  ],
                  const SizedBox(width: 8),
                  Text(
                    dateLabel,
                    maxLines: 1,
                    style: AppTypography.monoStyle(
                      11,
                      color: colors.mutedForeground,
                      height: 1.1,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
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
            ),
          ),
        _LoadedTextFile(:final lines) => () {
          final lineNoWidth = '${lines.length}'.length * 8.5 + 14;
          return SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: SizedBox(
              width: 1200,
              child: ListView.builder(
                padding: const EdgeInsets.symmetric(vertical: 8),
                itemCount: lines.length,
                itemBuilder: (context, index) {
                  final text = lines[index];
                  return Padding(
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
                          11.5,
                          color: colors.mutedForeground.withValues(alpha: 0.65),
                        ),
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: SelectableText.rich(
                        TextSpan(
                          style: AppTypography.monoStyle(
                            12.5,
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
                  tooltip: _dirPaneVisible ? 'Hide folder list' : 'Show folder list',
                  onPressed: () =>
                      setState(() => _dirPaneVisible = !_dirPaneVisible),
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
                              11.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      Flexible(
                        child: Text(
                          entry.name,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.monoStyle(
                            12,
                            color: colors.foreground,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (isMarkdown) ...[
                const SizedBox(width: 6),
                SegmentedControl<_FileViewMode>(
                  key: const Key('files-md-mode-toggle'),
                  value: _markdownMode,
                  onChanged: (next) => setState(() => _markdownMode = next),
                  options: const [
                    SegmentOption(value: _FileViewMode.preview, label: 'Preview'),
                    SegmentOption(value: _FileViewMode.source, label: 'Source'),
                  ],
                ),
              ],
              if (fileGit != null && widget.onOpenInDiff != null) ...[
                const SizedBox(width: 4),
                IconButton(
                  key: const Key('files-open-diff-button'),
                  tooltip: 'View diff in Changes',
                  onPressed: () => widget.onOpenInDiff!(entry.relativePath),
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
              if (loaded != null && loaded.absolutePath.isNotEmpty) ...[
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
                tooltip: 'Copy path',
                iconSize: 13.5,
              ),
              if (textFile != null)
                CopyButton(
                  buttonKey: const Key('files-copy-content-button'),
                  text: textFile.content,
                  tooltip: 'Copy file contents',
                  iconSize: 13.5,
                ),
            ],
          ),
        ),
        Container(
          key: const Key('files-viewer-metadata'),
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
          decoration: BoxDecoration(
            color: Colors.transparent,
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Text(
              metaItems.join(' · '),
              style: AppTypography.monoStyle(
                11,
                color: colors.mutedForeground,
                height: 1.2,
              ),
            ),
          ),
        ),
        if (isTruncated)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
            color: colors.tintFill(colors.warning),
            child: Text(
              'Showing first 512 KB of ${formatWorkspaceFileSize(entry.sizeBytes)}',
              style: TextStyle(fontSize: 11.5, color: colors.warningText),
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
            child: LayoutBuilder(
              builder: (context, constraints) {
                final sideBySide = constraints.maxWidth >= 700;
                if (sideBySide) {
                  return Row(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      if (_dirPaneVisible) ...[
                        SizedBox(
                          width: 320,
                          child: _buildDirectoryTree(colors, rows),
                        ),
                        const AppVerticalDivider(),
                      ],
                      Expanded(child: _buildViewer(colors, sideBySide: true)),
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
