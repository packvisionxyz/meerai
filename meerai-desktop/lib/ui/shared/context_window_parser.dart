class ContextWindowParseResult {
  const ContextWindowParseResult.ok(this.value) : error = null;
  const ContextWindowParseResult.error(this.error) : value = null;

  final int? value;
  final String? error;

  bool get isOk => error == null;
}

ContextWindowParseResult parseContextWindowInput(String raw) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty) {
    return const ContextWindowParseResult.ok(null);
  }
  final match = RegExp(r'^(\d+)([kKmM]?)$').firstMatch(trimmed);
  if (match == null) {
    return const ContextWindowParseResult.error(
      'Max context must be a whole number of tokens (e.g. 128000 or 256K).',
    );
  }
  final base = int.tryParse(match.group(1)!);
  if (base == null) {
    return const ContextWindowParseResult.error('Max context is out of range.');
  }
  final suffix = match.group(2)!.toLowerCase();
  final multiplier = suffix == 'm'
      ? 1024 * 1024
      : suffix == 'k'
      ? 1024
      : 1;
  if (base > (9007199254740991 ~/ multiplier)) {
    return const ContextWindowParseResult.error('Max context is out of range.');
  }
  return ContextWindowParseResult.ok(base * multiplier);
}

String formatTokenCount(int value) {
  final digits = value.toString();
  final buffer = StringBuffer();
  for (var i = 0; i < digits.length; i++) {
    if (i > 0 && (digits.length - i) % 3 == 0) buffer.write(',');
    buffer.write(digits[i]);
  }
  return buffer.toString();
}

String? formatContextWindowHint(String raw) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty) return null;
  final parsed = parseContextWindowInput(trimmed);
  if (!parsed.isOk || parsed.value == null) return null;
  return '${formatTokenCount(parsed.value!)} tokens';
}
