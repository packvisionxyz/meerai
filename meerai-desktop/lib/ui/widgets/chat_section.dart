import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import 'app_spinner.dart';
import 'chat_scroll.dart';
import 'markdown_view.dart';
import 'timeline_grouper.dart';
import 'timeline_list.dart';
import 'transcript.dart';

class ChatStreamingState {
  const ChatStreamingState({
    this.active = false,
    this.text = '',
    this.reasoning = '',
    this.activeTool,
    this.activity,
  });

  final bool active;
  final String text;
  final String reasoning;
  final String? activeTool;
  final ActivityStatusInfo? activity;
}

class ChatTimelineSource {
  const ChatTimelineSource({
    required this.scopeKey,
    required this.entryCount,
    required this.firstEntryId,
    required this.lastEntryId,
    required this.lastEntryTextLength,
    required this.lastEntryStatus,
    required this.lastEntryOutputLength,
    required this.buildRawEntries,
  });

  static ChatTimelineSource _fromEntries<T>({
    required String scopeKey,
    required List<T> entries,
    required String Function(T entry) idOf,
    required int Function(T entry) textLengthOf,
    required String Function(T entry) statusOf,
    required int Function(T entry) outputLengthOf,
    required TimelineRawEntry Function(T entry) convert,
  }) {
    final first = entries.isNotEmpty ? entries.first : null;
    final last = entries.isNotEmpty ? entries.last : null;
    return ChatTimelineSource(
      scopeKey: scopeKey,
      entryCount: entries.length,
      firstEntryId: first != null ? idOf(first) : '',
      lastEntryId: last != null ? idOf(last) : '',
      lastEntryTextLength: last != null ? textLengthOf(last) : 0,
      lastEntryStatus: last != null ? statusOf(last) : '',
      lastEntryOutputLength: last != null ? outputLengthOf(last) : 0,
      buildRawEntries: () => entries.map(convert).toList(growable: false),
    );
  }

  factory ChatTimelineSource.fromAgent({
    required String scopeKey,
    required List<AgentTranscriptEntry> entries,
  }) => _fromEntries(
    scopeKey: scopeKey,
    entries: entries,
    idOf: (e) => e.id,
    textLengthOf: (e) => e.text.length,
    statusOf: (e) => e.status ?? '',
    outputLengthOf: (e) => e.output?.length ?? 0,
    convert: TimelineRawEntry.fromAgent,
  );

  factory ChatTimelineSource.fromHub({
    required String scopeKey,
    required List<HubTranscriptEntry> entries,
  }) => _fromEntries(
    scopeKey: scopeKey,
    entries: entries,
    idOf: (e) => e.id,
    textLengthOf: (e) => e.text.length,
    statusOf: (e) => e.status ?? '',
    outputLengthOf: (e) => e.output?.length ?? 0,
    convert: TimelineRawEntry.fromHub,
  );

  factory ChatTimelineSource.fromStudio({
    required String scopeKey,
    required List<StudioChatEntryInfo> entries,
  }) => _fromEntries(
    scopeKey: scopeKey,
    entries: entries,
    idOf: (e) => e.id,
    textLengthOf: (e) => e.text.length,
    statusOf: (e) => e.status ?? '',
    outputLengthOf: (e) => e.output?.length ?? 0,
    convert: TimelineRawEntry.fromStudio,
  );

  final String scopeKey;
  final int entryCount;
  final String firstEntryId;
  final String lastEntryId;
  final int lastEntryTextLength;
  final String lastEntryStatus;
  final int lastEntryOutputLength;
  final List<TimelineRawEntry> Function() buildRawEntries;

  String get cacheKey =>
      '$scopeKey:$entryCount:$firstEntryId:$lastEntryId:'
      '$lastEntryTextLength:$lastEntryStatus:$lastEntryOutputLength';
}

class ChatTranscriptView extends StatelessWidget {
  const ChatTranscriptView({
    super.key,
    required this.restoreKey,
    required this.scrollController,
    required this.foldCache,
    required this.source,
    required this.emptyState,
    this.loading = false,
    this.isEmpty,
    this.streaming = const ChatStreamingState(),
    this.leadingItems = const <Widget>[],
    this.trailingItems = const <Widget>[],
    this.workspaceRoot,
    this.bridge,
    this.onOpenFile,
    this.assistantCopyKeyBuilder,
    this.promptActionsBuilder,
    this.assistantActionsBuilder,
    this.maxWidth = 760,
  });

  final String restoreKey;
  final ScrollController scrollController;
  final TimelineFoldCache foldCache;
  final ChatTimelineSource source;
  final Widget emptyState;
  final bool loading;
  final bool? isEmpty;
  final ChatStreamingState streaming;
  final List<Widget> leadingItems;
  final List<Widget> trailingItems;
  final String? workspaceRoot;
  final MeeraiRustBridge? bridge;
  final FileLinkCallback? onOpenFile;
  final Key Function(TimelineRawEntry entry)? assistantCopyKeyBuilder;
  final List<Widget> Function(TimelineRawEntry entry)? promptActionsBuilder;
  final List<Widget> Function(TimelineRawEntry entry, String? turnId)?
  assistantActionsBuilder;
  final double maxWidth;

  @override
  Widget build(BuildContext context) {
    if (loading && source.entryCount == 0) {
      return const AppSpinner.centered();
    }
    final effectiveEmpty =
        isEmpty ??
        (source.entryCount == 0 &&
            !streaming.active &&
            leadingItems.isEmpty &&
            trailingItems.isEmpty);
    if (effectiveEmpty) {
      return emptyState;
    }

    final folded = foldCache.resolve(source.cacheKey, source.buildRawEntries);
    final items = <Widget>[
      ...leadingItems,
      ...buildFoldedTimelineWidgets(
        folded: folded,
        workspaceRoot: workspaceRoot,
        bridge: bridge,
        onOpenFile: onOpenFile,
        assistantCopyKeyBuilder: assistantCopyKeyBuilder,
        promptActionsBuilder: promptActionsBuilder,
        assistantActionsBuilder: assistantActionsBuilder,
      ),
      if (streaming.active)
        Padding(
          key: const ValueKey('streaming'),
          padding: const EdgeInsets.only(bottom: AppSpacing.lg),
          child: StreamingTurn(
            streamingText: streaming.text,
            streamingReasoning: streaming.reasoning,
            activeTool: streaming.activeTool,
            activity: streaming.activity,
            bridge: bridge,
            onFileLinkTap: onOpenFile,
          ),
        ),
      ...trailingItems,
    ];

    return ChatScrollView(
      scrollController: scrollController,
      restoreKey: restoreKey,
      itemCount: items.length,
      itemBuilder: (context, index) => items[index],
      mapEntries: buildChatMapEntries(
        folded,
        itemOffset: leadingItems.length,
        workspaceRoot: workspaceRoot,
      ),
      maxWidth: maxWidth,
    );
  }
}

class ChatSection extends StatelessWidget {
  const ChatSection({
    super.key,
    this.topBanners = const <Widget>[],
    this.header,
    this.banners = const <Widget>[],
    this.bannerMaxWidth,
    required this.transcript,
    this.aboveComposer,
    required this.composer,
    this.onKeyEvent,
  });

  final List<Widget> topBanners;
  final Widget? header;
  final List<Widget> banners;
  final double? bannerMaxWidth;
  final Widget transcript;
  final Widget? aboveComposer;
  final Widget composer;
  final FocusOnKeyEventCallback? onKeyEvent;

  Widget _wrapBanner(Widget banner) {
    final maxWidth = bannerMaxWidth;
    if (maxWidth == null) return banner;
    return Center(
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: maxWidth),
        child: banner,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final column = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final banner in topBanners) _wrapBanner(banner),
        ?header,
        for (final banner in banners) _wrapBanner(banner),
        Expanded(child: transcript),
        ?aboveComposer,
        composer,
      ],
    );
    if (onKeyEvent != null) {
      return Focus(onKeyEvent: onKeyEvent, child: column);
    }
    return column;
  }
}

void scrollChatToBottom(
  ScrollController scrollController, {
  bool postFrame = false,
}) {
  void run() {
    if (scrollController.positions.length != 1) return;
    unawaited(
      scrollController.animateTo(
        scrollController.position.maxScrollExtent,
        duration: const Duration(milliseconds: 180),
        curve: Curves.easeOut,
      ),
    );
  }

  if (postFrame) {
    WidgetsBinding.instance.addPostFrameCallback((_) => run());
    return;
  }
  run();
}
