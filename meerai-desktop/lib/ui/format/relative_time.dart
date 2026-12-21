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
