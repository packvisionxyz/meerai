import 'dart:convert';

import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';

class TimelineRawEntry {
  const TimelineRawEntry({
    required this.type,
    required this.id,
    this.turnId,
    this.text = '',
    this.reasoning = '',
    this.name,
    this.args = '',
    this.status,
    this.output,
    this.editDiff = const <AgentUnifiedLine>[],
    this.durationMs,
    this.atMs = 0,
    this.agent,
    this.report,
    this.childSessionId,
    this.model,
    this.stepsUsed,
    this.maxSteps,
    this.activeTool,
    this.questions = const <Map<String, dynamic>>[],
    this.answers = const <Map<String, dynamic>>[],
    this.resolved = false,
  });

  final String type;
  final String id;
  final String? turnId;
  final String text;
  final String reasoning;
  final String? name;
  final String args;
  final String? status;
  final String? output;
  final List<AgentUnifiedLine> editDiff;
  final int? durationMs;
  final int atMs;
  final String? agent;
  final String? report;
  final String? childSessionId;
  final String? model;
  final int? stepsUsed;
  final int? maxSteps;
  final String? activeTool;
  final List<Map<String, dynamic>> questions;
  final List<Map<String, dynamic>> answers;
  final bool resolved;

  factory TimelineRawEntry.fromAgent(AgentTranscriptEntry entry) {
    return TimelineRawEntry(
      type: entry.type,
      id: entry.id,
      turnId: entry.turnId,
      text: entry.text,
      reasoning: entry.reasoning,
      name: entry.name,
      args: entry.args,
      status: entry.status,
      output: entry.output,
      editDiff: entry.editDiff,
      atMs: entry.atMs,
      agent: entry.agent,
      report: entry.report,
      childSessionId: entry.childSessionId,
      model: entry.model,
      stepsUsed: entry.stepsUsed,
      maxSteps: entry.maxSteps,
      activeTool: entry.activeTool,
      questions: entry.questions,
      answers: entry.answers,
      resolved: entry.resolved,
    );
  }

  factory TimelineRawEntry.fromHub(HubTranscriptEntry entry) {
    return TimelineRawEntry(
      type: entry.type,
      id: entry.id,
      text: entry.text,
      reasoning: entry.reasoning,
      name: entry.name,
      args: entry.args,
      status: entry.status,
      output: entry.output,
      editDiff: entry.editDiff,
      atMs: entry.atMs,
      agent: entry.agent,
      report: entry.report,
      childSessionId: entry.childSessionId,
      model: entry.model,
      stepsUsed: entry.stepsUsed,
      maxSteps: entry.maxSteps,
      activeTool: entry.activeTool,
      questions: entry.questions,
      answers: entry.answers,
      resolved: entry.resolved,
    );
  }

  factory TimelineRawEntry.fromStudio(StudioChatEntryInfo entry) {
    if (entry.kind == 'subagent') {
      return TimelineRawEntry(
        type: 'subagent',
        id: entry.id,
        name: entry.name,
        agent: entry.agent,
        status: entry.status,
        report: entry.output ?? entry.text,
        childSessionId: entry.childSessionId,
        stepsUsed: entry.stepsUsed,
        maxSteps: entry.maxSteps,
        activeTool: entry.activeTool,
        atMs: entry.atMs,
      );
    }
    if (entry.kind == 'tool') {
      return TimelineRawEntry(
        type: 'toolCall',
        id: entry.id,
        name: entry.toolName,
        args: entry.args ?? (entry.output == null ? entry.text : ''),
        status: entry.status,
        output: entry.output ?? (entry.args != null ? entry.text : null),
        editDiff: entry.editDiff,
        atMs: entry.atMs,
      );
    }
    return TimelineRawEntry(
      type: switch (entry.kind) {
        'user' => 'user',
        'assistant' => 'assistant',
        'error' => 'error',
        _ => 'system',
      },
      id: entry.id,
      text: entry.text,
      reasoning: entry.reasoning ?? '',
      status: entry.status,
      atMs: entry.atMs,
    );
  }
}

enum TimelineToolCategory { explore, command, edit, other }

class TimelineEditedFile {
  const TimelineEditedFile({
    required this.path,
    required this.additions,
    required this.deletions,
    required this.entry,
  });

  final String path;
  final int additions;
  final int deletions;
  final TimelineRawEntry entry;
}

sealed class TimelineItem {
  const TimelineItem();
}

final class TimelinePromptItem extends TimelineItem {
  const TimelinePromptItem({required this.entry, required this.isPinned});

  final TimelineRawEntry entry;
  final bool isPinned;
}

final class TimelineExploreGroupItem extends TimelineItem {
  const TimelineExploreGroupItem({
    required this.entries,
    required this.targets,
  });

  final List<TimelineRawEntry> entries;
  final List<String> targets;
}

final class TimelineCommandItem extends TimelineItem {
  const TimelineCommandItem({
    required this.entry,
    required this.command,
    required this.statusLabel,
    this.durationLabel,
  });

  final TimelineRawEntry entry;
  final String command;
  final String statusLabel;
  final String? durationLabel;
}

final class TimelineEditGroupItem extends TimelineItem {
  const TimelineEditGroupItem({
    required this.entries,
    required this.files,
    required this.totalAdditions,
    required this.totalDeletions,
  });

  final List<TimelineRawEntry> entries;
  final List<TimelineEditedFile> files;
  final int totalAdditions;
  final int totalDeletions;
}

final class TimelineOtherToolItem extends TimelineItem {
  const TimelineOtherToolItem({required this.entry});

  final TimelineRawEntry entry;
}

final class TimelineAssistantItem extends TimelineItem {
  const TimelineAssistantItem({required this.entry});

  final TimelineRawEntry entry;
}

final class TimelineNoticeItem extends TimelineItem {
  const TimelineNoticeItem({required this.entry});

  final TimelineRawEntry entry;
}

final class TimelineErrorItem extends TimelineItem {
  const TimelineErrorItem({required this.entry});

  final TimelineRawEntry entry;
}

final class TimelineThoughtItem extends TimelineItem {
  const TimelineThoughtItem({
    required this.reasoning,
    this.isStreaming = false,
  });

  final String reasoning;
  final bool isStreaming;
}

final class TimelineActivityDigestItem extends TimelineItem {
  const TimelineActivityDigestItem({
    required this.steps,
    required this.thoughtCount,
    required this.commandCount,
    required this.failedCount,
    required this.exploredFileCount,
    required this.editedFileCount,
    required this.totalAdditions,
    required this.totalDeletions,
    required this.otherToolCount,
    required this.hasRunning,
    this.durationMs,
  });

  final List<TimelineItem> steps;
  final int thoughtCount;
  final int commandCount;
  final int failedCount;
  final int exploredFileCount;
  final int editedFileCount;
  final int totalAdditions;
  final int totalDeletions;
  final int otherToolCount;
  final bool hasRunning;
  final int? durationMs;
}

class TimelineToolLineRange {
  const TimelineToolLineRange({required this.start, this.end});

  final int start;
  final int? end;

  String format() {
    if (end != null && end! > start) return '#L$start-$end';
    return '#L$start';
  }
}

TimelineToolLineRange? extractToolLineRange(TimelineRawEntry entry) {
  final map = _tryDecodeMap(entry.args);
  if (map == null) return null;
  int? parseInt(List<String> keys) {
    for (final k in keys) {
      final v = map[k];
      if (v is num && v > 0) return v.round();
      if (v is String) {
        final parsed = int.tryParse(v.trim());
        if (parsed != null && parsed > 0) return parsed;
      }
    }
    return null;
  }

  final start = parseInt(const [
    'startLine',
    'StartLine',
    'start_line',
    'offset',
    'line',
    'Line',
  ]);
  if (start == null) return null;
  final end = parseInt(const ['endLine', 'EndLine', 'end_line']);
  return TimelineToolLineRange(start: start, end: end);
}

String humanizeToolName(String raw) {
  var name = raw.trim();
  if (name.isEmpty) return 'Used tool';
  if (name.startsWith('mcp__')) {
    final rest = name.substring(5);
    final sep = rest.indexOf('__');
    if (sep >= 0 && sep + 2 < rest.length) {
      name = rest.substring(sep + 2);
    }
  }
  if (name.startsWith('code-') || name.startsWith('code_')) {
    name = name.substring(5);
  }
  final normalized = name.toLowerCase().replaceAll('-', '_');
  const exactNames = <String, String>{
    'hub_load_tool': 'Loaded tool',
    'load_tool': 'Loaded tool',
    'hub_observe': 'Observed workspace',
    'hub_task_list': 'Listed tasks',
    'hub_task_create': 'Created task',
    'hub_task_update': 'Updated task',
    'memory_get': 'Read memory',
    'memory_search': 'Searched memory',
    'memory_put': 'Saved memory',
    'memory_save': 'Saved memory',
    'memory_write': 'Saved memory',
    'memory_delete': 'Deleted memory',
  };
  final exact = exactNames[normalized];
  if (exact != null) return exact;
  final lower = name.toLowerCase();
  if (lower == 'read' ||
      lower == 'read_file' ||
      lower == 'view_file' ||
      lower == 'inspect') {
    return 'Analyzed';
  }
  if (lower.contains('grep') ||
      lower.contains('search') ||
      lower.contains('find')) {
    return 'Searched';
  }
  if (lower.contains('list') ||
      lower.contains('glob') ||
      lower.contains('repo_map') ||
      lower.contains('repo-map')) {
    return 'Listed';
  }
  if (lower.contains('edit') ||
      lower.contains('write') ||
      lower.contains('patch') ||
      lower.contains('replace') ||
      lower.contains('create')) {
    return 'Edited';
  }
  if (lower.contains('delete') || lower.contains('remove')) {
    return 'Deleted';
  }
  if (lower.contains('shell') ||
      lower.contains('bash') ||
      lower.contains('exec') ||
      lower.contains('run_command') ||
      lower == 'cmd' ||
      lower.contains('terminal')) {
    return 'Ran';
  }
  final words = name.replaceAll(RegExp(r'[_-]+'), ' ').trim();
  if (words.isEmpty) return 'Used tool';
  return '${words[0].toUpperCase()}${words.substring(1)}';
}

String? formatDigestDuration(int? durationMs) {
  if (durationMs == null || durationMs <= 0) return null;
  final totalSeconds = (durationMs / 1000).round();
  if (totalSeconds < 1) return '${durationMs}ms';
  if (totalSeconds < 60) return '${totalSeconds}s';
  final minutes = totalSeconds ~/ 60;
  final seconds = totalSeconds % 60;
  if (minutes < 60) {
    return seconds > 0 ? '${minutes}m ${seconds}s' : '${minutes}m';
  }
  final hours = minutes ~/ 60;
  final remMinutes = minutes % 60;
  return remMinutes > 0 ? '${hours}h ${remMinutes}m' : '${hours}h';
}

int? _entryDurationMs(TimelineRawEntry entry) {
  if (entry.durationMs != null && entry.durationMs! > 0) {
    return entry.durationMs;
  }
  final map = _tryDecodeMap(entry.args);
  final msVal = map?['duration_ms'] ?? map?['durationMs'];
  if (msVal is num && msVal > 0) return msVal.round();
  final statusMatch = _durationRegex.firstMatch(entry.status ?? '');
  if (statusMatch != null) {
    final value = double.tryParse(statusMatch.group(1)!);
    if (value != null && value > 0) {
      return statusMatch.group(2) == 's'
          ? (value * 1000).round()
          : value.round();
    }
  }
  return null;
}

List<TimelineItem> foldTimelineActivity(List<TimelineItem> items) {
  final result = <TimelineItem>[];
  var buf = <TimelineItem>[];

  void flush() {
    if (buf.isEmpty) return;
    var thoughts = 0;
    var commands = 0;
    var failed = 0;
    var explored = 0;
    var edited = 0;
    var adds = 0;
    var dels = 0;
    var others = 0;
    var running = false;
    var summedDurationMs = 0;
    var hasDurationSum = false;
    int? minAtMs;
    int? maxAtMs;

    void trackEntry(TimelineRawEntry entry) {
      final d = _entryDurationMs(entry);
      if (d != null && d > 0) {
        summedDurationMs += d;
        hasDurationSum = true;
      }
      if (entry.atMs > 0) {
        if (minAtMs == null || entry.atMs < minAtMs!) minAtMs = entry.atMs;
        if (maxAtMs == null || entry.atMs > maxAtMs!) maxAtMs = entry.atMs;
      }
    }

    for (final step in buf) {
      switch (step) {
        case TimelineThoughtItem():
          thoughts++;
          if (step.isStreaming) running = true;
        case TimelineCommandItem():
          commands++;
          trackEntry(step.entry);
          if (step.statusLabel == 'FAIL') failed++;
          if (step.statusLabel == 'RUNNING') running = true;
        case TimelineExploreGroupItem():
          explored += step.targets.isNotEmpty
              ? step.targets.length
              : step.entries.length;
          for (final e in step.entries) {
            trackEntry(e);
          }
          if (step.entries.any(
            (e) => timelineCommandStatusLabel(e.status) == 'RUNNING',
          )) {
            running = true;
          }
        case TimelineEditGroupItem():
          edited += step.files.length;
          adds += step.totalAdditions;
          dels += step.totalDeletions;
          for (final e in step.entries) {
            trackEntry(e);
          }
          if (step.entries.any(
            (e) => timelineCommandStatusLabel(e.status) == 'RUNNING',
          )) {
            running = true;
          }
        case TimelineOtherToolItem():
          others++;
          trackEntry(step.entry);
          final status = timelineCommandStatusLabel(step.entry.status);
          if (status == 'FAIL') failed++;
          if (status == 'RUNNING') running = true;
        default:
          break;
      }
    }

    int? totalDurationMs;
    if (hasDurationSum) {
      totalDurationMs = summedDurationMs;
    } else if (minAtMs != null && maxAtMs != null && maxAtMs! > minAtMs!) {
      totalDurationMs = maxAtMs! - minAtMs!;
    }

    result.add(
      TimelineActivityDigestItem(
        steps: List<TimelineItem>.unmodifiable(buf),
        thoughtCount: thoughts,
        commandCount: commands,
        failedCount: failed,
        exploredFileCount: explored,
        editedFileCount: edited,
        totalAdditions: adds,
        totalDeletions: dels,
        otherToolCount: others,
        hasRunning: running,
        durationMs: totalDurationMs,
      ),
    );
    buf = <TimelineItem>[];
  }

  for (final item in items) {
    if (item is TimelineOtherToolItem && item.entry.type == 'question') {
      flush();
      result.add(item);
      continue;
    }
    if (item is TimelineExploreGroupItem ||
        item is TimelineCommandItem ||
        item is TimelineEditGroupItem ||
        item is TimelineOtherToolItem ||
        item is TimelineThoughtItem) {
      buf.add(item);
      continue;
    }
    if (item is TimelineAssistantItem) {
      final hasText = item.entry.text.trim().isNotEmpty;
      final hasReasoning = item.entry.reasoning.trim().isNotEmpty;
      if (!hasText && hasReasoning) {
        buf.add(TimelineThoughtItem(reasoning: item.entry.reasoning));
        continue;
      }
      if (hasText && hasReasoning && buf.isNotEmpty) {
        buf.add(TimelineThoughtItem(reasoning: item.entry.reasoning));
        flush();
        result.add(
          TimelineAssistantItem(
            entry: TimelineRawEntry(
              type: item.entry.type,
              id: item.entry.id,
              turnId: item.entry.turnId,
              text: item.entry.text,
              name: item.entry.name,
              args: item.entry.args,
              status: item.entry.status,
              output: item.entry.output,
              editDiff: item.entry.editDiff,
              durationMs: item.entry.durationMs,
              atMs: item.entry.atMs,
              agent: item.entry.agent,
              report: item.entry.report,
              childSessionId: item.entry.childSessionId,
              model: item.entry.model,
              stepsUsed: item.entry.stepsUsed,
              maxSteps: item.entry.maxSteps,
              activeTool: item.entry.activeTool,
              questions: item.entry.questions,
              answers: item.entry.answers,
              resolved: item.entry.resolved,
            ),
          ),
        );
        continue;
      }
    }
    flush();
    result.add(item);
  }

  flush();
  return result;
}

final RegExp _pathArgRegex = RegExp(
  r'([A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)*\.[A-Za-z0-9]{1,10})',
);
final RegExp _durationRegex = RegExp(r'(\d+(?:\.\d+)?)\s*(ms|s)\b');
final RegExp _whitespaceRegex = RegExp(r'\s+');

TimelineToolCategory classifyTimelineTool(TimelineRawEntry entry) {
  if (entry.editDiff.isNotEmpty) return TimelineToolCategory.edit;
  final name = (entry.name ?? '').toLowerCase();
  if (name.contains('shell') ||
      name.contains('bash') ||
      name.contains('exec') ||
      name.contains('run_command') ||
      name == 'cmd' ||
      name.contains('terminal')) {
    return TimelineToolCategory.command;
  }
  if (name.contains('edit') ||
      name.contains('write') ||
      name.contains('patch') ||
      name.contains('create') ||
      name.contains('delete') ||
      name.contains('replace') ||
      name.contains('apply')) {
    return TimelineToolCategory.edit;
  }
  if (name.contains('read') ||
      name.contains('search') ||
      name.contains('list') ||
      name.contains('grep') ||
      name.contains('glob') ||
      name.contains('find') ||
      name.contains('repo_map') ||
      name.contains('repo-map') ||
      name.contains('inspect') ||
      name.contains('fetch')) {
    return TimelineToolCategory.explore;
  }
  return TimelineToolCategory.other;
}

Map<String, dynamic>? _tryDecodeMap(String raw) {
  final trimmed = raw.trim();
  if (!trimmed.startsWith('{')) return null;
  try {
    final decoded = jsonDecode(trimmed);
    if (decoded is Map) return Map<String, dynamic>.from(decoded);
  } catch (_) {}
  return null;
}

String extractToolTarget(TimelineRawEntry entry) {
  final map = _tryDecodeMap(entry.args);
  if (map != null) {
    for (final key in const [
      'path',
      'file_path',
      'filePath',
      'target',
      'Path',
      'dir',
      'directory',
      'file',
      'query',
      'pattern',
      'url',
      'uri',
      'name',
      'tool',
      'tool_name',
      'agent',
      'title',
      'task',
      'workspace',
      'scope',
      'key',
      'id',
    ]) {
      final raw = map[key];
      if (raw is String) {
        final val = raw.trim();
        if (val.isNotEmpty) return val;
      }
    }
    final isMemory = (entry.name ?? '').toLowerCase().contains('memory');
    for (final key in const ['ids', 'paths', 'files', 'names']) {
      final raw = map[key];
      if (raw is List && raw.isNotEmpty) {
        if (isMemory) {
          return raw.length == 1 ? '1 memory' : '${raw.length} memories';
        }
        if (raw.length == 1 &&
            raw.first is String &&
            (raw.first as String).trim().isNotEmpty) {
          return (raw.first as String).trim();
        }
        return '${raw.length} items';
      }
    }
    return '';
  }
  final match = _pathArgRegex.firstMatch(entry.args);
  if (match != null) return match.group(1)!;
  final fallback = entry.args.replaceAll(_whitespaceRegex, ' ').trim();
  if (fallback.isEmpty || fallback == '{}' || fallback == '[]') {
    return '';
  }
  return fallback.length > 80 ? '${fallback.substring(0, 80)}…' : fallback;
}

String extractShellCommand(TimelineRawEntry entry) {
  final map = _tryDecodeMap(entry.args);
  if (map != null) {
    for (final key in const ['command', 'cmd', 'CommandLine']) {
      final val = map[key]?.toString().trim();
      if (val != null && val.isNotEmpty) return val;
    }
  }
  final trimmed = entry.args.replaceAll(_whitespaceRegex, ' ').trim();
  return trimmed.isNotEmpty ? trimmed : (entry.name ?? 'command');
}

String timelineCommandStatusLabel(String? status) {
  final s = (status ?? '').trim().toLowerCase();
  if (s == 'running' || s == 'pending' || s == 'in_progress') {
    return 'RUNNING';
  }
  if (s == 'failed' || s == 'error' || s == 'denied' || s == 'cancelled') {
    return 'FAIL';
  }
  if (s == 'done' ||
      s == 'completed' ||
      s == 'ok' ||
      s == 'passed' ||
      s == 'success' ||
      s == 'succeeded') {
    return 'PASS';
  }
  return 'UNKNOWN';
}

enum ToolRunStatus { running, failed, passed, unknown }

ToolRunStatus classifyToolStatus(String? rawStatus, {bool hasError = false}) {
  if (hasError) return ToolRunStatus.failed;
  final s = (rawStatus ?? '').trim().toLowerCase();
  if (s.contains('running') || s.contains('pending') || s.contains('stream')) {
    return ToolRunStatus.running;
  }
  if (s.contains('fail') ||
      s.contains('error') ||
      s.contains('cancel') ||
      s.contains('denied') ||
      s.contains('declin') ||
      s.contains('timeout') ||
      RegExp(r'exit\s+[1-9]').hasMatch(s)) {
    return ToolRunStatus.failed;
  }
  if (s == 'done' ||
      s == 'completed' ||
      s == 'ok' ||
      s == 'passed' ||
      s == 'success' ||
      s == 'succeeded') {
    return ToolRunStatus.passed;
  }
  return ToolRunStatus.unknown;
}

String? _extractDurationLabel(TimelineRawEntry entry) {
  final ms = _entryDurationMs(entry);
  if (ms == null || ms <= 0) return null;
  if (ms >= 1000) return '${(ms / 1000).toStringAsFixed(1)}s';
  return '${ms}ms';
}

List<TimelineItem> groupTimelineEntries(List<TimelineRawEntry> entries) {
  final result = <TimelineItem>[];
  var seenFirstPrompt = false;
  var exploreBuf = <TimelineRawEntry>[];
  var editBuf = <TimelineRawEntry>[];

  void flushExplore() {
    if (exploreBuf.isEmpty) return;
    final targets = <String>[];
    for (final e in exploreBuf) {
      final t = extractToolTarget(e);
      if (t.isNotEmpty && !targets.contains(t)) {
        targets.add(t);
      }
    }
    result.add(
      TimelineExploreGroupItem(
        entries: List<TimelineRawEntry>.unmodifiable(exploreBuf),
        targets: List<String>.unmodifiable(targets),
      ),
    );
    exploreBuf = <TimelineRawEntry>[];
  }

  void flushEdit() {
    if (editBuf.isEmpty) return;
    var totalAdd = 0;
    var totalDel = 0;
    final files = <TimelineEditedFile>[];
    for (final e in editBuf) {
      var add = 0;
      var del = 0;
      for (final line in e.editDiff) {
        if (line.kind == 'added') add++;
        if (line.kind == 'removed') del++;
      }
      totalAdd += add;
      totalDel += del;
      files.add(
        TimelineEditedFile(
          path: extractToolTarget(e),
          additions: add,
          deletions: del,
          entry: e,
        ),
      );
    }
    result.add(
      TimelineEditGroupItem(
        entries: List<TimelineRawEntry>.unmodifiable(editBuf),
        files: List<TimelineEditedFile>.unmodifiable(files),
        totalAdditions: totalAdd,
        totalDeletions: totalDel,
      ),
    );
    editBuf = <TimelineRawEntry>[];
  }

  for (final entry in entries) {
    if (entry.type == 'toolCall' ||
        entry.type == 'tool' ||
        entry.type == 'command') {
      final category = classifyTimelineTool(entry);
      switch (category) {
        case TimelineToolCategory.explore:
          flushEdit();
          exploreBuf.add(entry);
        case TimelineToolCategory.edit:
          flushExplore();
          editBuf.add(entry);
        case TimelineToolCategory.command:
          flushExplore();
          flushEdit();
          result.add(
            TimelineCommandItem(
              entry: entry,
              command: extractShellCommand(entry),
              statusLabel: timelineCommandStatusLabel(entry.status),
              durationLabel: _extractDurationLabel(entry),
            ),
          );
        case TimelineToolCategory.other:
          flushExplore();
          flushEdit();
          result.add(TimelineOtherToolItem(entry: entry));
      }
      continue;
    }

    flushExplore();
    flushEdit();

    if (entry.type == 'user') {
      final isPinned = !seenFirstPrompt;
      seenFirstPrompt = true;
      result.add(TimelinePromptItem(entry: entry, isPinned: isPinned));
    } else if (entry.type == 'error') {
      result.add(TimelineErrorItem(entry: entry));
    } else if (entry.type == 'system' ||
        entry.type == 'notice' ||
        entry.type == 'compaction' ||
        entry.type == 'activityDigest') {
      if (entry.text.trim().isNotEmpty) {
        result.add(TimelineNoticeItem(entry: entry));
      }
    } else if (entry.type == 'subagent' || entry.type == 'question') {
      result.add(TimelineOtherToolItem(entry: entry));
    } else if (entry.type == 'assistant') {
      if (entry.text.trim().isNotEmpty || entry.reasoning.trim().isNotEmpty) {
        result.add(TimelineAssistantItem(entry: entry));
      }
    } else if (entry.text.trim().isNotEmpty) {
      result.add(TimelineNoticeItem(entry: entry));
    }
  }

  flushExplore();
  flushEdit();
  return result;
}

sealed class DigestDisplayStep {
  const DigestDisplayStep();
}

final class DigestSingleStep extends DigestDisplayStep {
  const DigestSingleStep({required this.item});

  final TimelineItem item;
}

final class DigestToolBatchStep extends DigestDisplayStep {
  const DigestToolBatchStep({
    required this.verb,
    required this.groupLabel,
    required this.entries,
    required this.targets,
    required this.hasRunning,
    required this.failedCount,
  });

  final String verb;
  final String groupLabel;
  final List<TimelineRawEntry> entries;
  final List<String> targets;
  final bool hasRunning;
  final int failedCount;
}

final class DigestActivityPhase {
  const DigestActivityPhase({
    this.thought,
    required this.steps,
    required this.stepCount,
    required this.hasRunning,
    required this.failedCount,
  });

  final TimelineThoughtItem? thought;
  final List<DigestDisplayStep> steps;
  final int stepCount;
  final bool hasRunning;
  final int failedCount;
}

String _batchGroupLabel(String verb, List<TimelineRawEntry> run) {
  if (verb == 'Loaded tool') return 'Loaded ${run.length} tools';
  if (verb == 'Read memory') {
    var totalIds = 0;
    var allHaveIds = true;
    for (final entry in run) {
      final map = _tryDecodeMap(entry.args);
      final ids = map?['ids'];
      if (ids is List && ids.isNotEmpty) {
        totalIds += ids.length;
      } else {
        allHaveIds = false;
        break;
      }
    }
    final count = allHaveIds ? totalIds : run.length;
    return count == 1 ? 'Read 1 memory' : 'Read $count memories';
  }
  if (verb == 'Saved memory') return 'Saved ${run.length} memories';
  if (verb == 'Observed workspace') {
    return 'Observed workspace (${run.length})';
  }
  return '$verb (${run.length})';
}

List<DigestDisplayStep> _compactPhaseSteps(List<TimelineItem> rawSteps) {
  final compacted = <DigestDisplayStep>[];
  var exploreEntries = <TimelineRawEntry>[];
  var exploreTargets = <String>[];
  var editEntries = <TimelineRawEntry>[];
  var editFiles = <TimelineEditedFile>[];
  var editAdds = 0;
  var editDels = 0;
  String? batchVerb;
  var batchEntries = <TimelineRawEntry>[];

  void flushExplore() {
    if (exploreEntries.isEmpty) return;
    compacted.add(
      DigestSingleStep(
        item: TimelineExploreGroupItem(
          entries: List<TimelineRawEntry>.unmodifiable(exploreEntries),
          targets: List<String>.unmodifiable(exploreTargets),
        ),
      ),
    );
    exploreEntries = <TimelineRawEntry>[];
    exploreTargets = <String>[];
  }

  void flushEdit() {
    if (editEntries.isEmpty) return;
    compacted.add(
      DigestSingleStep(
        item: TimelineEditGroupItem(
          entries: List<TimelineRawEntry>.unmodifiable(editEntries),
          files: List<TimelineEditedFile>.unmodifiable(editFiles),
          totalAdditions: editAdds,
          totalDeletions: editDels,
        ),
      ),
    );
    editEntries = <TimelineRawEntry>[];
    editFiles = <TimelineEditedFile>[];
    editAdds = 0;
    editDels = 0;
  }

  void flushBatch() {
    if (batchEntries.isEmpty) return;
    if (batchEntries.length == 1) {
      compacted.add(
        DigestSingleStep(
          item: TimelineOtherToolItem(entry: batchEntries.first),
        ),
      );
    } else {
      final verb = batchVerb ?? 'Used tool';
      final targets = <String>[];
      var hasRunning = false;
      var failedCount = 0;
      for (final entry in batchEntries) {
        final target = extractToolTarget(entry);
        if (target.isNotEmpty && !targets.contains(target)) {
          targets.add(target);
        }
        final status = timelineCommandStatusLabel(entry.status);
        if (status == 'RUNNING') hasRunning = true;
        if (status == 'FAIL') failedCount++;
      }
      compacted.add(
        DigestToolBatchStep(
          verb: verb,
          groupLabel: _batchGroupLabel(verb, batchEntries),
          entries: List<TimelineRawEntry>.unmodifiable(batchEntries),
          targets: List<String>.unmodifiable(targets),
          hasRunning: hasRunning,
          failedCount: failedCount,
        ),
      );
    }
    batchVerb = null;
    batchEntries = <TimelineRawEntry>[];
  }

  for (final step in rawSteps) {
    if (step is TimelineExploreGroupItem) {
      flushEdit();
      flushBatch();
      exploreEntries.addAll(step.entries);
      for (final target in step.targets) {
        if (target.isNotEmpty && !exploreTargets.contains(target)) {
          exploreTargets.add(target);
        }
      }
      continue;
    }
    if (step is TimelineEditGroupItem) {
      flushExplore();
      flushBatch();
      editEntries.addAll(step.entries);
      editFiles.addAll(step.files);
      editAdds += step.totalAdditions;
      editDels += step.totalDeletions;
      continue;
    }
    if (step is TimelineOtherToolItem &&
        step.entry.type != 'question' &&
        step.entry.type != 'subagent') {
      flushExplore();
      flushEdit();
      final verb = humanizeToolName(step.entry.name ?? step.entry.type);
      if (batchVerb != null && batchVerb != verb) {
        flushBatch();
      }
      batchVerb = verb;
      batchEntries.add(step.entry);
      continue;
    }
    flushExplore();
    flushEdit();
    flushBatch();
    compacted.add(DigestSingleStep(item: step));
  }

  flushExplore();
  flushEdit();
  flushBatch();
  return compacted;
}

DigestActivityPhase _buildPhase(
  TimelineThoughtItem? thought,
  List<TimelineItem> rawSteps,
) {
  final compacted = _compactPhaseSteps(rawSteps);
  var stepCount = 0;
  var hasRunning = thought?.isStreaming == true;
  var failedCount = 0;

  for (final step in compacted) {
    switch (step) {
      case DigestToolBatchStep():
        stepCount += step.entries.length;
        if (step.hasRunning) hasRunning = true;
        failedCount += step.failedCount;
      case DigestSingleStep(:final item):
        switch (item) {
          case TimelineExploreGroupItem():
            stepCount += item.entries.length;
            if (item.entries.any(
              (e) => timelineCommandStatusLabel(e.status) == 'RUNNING',
            )) {
              hasRunning = true;
            }
          case TimelineEditGroupItem():
            stepCount += item.files.length;
            if (item.entries.any(
              (e) => timelineCommandStatusLabel(e.status) == 'RUNNING',
            )) {
              hasRunning = true;
            }
          case TimelineCommandItem():
            stepCount++;
            if (item.statusLabel == 'RUNNING') hasRunning = true;
            if (item.statusLabel == 'FAIL') failedCount++;
          case TimelineOtherToolItem():
            stepCount++;
            final status = timelineCommandStatusLabel(item.entry.status);
            if (status == 'RUNNING') hasRunning = true;
            if (status == 'FAIL') failedCount++;
          default:
            break;
        }
    }
  }

  return DigestActivityPhase(
    thought: thought,
    steps: List<DigestDisplayStep>.unmodifiable(compacted),
    stepCount: stepCount,
    hasRunning: hasRunning,
    failedCount: failedCount,
  );
}

List<DigestActivityPhase> buildDigestPhases(List<TimelineItem> steps) {
  final phases = <DigestActivityPhase>[];
  TimelineThoughtItem? currentThought;
  var currentSteps = <TimelineItem>[];

  void flush() {
    if (currentThought == null && currentSteps.isEmpty) return;
    phases.add(_buildPhase(currentThought, currentSteps));
    currentThought = null;
    currentSteps = <TimelineItem>[];
  }

  for (final step in steps) {
    if (step is TimelineThoughtItem) {
      flush();
      currentThought = step;
    } else {
      currentSteps.add(step);
    }
  }
  flush();
  return phases;
}

String summarizeDigestPhase(DigestActivityPhase phase) {
  var explored = 0;
  var edited = 0;
  var commands = 0;
  var other = 0;
  final extraLabels = <String>[];

  for (final step in phase.steps) {
    switch (step) {
      case DigestToolBatchStep():
        extraLabels.add(step.groupLabel);
      case DigestSingleStep(:final item):
        switch (item) {
          case TimelineExploreGroupItem():
            explored += item.entries.length;
          case TimelineEditGroupItem():
            edited += item.files.length;
          case TimelineCommandItem():
            commands++;
          case TimelineOtherToolItem():
            other++;
          default:
            break;
        }
    }
  }

  final parts = <String>[];
  if (explored > 0) {
    parts.add(explored == 1 ? 'Explored 1 item' : 'Explored $explored items');
  }
  if (edited > 0) {
    parts.add(edited == 1 ? 'Edited 1 file' : 'Edited $edited files');
  }
  if (commands > 0) {
    parts.add(commands == 1 ? 'Ran 1 command' : 'Ran $commands commands');
  }
  parts.addAll(extraLabels);
  if (other > 0) {
    parts.add(other == 1 ? '1 tool call' : '$other tool calls');
  }
  if (parts.isEmpty) return 'Prepared context';
  return parts.join(' \u00b7 ');
}
