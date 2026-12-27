import 'package:material_ui/material_ui.dart';

import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import 'activity_row.dart';
import 'markdown_view.dart';
import 'timeline_grouper.dart';
import 'transcript.dart';

class TimelineFoldCache {
  String _key = '';
  List<TimelineItem> _items = const [];

  List<TimelineItem> resolve(
    String key,
    List<TimelineRawEntry> Function() rawBuilder,
  ) {
    if (key == _key) return _items;
    final folded = foldTimelineActivity(groupTimelineEntries(rawBuilder()));
    _key = key;
    _items = folded;
    return folded;
  }

  void clear() {
    _key = '';
    _items = const [];
  }
}

List<Widget> buildFoldedTimelineWidgets({
  required List<TimelineItem> folded,
  String? workspaceRoot,
  MeeraiRustBridge? bridge,
  FileLinkCallback? onOpenFile,
  Key Function(TimelineRawEntry entry)? assistantCopyKeyBuilder,
  List<Widget> Function(TimelineRawEntry entry)? promptActionsBuilder,
  List<Widget> Function(TimelineRawEntry entry, String? turnId)?
  assistantActionsBuilder,
}) {
  final turnIdsForIndex = List<String?>.filled(folded.length, null);
  String? runningTurnId;
  for (var i = 0; i < folded.length; i++) {
    final item = folded[i];
    if (item is TimelinePromptItem &&
        item.entry.turnId != null &&
        item.entry.turnId!.isNotEmpty) {
      runningTurnId = item.entry.turnId;
    }
    turnIdsForIndex[i] = runningTurnId;
  }

  return [
    for (var i = 0; i < folded.length; i++)
      Padding(
        key: ValueKey(switch (folded[i]) {
          TimelinePromptItem(:final entry) => 'prompt-${entry.id}',
          TimelineAssistantItem(:final entry) => 'assistant-${entry.id}',
          TimelineNoticeItem(:final entry) => 'notice-${entry.id}',
          TimelineErrorItem(:final entry) => 'error-${entry.id}',
          TimelineCommandItem(:final entry) => 'cmd-${entry.id}',
          TimelineOtherToolItem(:final entry) => 'tool-${entry.id}',
          TimelineActivityDigestItem() => 'digest-$i',
          TimelineThoughtItem() => 'thought-$i',
          TimelineExploreGroupItem() => 'explore-$i',
          TimelineEditGroupItem() => 'edit-$i',
        }),
        padding: EdgeInsets.only(
          bottom:
              (folded[i] is TimelineActivityDigestItem &&
                  i + 1 < folded.length &&
                  folded[i + 1] is TimelineAssistantItem)
              ? AppSpacing.sm
              : AppSpacing.lg,
        ),
        child: switch (folded[i]) {
          TimelinePromptItem(:final entry) => UserMessageBubble(
            text: entry.text,
            workspaceRoot: workspaceRoot,
            onOpenFile: onOpenFile,
            actions: promptActionsBuilder?.call(entry) ?? const [],
          ),
          TimelineActivityDigestItem() => ActivityDigestRow(
            item: folded[i] as TimelineActivityDigestItem,
            onOpenFile: onOpenFile,
          ),
          TimelineThoughtItem() => ReasoningBlock(
            reasoning: (folded[i] as TimelineThoughtItem).reasoning,
            isStreaming: (folded[i] as TimelineThoughtItem).isStreaming,
          ),
          TimelineExploreGroupItem() => ExploreGroupRow(
            item: folded[i] as TimelineExploreGroupItem,
            onOpenFile: onOpenFile,
          ),
          TimelineCommandItem() => CommandRow(
            item: folded[i] as TimelineCommandItem,
          ),
          TimelineEditGroupItem() => EditGroupRow(
            item: folded[i] as TimelineEditGroupItem,
            onOpenFile: onOpenFile,
          ),
          TimelineOtherToolItem() => OtherToolRow(
            item: folded[i] as TimelineOtherToolItem,
          ),
          TimelineAssistantItem(:final entry) => AssistantMessage(
            text: entry.text,
            reasoning: entry.reasoning,
            bridge: bridge,
            copyKey: assistantCopyKeyBuilder?.call(entry),
            onFileLinkTap: onOpenFile,
            actions:
                assistantActionsBuilder?.call(entry, turnIdsForIndex[i]) ??
                const [],
          ),
          TimelineNoticeItem(:final entry) => SystemNoticeCard(
            text: entry.text,
            kind: entry.type,
          ),
          TimelineErrorItem(:final entry) => ErrorCard(text: entry.text),
        },
      ),
  ];
}
