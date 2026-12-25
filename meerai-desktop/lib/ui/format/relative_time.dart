String formatRelativeTime(int updatedAtMs, {DateTime? now}) {
  if (updatedAtMs <= 0) return '';
  final reference = now ?? DateTime.now();
  final diff = reference.millisecondsSinceEpoch - updatedAtMs;
  if (diff < 60000) return 'now';
  final minutes = diff ~/ 60000;
  if (minutes < 60) return '${minutes}m';
  final hours = minutes ~/ 60;
  if (hours < 24) return '${hours}h';
  final days = hours ~/ 24;
  if (days < 30) return '${days}d';
  return '${days ~/ 30}mo';
}

const List<String> _shortMonths = [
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

String _formatClockTime(DateTime dt) {
  final hour24 = dt.hour;
  final period = hour24 >= 12 ? 'PM' : 'AM';
  final hour12 = hour24 % 12 == 0 ? 12 : hour24 % 12;
  final minute = dt.minute.toString().padLeft(2, '0');
  return '$hour12:$minute $period';
}

String formatUpdatedTimestamp(int updatedAtMs, {DateTime? now}) {
  if (updatedAtMs <= 0) return '';
  final dt = DateTime.fromMillisecondsSinceEpoch(updatedAtMs);
  final ref = now ?? DateTime.now();
  final timeStr = _formatClockTime(dt);
  final dtDay = DateTime(dt.year, dt.month, dt.day);
  final refDay = DateTime(ref.year, ref.month, ref.day);
  final dayDiff = refDay.difference(dtDay).inDays;
  if (dayDiff == 0) {
    return 'Updated $timeStr';
  }
  if (dayDiff == 1) {
    return 'Updated Yesterday, $timeStr';
  }
  final monthShort = _shortMonths[dt.month - 1];
  if (dt.year == ref.year) {
    return 'Updated $monthShort ${dt.day}, $timeStr';
  }
  return 'Updated $monthShort ${dt.day}, ${dt.year}';
}

String formatFullDateTime(int timestampMs) {
  if (timestampMs <= 0) return '';
  final dt = DateTime.fromMillisecondsSinceEpoch(timestampMs);
  final monthShort = _shortMonths[dt.month - 1];
  final timeStr = _formatClockTime(dt);
  return '$monthShort ${dt.day}, ${dt.year} · $timeStr';
}
