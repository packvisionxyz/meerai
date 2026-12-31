import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import 'chat_scroll.dart';
import 'copy_button.dart';
import 'app_divider.dart';
import 'app_icons.dart';
import 'file_language_icon.dart';
import 'horizontal_scroll_box.dart';
import 'markdown_view.dart';
import 'app_selection_area.dart';
import 'shells.dart';
import 'status_badge.dart';
import 'tap_surface.dart';
import 'timeline_grouper.dart';

const Set<String> _messageImageExtensions = {
  '.png',
  '.jpg',
  '.jpeg',
  '.webp',
  '.gif',
  '.bmp',
};

enum UserMessageAttachmentKind { image, file, dir }

class UserMessageAttachment {
  const UserMessageAttachment({
    required this.path,
    required this.resolvedPath,
    required this.kind,
  });

  final String path;
  final String resolvedPath;
  final UserMessageAttachmentKind kind;
}

class ParsedUserMessage {
  const ParsedUserMessage({required this.bodyText, required this.attachments});

  final String bodyText;
  final List<UserMessageAttachment> attachments;
}

String _resolveAttachmentPath(String rawPath, String? workspaceRoot) {
  if (p.isAbsolute(rawPath) ||
      workspaceRoot == null ||
      workspaceRoot.trim().isEmpty) {
    return rawPath;
  }
  return p.normalize(p.join(workspaceRoot.trim(), rawPath));
}

UserMessageAttachmentKind _classifyAttachmentKind(
  String rawLabel,
  String path,
) {
  final lowerLabel = rawLabel.toLowerCase();
  if (lowerLabel == 'dir') return UserMessageAttachmentKind.dir;
  if (lowerLabel == 'image' ||
      _messageImageExtensions.contains(p.extension(path).toLowerCase())) {
    return UserMessageAttachmentKind.image;
  }
  return UserMessageAttachmentKind.file;
}

final RegExp _attachedLinePattern = RegExp(
  r'^-\s*\[(image|file|dir)\]\s+(.+)$',
);

ParsedUserMessage parseUserMessageAttachments(
  String text, {
  String? workspaceRoot,
}) {
  final normalized = text.replaceAll('\r\n', '\n');
  final lines = normalized.split('\n');
  final bodyLines = <String>[];
  final attachments = <UserMessageAttachment>[];
  final seen = <String>{};

  void addAttachment(String label, String rawPath) {
    final cleanPath = rawPath.trim();
    if (cleanPath.isEmpty || !seen.add('$label::$cleanPath')) return;
    attachments.add(
      UserMessageAttachment(
        path: cleanPath,
        resolvedPath: _resolveAttachmentPath(cleanPath, workspaceRoot),
        kind: _classifyAttachmentKind(label, cleanPath),
      ),
    );
  }

  var i = 0;
  while (i < lines.length) {
    final trimmed = lines[i].trim();
    if (trimmed == 'Attached context:' ||
        trimmed == 'Inspect the attached context:') {
      final parsedBlock = <(String, String)>[];
      var j = i + 1;
      while (j < lines.length) {
        final match = _attachedLinePattern.firstMatch(lines[j].trim());
        if (match == null) break;
        parsedBlock.add((match.group(1)!, match.group(2)!));
        j++;
      }
      if (parsedBlock.isNotEmpty) {
        for (final entry in parsedBlock) {
          addAttachment(entry.$1, entry.$2);
        }
        i = j;
        continue;
      }
    }
    bodyLines.add(lines[i]);
    i++;
  }

  while (bodyLines.isNotEmpty) {
    final tail = bodyLines.last.trim();
    if (tail.isEmpty) {
      bodyLines.removeLast();
      continue;
    }
    if (!tail.startsWith('@') || tail.contains(RegExp(r'\s'))) break;
    final candidatePath = tail.substring(1).trim();
    if (!_messageImageExtensions.contains(
      p.extension(candidatePath).toLowerCase(),
    )) {
      break;
    }
    addAttachment('image', candidatePath);
    bodyLines.removeLast();
  }

  return ParsedUserMessage(
    bodyText: bodyLines.join('\n').trim(),
    attachments: attachments,
  );
}

String _normalizeMapPreview(String raw) {
  final collapsed = raw.replaceAll(RegExp(r'\s+'), ' ').trim();
  if (collapsed.length <= 72) return collapsed;
  return '${collapsed.substring(0, 71).trimRight()}…';
}

List<ChatMapEntry> buildChatMapEntries(
  List<TimelineItem> folded, {
  int itemOffset = 0,
  String? workspaceRoot,
}) {
  final entries = <ChatMapEntry>[];
  for (var i = 0; i < folded.length; i++) {
    final item = folded[i];
    if (item is TimelinePromptItem) {
      final parsed = parseUserMessageAttachments(
        item.entry.text,
        workspaceRoot: workspaceRoot,
      );
      var preview = _normalizeMapPreview(parsed.bodyText);
      if (preview.isEmpty && parsed.attachments.isNotEmpty) {
        final hasImage = parsed.attachments.any(
          (attachment) => attachment.kind == UserMessageAttachmentKind.image,
        );
        preview = hasImage ? 'Image attachment' : 'Attachment';
      }
      entries.add(ChatMapEntry(itemIndex: itemOffset + i, preview: preview));
    }
  }
  return entries;
}

void _showImagePreviewDialog(BuildContext context, UserMessageAttachment item) {
  final label = p.basename(item.path).isNotEmpty
      ? p.basename(item.path)
      : item.path;
  showDialog<void>(
    context: context,
    builder: (dialogContext) => DialogShell(
      title: label,
      icon: Icons.image_outlined,
      maxWidth: 960,
      maxHeight: 720,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: InteractiveViewer(
          minScale: 0.5,
          maxScale: 4.0,
          child: Center(
            child: Image.file(File(item.resolvedPath), fit: BoxFit.contain),
          ),
        ),
      ),
    ),
  );
}

class UserMessageBubble extends StatefulWidget {
  const UserMessageBubble({
    super.key,
    required this.text,
    this.workspaceRoot,
    this.onOpenFile,
    this.actions = const <Widget>[],
    this.maxWidth = 640,
  });

  final String text;
  final String? workspaceRoot;
  final FileLinkCallback? onOpenFile;
  final List<Widget> actions;
  final double maxWidth;

  @override
  State<UserMessageBubble> createState() => _UserMessageBubbleState();
}

class _UserMessageBubbleState extends State<UserMessageBubble> {
  bool _hovered = false;
  bool _actionsFocused = false;

  Widget _buildImageTile(
    BuildContext context,
    AppColors colors,
    UserMessageAttachment item, {
    required bool single,
  }) {
    final baseName = p.basename(item.path).isNotEmpty
        ? p.basename(item.path)
        : item.path;
    final fallback = Container(
      width: single ? 180 : 112,
      height: single ? 96 : 112,
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: colors.surfaceInput,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.hairline),
      ),
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          Icon(
            Icons.broken_image_outlined,
            size: 18,
            color: colors.mutedForeground,
          ),
          const SizedBox(height: 6),
          Text(
            baseName,
            maxLines: 2,
            textAlign: TextAlign.center,
            overflow: TextOverflow.ellipsis,
            style: AppTypography.monoStyle(12.0, color: colors.mutedForeground),
          ),
        ],
      ),
    );

    final image = Image.file(
      File(item.resolvedPath),
      fit: BoxFit.cover,
      errorBuilder: (_, _, _) => fallback,
    );

    return TapSurface(
      key: Key('user-message-image-$baseName'),
      borderRadius: AppRadii.radiusMd,
      foregroundHover: true,
      tooltip: item.path,
      onTap: () => _showImagePreviewDialog(context, item),
      child: Container(
        constraints: single
            ? const BoxConstraints(maxWidth: 280, maxHeight: 200)
            : const BoxConstraints.tightFor(width: 112, height: 112),
        decoration: BoxDecoration(
          borderRadius: AppRadii.radiusMd,
          border: Border.all(color: colors.hairline),
        ),
        clipBehavior: Clip.antiAlias,
        child: image,
      ),
    );
  }

  Widget _buildAttachmentChip(AppColors colors, UserMessageAttachment item) {
    final baseName = p.basename(item.path).isNotEmpty
        ? p.basename(item.path)
        : item.path;
    final icon = item.kind == UserMessageAttachmentKind.dir
        ? Icons.folder_outlined
        : Icons.insert_drive_file_outlined;
    final onOpenFile = widget.onOpenFile;
    final chipBody = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 13, color: colors.mutedForeground),
          const SizedBox(width: 5),
          Flexible(
            child: Text(
              baseName,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: AppTypography.monoStyle(12.5, color: colors.foreground),
            ),
          ),
        ],
      ),
    );
    return TapSurface(
      key: Key('user-attachment-chip-${item.path}'),
      borderRadius: AppRadii.radiusMd,
      color: colors.surfaceInput,
      tooltip: onOpenFile != null
          ? '${item.path} — Open in side pane'
          : item.path,
      onTap: onOpenFile != null ? () => onOpenFile(item.path, null) : null,
      child: Container(
        decoration: BoxDecoration(
          borderRadius: AppRadii.radiusMd,
          border: Border.all(color: colors.hairline),
        ),
        child: chipBody,
      ),
    );
  }

  static final RegExp _quotedRefPattern = RegExp(
    r'`([^`\n]+)`'
    r'|@((?:\./|/)?[A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)*/?(?::(\d+)(?:-(\d+))?)?)',
  );

  static final RegExp _exactRefBodyPattern = RegExp(
    r'^@?(\./|/)?([A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)*/?)(?::(\d+)(?:-(\d+))?)?$',
  );

  ({String path, int? line, String? suffix, bool isDirectory})? _parseUserRef(
    String raw,
  ) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty || trimmed.contains(' ') || trimmed.contains('://')) {
      return null;
    }
    final match = _exactRefBodyPattern.firstMatch(trimmed);
    if (match == null) return null;
    final prefix = match.group(1) ?? '';
    final body = match.group(2) ?? '';
    final startStr = match.group(3);
    final endStr = match.group(4);
    final path = prefix == '/' ? '/$body' : '$prefix$body';
    if (body.endsWith('/')) {
      if (startStr != null || body == '/') return null;
      return (path: path, line: null, suffix: null, isDirectory: true);
    }
    final slash = body.lastIndexOf('/');
    final base = slash >= 0 ? body.substring(slash + 1) : body;
    final dot = base.lastIndexOf('.');
    final hasKnownExt =
        dot > 0 &&
        dot < base.length - 1 &&
        isKnownFileExtension(base.substring(dot + 1));
    final hasKnownName = isKnownBareFileName(base);
    if (!hasKnownExt && !hasKnownName) return null;
    final line = startStr != null ? int.tryParse(startStr) : null;
    final suffix = startStr != null
        ? (endStr != null ? ':$startStr-$endStr' : ':$startStr')
        : null;
    return (path: path, line: line, suffix: suffix, isDirectory: false);
  }

  Widget _buildBodyText(AppColors colors, String bodyText) {
    final baseStyle = TextStyle(
      fontSize: 13.5,
      height: 1.55,
      letterSpacing: -0.05,
      color: colors.foreground,
    );
    final onOpenFile = widget.onOpenFile;
    if (onOpenFile == null) {
      return AppSelectionArea(child: Text(bodyText, style: baseStyle));
    }

    final spans = <InlineSpan>[];
    var cursor = 0;
    var hasRef = false;
    for (final match in _quotedRefPattern.allMatches(bodyText)) {
      final before = match.start >= 7
          ? bodyText.substring(match.start - 7, match.start)
          : '';
      final beforeS = match.start >= 8
          ? bodyText.substring(match.start - 8, match.start)
          : '';
      if (before.endsWith('http://') || beforeS.endsWith('https://')) {
        continue;
      }
      final candidate = match.group(1) ?? match.group(2) ?? '';
      final parsed = _parseUserRef(
        match.group(1) != null ? candidate : match.group(0)!,
      );
      if (parsed == null) continue;
      hasRef = true;
      if (match.start > cursor) {
        spans.add(TextSpan(text: bodyText.substring(cursor, match.start)));
      }
      final trimmedPath = parsed.isDirectory && parsed.path.endsWith('/')
          ? parsed.path.substring(0, parsed.path.length - 1)
          : parsed.path;
      final slash = trimmedPath.lastIndexOf('/');
      final baseName = slash >= 0
          ? trimmedPath.substring(slash + 1)
          : trimmedPath;
      final displayLabel = parsed.isDirectory
          ? '$baseName/'
          : '$baseName${parsed.suffix ?? ''}';
      final accent = parsed.isDirectory
          ? colors.infoText
          : fileLanguageAccentColor(parsed.path, colors);
      spans.add(
        WidgetSpan(
          alignment: PlaceholderAlignment.baseline,
          baseline: TextBaseline.alphabetic,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 1.5),
            child: TapSurface(
              borderRadius: AppRadii.radiusSm,
              color: colors.tintFill(accent),
              hoverColor: accent.withValues(alpha: 0.16),
              tooltip: parsed.isDirectory
                  ? '${parsed.path} — Open folder in side pane'
                  : '${parsed.path}${parsed.suffix ?? ''} — Open in side pane',
              onTap: () => onOpenFile(parsed.path, parsed.line),
              child: DecoratedBox(
                decoration: BoxDecoration(
                  borderRadius: AppRadii.radiusSm,
                  border: Border.all(
                    color: colors.tintBorder(accent),
                    width: 0.8,
                  ),
                ),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 5.5,
                    vertical: 1.5,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      SelectionContainer.disabled(
                        child: IgnoreBaseline(
                          child: parsed.isDirectory
                              ? Icon(
                                  Icons.folder_outlined,
                                  size: 11.5,
                                  color: accent,
                                )
                              : FileLanguageIcon(path: parsed.path, size: 11.5),
                        ),
                      ),
                      const SizedBox(width: 4),
                      Text(
                        displayLabel,
                        textHeightBehavior: const TextHeightBehavior(
                          applyHeightToFirstAscent: false,
                          applyHeightToLastDescent: false,
                        ),
                        style: AppTypography.monoStyle(
                          13.0,
                          color: accent,
                          height: 1.15,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      cursor = match.end;
    }

    if (!hasRef) {
      return AppSelectionArea(child: Text(bodyText, style: baseStyle));
    }
    if (cursor < bodyText.length) {
      spans.add(TextSpan(text: bodyText.substring(cursor)));
    }
    return AppSelectionArea(
      child: Text.rich(TextSpan(style: baseStyle, children: spans)),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final showActions = _hovered || _actionsFocused;
    final parsed = parseUserMessageAttachments(
      widget.text,
      workspaceRoot: widget.workspaceRoot,
    );
    final imageItems = parsed.attachments
        .where((item) => item.kind == UserMessageAttachmentKind.image)
        .toList(growable: false);
    final otherItems = parsed.attachments
        .where((item) => item.kind != UserMessageAttachmentKind.image)
        .toList(growable: false);
    final hasAttachments = imageItems.isNotEmpty || otherItems.isNotEmpty;

    final bodyTextWidget = parsed.bodyText.isEmpty
        ? null
        : _buildBodyText(colors, parsed.bodyText);

    return MouseRegion(
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: Align(
        alignment: Alignment.centerRight,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: widget.maxWidth),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 14,
                  vertical: 10,
                ),
                decoration: BoxDecoration(
                  color: colors.brightness == Brightness.dark
                      ? colors.card
                      : colors.secondary,
                  borderRadius: AppRadii.radiusXl,
                  border: Border.all(color: colors.hairline),
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (imageItems.isNotEmpty)
                      SelectionContainer.disabled(
                        child: Wrap(
                          spacing: 8,
                          runSpacing: 8,
                          children: [
                            for (final item in imageItems)
                              _buildImageTile(
                                context,
                                colors,
                                item,
                                single: imageItems.length == 1,
                              ),
                          ],
                        ),
                      ),
                    if (otherItems.isNotEmpty) ...[
                      if (imageItems.isNotEmpty) const SizedBox(height: 8),
                      SelectionContainer.disabled(
                        child: Wrap(
                          spacing: 6,
                          runSpacing: 6,
                          children: [
                            for (final item in otherItems)
                              _buildAttachmentChip(colors, item),
                          ],
                        ),
                      ),
                    ],
                    if (bodyTextWidget != null) ...[
                      if (hasAttachments) const SizedBox(height: 8),
                      bodyTextWidget,
                    ],
                  ],
                ),
              ),
              if (widget.actions.isNotEmpty) ...[
                const SizedBox(height: 3),
                SelectionContainer.disabled(
                  child: Focus(
                    skipTraversal: true,
                    canRequestFocus: false,
                    onFocusChange: (focused) {
                      if (_actionsFocused != focused) {
                        setState(() => _actionsFocused = focused);
                      }
                    },
                    child: AnimatedOpacity(
                      duration: const Duration(milliseconds: 120),
                      opacity: showActions ? 1.0 : 0.0,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: widget.actions,
                      ),
                    ),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class ReasoningBlock extends StatefulWidget {
  const ReasoningBlock({
    super.key,
    required this.reasoning,
    this.isStreaming = false,
    this.initiallyExpanded = false,
  });

  final String reasoning;
  final bool isStreaming;
  final bool initiallyExpanded;

  @override
  State<ReasoningBlock> createState() => _ReasoningBlockState();
}

class _ReasoningBlockState extends State<ReasoningBlock> {
  late bool _expanded = widget.initiallyExpanded;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: TapSurface(
              borderRadius: AppRadii.radiusSm,
              bleedHorizontal: 8,
              onTap: () => setState(() => _expanded = !_expanded),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 6),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (widget.isStreaming) ...[
                      PulsingDot(color: colors.info, size: 6, pulse: true),
                      const SizedBox(width: 6),
                    ],
                    Text(
                      widget.isStreaming ? 'Thinking\u2026' : 'Thought',
                      style: TextStyle(
                        fontSize: 13.5,
                        fontWeight: FontWeight.w500,
                        color: widget.isStreaming
                            ? colors.infoText
                            : colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(width: 3),
                    ChevronIcon.disclosure(
                      expanded: _expanded,
                      size: 14,
                      color: colors.mutedForeground,
                    ),
                  ],
                ),
              ),
            ),
          ),
          if (_expanded)
            Container(
              margin: const EdgeInsets.only(left: 10, top: 2, bottom: 4),
              padding: const EdgeInsets.only(left: 12),
              constraints: const BoxConstraints(maxHeight: 260),
              decoration: BoxDecoration(
                border: Border(
                  left: BorderSide(color: colors.hairline, width: 2),
                ),
              ),
              child: SingleChildScrollView(
                padding: const EdgeInsets.symmetric(vertical: 2),
                child: Text(
                  widget.reasoning,
                  style: TextStyle(
                    fontSize: 13.5,
                    height: 1.52,
                    color: colors.mutedForeground,
                    fontStyle: FontStyle.italic,
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class AssistantMessage extends StatefulWidget {
  const AssistantMessage({
    super.key,
    required this.text,
    this.reasoning = '',
    this.bridge,
    this.copyKey,
    this.actions = const <Widget>[],
    this.maxWidth = 760,
    this.onFileLinkTap,
  });

  final String text;
  final String reasoning;
  final MeeraiRustBridge? bridge;
  final Key? copyKey;
  final List<Widget> actions;
  final double maxWidth;
  final FileLinkCallback? onFileLinkTap;

  @override
  State<AssistantMessage> createState() => _AssistantMessageState();
}

class _AssistantMessageState extends State<AssistantMessage> {
  bool _hovered = false;
  bool _actionsFocused = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final showActions = _hovered || _actionsFocused;
    return MouseRegion(
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: Align(
        alignment: Alignment.centerLeft,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: widget.maxWidth),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (widget.reasoning.isNotEmpty)
                ReasoningBlock(reasoning: widget.reasoning),
              if (widget.text.isNotEmpty)
                MarkdownView(
                  source: widget.text,
                  bridge: widget.bridge,
                  textStyle: AppTypography.proseStyle(colors.foreground),
                  onFileLinkTap: widget.onFileLinkTap,
                ),
              if (widget.text.trim().isNotEmpty) ...[
                const SizedBox(height: 4),
                SelectionContainer.disabled(
                  child: Focus(
                    skipTraversal: true,
                    canRequestFocus: false,
                    onFocusChange: (focused) {
                      if (_actionsFocused != focused) {
                        setState(() => _actionsFocused = focused);
                      }
                    },
                    child: AnimatedOpacity(
                      duration: const Duration(milliseconds: 140),
                      opacity: showActions ? 1.0 : 0.0,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          CopyButton(
                            buttonKey: widget.copyKey,
                            text: widget.text,
                            tooltip: 'Copy message',
                            iconSize: 13.5,
                          ),
                          ...widget.actions,
                        ],
                      ),
                    ),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class ToolCallCard extends StatefulWidget {
  const ToolCallCard({
    super.key,
    required this.name,
    this.type = 'toolCall',
    this.status,
    this.args = '',
    this.output,
    this.editDiff = const <AgentUnifiedLine>[],
    this.initiallyExpanded = false,
  });

  final String name;
  final String type;
  final String? status;
  final String args;
  final String? output;
  final List<AgentUnifiedLine> editDiff;
  final bool initiallyExpanded;

  @override
  State<ToolCallCard> createState() => _ToolCallCardState();
}

class _ToolCallCardState extends State<ToolCallCard> {
  static final RegExp _whitespaceRegex = RegExp(r'\s+');
  static const int _argsCap = 4000;
  static const int _outputCap = 6000;
  static const int _diffLineCap = 120;

  late bool _expanded = widget.initiallyExpanded;
  bool _showAllArgs = false;
  bool _showAllOutput = false;
  bool _showAllDiff = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final toolStatus = classifyToolStatus(widget.status);
    final isRunning = toolStatus == ToolRunStatus.running;
    final isError = toolStatus == ToolRunStatus.failed;
    final isDone = toolStatus == ToolRunStatus.passed;
    final isSubagent = widget.type == 'subagent';
    final tone = isError
        ? AppTone.destructive
        : isRunning
        ? AppTone.info
        : isDone
        ? AppTone.success
        : AppTone.neutral;
    final argsPreview = widget.args.replaceAll(_whitespaceRegex, ' ').trim();
    final hasDetails =
        widget.args.isNotEmpty ||
        widget.editDiff.isNotEmpty ||
        (widget.output != null && widget.output!.isNotEmpty);

    final argsTruncated = !_showAllArgs && widget.args.length > _argsCap;
    final shownArgs = argsTruncated
        ? '${widget.args.substring(0, _argsCap)}\n…'
        : widget.args;

    final outputText = widget.output ?? '';
    final outputTruncated = !_showAllOutput && outputText.length > _outputCap;
    final shownOutput = outputTruncated
        ? '${outputText.substring(0, _outputCap)}\n…'
        : outputText;

    final diffTruncated =
        !_showAllDiff && widget.editDiff.length > _diffLineCap;
    final visibleDiffCount = diffTruncated
        ? _diffLineCap
        : widget.editDiff.length;

    return Container(
      decoration: BoxDecoration(
        color: isError ? colors.tintFill(colors.destructive) : colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(
          color: isError
              ? colors.tintBorder(colors.destructive)
              : colors.border,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: TapSurface(
              borderRadius: BorderRadius.zero,
              onTap: hasDetails
                  ? () => setState(() => _expanded = !_expanded)
                  : null,
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 10,
                  vertical: 8,
                ),
                child: Row(
                  children: [
                    hasDetails
                        ? ChevronIcon.disclosure(
                            expanded: _expanded,
                            size: 15,
                            color: colors.mutedForeground,
                          )
                        : Icon(
                            Icons.circle_outlined,
                            size: 10,
                            color: colors.mutedForeground,
                          ),
                    const SizedBox(width: 6),
                    if (isRunning) ...[
                      PulsingDot(color: colors.info, pulse: true),
                      const SizedBox(width: 6),
                    ] else ...[
                      Icon(
                        isSubagent
                            ? Icons.account_tree_outlined
                            : isError
                            ? Icons.error_outline
                            : Icons.build_outlined,
                        size: 13.5,
                        color: isError
                            ? colors.destructive
                            : colors.mutedForeground,
                      ),
                      const SizedBox(width: 6),
                    ],
                    Flexible(
                      flex: 0,
                      child: Text(
                        widget.name,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          13.5,
                          color: colors.foreground,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    if (!_expanded && argsPreview.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          argsPreview,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.monoStyle(
                            13.0,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ] else
                      const Spacer(),
                    if (widget.status != null && widget.status!.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      StatusBadge(
                        label: widget.status!,
                        tone: tone,
                        pulse: isRunning,
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
          if (_expanded && hasDetails)
            Container(
              padding: const EdgeInsets.all(12),
              color: colors.muted.withValues(alpha: 0.45),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (widget.args.isNotEmpty) ...[
                    SelectionContainer.disabled(
                      child: Row(
                        children: [
                          Text(
                            'INPUT',
                            style: TextStyle(
                              fontSize: 12.0,
                              fontWeight: FontWeight.w600,
                              letterSpacing: 0.6,
                              color: colors.mutedForeground,
                            ),
                          ),
                          const Spacer(),
                          CopyButton(
                            text: widget.args,
                            tooltip: 'Copy input',
                            iconSize: 12,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 4),
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxHeight: 160),
                      child: SingleChildScrollView(
                        child: Text(
                          shownArgs,
                          style: AppTypography.monoStyle(
                            13.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ),
                    if (widget.args.length > _argsCap)
                      Align(
                        alignment: Alignment.centerLeft,
                        child: TextButton(
                          style: AppButtonStyles.compactText(context),
                          onPressed: () =>
                              setState(() => _showAllArgs = !_showAllArgs),
                          child: Text(
                            argsTruncated
                                ? 'Show all (${widget.args.length} chars)'
                                : 'Show less',
                          ),
                        ),
                      ),
                  ],
                  if (widget.editDiff.isNotEmpty) ...[
                    if (widget.args.isNotEmpty) const SizedBox(height: 8),
                    Container(
                      decoration: BoxDecoration(
                        color: colors.background,
                        borderRadius: AppRadii.radiusSm,
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxHeight: 280),
                        child: HorizontalScrollBox(
                          minWidthToParent: true,
                          child: SingleChildScrollView(
                            primary: false,
                            child: IntrinsicWidth(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: [
                                  for (var i = 0; i < visibleDiffCount; i++)
                                    Container(
                                      color: switch (widget.editDiff[i].kind) {
                                        'added' => colors.tintFill(
                                          colors.success,
                                        ),
                                        'removed' => colors.tintFill(
                                          colors.destructive,
                                        ),
                                        _ => Colors.transparent,
                                      },
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 8,
                                        vertical: 1.5,
                                      ),
                                      child: Text(
                                        widget.editDiff[i].text,
                                        softWrap: false,
                                        style: AppTypography.monoStyle(
                                          13.5,
                                          color: switch (widget
                                              .editDiff[i]
                                              .kind) {
                                            'added' => colors.successText,
                                            'removed' => colors.destructiveText,
                                            _ => colors.foreground,
                                          },
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                    if (widget.editDiff.length > _diffLineCap)
                      Align(
                        alignment: Alignment.centerLeft,
                        child: TextButton(
                          style: AppButtonStyles.compactText(context),
                          onPressed: () =>
                              setState(() => _showAllDiff = !_showAllDiff),
                          child: Text(
                            diffTruncated
                                ? 'Show all (${widget.editDiff.length} lines)'
                                : 'Show less',
                          ),
                        ),
                      ),
                  ],
                  if (widget.output != null && widget.output!.isNotEmpty) ...[
                    if (widget.args.isNotEmpty || widget.editDiff.isNotEmpty)
                      const SizedBox(height: 8),
                    SelectionContainer.disabled(
                      child: Row(
                        children: [
                          Text(
                            'OUTPUT',
                            style: TextStyle(
                              fontSize: 12.0,
                              fontWeight: FontWeight.w600,
                              letterSpacing: 0.6,
                              color: colors.mutedForeground,
                            ),
                          ),
                          const Spacer(),
                          CopyButton(
                            text: widget.output!,
                            tooltip: 'Copy output',
                            iconSize: 12,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 4),
                    Container(
                      decoration: BoxDecoration(
                        color: colors.background,
                        borderRadius: AppRadii.radiusSm,
                      ),
                      clipBehavior: Clip.antiAlias,
                      constraints: const BoxConstraints(maxHeight: 240),
                      child: HorizontalScrollBox(
                        minWidthToParent: true,
                        child: SingleChildScrollView(
                          primary: false,
                          padding: const EdgeInsets.all(10),
                          child: Text(
                            shownOutput,
                            softWrap: false,
                            style: AppTypography.monoStyle(
                              13.5,
                              color: colors.foreground,
                            ),
                          ),
                        ),
                      ),
                    ),
                    if (outputText.length > _outputCap)
                      Align(
                        alignment: Alignment.centerLeft,
                        child: TextButton(
                          style: AppButtonStyles.compactText(context),
                          onPressed: () =>
                              setState(() => _showAllOutput = !_showAllOutput),
                          child: Text(
                            outputTruncated
                                ? 'Show all (${outputText.length} chars)'
                                : 'Show less',
                          ),
                        ),
                      ),
                  ],
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class SystemNoticeCard extends StatelessWidget {
  const SystemNoticeCard({super.key, required this.text, this.kind});

  final String text;
  final String? kind;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final icon = switch (kind) {
      'compaction' => Icons.compress,
      'activityDigest' => Icons.summarize_outlined,
      _ => Icons.info_outline,
    };
    return SelectionContainer.disabled(
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: Row(
          children: [
            const Expanded(child: AppDivider()),
            const SizedBox(width: 10),
            Icon(
              icon,
              size: 13,
              color: colors.mutedForeground.withValues(alpha: 0.78),
            ),
            const SizedBox(width: 5),
            Flexible(
              child: Text(
                text,
                textAlign: TextAlign.center,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
              ),
            ),
            const SizedBox(width: 10),
            const Expanded(child: AppDivider()),
          ],
        ),
      ),
    );
  }
}

class ErrorCard extends StatelessWidget {
  const ErrorCard({super.key, required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      decoration: BoxDecoration(
        color: colors.tintFill(colors.destructive),
        borderRadius: AppRadii.radiusLg,
      ),
      clipBehavior: Clip.antiAlias,
      child: IntrinsicHeight(
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(width: 3, color: colors.destructive),
            Expanded(
              child: Padding(
                padding: const EdgeInsets.all(AppSpacing.md),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Icon(
                      Icons.error_outline,
                      size: 16,
                      color: colors.destructiveText,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: AppSelectionArea(
                        child: Text(
                          text,
                          style: TextStyle(
                            fontSize: 13.5,
                            height: 1.5,
                            color: colors.destructiveText,
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

String formatElapsedShort(int ms) {
  final totalSeconds = (ms / 1000).floor().clamp(0, 1 << 30);
  if (totalSeconds < 60) return '${totalSeconds}s';
  final minutes = totalSeconds ~/ 60;
  final seconds = totalSeconds % 60;
  if (minutes < 60) return '${minutes}m ${seconds}s';
  final hours = minutes ~/ 60;
  final remMinutes = minutes % 60;
  return '${hours}h ${remMinutes}m';
}

String humanizeTurnPhase(String phase) {
  return switch (phase) {
    'routingWait' || 'routing_wait' => 'Queued for LLM',
    'llmConnecting' || 'llm_connecting' => 'Connecting to LLM',
    'llmWaiting' || 'llm_waiting' => 'Waiting for LLM response',
    'llmStreaming' || 'llm_streaming' => 'Streaming LLM response',
    'llmToolArgs' || 'llm_tool_args' => 'Receiving tool arguments',
    'llmRetrying' || 'llm_retrying' => 'Retrying LLM request',
    'compacting' => 'Compacting context',
    'waitingApproval' || 'waiting_approval' => 'Waiting for approval',
    'waitingQuestion' || 'waiting_question' => 'Waiting for answer',
    'runningTools' || 'running_tools' => 'Running tool',
    'runningHook' || 'running_hook' => 'Running hook',
    _ => phase.isNotEmpty ? phase : 'Working',
  };
}

class ActivityStatusInfo {
  const ActivityStatusInfo({
    required this.phase,
    required this.label,
    this.detail,
    this.step = 0,
    this.retries = 0,
    required this.startedAtMs,
  });

  final String phase;
  final String label;
  final String? detail;
  final int step;
  final int retries;
  final int startedAtMs;

  String get displayLabel {
    final d = detail?.trim();
    if (d != null && d.isNotEmpty) {
      return '$label: $d';
    }
    return label;
  }

  factory ActivityStatusInfo.fromTurnActivityJson(Map<String, dynamic> json) {
    final phase = json['phase']?.toString() ?? '';
    final explicitLabel = json['label']?.toString().trim();
    return ActivityStatusInfo(
      phase: phase,
      label: (explicitLabel != null && explicitLabel.isNotEmpty)
          ? explicitLabel
          : humanizeTurnPhase(phase),
      detail: json['detail']?.toString(),
      step: (json['step'] as num?)?.toInt() ?? 0,
      retries: (json['llmRetries'] as num?)?.toInt() ?? 0,
      startedAtMs: (json['phaseStartedAtMs'] as num?)?.toInt() ?? 0,
    );
  }
}

class LiveActivityLine extends StatefulWidget {
  const LiveActivityLine({
    super.key,
    required this.label,
    this.prefix,
    this.step = 0,
    this.retries = 0,
    this.startedAtMs,
    this.dotColor,
    this.textColor,
    this.fontSize = 13.0,
    this.dotSize = 6.0,
  });

  final String label;
  final String? prefix;
  final int step;
  final int retries;
  final int? startedAtMs;
  final Color? dotColor;
  final Color? textColor;
  final double fontSize;
  final double dotSize;

  @override
  State<LiveActivityLine> createState() => _LiveActivityLineState();
}

class _LiveActivityLineState extends State<LiveActivityLine> {
  Timer? _timer;
  late int _fallbackStartMs;

  @override
  void initState() {
    super.initState();
    _fallbackStartMs = DateTime.now().millisecondsSinceEpoch;
    _timer = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void didUpdateWidget(covariant LiveActivityLine oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.label != widget.label &&
        (widget.startedAtMs == null || widget.startedAtMs! <= 0)) {
      _fallbackStartMs = DateTime.now().millisecondsSinceEpoch;
    }
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final start = (widget.startedAtMs != null && widget.startedAtMs! > 0)
        ? widget.startedAtMs!
        : _fallbackStartMs;
    final elapsedMs = (DateTime.now().millisecondsSinceEpoch - start).clamp(
      0,
      1 << 30,
    );
    final meta = <String>[
      if (widget.step > 0) 'step ${widget.step}',
      if (widget.retries > 0) 'retry ${widget.retries}',
      formatElapsedShort(elapsedMs),
    ];
    final prefix = widget.prefix?.trim();

    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        PulsingDot(
          color: widget.dotColor ?? colors.info,
          size: widget.dotSize,
          pulse: true,
        ),
        const SizedBox(width: 7),
        if (prefix != null && prefix.isNotEmpty) ...[
          Text(
            '$prefix:',
            style: TextStyle(
              fontSize: widget.fontSize,
              fontWeight: FontWeight.w600,
              color: colors.foregroundStrong,
            ),
          ),
          const SizedBox(width: 5),
        ],
        Flexible(
          child: Text(
            widget.label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: widget.fontSize,
              fontWeight: FontWeight.w500,
              color: widget.textColor ?? colors.mutedForeground,
            ),
          ),
        ),
        const SizedBox(width: 8),
        Text(
          meta.join(' · '),
          style: AppTypography.monoStyle(
            (widget.fontSize - 1.0).clamp(11.0, 13.0),
            color: colors.mutedForeground,
          ),
        ),
      ],
    );
  }
}

class StreamingTurn extends StatelessWidget {
  const StreamingTurn({
    super.key,
    required this.streamingText,
    this.streamingReasoning = '',
    this.activeTool,
    this.activity,
    this.bridge,
    this.maxWidth = 760,
    this.onFileLinkTap,
  });

  final String streamingText;
  final String streamingReasoning;
  final String? activeTool;
  final ActivityStatusInfo? activity;
  final MeeraiRustBridge? bridge;
  final double maxWidth;
  final FileLinkCallback? onFileLinkTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final hasTool = activeTool != null && activeTool!.isNotEmpty;
    final hasText = streamingText.isNotEmpty;
    final hasReasoning = streamingReasoning.isNotEmpty;
    final act = activity;
    final effectiveLabel = act != null
        ? act.displayLabel
        : (hasTool ? '${humanizeToolName(activeTool!)}…' : 'Thinking…');
    final showStatusLine =
        hasTool || !hasText || (act != null && act.phase == 'llmRetrying');

    return SelectionContainer.disabled(
      child: Align(
        alignment: Alignment.centerLeft,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: maxWidth),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (hasReasoning)
                ReasoningBlock(
                  reasoning: streamingReasoning,
                  isStreaming: true,
                  initiallyExpanded: !hasText,
                ),
              if (showStatusLine)
                Padding(
                  padding: EdgeInsets.only(bottom: hasText ? 6 : 2, top: 2),
                  child: LiveActivityLine(
                    label: effectiveLabel,
                    step: act?.step ?? 0,
                    retries: act?.retries ?? 0,
                    startedAtMs: act?.startedAtMs,
                    dotColor: act?.phase == 'llmRetrying'
                        ? colors.warning
                        : colors.info,
                    fontSize: 13.5,
                  ),
                ),
              if (hasText)
                MarkdownView(
                  source: streamingText,
                  bridge: bridge,
                  textStyle: AppTypography.proseStyle(colors.foreground),
                  onFileLinkTap: onFileLinkTap,
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class QuestionCard extends StatelessWidget {
  const QuestionCard({
    super.key,
    required this.questions,
    this.answers = const <Map<String, dynamic>>[],
    this.resolved = false,
    this.fallbackText = '',
    this.fallbackArgs = '',
  });

  final List<Map<String, dynamic>> questions;
  final List<Map<String, dynamic>> answers;
  final bool resolved;
  final String fallbackText;
  final String fallbackArgs;

  String _readString(Map<String, dynamic> map, List<String> keys) {
    for (final key in keys) {
      final val = map[key]?.toString().trim();
      if (val != null && val.isNotEmpty) return val;
    }
    return '';
  }

  List<String> _readOptions(Map<String, dynamic> map) {
    final raw = map['options'];
    if (raw is! List) return const <String>[];
    final out = <String>[];
    for (final item in raw) {
      if (item is Map) {
        final label = _readString(Map<String, dynamic>.from(item), const [
          'label',
          'text',
          'title',
          'value',
        ]);
        if (label.isNotEmpty) out.add(label);
      } else {
        final s = item?.toString().trim() ?? '';
        if (s.isNotEmpty) out.add(s);
      }
    }
    return out;
  }

  String _formatAnswer(Map<String, dynamic> map) {
    final values = map['values'] ?? map['selected'];
    if (values is List) {
      return values
          .map((e) => e.toString())
          .where((s) => s.isNotEmpty)
          .join(', ');
    }
    return _readString(map, const ['answer', 'value', 'text', 'selected']);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final answerTexts = answers
        .map(_formatAnswer)
        .where((s) => s.isNotEmpty)
        .toList();
    final hasQuestions = questions.isNotEmpty;
    final bodyFallback = fallbackText.trim().isNotEmpty
        ? fallbackText.trim()
        : fallbackArgs.trim();

    return Container(
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(
          color: resolved ? colors.border : colors.tintBorder(colors.warning),
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            color: resolved
                ? colors.bandFooter
                : colors.tintFill(colors.warning),
            child: Row(
              children: [
                Icon(
                  Icons.help_outline,
                  size: 14,
                  color: resolved ? colors.mutedForeground : colors.warningText,
                ),
                const SizedBox(width: 6),
                Text(
                  questions.length > 1 ? 'Questions' : 'Question',
                  style: TextStyle(
                    fontSize: 13.5,
                    fontWeight: FontWeight.w600,
                    color: colors.foreground,
                  ),
                ),
                const Spacer(),
                StatusBadge(
                  label: resolved ? 'Resolved' : 'Pending',
                  tone: resolved ? AppTone.success : AppTone.warning,
                ),
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.all(12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (hasQuestions)
                  for (var i = 0; i < questions.length; i++) ...[
                    if (i > 0) const SizedBox(height: 10),
                    Builder(
                      builder: (context) {
                        final q = questions[i];
                        final header = _readString(q, const [
                          'header',
                          'title',
                          'label',
                        ]);
                        final prompt = _readString(q, const [
                          'question',
                          'prompt',
                          'text',
                          'message',
                        ]);
                        final options = _readOptions(q);
                        return Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            if (header.isNotEmpty)
                              Text(
                                header,
                                style: AppTypography.sectionLabelStyle(
                                  colors.mutedForeground,
                                ),
                              ),
                            if (prompt.isNotEmpty) ...[
                              if (header.isNotEmpty) const SizedBox(height: 3),
                              Text(
                                prompt,
                                style: TextStyle(
                                  fontSize: 13.5,
                                  height: 1.45,
                                  color: colors.foreground,
                                ),
                              ),
                            ],
                            if (options.isNotEmpty) ...[
                              const SizedBox(height: 6),
                              Wrap(
                                spacing: 6,
                                runSpacing: 6,
                                children: [
                                  for (final opt in options)
                                    Container(
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 8,
                                        vertical: 3,
                                      ),
                                      decoration: BoxDecoration(
                                        color: answerTexts.contains(opt)
                                            ? colors.tintFill(colors.success)
                                            : colors.secondary,
                                        borderRadius: AppRadii.radiusSm,
                                        border: Border.all(
                                          color: answerTexts.contains(opt)
                                              ? colors.tintBorder(
                                                  colors.success,
                                                )
                                              : colors.border,
                                        ),
                                      ),
                                      child: Text(
                                        opt,
                                        style: TextStyle(
                                          fontSize: 13.5,
                                          fontWeight: answerTexts.contains(opt)
                                              ? FontWeight.w600
                                              : FontWeight.w400,
                                          color: answerTexts.contains(opt)
                                              ? colors.successText
                                              : colors.foreground,
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            ],
                          ],
                        );
                      },
                    ),
                  ]
                else if (bodyFallback.isNotEmpty)
                  Text(
                    bodyFallback,
                    style: TextStyle(
                      fontSize: 13.5,
                      height: 1.45,
                      color: colors.foreground,
                    ),
                  )
                else
                  Text(
                    'Awaiting response.',
                    style: TextStyle(
                      fontSize: 13.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                if (answerTexts.isNotEmpty) ...[
                  const SizedBox(height: 10),
                  const AppDivider(),
                  const SizedBox(height: 8),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        'Answer: ',
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                          color: colors.mutedForeground,
                        ),
                      ),
                      Expanded(
                        child: Text(
                          answerTexts.join(' · '),
                          style: TextStyle(
                            fontSize: 13.5,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                    ],
                  ),
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class SubagentCard extends StatefulWidget {
  const SubagentCard({
    super.key,
    required this.agent,
    this.name,
    this.status,
    this.model,
    this.stepsUsed,
    this.maxSteps,
    this.activeTool,
    this.report,
    this.childSessionId,
    this.args = '',
    this.output,
    this.initiallyExpanded = false,
  });

  final String agent;
  final String? name;
  final String? status;
  final String? model;
  final int? stepsUsed;
  final int? maxSteps;
  final String? activeTool;
  final String? report;
  final String? childSessionId;
  final String args;
  final String? output;
  final bool initiallyExpanded;

  @override
  State<SubagentCard> createState() => _SubagentCardState();
}

class _SubagentCardState extends State<SubagentCard> {
  static const int _textCap = 6000;
  static const int _argsCap = 4000;

  late bool _expanded = widget.initiallyExpanded;
  bool _showAllReport = false;
  bool _showAllOutput = false;
  bool _showAllArgs = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final toolStatus = classifyToolStatus(widget.status);
    final isRunning = toolStatus == ToolRunStatus.running;
    final isError = toolStatus == ToolRunStatus.failed;
    final isDone = toolStatus == ToolRunStatus.passed;
    final tone = isError
        ? AppTone.destructive
        : isRunning
        ? AppTone.info
        : isDone
        ? AppTone.success
        : AppTone.neutral;

    final title = widget.agent.trim().isNotEmpty
        ? widget.agent.trim()
        : (widget.name?.trim().isNotEmpty == true
              ? widget.name!.trim()
              : 'subagent');
    final subtitle =
        (widget.name != null &&
            widget.name!.trim().isNotEmpty &&
            widget.name!.trim() != title)
        ? widget.name!.trim()
        : '';
    final stepsLabel = widget.stepsUsed != null
        ? (widget.maxSteps != null && widget.maxSteps! > 0
              ? '${widget.stepsUsed}/${widget.maxSteps} steps'
              : '${widget.stepsUsed} steps')
        : null;
    final reportText = widget.report?.trim() ?? '';
    final outputText = widget.output?.trim() ?? '';
    final argsText = widget.args.trim();
    final childId = widget.childSessionId?.trim() ?? '';
    final hasDetails =
        reportText.isNotEmpty || outputText.isNotEmpty || argsText.isNotEmpty;

    final reportTruncated = !_showAllReport && reportText.length > _textCap;
    final shownReport = reportTruncated
        ? '${reportText.substring(0, _textCap)}\n…'
        : reportText;

    final outputTruncated = !_showAllOutput && outputText.length > _textCap;
    final shownOutput = outputTruncated
        ? '${outputText.substring(0, _textCap)}\n…'
        : outputText;

    final argsTruncated = !_showAllArgs && argsText.length > _argsCap;
    final shownArgs = argsTruncated
        ? '${argsText.substring(0, _argsCap)}\n…'
        : argsText;

    return Container(
      decoration: BoxDecoration(
        color: isError ? colors.tintFill(colors.destructive) : colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(
          color: isError
              ? colors.tintBorder(colors.destructive)
              : colors.border,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: TapSurface(
              borderRadius: BorderRadius.zero,
              onTap: hasDetails
                  ? () => setState(() => _expanded = !_expanded)
                  : null,
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 10,
                  vertical: 8,
                ),
                child: Row(
                  children: [
                    hasDetails
                        ? ChevronIcon.disclosure(
                            expanded: _expanded,
                            size: 15,
                            color: colors.mutedForeground,
                          )
                        : Icon(
                            Icons.circle_outlined,
                            size: 10,
                            color: colors.mutedForeground,
                          ),
                    const SizedBox(width: 6),
                    Icon(
                      Icons.account_tree_outlined,
                      size: 14,
                      color: isError
                          ? colors.destructiveText
                          : colors.mutedForeground,
                    ),
                    const SizedBox(width: 6),
                    Flexible(
                      flex: 0,
                      child: Text(
                        title,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          13.5,
                          color: colors.foreground,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                    if (subtitle.isNotEmpty) ...[
                      const SizedBox(width: 6),
                      Flexible(
                        child: Text(
                          subtitle,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ] else
                      const Spacer(),
                    if (widget.model != null && widget.model!.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      Text(
                        widget.model!,
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                    if (stepsLabel != null) ...[
                      const SizedBox(width: 8),
                      Text(
                        stepsLabel,
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                    if (widget.status != null && widget.status!.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      StatusBadge(
                        label: widget.status!,
                        tone: tone,
                        pulse: isRunning,
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
          if ((widget.activeTool != null && widget.activeTool!.isNotEmpty) ||
              childId.isNotEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(32, 0, 10, 8),
              child: Wrap(
                spacing: 8,
                runSpacing: 4,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  if (widget.activeTool != null &&
                      widget.activeTool!.isNotEmpty)
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        PulsingDot(
                          color: colors.info,
                          size: 5.5,
                          pulse: isRunning,
                        ),
                        const SizedBox(width: 6),
                        Text(
                          widget.activeTool!,
                          style: AppTypography.monoStyle(
                            12.5,
                            color: colors.infoText,
                          ),
                        ),
                      ],
                    ),
                  if (childId.isNotEmpty)
                    Container(
                      padding: const EdgeInsets.only(left: 7, right: 2),
                      decoration: BoxDecoration(
                        color: colors.secondary,
                        borderRadius: AppRadii.radiusSm,
                        border: Border.all(color: colors.border),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Text(
                            childId.length > 12
                                ? 'session ${childId.substring(0, 12)}'
                                : 'session $childId',
                            style: AppTypography.monoStyle(
                              12.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                          CopyButton(
                            text: childId,
                            tooltip: 'Copy child session ID',
                            iconSize: 12,
                          ),
                        ],
                      ),
                    ),
                ],
              ),
            ),
          if (_expanded && hasDetails)
            Container(
              padding: const EdgeInsets.all(12),
              color: colors.muted.withValues(alpha: 0.45),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (reportText.isNotEmpty) ...[
                    SelectionContainer.disabled(
                      child: Row(
                        children: [
                          Text(
                            'REPORT',
                            style: AppTypography.sectionLabelStyle(
                              colors.mutedForeground,
                            ),
                          ),
                          const Spacer(),
                          CopyButton(
                            text: reportText,
                            tooltip: 'Copy report',
                            iconSize: 12,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 4),
                    Text(
                      shownReport,
                      style: TextStyle(
                        fontSize: 13.5,
                        height: 1.48,
                        color: colors.foreground,
                      ),
                    ),
                    if (reportText.length > _textCap)
                      Align(
                        alignment: Alignment.centerLeft,
                        child: TextButton(
                          style: AppButtonStyles.compactText(context),
                          onPressed: () =>
                              setState(() => _showAllReport = !_showAllReport),
                          child: Text(
                            reportTruncated
                                ? 'Show all (${reportText.length} chars)'
                                : 'Show less',
                          ),
                        ),
                      ),
                  ],
                  if (argsText.isNotEmpty) ...[
                    if (reportText.isNotEmpty) const SizedBox(height: 8),
                    Text(
                      'INPUT',
                      style: AppTypography.sectionLabelStyle(
                        colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 4),
                    Text(
                      shownArgs,
                      style: AppTypography.monoStyle(
                        13.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                    if (argsText.length > _argsCap)
                      Align(
                        alignment: Alignment.centerLeft,
                        child: TextButton(
                          style: AppButtonStyles.compactText(context),
                          onPressed: () =>
                              setState(() => _showAllArgs = !_showAllArgs),
                          child: Text(
                            argsTruncated
                                ? 'Show all (${argsText.length} chars)'
                                : 'Show less',
                          ),
                        ),
                      ),
                  ],
                  if (outputText.isNotEmpty) ...[
                    if (reportText.isNotEmpty || argsText.isNotEmpty)
                      const SizedBox(height: 8),
                    SelectionContainer.disabled(
                      child: Row(
                        children: [
                          Text(
                            'OUTPUT',
                            style: AppTypography.sectionLabelStyle(
                              colors.mutedForeground,
                            ),
                          ),
                          const Spacer(),
                          CopyButton(
                            text: outputText,
                            tooltip: 'Copy output',
                            iconSize: 12,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 4),
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxHeight: 240),
                      child: SingleChildScrollView(
                        child: Text(
                          shownOutput,
                          style: AppTypography.monoStyle(
                            13.5,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                    ),
                    if (outputText.length > _textCap)
                      Align(
                        alignment: Alignment.centerLeft,
                        child: TextButton(
                          style: AppButtonStyles.compactText(context),
                          onPressed: () =>
                              setState(() => _showAllOutput = !_showAllOutput),
                          child: Text(
                            outputTruncated
                                ? 'Show all (${outputText.length} chars)'
                                : 'Show less',
                          ),
                        ),
                      ),
                  ],
                ],
              ),
            ),
        ],
      ),
    );
  }
}
