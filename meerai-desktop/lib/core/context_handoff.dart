import 'dart:convert';

class ContextHandoffEntry {
  const ContextHandoffEntry({
    required this.type,
    required this.text,
    this.name,
    this.args = '',
    this.hasEditDiff = false,
  });

  final String type;
  final String text;
  final String? name;
  final String args;
  final bool hasEditDiff;
}

String truncateHandoffText(String text, int maxChars) {
  if (text.length <= maxChars) return text;
  const suffix = '…[truncated]';
  if (maxChars <= suffix.length) return text.substring(0, maxChars);
  return '${text.substring(0, maxChars - suffix.length)}$suffix';
}

String? extractToolPathFromArgs(String rawArgs) {
  final trimmed = rawArgs.trim();
  if (trimmed.isEmpty) return null;
  try {
    final decoded = jsonDecode(trimmed);
    if (decoded is Map) {
      for (final key in const [
        'path',
        'file_path',
        'filePath',
        'target_file',
        'filename',
      ]) {
        final value = decoded[key]?.toString().trim();
        if (value != null && value.isNotEmpty) return value;
      }
    }
  } catch (_) {}
  return null;
}

String buildContextHandoff({
  required String header,
  required Iterable<ContextHandoffEntry> entries,
  int maxUserRequests = 5,
  int maxAssistantNotes = 3,
  int maxModifiedFiles = 30,
  int maxTotalChars = 4000,
}) {
  final userRequests = <String>[];
  final assistantNotes = <String>[];
  final modifiedFiles = <String>{};

  for (final entry in entries) {
    if (entry.type == 'user') {
      final text = entry.text.trim();
      if (text.isNotEmpty) {
        userRequests.add(truncateHandoffText(text, 300));
      }
    } else if (entry.type == 'assistant') {
      final text = entry.text.trim();
      if (text.isNotEmpty) {
        assistantNotes.add(truncateHandoffText(text, 600));
      }
    } else if (entry.type == 'tool') {
      final lowerName = (entry.name ?? '').toLowerCase();
      final looksMutating =
          entry.hasEditDiff ||
          lowerName.contains('edit') ||
          lowerName.contains('write') ||
          lowerName.contains('patch') ||
          lowerName.contains('create') ||
          lowerName.contains('replace') ||
          lowerName.contains('delete');
      if (looksMutating) {
        final extracted = extractToolPathFromArgs(entry.args);
        if (extracted != null) {
          modifiedFiles.add(extracted);
        }
      }
    }
  }

  final recentUsers = userRequests.length <= maxUserRequests
      ? userRequests
      : userRequests.sublist(userRequests.length - maxUserRequests);
  final recentAssistant = assistantNotes.length <= maxAssistantNotes
      ? assistantNotes
      : assistantNotes.sublist(assistantNotes.length - maxAssistantNotes);

  final buf = StringBuffer()..writeln(header);
  if (recentUsers.isNotEmpty) {
    buf
      ..writeln()
      ..writeln('Recent user requests:');
    for (final req in recentUsers) {
      buf.writeln('- $req');
    }
  }
  if (recentAssistant.isNotEmpty) {
    buf
      ..writeln()
      ..writeln('Assistant conclusions:');
    for (final note in recentAssistant) {
      buf.writeln('- $note');
    }
  }
  if (modifiedFiles.isNotEmpty) {
    buf
      ..writeln()
      ..writeln('Modified files:');
    for (final file in modifiedFiles.take(maxModifiedFiles)) {
      buf.writeln('- $file');
    }
  }
  if (recentUsers.isEmpty && recentAssistant.isEmpty && modifiedFiles.isEmpty) {
    buf
      ..writeln()
      ..writeln('No transcript entries recorded yet.');
  }
  return truncateHandoffText(buf.toString().trimRight(), maxTotalChars);
}
