enum LlamaPresetSource { local, hfRepo }

class LlamaIniKeyValue {
  const LlamaIniKeyValue({required this.key, required this.value});

  final String key;
  final String value;
}

class LlamaPresetDraft {
  const LlamaPresetDraft({
    required this.id,
    required this.source,
    this.modelPath = '',
    this.hfRepo = '',
    this.hfFile = '',
    this.mmproj = '',
    this.modelDraft = '',
    this.shard = '',
    this.loadOnStartup = false,
    this.ctxSize,
    this.imageMaxTokens,
    this.temp,
    this.topP,
    this.topK,
    this.extraEntries = const [],
  });

  final String id;
  final LlamaPresetSource source;
  final String modelPath;
  final String hfRepo;
  final String hfFile;
  final String mmproj;
  final String modelDraft;
  final String shard;
  final bool loadOnStartup;
  final int? ctxSize;
  final int? imageMaxTokens;
  final double? temp;
  final double? topP;
  final int? topK;
  final List<LlamaIniKeyValue> extraEntries;
}

const List<String> structuredDefaultKeys = [
  'ngl',
  'np',
  'fa',
  'ctk',
  'ctv',
  'fit-target',
];

const Set<String> _knownPresetKeys = {
  'model',
  'm',
  'model-draft',
  'md',
  'spec-draft-model',
  'shard',
  'ple',
  'mmproj',
  'mm',
  'hf-repo',
  'hf',
  'hfr',
  'hf-file',
  'hff',
  'load-on-startup',
  'ctx-size',
  'c',
  'image-max-tokens',
  'temp',
  'temperature',
  'top-p',
  'top-k',
};

const Set<String> _knownDefaultKeys = {
  'ngl',
  'n-gpu-layers',
  'np',
  'parallel',
  'fa',
  'flash-attn',
  'ctk',
  'cache-type-k',
  'ctv',
  'cache-type-v',
  'fit-target',
};

String? validateLlamaPresetId(String raw) {
  final id = raw.trim();
  if (id.isEmpty) {
    return 'Model ID is required.';
  }
  if (id == '*') {
    return 'Model ID cannot be "*".';
  }
  if (id.contains('[') || id.contains(']')) {
    return 'Model ID cannot contain "[" or "]".';
  }
  if (_hasControlChars(id)) {
    return 'Model ID cannot contain control characters.';
  }
  return null;
}

String? validateLlamaIniKey(String raw) {
  final key = raw.trim();
  if (key.isEmpty) {
    return 'Key is required.';
  }
  if (key.contains('=')) {
    return 'Key cannot contain "=".';
  }
  if (_hasControlChars(key)) {
    return 'Key cannot contain control characters.';
  }
  return null;
}

bool _hasControlChars(String value) {
  for (final code in value.codeUnits) {
    if (code < 32 || code == 127) {
      return true;
    }
  }
  return false;
}

String formatLlamaCtxBadge(int ctxSize) {
  const mib = 1024 * 1024;
  const kib = 1024;
  if (ctxSize >= mib && ctxSize % mib == 0) {
    return '${ctxSize ~/ mib}M';
  }
  if (ctxSize >= kib && ctxSize % kib == 0) {
    return '${ctxSize ~/ kib}K';
  }
  if (ctxSize >= 1000) {
    return '${(ctxSize / 1000).round()}K';
  }
  return '$ctxSize';
}

String formatLlamaFloat(double value) {
  final rendered = value.toStringAsFixed(4);
  var end = rendered.length;
  while (end > 0 && rendered[end - 1] == '0') {
    end--;
  }
  final trimmed = rendered.substring(0, end);
  if (trimmed.endsWith('.')) {
    return '${trimmed}0';
  }
  return trimmed;
}

String? _parseSectionHeader(String line) {
  final trimmed = line.trim();
  if (!trimmed.startsWith('[') || !trimmed.endsWith(']')) {
    return null;
  }
  final inner = trimmed.substring(1, trimmed.length - 1).trim();
  return inner.isEmpty ? null : inner;
}

(String, String)? _parseKv(String line) {
  final idx = line.indexOf('=');
  if (idx < 0) return null;
  final key = line.substring(0, idx).trim();
  if (key.isEmpty) return null;
  final value = line.substring(idx + 1).trim();
  return (key, value);
}

bool _isCommentLine(String trimmed) =>
    trimmed.startsWith('#') || trimmed.startsWith(';');

bool? _parseIniBool(String value) {
  return switch (value.trim().toLowerCase()) {
    'true' || '1' || 'yes' || 'on' => true,
    'false' || '0' || 'no' || 'off' => false,
    _ => null,
  };
}

String _canonicalPresetKey(String key) {
  return switch (key.toLowerCase()) {
    'm' => 'model',
    'md' || 'spec-draft-model' => 'model-draft',
    'ple' => 'shard',
    'mm' => 'mmproj',
    'hf' || 'hfr' => 'hf-repo',
    'hff' => 'hf-file',
    'c' => 'ctx-size',
    'temperature' => 'temp',
    final other => other,
  };
}

String _canonicalDefaultKey(String key) {
  return switch (key.toLowerCase()) {
    'n-gpu-layers' => 'ngl',
    'parallel' => 'np',
    'flash-attn' => 'fa',
    'cache-type-k' => 'ctk',
    'cache-type-v' => 'ctv',
    final other => other,
  };
}

List<String> _splitLines(String content) {
  if (content.isEmpty) return const [];
  final normalized = content.replaceAll('\r\n', '\n').replaceAll('\r', '\n');
  final lines = normalized.split('\n');
  if (lines.isNotEmpty && lines.last.isEmpty) {
    lines.removeLast();
  }
  return lines;
}

List<LlamaIniKeyValue> parseLlamaIniSectionEntries(
  String content,
  String sectionId,
) {
  final target = sectionId.trim();
  if (target.isEmpty) return const [];
  final entries = <LlamaIniKeyValue>[];
  String? currentSection;
  for (final line in _splitLines(content)) {
    final trimmed = line.trim();
    if (trimmed.isEmpty || _isCommentLine(trimmed)) continue;
    final section = _parseSectionHeader(trimmed);
    if (section != null) {
      currentSection = section;
      continue;
    }
    final inTarget =
        currentSection == target || (target == '*' && currentSection == null);
    if (!inTarget) continue;
    final kv = _parseKv(trimmed);
    if (kv == null) continue;
    entries.add(LlamaIniKeyValue(key: kv.$1, value: kv.$2));
  }
  return entries;
}

List<LlamaIniKeyValue> extractExtraPresetEntries(
  String content,
  String sectionId,
) {
  return parseLlamaIniSectionEntries(content, sectionId)
      .where((entry) => !_knownPresetKeys.contains(entry.key.toLowerCase()))
      .toList();
}

Map<String, String> extractStructuredDefaults(String content) {
  final result = <String, String>{};
  for (final entry in parseLlamaIniSectionEntries(content, '*')) {
    final lower = entry.key.toLowerCase();
    if (_knownDefaultKeys.contains(lower)) {
      result[_canonicalDefaultKey(lower)] = entry.value;
    }
  }
  return result;
}

List<LlamaIniKeyValue> extractExtraDefaultEntries(String content) {
  return parseLlamaIniSectionEntries(content, '*')
      .where((entry) => !_knownDefaultKeys.contains(entry.key.toLowerCase()))
      .toList();
}

String _stripLoadOnStartupExcept(String content, String keepSection) {
  final out = <String>[];
  String? currentSection;
  for (final line in _splitLines(content)) {
    final trimmed = line.trim();
    final section = _parseSectionHeader(trimmed);
    if (section != null) {
      currentSection = section;
      out.add(line);
      continue;
    }
    if (!_isCommentLine(trimmed) &&
        currentSection != null &&
        currentSection != '*' &&
        currentSection != keepSection) {
      final kv = _parseKv(trimmed);
      if (kv != null &&
          kv.$1.toLowerCase() == 'load-on-startup' &&
          _parseIniBool(kv.$2) == true) {
        continue;
      }
    }
    out.add(line);
  }
  return out.isEmpty ? '' : '${out.join('\n')}\n';
}

List<LlamaIniKeyValue> _presetDesiredEntries(LlamaPresetDraft draft) {
  final entries = <LlamaIniKeyValue>[];
  void addIfNotEmpty(String key, String value) {
    final trimmed = value.trim();
    if (trimmed.isNotEmpty) {
      entries.add(LlamaIniKeyValue(key: key, value: trimmed));
    }
  }

  if (draft.source == LlamaPresetSource.local) {
    addIfNotEmpty('model', draft.modelPath);
  } else {
    addIfNotEmpty('hf-repo', draft.hfRepo);
    addIfNotEmpty('hf-file', draft.hfFile);
  }
  addIfNotEmpty('model-draft', draft.modelDraft);
  addIfNotEmpty('shard', draft.shard);
  addIfNotEmpty('mmproj', draft.mmproj);
  if (draft.loadOnStartup) {
    entries.add(
      const LlamaIniKeyValue(key: 'load-on-startup', value: 'true'),
    );
  }
  if (draft.ctxSize != null) {
    entries.add(
      LlamaIniKeyValue(key: 'ctx-size', value: '${draft.ctxSize}'),
    );
  }
  if (draft.imageMaxTokens != null) {
    entries.add(
      LlamaIniKeyValue(
        key: 'image-max-tokens',
        value: '${draft.imageMaxTokens}',
      ),
    );
  }
  if (draft.temp != null) {
    entries.add(
      LlamaIniKeyValue(key: 'temp', value: formatLlamaFloat(draft.temp!)),
    );
  }
  if (draft.topP != null) {
    entries.add(
      LlamaIniKeyValue(key: 'top-p', value: formatLlamaFloat(draft.topP!)),
    );
  }
  if (draft.topK != null) {
    entries.add(LlamaIniKeyValue(key: 'top-k', value: '${draft.topK}'));
  }

  final seenExtra = <String>{};
  for (final extra in draft.extraEntries) {
    final key = extra.key.trim();
    final value = extra.value.trim();
    if (key.isEmpty || value.isEmpty) continue;
    final lower = key.toLowerCase();
    if (_knownPresetKeys.contains(lower) || !seenExtra.add(lower)) continue;
    entries.add(LlamaIniKeyValue(key: key, value: value));
  }
  return entries;
}

void _appendRemaining(
  List<String> outLines,
  List<LlamaIniKeyValue> desired,
  Set<String> handled,
) {
  final insertAt = _trailingBlankInsertIndex(outLines);
  final toInsert = <String>[];
  for (final entry in desired) {
    final canonical = entry.key.toLowerCase();
    if (!handled.contains(canonical)) {
      toInsert.add('${entry.key} = ${entry.value}');
      handled.add(canonical);
    }
  }
  if (toInsert.isNotEmpty) {
    outLines.insertAll(insertAt, toInsert);
  }
}

int _trailingBlankInsertIndex(List<String> lines) {
  var idx = lines.length;
  while (idx > 0 && lines[idx - 1].trim().isEmpty) {
    idx--;
  }
  return idx;
}

String upsertLlamaIniModelSection(
  String content, {
  required String? originalId,
  required LlamaPresetDraft draft,
}) {
  final newId = draft.id.trim();
  final matchId = (originalId != null && originalId.trim().isNotEmpty)
      ? originalId.trim()
      : newId;
  final working = draft.loadOnStartup
      ? _stripLoadOnStartupExcept(content, matchId)
      : content;
  final desired = _presetDesiredEntries(draft);
  final desiredByKey = <String, LlamaIniKeyValue>{
    for (final entry in desired) entry.key.toLowerCase(): entry,
  };
  final handled = <String>{};

  final outLines = <String>[];
  var inTarget = false;
  var foundTarget = false;

  for (final line in _splitLines(working)) {
    final trimmed = line.trim();
    final section = _parseSectionHeader(trimmed);
    if (section != null) {
      if (inTarget) {
        _appendRemaining(outLines, desired, handled);
      }
      if (!foundTarget && section == matchId) {
        inTarget = true;
        foundTarget = true;
        outLines.add('[$newId]');
      } else {
        inTarget = false;
        outLines.add(line);
      }
      continue;
    }

    if (inTarget && !_isCommentLine(trimmed)) {
      final kv = _parseKv(trimmed);
      if (kv != null) {
        final rawLower = kv.$1.toLowerCase();
        final canonical = _knownPresetKeys.contains(rawLower)
            ? _canonicalPresetKey(rawLower)
            : rawLower;
        final replacement = desiredByKey[canonical];
        if (replacement == null) {
          continue;
        }
        if (handled.contains(canonical)) {
          continue;
        }
        outLines.add('${replacement.key} = ${replacement.value}');
        handled.add(canonical);
        continue;
      }
    }

    outLines.add(line);
  }

  if (inTarget) {
    _appendRemaining(outLines, desired, handled);
  }

  if (!foundTarget) {
    while (outLines.isNotEmpty && outLines.last.trim().isEmpty) {
      outLines.removeLast();
    }
    if (outLines.isNotEmpty) {
      outLines.add('');
    }
    outLines.add('[$newId]');
    for (final entry in desired) {
      outLines.add('${entry.key} = ${entry.value}');
    }
  }

  return _normalizeTrailingNewline(outLines);
}

String updateLlamaIniDefaults(
  String content, {
  required Map<String, String?> structuredDefaults,
  required List<LlamaIniKeyValue> extraEntries,
}) {
  final desired = <LlamaIniKeyValue>[];
  for (final key in structuredDefaultKeys) {
    final raw = structuredDefaults[key]?.trim() ?? '';
    if (raw.isNotEmpty) {
      desired.add(LlamaIniKeyValue(key: key, value: raw));
    }
  }
  final seenExtra = <String>{};
  for (final extra in extraEntries) {
    final key = extra.key.trim();
    final value = extra.value.trim();
    if (key.isEmpty || value.isEmpty) continue;
    final lower = key.toLowerCase();
    if (_knownDefaultKeys.contains(lower) || !seenExtra.add(lower)) continue;
    desired.add(LlamaIniKeyValue(key: key, value: value));
  }
  final desiredByKey = <String, LlamaIniKeyValue>{
    for (final entry in desired) entry.key.toLowerCase(): entry,
  };
  final handled = <String>{};

  final outLines = <String>[];
  String? currentSection;
  var foundDefaultsHeader = false;
  var inDefaults = false;
  var sawPreambleKv = false;

  final lines = _splitLines(content);
  for (final line in lines) {
    final trimmed = line.trim();
    final section = _parseSectionHeader(trimmed);
    if (section != null) {
      if (inDefaults) {
        _appendRemaining(outLines, desired, handled);
      }
      currentSection = section;
      if (section == '*') {
        foundDefaultsHeader = true;
        inDefaults = true;
      } else {
        inDefaults = false;
      }
      outLines.add(line);
      continue;
    }

    if (!_isCommentLine(trimmed)) {
      final kv = _parseKv(trimmed);
      if (kv != null && (inDefaults || currentSection == null)) {
        if (currentSection == null) {
          sawPreambleKv = true;
        }
        final rawLower = kv.$1.toLowerCase();
        final canonical = _knownDefaultKeys.contains(rawLower)
            ? _canonicalDefaultKey(rawLower)
            : rawLower;
        final replacement = desiredByKey[canonical];
        if (replacement == null || handled.contains(canonical)) {
          continue;
        }
        outLines.add('${replacement.key} = ${replacement.value}');
        handled.add(canonical);
        continue;
      }
    }

    outLines.add(line);
  }

  if (inDefaults) {
    _appendRemaining(outLines, desired, handled);
  } else if (!foundDefaultsHeader && sawPreambleKv) {
    final firstSectionIdx = outLines.indexWhere(
      (line) => _parseSectionHeader(line) != null,
    );
    final headerInsertIdx = 0;
    outLines.insert(headerInsertIdx, '[*]');
    if (firstSectionIdx < 0) {
      _appendRemaining(outLines, desired, handled);
    } else {
      final adjustedEnd = firstSectionIdx + 1;
      final head = outLines.sublist(0, adjustedEnd);
      final tail = outLines.sublist(adjustedEnd);
      _appendRemaining(head, desired, handled);
      outLines
        ..clear()
        ..addAll(head)
        ..addAll(tail);
    }
  } else if (!foundDefaultsHeader) {
    final prefix = <String>['[*]'];
    for (final entry in desired) {
      prefix.add('${entry.key} = ${entry.value}');
    }
    while (outLines.isNotEmpty && outLines.first.trim().isEmpty) {
      outLines.removeAt(0);
    }
    if (outLines.isNotEmpty) {
      prefix.add('');
    }
    outLines.insertAll(0, prefix);
  }

  return _normalizeTrailingNewline(outLines);
}

String removeLlamaIniSection(String content, String sectionId) {
  final target = sectionId.trim();
  if (target.isEmpty) return content;
  final lines = _splitLines(content);
  final kept = <String>[];
  var skipping = false;
  for (final raw in lines) {
    final trimmed = raw.trim();
    final section = _parseSectionHeader(trimmed);
    if (section != null) {
      skipping = section == target;
      if (skipping) continue;
    }
    if (!skipping) {
      kept.add(raw);
    }
  }
  final cleaned = <String>[];
  for (final line in kept) {
    if (line.trim().isEmpty) {
      if (cleaned.isEmpty || cleaned.last.trim().isEmpty) continue;
    }
    cleaned.add(line);
  }
  while (cleaned.isNotEmpty && cleaned.last.trim().isEmpty) {
    cleaned.removeLast();
  }
  if (cleaned.isEmpty) {
    return '[*]\n';
  }
  return '${cleaned.join('\n')}\n';
}

String _normalizeTrailingNewline(List<String> lines) {
  final copy = List<String>.from(lines);
  while (copy.isNotEmpty && copy.last.trim().isEmpty) {
    copy.removeLast();
  }
  if (copy.isEmpty) {
    return '[*]\n';
  }
  return '${copy.join('\n')}\n';
}
