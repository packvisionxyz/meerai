import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../bridge/rust_bridge.dart';
import '../../theme/app_theme.dart';
import 'confirm_dialog.dart';
import 'copy_button.dart';
import 'file_language_icon.dart';
import 'horizontal_scroll_box.dart';
import 'app_selection_area.dart';

typedef FileLinkCallback = void Function(String path, int? line);

const TextHeightBehavior _tightPillHeightBehavior = TextHeightBehavior(
  applyHeightToFirstAscent: false,
  applyHeightToLastDescent: false,
);

final RegExp _fileRefPattern = RegExp(
  r'(?<![\w:/])([A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)+\.[A-Za-z0-9]{1,10})(?::(\d+)(?:-(\d+))?)?',
);

final RegExp _proseBareFileWithLinePattern = RegExp(
  r'(?<![\w:/\.])([A-Za-z0-9_.\-]+\.[A-Za-z0-9]{1,10}):(\d+)(?:-(\d+))?(?![\w/])',
);

final RegExp _exactFileRefPattern = RegExp(
  r'^(@?)(\./|/)?([A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)*/?)(?::(\d+)(?:-(\d+))?)?$',
);

final RegExp _urlLineFragmentPattern = RegExp(r'^L?(\d+)(?:-L?\d+)?$');
final RegExp _urlLineSuffixPattern = RegExp(r':(\d+)(?:-\d+)?$');

final RegExp _symbolTypePattern = RegExp(
  r'^(?:[A-Z][a-zA-Z0-9]*)+(?:\s*<[^>]+>)?$',
);

final RegExp _symbolFnPattern = RegExp(
  r'^(?:[A-Za-z_][A-Za-z0-9_]*::)+[A-Za-z_][A-Za-z0-9_]*(?:\([^)]*\))?$'
  r'|^(?:_?[a-z][a-zA-Z0-9]*_[a-zA-Z0-9_]+|_[a-zA-Z][a-zA-Z0-9_]*|[a-z][a-z0-9]*[A-Z][a-zA-Z0-9]*)(?:\([^)]*\))?$'
  r'|^[A-Za-z_][A-Za-z0-9_]*\([^)]*\)$',
);

final RegExp _symbolConstOrFlagPattern = RegExp(
  r'^(?:[A-Z][A-Z0-9]*_[A-Z0-9_]+|--?[a-zA-Z][a-zA-Z0-9_\-]*)$',
);

({String path, int? line, String? lineSuffix, bool isDirectory})?
_parseExactFileRef(String raw) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty || trimmed.contains(' ') || trimmed.contains('://')) {
    return null;
  }
  final match = _exactFileRefPattern.firstMatch(trimmed);
  if (match == null) return null;
  final prefix = match.group(2) ?? '';
  final body = match.group(3) ?? '';
  final startStr = match.group(4);
  final endStr = match.group(5);
  final path = prefix == '/' ? '/$body' : '$prefix$body';
  if (body.endsWith('/')) {
    if (startStr != null) return null;
    final dirBody = body.substring(0, body.length - 1);
    if (dirBody.isEmpty) return null;
    return (path: path, line: null, lineSuffix: null, isDirectory: true);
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
  final lineSuffix = startStr != null
      ? (endStr != null ? ':$startStr-$endStr' : ':$startStr')
      : null;
  return (path: path, line: line, lineSuffix: lineSuffix, isDirectory: false);
}

({String path, int? line})? _parseLocalFileUrl(String url) {
  final trimmed = url.trim();
  if (trimmed.isEmpty ||
      trimmed.startsWith('#') ||
      trimmed.contains('\x00') ||
      trimmed.contains(RegExp(r'\s'))) {
    return null;
  }
  final uri = Uri.tryParse(trimmed);
  if (uri == null) return null;
  if (uri.hasScheme) {
    if (uri.scheme.toLowerCase() != 'file') return null;
    int? line;
    if (uri.fragment.isNotEmpty) {
      final fragMatch = _urlLineFragmentPattern.firstMatch(uri.fragment);
      if (fragMatch != null) {
        line = int.tryParse(fragMatch.group(1)!);
      }
    }
    String filePath;
    try {
      filePath = uri.toFilePath();
    } catch (_) {
      filePath = Uri.decodeFull(uri.path);
    }
    final colonMatch = _urlLineSuffixPattern.firstMatch(filePath);
    if (colonMatch != null) {
      line ??= int.tryParse(colonMatch.group(1)!);
      filePath = filePath.substring(0, colonMatch.start);
    }
    if (filePath.isEmpty) return null;
    return (path: filePath, line: line);
  }
  var rel = trimmed.startsWith('@') ? trimmed.substring(1) : trimmed;
  if (rel.isEmpty || rel.contains('://')) return null;
  int? line;
  final hashIdx = rel.indexOf('#');
  if (hashIdx >= 0) {
    final frag = rel.substring(hashIdx + 1);
    rel = rel.substring(0, hashIdx);
    final fragMatch = _urlLineFragmentPattern.firstMatch(frag);
    if (fragMatch != null) {
      line = int.tryParse(fragMatch.group(1)!);
    }
  }
  final colonMatch = _urlLineSuffixPattern.firstMatch(rel);
  if (colonMatch != null) {
    line ??= int.tryParse(colonMatch.group(1)!);
    rel = rel.substring(0, colonMatch.start);
  }
  try {
    rel = Uri.decodeFull(rel);
  } catch (_) {}
  if (rel.isEmpty || rel.contains('\x00')) return null;
  return (path: rel, line: line);
}

String? _classifyInlineSymbol(String raw) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty || trimmed.contains('\n') || trimmed.length > 64) {
    return null;
  }
  if (_symbolConstOrFlagPattern.hasMatch(trimmed)) {
    return 'number';
  }
  if (_symbolFnPattern.hasMatch(trimmed)) {
    return 'function';
  }
  if (_symbolTypePattern.hasMatch(trimmed)) {
    return 'type';
  }
  return null;
}

class MarkdownView extends StatefulWidget {
  const MarkdownView({
    super.key,
    required this.source,
    this.bridge,
    this.textStyle,
    this.onFileLinkTap,
    this.onSelectionChanged,
    this.onCommentSelection,
  });

  final String source;
  final MeeraiRustBridge? bridge;
  final TextStyle? textStyle;
  final FileLinkCallback? onFileLinkTap;
  final ValueChanged<String>? onSelectionChanged;
  final ValueChanged<String>? onCommentSelection;

  @override
  State<MarkdownView> createState() => _MarkdownViewState();
}

class _MarkdownViewState extends State<MarkdownView> {
  final List<TapGestureRecognizer> _recognizers = [];
  Map<String, dynamic> _cachedTree = const <String, dynamic>{};
  String? _cachedTreeSource;
  MeeraiRustBridge? _cachedTreeBridge;
  Widget? _cachedBody;
  Object? _cachedBodyKey;
  String _selectedPlainText = '';
  int _selectionRevision = 0;

  @override
  void initState() {
    super.initState();
    _syncTree();
  }

  @override
  void didUpdateWidget(covariant MarkdownView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.source != oldWidget.source || widget.bridge != oldWidget.bridge) {
      if (widget.source != oldWidget.source) {
        _selectionRevision++;
      }
      _syncTree();
      _cachedBody = null;
      _cachedBodyKey = null;
    } else if (widget.textStyle != oldWidget.textStyle ||
        widget.onFileLinkTap != oldWidget.onFileLinkTap) {
      _cachedBody = null;
      _cachedBodyKey = null;
    }
  }

  void _syncTree() {
    final activeBridge = widget.bridge ?? MeeraiRustBridge.instance;
    if (_cachedTreeSource == widget.source &&
        _cachedTreeBridge == activeBridge) {
      return;
    }
    _cachedTreeSource = widget.source;
    _cachedTreeBridge = activeBridge;
    if (widget.source.trim().isEmpty) {
      _cachedTree = const <String, dynamic>{};
      return;
    }
    _cachedTree = activeBridge.renderMarkdownTree(widget.source);
  }

  @override
  void dispose() {
    _disposeRecognizers();
    super.dispose();
  }

  void _disposeRecognizers() {
    for (final r in _recognizers) {
      r.dispose();
    }
    _recognizers.clear();
  }

  bool _isAllowedScheme(Uri? uri) {
    if (uri == null) return false;
    final scheme = uri.scheme.toLowerCase();
    return scheme == 'http' || scheme == 'https' || scheme == 'mailto';
  }

  TapGestureRecognizer _linkRecognizer(String url) {
    final recognizer = TapGestureRecognizer()
      ..onTap = () {
        unawaited(_confirmAndOpenExternalLink(url));
      };
    _recognizers.add(recognizer);
    return recognizer;
  }

  Future<void> _confirmAndOpenExternalLink(String url) async {
    final uri = Uri.tryParse(url);
    if (!_isAllowedScheme(uri) || !mounted) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Open external link?',
      message: url,
      confirmLabel: 'Open link',
      destructive: false,
      icon: Icons.open_in_new,
    );
    if (confirmed && mounted) {
      await launchUrl(uri!, mode: LaunchMode.externalApplication);
    }
  }

  InlineSpan _inlineCodeSpan(
    BuildContext context,
    String text,
    double codeSize,
  ) {
    final colors = AppColors.of(context);
    final dark = colors.brightness == Brightness.dark;
    final symbolKind = _classifyInlineSymbol(text);
    final Color bg;
    final Color fg;
    final Color borderColor;
    if (symbolKind != null) {
      final accent = AppSyntaxColors.forKind(symbolKind, dark: dark);
      bg = accent.withValues(alpha: dark ? 0.13 : 0.09);
      fg = accent;
      borderColor = accent.withValues(alpha: dark ? 0.24 : 0.20);
    } else {
      bg = colors.inlineCodeBackground;
      fg = colors.foregroundStrong;
      borderColor = colors.border;
    }
    if (text.contains('\n') || text.length > 36) {
      return TextSpan(
        text: text,
        style: AppTypography.monoStyle(
          codeSize,
          color: fg,
        ).copyWith(backgroundColor: bg),
      );
    }
    return WidgetSpan(
      alignment: PlaceholderAlignment.baseline,
      baseline: TextBaseline.alphabetic,
      child: Container(
        margin: const EdgeInsets.symmetric(horizontal: 1.5),
        padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1.5),
        decoration: BoxDecoration(
          color: bg,
          borderRadius: AppRadii.radiusSm,
          border: Border.all(color: borderColor, width: 0.75),
        ),
        child: Text(
          text,
          textHeightBehavior: _tightPillHeightBehavior,
          style: AppTypography.monoStyle(
            codeSize,
            color: fg,
            height: 1.15,
            fontWeight: symbolKind != null ? FontWeight.w500 : FontWeight.w400,
          ),
        ),
      ),
    );
  }

  TapGestureRecognizer _fileLinkRecognizer(String path, int? line) {
    final recognizer = TapGestureRecognizer()
      ..onTap = () {
        widget.onFileLinkTap?.call(path, line);
      };
    _recognizers.add(recognizer);
    return recognizer;
  }

  WidgetSpan _fileLinkPillSpan(
    BuildContext context, {
    required String path,
    required int? line,
    String? lineSuffix,
    required double codeSize,
    bool isDirectory = false,
    FileLinkCallback? onTap,
  }) {
    final colors = AppColors.of(context);
    final trimmedPath = isDirectory && path.endsWith('/')
        ? path.substring(0, path.length - 1)
        : path;
    final slash = trimmedPath.lastIndexOf('/');
    final baseName = slash >= 0 ? trimmedPath.substring(slash + 1) : trimmedPath;
    final displayBase = isDirectory ? '$baseName/' : baseName;
    final suffix = lineSuffix ?? (line != null ? ':$line' : '');
    final fullPath = '$path$suffix';
    final accent = isDirectory
        ? colors.infoText
        : fileLanguageAccentColor(path, colors);
    final isInteractive = onTap != null;
    final pillBg = colors.tintFill(accent);
    final pillBorder = colors.tintBorder(accent);
    final radius = AppRadii.radiusSm;

    final pillContent = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 5.5, vertical: 1.5),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          SelectionContainer.disabled(
            child: IgnoreBaseline(
              child: isDirectory
                  ? Icon(
                      Icons.folder_outlined,
                      size: codeSize.clamp(11.0, 12.5),
                      color: accent,
                    )
                  : FileLanguageIcon(
                      path: path,
                      size: codeSize.clamp(11.0, 12.5),
                    ),
            ),
          ),
          const SizedBox(width: 4.5),
          Flexible(
            child: Text.rich(
              TextSpan(
                children: [
                  TextSpan(
                    text: displayBase,
                    style: AppTypography.monoStyle(
                      codeSize,
                      color: accent,
                      height: 1.15,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  if (suffix.isNotEmpty)
                    TextSpan(
                      text: suffix,
                      style: AppTypography.monoStyle(
                        codeSize,
                        color: accent.withValues(alpha: 0.78),
                        height: 1.15,
                        fontWeight: FontWeight.w400,
                      ),
                    ),
                ],
              ),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              textHeightBehavior: _tightPillHeightBehavior,
            ),
          ),
        ],
      ),
    );

    return WidgetSpan(
      alignment: PlaceholderAlignment.baseline,
      baseline: TextBaseline.alphabetic,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 1.5),
        child: Tooltip(
          message: isInteractive
              ? (isDirectory
                    ? '$fullPath — Open folder in side pane'
                    : '$fullPath — Open in side pane')
              : fullPath,
          child: MouseRegion(
            cursor: isInteractive
                ? SystemMouseCursors.click
                : SystemMouseCursors.basic,
            child: Material(
              color: pillBg,
              shape: RoundedRectangleBorder(
                borderRadius: radius,
                side: BorderSide(color: pillBorder, width: 0.8),
              ),
              clipBehavior: Clip.antiAlias,
              child: isInteractive
                  ? InkWell(
                      borderRadius: radius,
                      hoverColor: accent.withValues(alpha: 0.16),
                      onTap: () => onTap(path, line),
                      child: pillContent,
                    )
                  : pillContent,
            ),
          ),
        ),
      ),
    );
  }

  List<InlineSpan> _textWithFileLinks(
    BuildContext context,
    String text,
    TextStyle? baseStyle, {
    required bool isInlineCode,
  }) {
    final codeSize = ((baseStyle?.fontSize ?? 13.5) - 1.5).clamp(11.0, 12.5);
    final onFileLinkTap = widget.onFileLinkTap;
    if (text.isEmpty) {
      return isInlineCode
          ? [_inlineCodeSpan(context, text, codeSize)]
          : [TextSpan(text: text)];
    }

    if (isInlineCode) {
      final exact = _parseExactFileRef(text);
      if (exact != null) {
        return [
          _fileLinkPillSpan(
            context,
            path: exact.path,
            line: exact.line,
            lineSuffix: exact.lineSuffix,
            codeSize: codeSize,
            isDirectory: exact.isDirectory,
            onTap: onFileLinkTap,
          ),
        ];
      }
      return [_inlineCodeSpan(context, text, codeSize)];
    }

    final combined = <({int start, int end, String path, int? line, String? suffix})>[];
    for (final match in _fileRefPattern.allMatches(text)) {
      final raw = match.group(0) ?? '';
      final before = match.start >= 7
          ? text.substring(match.start - 7, match.start)
          : '';
      final beforeS = match.start >= 8
          ? text.substring(match.start - 8, match.start)
          : '';
      if (before.endsWith('http://') || beforeS.endsWith('https://')) {
        continue;
      }
      final path = match.group(1) ?? raw;
      final startStr = match.group(2);
      final endStr = match.group(3);
      final line = startStr != null ? int.tryParse(startStr) : null;
      final suffix = startStr != null
          ? (endStr != null ? ':$startStr-$endStr' : ':$startStr')
          : null;
      combined.add((
        start: match.start,
        end: match.end,
        path: path,
        line: line,
        suffix: suffix,
      ));
    }
    for (final match in _proseBareFileWithLinePattern.allMatches(text)) {
      if (combined.any((c) => match.start < c.end && match.end > c.start)) {
        continue;
      }
      final path = match.group(1) ?? '';
      final dot = path.lastIndexOf('.');
      final ext = dot >= 0 ? path.substring(dot + 1) : '';
      if (!isKnownFileExtension(ext) && !isKnownBareFileName(path)) {
        continue;
      }
      final startStr = match.group(2);
      final endStr = match.group(3);
      final line = startStr != null ? int.tryParse(startStr) : null;
      final suffix = startStr != null
          ? (endStr != null ? ':$startStr-$endStr' : ':$startStr')
          : null;
      combined.add((
        start: match.start,
        end: match.end,
        path: path,
        line: line,
        suffix: suffix,
      ));
    }

    if (combined.isEmpty) {
      return [TextSpan(text: text)];
    }

    combined.sort((a, b) => a.start.compareTo(b.start));
    final spans = <InlineSpan>[];
    var cursor = 0;
    for (final match in combined) {
      if (match.start < cursor) continue;
      if (match.start > cursor) {
        spans.add(TextSpan(text: text.substring(cursor, match.start)));
      }
      spans.add(
        _fileLinkPillSpan(
          context,
          path: match.path,
          line: match.line,
          lineSuffix: match.suffix,
          codeSize: codeSize,
          onTap: onFileLinkTap,
        ),
      );
      cursor = match.end;
    }
    if (cursor < text.length) {
      spans.add(TextSpan(text: text.substring(cursor)));
    }
    return spans;
  }

  Widget _wrapStandaloneSelection(BuildContext context, Widget child) {
    final trackSelection =
        widget.onSelectionChanged != null || widget.onCommentSelection != null;
    if (!trackSelection) {
      return AppSelectionArea(
        selectionKey: ValueKey<int>(_selectionRevision),
        child: child,
      );
    }
    return AppSelectionArea(
      selectionKey: ValueKey<int>(_selectionRevision),
      onSelectionChanged: (content) {
        final text = content?.plainText.trim() ?? '';
        _selectedPlainText = text;
        widget.onSelectionChanged?.call(text);
      },
      contextMenuBuilder: widget.onCommentSelection == null
          ? null
          : (ctx, selectableRegionState) {
              final items = List<ContextMenuButtonItem>.of(
                selectableRegionState.contextMenuButtonItems,
              );
              final quote = _selectedPlainText;
              if (quote.isNotEmpty) {
                items.insert(
                  0,
                  ContextMenuButtonItem(
                    label: 'Comment on selection',
                    onPressed: () {
                      selectableRegionState.hideToolbar();
                      widget.onCommentSelection?.call(quote);
                    },
                  ),
                );
              }
              return AdaptiveTextSelectionToolbar.buttonItems(
                anchors: selectableRegionState.contextMenuAnchors,
                buttonItems: items,
              );
            },
      child: child,
    );
  }

  @override
  Widget build(BuildContext context) {
    if (widget.source.trim().isEmpty) return const SizedBox.shrink();
    final colors = AppColors.of(context);
    final baseStyle =
        widget.textStyle ?? AppTypography.proseStyle(colors.foreground);
    final baseFontSize = baseStyle.fontSize ?? 13.5;
    final bridgeAvailable =
        (widget.bridge ?? MeeraiRustBridge.instance).isNativeLoaded;
    final cacheKey = (
      widget.source,
      colors.brightness,
      baseFontSize,
      bridgeAvailable,
      widget.textStyle,
      widget.onFileLinkTap != null,
    );

    if (_cachedBody == null || _cachedBodyKey != cacheKey) {
      _disposeRecognizers();
      _cachedBodyKey = cacheKey;
      final rawBlocks = _cachedTree['blocks'];
      if (rawBlocks is! List || rawBlocks.isEmpty) {
        _cachedBody = Text(widget.source, style: widget.textStyle);
      } else {
        final blocks = <Widget>[];
        for (final raw in rawBlocks) {
          if (raw is! Map) continue;
          final map = Map<String, dynamic>.from(raw);
          final built = _renderBlock(context, map);
          if (built != null) {
            blocks.add(built);
          }
        }
        if (blocks.isEmpty) {
          _cachedBody = Text(widget.source, style: widget.textStyle);
        } else {
          _cachedBody = Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (var i = 0; i < blocks.length; i++) ...[
                if (i > 0) const SizedBox(height: 11),
                blocks[i],
              ],
            ],
          );
        }
      }
    }

    return _wrapStandaloneSelection(context, _cachedBody!);
  }

  Widget? _renderBlock(
    BuildContext context,
    Map<String, dynamic> block, {
    TextStyle? baseStyleOverride,
  }) {
    final colors = AppColors.of(context);
    final baseStyle =
        baseStyleOverride ??
        widget.textStyle ??
        AppTypography.proseStyle(colors.foreground);
    final baseSize = baseStyle.fontSize ?? 13.5;
    final type = block['type']?.toString() ?? block['kind']?.toString() ?? '';
    final rawData = block['data'];
    final data = rawData is Map ? Map<String, dynamic>.from(rawData) : block;

    switch (type) {
      case 'paragraph':
        final inlines = data['inlines'];
        if (inlines is List) {
          return Text.rich(
            TextSpan(
              style: baseStyle,
              children: _renderInlines(context, inlines, baseStyle),
            ),
          );
        }
        final fallback = data['text']?.toString() ?? '';
        return Text(fallback, style: baseStyle);

      case 'heading':
        final level = (data['level'] as num?)?.toInt() ?? 1;
        final fontSize = switch (level) {
          1 => baseSize + 4.5,
          2 => baseSize + 2.0,
          3 => baseSize + 0.5,
          _ => baseSize,
        };
        final height = switch (level) {
          1 => 1.28,
          2 => 1.32,
          3 => 1.38,
          _ => 1.44,
        };
        final letterSpacing = switch (level) {
          1 => -0.4,
          2 => -0.28,
          3 => -0.15,
          _ => -0.1,
        };
        final headingStyle = baseStyle.copyWith(
          fontSize: fontSize,
          fontWeight: FontWeight.w600,
          height: height,
          letterSpacing: letterSpacing,
          color: colors.foregroundStrong,
        );
        final inlines = data['inlines'];
        final content = Text.rich(
          TextSpan(
            style: headingStyle,
            children: inlines is List
                ? _renderInlines(context, inlines, headingStyle)
                : [TextSpan(text: data['text']?.toString() ?? '')],
          ),
        );
        if (level <= 2) {
          return Container(
            width: double.infinity,
            margin: EdgeInsets.only(top: level == 1 ? 10 : 12),
            padding: EdgeInsets.only(bottom: level == 1 ? 6 : 5),
            decoration: BoxDecoration(
              border: Border(
                bottom: BorderSide(color: colors.hairline),
              ),
            ),
            child: content,
          );
        }
        return Padding(
          padding: const EdgeInsets.only(top: 6),
          child: content,
        );

      case 'codeBlock':
        final lang = data['lang']?.toString() ?? '';
        final code = data['code']?.toString() ?? '';
        final tokens = data['tokens'];
        return _CodeBlockView(
          lang: lang,
          code: code,
          tokens: tokens,
          fontSize: baseSize - 1.0,
        );

      case 'blockQuote':
        final inner = _renderBlockList(
          context,
          data['blocks'],
          baseStyle: baseStyle.copyWith(color: colors.secondaryForeground),
        );
        return Container(
          padding: const EdgeInsets.only(left: AppSpacing.md),
          decoration: BoxDecoration(
            border: Border(
              left: BorderSide(
                color: colors.border,
                width: 3,
              ),
            ),
          ),
          child: inner,
        );

      case 'alert':
        final kind = data['kind']?.toString() ?? 'note';
        final title = data['title']?.toString() ?? kind.toUpperCase();
        final tone = switch (kind) {
          'warning' => AppTone.warning,
          'caution' => AppTone.destructive,
          'tip' => AppTone.success,
          'important' => AppTone.primary,
          _ => AppTone.info,
        };
        final (accent, _) = colors.toneColors(tone);
        final titleColor = colors.toneTextColor(tone);
        return Container(
          width: double.infinity,
          padding: const EdgeInsets.all(AppSpacing.md),
          decoration: BoxDecoration(
            color: colors.tintFill(accent),
            border: Border(left: BorderSide(color: accent, width: 3)),
            borderRadius: AppRadii.radiusMd,
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                title,
                style: baseStyle.copyWith(
                  fontSize: baseSize,
                  fontWeight: FontWeight.w600,
                  color: titleColor,
                ),
              ),
              const SizedBox(height: 4),
              _renderBlockList(context, data['blocks']),
            ],
          ),
        );

      case 'list':
        final ordered = data['ordered'] == true;
        final start = (data['start'] as num?)?.toInt() ?? 1;
        final items = data['items'];
        if (items is! List) return const SizedBox.shrink();
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            for (var i = 0; i < items.length; i++)
              if (items[i] is Map)
                _renderListItem(
                  context,
                  Map<String, dynamic>.from(items[i] as Map),
                  ordered: ordered,
                  number: start + i,
                  baseStyle: baseStyle,
                ),
          ],
        );

      case 'table':
        return _renderTable(context, data, baseStyle);

      case 'thematicBreak':
        return Divider(color: colors.hairline, height: 14);

      case 'footnoteDefinition':
        final label = data['label']?.toString() ?? '';
        return Container(
          padding: const EdgeInsets.only(left: AppSpacing.md),
          decoration: BoxDecoration(
            border: Border(
              left: BorderSide(color: colors.border, width: 2),
            ),
          ),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                '[$label] ',
                style: AppTypography.monoStyle(
                  (baseSize - 1.5).clamp(11.0, 12.5),
                  color: colors.mutedForeground,
                  fontWeight: FontWeight.w600,
                ),
              ),
              Expanded(child: _renderBlockList(context, data['blocks'])),
            ],
          ),
        );

      case 'image':
        return _buildImagePlaceholder(context, data, baseStyle);

      case 'mathBlock':
      case 'htmlBlock':
      case 'frontMatter':
        return Container(
          width: double.infinity,
          decoration: BoxDecoration(
            color: colors.card,
            borderRadius: AppRadii.radiusMd,
          ),
          clipBehavior: Clip.antiAlias,
          child: HorizontalScrollBox(
            scrollViewKey: const Key('markdown-preformatted-scroll'),
            padding: const EdgeInsets.all(AppSpacing.md),
            minWidthToParent: true,
            child: Text(
              data['text']?.toString() ?? '',
              softWrap: false,
              style: AppTypography.monoStyle(
                baseSize - 1.0,
                color: colors.foreground,
              ),
            ),
          ),
        );

      default:
        return null;
    }
  }

  Widget _renderBlockList(
    BuildContext context,
    Object? rawBlocks, {
    TextStyle? baseStyle,
  }) {
    if (rawBlocks is! List || rawBlocks.isEmpty) {
      return const SizedBox.shrink();
    }
    final children = <Widget>[];
    for (final raw in rawBlocks) {
      if (raw is! Map) continue;
      final w = _renderBlock(
        context,
        Map<String, dynamic>.from(raw),
        baseStyleOverride: baseStyle,
      );
      if (w != null) children.add(w);
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (var i = 0; i < children.length; i++) ...[
          if (i > 0) const SizedBox(height: 6),
          children[i],
        ],
      ],
    );
  }

  Widget _renderListItem(
    BuildContext context,
    Map<String, dynamic> item, {
    required bool ordered,
    required int number,
    TextStyle? baseStyle,
  }) {
    final colors = AppColors.of(context);
    final task = item['task']?.toString();
    final Widget marker;
    if (task == 'done' || task == 'open') {
      marker = Icon(
        task == 'done' ? Icons.check_box : Icons.check_box_outline_blank,
        size: 14,
        color: task == 'done' ? colors.primary : colors.mutedForeground,
      );
    } else {
      marker = Text(
        ordered ? '$number.' : '•',
        style: baseStyle?.copyWith(color: colors.mutedForeground),
      );
    }

    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SelectionContainer.disabled(
            child: SizedBox(
              width: 22,
              child: Padding(
                padding: const EdgeInsets.only(top: 1),
                child: marker,
              ),
            ),
          ),
          Expanded(child: _renderBlockList(context, item['blocks'])),
        ],
      ),
    );
  }

  Widget _buildImagePlaceholder(
    BuildContext context,
    Map<String, dynamic> data,
    TextStyle? baseStyle,
  ) {
    final colors = AppColors.of(context);
    final alt = data['alt']?.toString().trim() ?? '';
    final title = data['title']?.toString().trim() ?? '';
    final url = data['url']?.toString().trim() ?? '';
    final caption = alt.isNotEmpty
        ? alt
        : (title.isNotEmpty ? title : 'Image');
    final tooltipMessage = url.isNotEmpty ? '$caption ($url)' : caption;

    return Tooltip(
      message: tooltipMessage,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
        decoration: BoxDecoration(
          color: colors.card,
          borderRadius: AppRadii.radiusMd,
          border: Border.all(color: colors.border),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              Icons.image_outlined,
              size: 14,
              color: colors.mutedForeground,
            ),
            const SizedBox(width: 6),
            Flexible(
              child: Text(
                caption,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: (baseStyle ?? const TextStyle(fontSize: 13.0)).copyWith(
                  color: colors.mutedForeground,
                  fontStyle: FontStyle.italic,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _renderTable(
    BuildContext context,
    Map<String, dynamic> data,
    TextStyle? baseStyle,
  ) {
    final colors = AppColors.of(context);
    final head = data['head'];
    final body = data['body'];
    final rawAlign = data['align'] ?? data['alignments'] ?? data['alignment'];
    final alignments = <TextAlign>[
      if (rawAlign is List)
        for (final entry in rawAlign)
          switch (entry?.toString().toLowerCase()) {
            'center' => TextAlign.center,
            'right' => TextAlign.right,
            _ => TextAlign.left,
          },
    ];
    var colCount = 0;
    void measureCols(Object? source) {
      if (source is! List) return;
      for (final rawRow in source) {
        if (rawRow is List && rawRow.length > colCount) {
          colCount = rawRow.length;
        }
      }
    }

    measureCols(head);
    measureCols(body);
    if (colCount == 0) return const SizedBox.shrink();

    final rows = <TableRow>[];

    void addRows(Object? source, {required bool isHeader}) {
      if (source is! List) return;
      final cellStyle = isHeader
          ? baseStyle?.copyWith(fontWeight: FontWeight.w600)
          : baseStyle;
      for (var rowIndex = 0; rowIndex < source.length; rowIndex++) {
        final rawRow = source[rowIndex];
        if (rawRow is! List) continue;
        final decoration = isHeader
            ? BoxDecoration(color: colors.card)
            : (rowIndex.isOdd
                  ? BoxDecoration(color: colors.muted.withValues(alpha: 0.28))
                  : null);
        rows.add(
          TableRow(
            decoration: decoration,
            children: [
              for (var colIndex = 0; colIndex < colCount; colIndex++)
                Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 12,
                    vertical: 8,
                  ),
                  child: colIndex < rawRow.length && rawRow[colIndex] is List
                      ? ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: 320),
                          child: Text.rich(
                            TextSpan(
                              style: cellStyle,
                              children: _renderInlines(
                                context,
                                rawRow[colIndex] as List,
                                cellStyle,
                              ),
                            ),
                            textAlign: colIndex < alignments.length
                                ? alignments[colIndex]
                                : TextAlign.left,
                          ),
                        )
                      : const SizedBox.shrink(),
                ),
            ],
          ),
        );
      }
    }

    addRows(head, isHeader: true);
    addRows(body, isHeader: false);
    if (rows.isEmpty) return const SizedBox.shrink();

    return Container(
      decoration: BoxDecoration(
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.border),
      ),
      clipBehavior: Clip.antiAlias,
      child: HorizontalScrollBox(
        scrollViewKey: const Key('markdown-table-scroll'),
        minWidthToParent: true,
        child: Table(
          defaultColumnWidth: const IntrinsicColumnWidth(),
          border: TableBorder(
            horizontalInside: BorderSide(color: colors.hairline),
          ),
          children: rows,
        ),
      ),
    );
  }

  List<InlineSpan> _renderInlines(
    BuildContext context,
    List<dynamic> inlines,
    TextStyle? baseStyle, {
    GestureRecognizer? linkRecognizer,
  }) {
    final colors = AppColors.of(context);
    final spans = <InlineSpan>[];
    for (final raw in inlines) {
      if (raw is! Map) continue;
      final map = Map<String, dynamic>.from(raw);
      final type = map['type']?.toString() ?? '';
      final rawData = map['data'];
      final data = rawData is Map
          ? Map<String, dynamic>.from(rawData)
          : map;

      switch (type) {
        case 'text':
          if (linkRecognizer != null) {
            spans.add(
              TextSpan(
                text: data['text']?.toString() ?? '',
                recognizer: linkRecognizer,
                mouseCursor: SystemMouseCursors.click,
              ),
            );
          } else {
            spans.addAll(
              _textWithFileLinks(
                context,
                data['text']?.toString() ?? '',
                baseStyle,
                isInlineCode: false,
              ),
            );
          }
        case 'lineBreak':
          spans.add(const TextSpan(text: '\n'));
        case 'code':
          final codeText = data['text']?.toString() ?? '';
          if (linkRecognizer is TapGestureRecognizer) {
            final codeSize =
                ((baseStyle?.fontSize ?? 13.5) - 1.5).clamp(11.0, 12.5);
            final codeSpan = _inlineCodeSpan(context, codeText, codeSize);
            if (codeSpan is WidgetSpan) {
              spans.add(
                WidgetSpan(
                  alignment: PlaceholderAlignment.baseline,
                  baseline: TextBaseline.alphabetic,
                  child: MouseRegion(
                    cursor: SystemMouseCursors.click,
                    child: GestureDetector(
                      onTap: linkRecognizer.onTap,
                      child: codeSpan.child,
                    ),
                  ),
                ),
              );
            } else {
              spans.add(
                TextSpan(
                  text: codeText,
                  style: baseStyle,
                  recognizer: linkRecognizer,
                  mouseCursor: SystemMouseCursors.click,
                ),
              );
            }
          } else {
            spans.addAll(
              _textWithFileLinks(
                context,
                codeText,
                baseStyle,
                isInlineCode: true,
              ),
            );
          }
        case 'strong':
          final nested = data['inlines'];
          final style = baseStyle?.copyWith(
            fontWeight: FontWeight.w600,
            color: colors.foregroundStrong,
          );
          spans.add(
            TextSpan(
              style: style,
              children: nested is List
                  ? _renderInlines(
                      context,
                      nested,
                      style,
                      linkRecognizer: linkRecognizer,
                    )
                  : const [],
            ),
          );
        case 'emph':
          final nested = data['inlines'];
          final style = baseStyle?.copyWith(fontStyle: FontStyle.italic);
          spans.add(
            TextSpan(
              style: style,
              children: nested is List
                  ? _renderInlines(
                      context,
                      nested,
                      style,
                      linkRecognizer: linkRecognizer,
                    )
                  : const [],
            ),
          );
        case 'strikethrough':
          final nested = data['inlines'];
          final style = baseStyle?.copyWith(
            decoration: TextDecoration.lineThrough,
          );
          spans.add(
            TextSpan(
              style: style,
              children: nested is List
                  ? _renderInlines(
                      context,
                      nested,
                      style,
                      linkRecognizer: linkRecognizer,
                    )
                  : const [],
            ),
          );
        case 'link':
          final nested = data['inlines'];
          final url = data['url']?.toString() ?? '';
          final localRaw = data['localPath']?.toString() ?? '';
          final uri = Uri.tryParse(url);
          final canLaunch = _isAllowedScheme(uri);
          final localFile = (!canLaunch && widget.onFileLinkTap != null)
              ? _parseLocalFileUrl(localRaw.isNotEmpty ? localRaw : url)
              : null;
          final recognizer = canLaunch
              ? _linkRecognizer(url)
              : (localFile != null
                    ? _fileLinkRecognizer(localFile.path, localFile.line)
                    : null);
          final style = (canLaunch || localFile != null)
              ? baseStyle?.copyWith(
                  color: colors.infoText,
                  decoration: TextDecoration.underline,
                  decorationColor: colors.infoText.withValues(alpha: 0.55),
                )
              : baseStyle;
          spans.add(
            TextSpan(
              style: style,
              recognizer: recognizer,
              children: nested is List
                  ? _renderInlines(
                      context,
                      nested,
                      style,
                      linkRecognizer: recognizer,
                    )
                  : [TextSpan(text: url, recognizer: recognizer)],
            ),
          );
        case 'image':
          final alt = data['alt']?.toString().trim() ?? '';
          final title = data['title']?.toString().trim() ?? '';
          final label = alt.isNotEmpty
              ? alt
              : (title.isNotEmpty ? title : 'image');
          spans.add(
            TextSpan(
              text: '[Image: $label]',
              style: baseStyle?.copyWith(
                color: colors.mutedForeground,
                fontStyle: FontStyle.italic,
              ),
            ),
          );
        case 'superscript':
          final nested = data['inlines'];
          final style = baseStyle?.copyWith(
            fontSize: ((baseStyle.fontSize ?? 13.5) * 0.72).clamp(9.0, 11.0),
            fontFeatures: const <FontFeature>[FontFeature.superscripts()],
          );
          spans.add(
            TextSpan(
              style: style,
              children: nested is List
                  ? _renderInlines(context, nested, style)
                  : [TextSpan(text: data['text']?.toString() ?? '')],
            ),
          );
        case 'subscript':
          final nested = data['inlines'];
          final style = baseStyle?.copyWith(
            fontSize: ((baseStyle.fontSize ?? 13.5) * 0.72).clamp(9.0, 11.0),
            fontFeatures: const <FontFeature>[FontFeature.subscripts()],
          );
          spans.add(
            TextSpan(
              style: style,
              children: nested is List
                  ? _renderInlines(context, nested, style)
                  : [TextSpan(text: data['text']?.toString() ?? '')],
            ),
          );
        case 'math':
          spans.add(
            TextSpan(
              text: data['text']?.toString() ?? '',
              style: AppTypography.monoStyle(
                (baseStyle?.fontSize ?? 13.5) - 1.5,
                color: colors.foreground,
              ),
            ),
          );
        case 'footnoteReference':
          spans.add(
            TextSpan(
              text: '[${data['label']?.toString() ?? ''}]',
              style: baseStyle?.copyWith(
                fontSize: (baseStyle.fontSize ?? 13.5) - 1.5,
                color: colors.infoText,
              ),
            ),
          );
      }
    }
    return spans;
  }
}

class _CodeBlockView extends StatelessWidget {
  const _CodeBlockView({
    required this.lang,
    required this.code,
    required this.tokens,
    this.fontSize = 12.5,
  });

  final String lang;
  final String code;
  final Object? tokens;
  final double fontSize;

  Color _tokenColor(String kind) => AppSyntaxColors.forKind(kind, dark: true);

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final spans = <TextSpan>[];
    if (tokens is List && (tokens as List).isNotEmpty) {
      for (final raw in tokens as List) {
        if (raw is! Map) continue;
        final kind = raw['kind']?.toString() ?? 'plain';
        final text = raw['text']?.toString() ?? '';
        spans.add(
          TextSpan(
            text: text,
            style: TextStyle(color: _tokenColor(kind)),
          ),
        );
      }
    } else {
      spans.add(TextSpan(text: code));
    }

    return Container(
      width: double.infinity,
      decoration: BoxDecoration(
        color: colors.codeStage,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.border),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: Container(
              height: 32,
              padding: const EdgeInsets.symmetric(horizontal: 12),
              color: Colors.white.withValues(alpha: 0.04),
              child: Row(
                children: [
                  Text(
                    lang.isEmpty ? 'code' : lang,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.codeStageMuted,
                    ),
                  ),
                  const Spacer(),
                  CopyButton(
                    text: code,
                    compactLabel: 'Copy',
                    iconSize: 12,
                    color: colors.codeStageIcon,
                    copiedColor: colors.codeStageSuccess,
                  ),
                ],
              ),
            ),
          ),
          HorizontalScrollBox(
            padding: const EdgeInsets.all(14),
            child: Text.rich(
              TextSpan(
                style: AppTypography.monoStyle(
                  fontSize,
                  color: colors.codeStageForeground,
                  height: 1.55,
                ),
                children: spans,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
