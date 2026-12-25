import '../../api/studio_api_client.dart';
import '../../ui/widgets/rail_chrome.dart';

const String studioBoardThreadPrefix = 'Board · ';
const String studioChangesThreadPrefix = 'Git Changes · ';
const String studioLegacyChangeRequestsThreadPrefix = 'Change Requests · ';
const String studioLegacyChangesThreadPrefix = 'Changes · ';

String studioScopePrefix(String scope) => switch (scope) {
  'chat' => '',
  'board' => studioBoardThreadPrefix,
  'changes' => studioChangesThreadPrefix,
  _ => '$scope · ',
};

bool studioThreadMatchesScope(StudioThreadInfo thread, String scope) {
  final title = thread.title;
  if (scope == 'chat') {
    return !title.startsWith(studioBoardThreadPrefix) &&
        !title.startsWith(studioChangesThreadPrefix) &&
        !title.startsWith(studioLegacyChangeRequestsThreadPrefix) &&
        !title.startsWith(studioLegacyChangesThreadPrefix);
  }
  if (scope == 'changes') {
    return title.startsWith(studioChangesThreadPrefix) ||
        title.startsWith(studioLegacyChangeRequestsThreadPrefix) ||
        title.startsWith(studioLegacyChangesThreadPrefix);
  }
  return title.startsWith(studioScopePrefix(scope));
}

String studioDisplayTitleForThread(StudioThreadInfo thread, String scope) {
  String raw = thread.title;
  if (scope == 'changes') {
    for (final prefix in const [
      studioChangesThreadPrefix,
      studioLegacyChangeRequestsThreadPrefix,
      studioLegacyChangesThreadPrefix,
    ]) {
      if (raw.startsWith(prefix)) {
        raw = raw.substring(prefix.length);
        break;
      }
    }
  } else {
    final prefix = studioScopePrefix(scope);
    if (prefix.isNotEmpty && raw.startsWith(prefix)) {
      raw = raw.substring(prefix.length);
    }
  }
  return formatRailSessionTitle(raw, fallback: 'New session');
}
