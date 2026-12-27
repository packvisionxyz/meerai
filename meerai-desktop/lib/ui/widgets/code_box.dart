import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_selection_area.dart';
import 'copy_button.dart';
import 'resizable_pane.dart';
import 'search_field.dart';
import 'shells.dart';

enum _LogSeverity { normal, debug, warn, error }

_LogSeverity _classifyLogLine(String line) {
  final lower = line.toLowerCase();
  if (lower.contains('error') ||
      lower.contains('fatal') ||
      lower.contains('exception') ||
      lower.contains('panic') ||
      lower.contains('traceback') ||
      lower.contains('failed')) {
    return _LogSeverity.error;
  }
  if (lower.contains('warning') || lower.contains('warn')) {
    return _LogSeverity.warn;
  }
  if (lower.contains('[debug]') ||
      lower.contains('[trace]') ||
      lower.contains('level=debug') ||
      lower.contains('level=trace') ||
      lower.startsWith('debug ') ||
      lower.startsWith('trace ')) {
    return _LogSeverity.debug;
  }
  return _LogSeverity.normal;
}

class LogBox extends StatefulWidget {
  const LogBox({
    super.key,
    required this.lines,
    this.scrollController,
    this.emptyText = 'No logs captured yet.',
    this.maxHeight,
    this.padding = const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
    this.showLineNumbers = true,
    this.wrapLines = true,
    this.lineNumberOffset = 0,
  });

  final List<String> lines;
  final ScrollController? scrollController;
  final String emptyText;
  final double? maxHeight;
  final EdgeInsetsGeometry padding;
  final bool showLineNumbers;
  final bool wrapLines;
  final int lineNumberOffset;

  @override
  State<LogBox> createState() => _LogBoxState();
}

class _LogBoxState extends State<LogBox> {
  static const int _initialLineCap = 1000;
  bool _showAll = false;
  ScrollController? _ownedController;

  ScrollController get _effectiveController =>
      widget.scrollController ?? (_ownedController ??= ScrollController());

  @override
  void didUpdateWidget(covariant LogBox oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.lines.length <= _initialLineCap && _showAll) {
      _showAll = false;
    }
    if (widget.scrollController != null && _ownedController != null) {
      _ownedController!.dispose();
      _ownedController = null;
    }
  }

  @override
  void dispose() {
    _ownedController?.dispose();
    super.dispose();
  }

  Widget _buildLineRow(
    BuildContext context,
    AppColors colors,
    String line,
    int displayLineNumber,
    double gutterWidth,
  ) {
    final severity = _classifyLogLine(line);
    final Color fg = switch (severity) {
      _LogSeverity.error => colors.destructiveText,
      _LogSeverity.warn => colors.warningText,
      _LogSeverity.debug => colors.codeStageMuted,
      _LogSeverity.normal => colors.codeStageForeground,
    };
    final Color? bg = switch (severity) {
      _LogSeverity.error => colors.destructive.withValues(alpha: 0.08),
      _LogSeverity.warn => colors.warning.withValues(alpha: 0.06),
      _ => null,
    };
    final textWidget = Text(
      line.isEmpty ? ' ' : line,
      softWrap: widget.wrapLines,
      overflow: widget.wrapLines ? TextOverflow.clip : TextOverflow.visible,
      style: AppTypography.monoStyle(12.5, height: 1.5, color: fg),
    );

    return Container(
      color: bg,
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
      child: widget.showLineNumbers
          ? Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SelectionContainer.disabled(
                  child: SizedBox(
                    width: gutterWidth,
                    child: Padding(
                      padding: const EdgeInsets.only(right: 10),
                      child: Text(
                        '$displayLineNumber',
                        textAlign: TextAlign.right,
                        style: AppTypography.monoStyle(
                          12.0,
                          height: 1.56,
                          color: colors.codeStageMuted.withValues(alpha: 0.6),
                        ),
                      ),
                    ),
                  ),
                ),
                Expanded(child: textWidget),
              ],
            )
          : textWidget,
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final truncated = !_showAll && widget.lines.length > _initialLineCap;
    final startIndex = truncated ? widget.lines.length - _initialLineCap : 0;
    final visibleCount = widget.lines.length - startIndex;
    final maxLineNumber = widget.lineNumberOffset + widget.lines.length;
    final digits = math.max(3, maxLineNumber.toString().length);
    final gutterWidth = digits * 8.0 + 12.0;

    final listView = Scrollbar(
      controller: _effectiveController,
      thumbVisibility: true,
      child: AppSelectionArea(
        child: ListView.builder(
          controller: _effectiveController,
          shrinkWrap: false,
          addAutomaticKeepAlives: false,
          padding: widget.padding,
          itemCount: visibleCount,
          itemBuilder: (context, index) {
            final actualIndex = startIndex + index;
            return _buildLineRow(
              context,
              colors,
              widget.lines[actualIndex],
              widget.lineNumberOffset + actualIndex + 1,
              gutterWidth,
            );
          },
        ),
      ),
    );

    return Container(
      width: double.infinity,
      constraints: widget.maxHeight == null
          ? null
          : BoxConstraints(maxHeight: widget.maxHeight!),
      decoration: BoxDecoration(
        color: colors.codeStage,
        borderRadius: AppRadii.radiusLg,
      ),
      clipBehavior: Clip.antiAlias,
      child: widget.lines.isEmpty
          ? Center(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Text(
                  widget.emptyText,
                  style: TextStyle(
                    fontSize: 13.0,
                    color: colors.codeStageForeground.withValues(alpha: 0.65),
                  ),
                ),
              ),
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (truncated)
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 8,
                      vertical: 2,
                    ),
                    color: Colors.white.withValues(alpha: 0.04),
                    child: Align(
                      alignment: Alignment.centerLeft,
                      child: TextButton(
                        style: AppButtonStyles.compactText(context).copyWith(
                          minimumSize: const WidgetStatePropertyAll<Size>(
                            Size(0, AppControlSize.xs),
                          ),
                          padding: const WidgetStatePropertyAll<EdgeInsets>(
                            EdgeInsets.symmetric(horizontal: 6),
                          ),
                          foregroundColor: WidgetStatePropertyAll<Color>(
                            colors.codeStageLink,
                          ),
                        ),
                        onPressed: () => setState(() => _showAll = true),
                        child: Text('Show earlier $startIndex lines'),
                      ),
                    ),
                  ),
                Expanded(
                  child: widget.wrapLines
                      ? listView
                      : LayoutBuilder(
                          builder: (context, constraints) {
                            var maxChars = 0;
                            for (
                              var i = startIndex;
                              i < widget.lines.length;
                              i++
                            ) {
                              final len = widget.lines[i].length;
                              if (len > maxChars) maxChars = len;
                            }
                            final targetWidth = math.max(
                              constraints.maxWidth,
                              maxChars * 7.8 +
                                  (widget.showLineNumbers ? gutterWidth : 0) +
                                  40,
                            );
                            return SingleChildScrollView(
                              scrollDirection: Axis.horizontal,
                              child: SizedBox(
                                width: targetWidth,
                                child: listView,
                              ),
                            );
                          },
                        ),
                ),
              ],
            ),
    );
  }
}

class ResizableLogPanel extends StatefulWidget {
  const ResizableLogPanel({
    super.key,
    required this.title,
    required this.lines,
    this.emptyText = 'No logs captured yet.',
    this.expanded = false,
    this.initialHeight = 320,
    this.minHeight = 160,
    this.maxHeight = 760,
    this.persistenceKey,
    this.onRefresh,
    this.busy = false,
    this.showFilter = false,
    this.autoScroll = true,
    this.listenable,
    this.linesBuilder,
  });

  final String title;
  final List<String> lines;
  final String emptyText;
  final bool expanded;
  final double initialHeight;
  final double minHeight;
  final double maxHeight;
  final String? persistenceKey;
  final VoidCallback? onRefresh;
  final bool busy;
  final bool showFilter;
  final bool autoScroll;
  final Listenable? listenable;
  final List<String> Function()? linesBuilder;

  @override
  State<ResizableLogPanel> createState() => _ResizableLogPanelState();
}

void _scrollToBottom(
  ScrollController controller,
  bool Function() isMounted, {
  int remaining = 4,
}) {
  WidgetsBinding.instance.addPostFrameCallback((_) {
    if (!isMounted() || !controller.hasClients) return;
    final max = controller.position.maxScrollExtent;
    controller.jumpTo(max);
    if (remaining > 1) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (isMounted() &&
            controller.hasClients &&
            (controller.position.maxScrollExtent - controller.offset).abs() >
                1.0) {
          _scrollToBottom(controller, isMounted, remaining: remaining - 1);
        }
      });
    }
  });
}

class _ResizableLogPanelState extends State<ResizableLogPanel> {
  final ScrollController _scrollController = ScrollController();
  final TextEditingController _filterController = TextEditingController();
  bool _wrapLines = true;
  bool _dragging = false;
  bool _hoverHandle = false;
  double? _managedHeight;
  String? _loadedKey;
  String _lastLogSignature = '';

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final key = widget.persistenceKey;
    if (key != null && _loadedKey != key) {
      _loadedKey = key;
      _managedHeight =
          (PaneSizeScope.maybeOf(context)?.read(key, widget.initialHeight) ??
                  widget.initialHeight)
              .clamp(widget.minHeight, widget.maxHeight);
    }
  }

  @override
  void dispose() {
    _filterController.dispose();
    _scrollController.dispose();
    super.dispose();
  }

  double get _currentHeight => (_managedHeight ?? widget.initialHeight).clamp(
    widget.minHeight,
    widget.maxHeight,
  );

  void _applyHeight(double next) {
    final clamped = next.clamp(widget.minHeight, widget.maxHeight);
    final key = widget.persistenceKey;
    if (key != null) {
      PaneSizeScope.maybeOf(context)?.write(key, clamped);
    }
    if (_managedHeight != clamped) {
      setState(() => _managedHeight = clamped);
    }
  }

  String _signature(List<String> lines) {
    if (lines.isEmpty) return '0';
    final tailStart = lines.length > 3 ? lines.length - 3 : 0;
    return '${lines.length}|${lines.first}|${lines.sublist(tailStart).join('\u0000')}';
  }

  void _openExpanded() {
    showLogViewerDialog(
      context,
      title: widget.title,
      lines: widget.lines,
      listenable: widget.listenable,
      linesBuilder: widget.linesBuilder,
      emptyText: widget.emptyText,
      onRefresh: widget.onRefresh,
      initialFilter: _filterController.text,
      initialWrapLines: _wrapLines,
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final query = _filterController.text.trim().toLowerCase();
    final filtered = query.isEmpty
        ? widget.lines
        : widget.lines
              .where((line) => line.toLowerCase().contains(query))
              .toList(growable: false);
    final signature = _signature(filtered);
    if (widget.autoScroll &&
        filtered.isNotEmpty &&
        signature != _lastLogSignature) {
      _lastLogSignature = signature;
      _scrollToBottom(_scrollController, () => mounted);
    } else if (filtered.isEmpty) {
      _lastLogSignature = '0';
    }

    final countLabel = query.isEmpty
        ? '${widget.lines.length}'
        : '${filtered.length}/${widget.lines.length}';

    final header = LayoutBuilder(
      builder: (context, constraints) {
        final compactHeader = constraints.maxWidth < 680;
        final titleRow = Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(
              widget.title,
              style: AppTypography.controlLabel(colors.mutedForeground),
            ),
            const SizedBox(width: 6),
            Text(
              '($countLabel)',
              style: AppTypography.monoStyle(
                12.0,
                color: colors.mutedForeground,
              ),
            ),
          ],
        );
        final actions = <Widget>[
          if (widget.showFilter)
            SizedBox(
              width: compactHeader ? 140 : 180,
              child: SearchField(
                controller: _filterController,
                compact: true,
                height: AppControlSize.compact,
                hintText: 'Filter…',
                onChanged: (_) => setState(() {}),
              ),
            ),
          IconButton(
            tooltip: _wrapLines ? 'Disable line wrap' : 'Enable line wrap',
            constraints: const BoxConstraints.tightFor(
              width: AppControlSize.compact,
              height: AppControlSize.compact,
            ),
            padding: EdgeInsets.zero,
            onPressed: () => setState(() => _wrapLines = !_wrapLines),
            icon: Icon(
              _wrapLines ? Icons.wrap_text : Icons.notes,
              size: 15,
              color: _wrapLines ? colors.foreground : colors.mutedForeground,
            ),
          ),
          if (filtered.isNotEmpty)
            CopyButton(
              text: filtered.join('\n'),
              tooltip: 'Copy visible logs',
              iconSize: 14,
            ),
          if (widget.onRefresh != null)
            IconButton(
              tooltip: 'Refresh logs',
              constraints: const BoxConstraints.tightFor(
                width: AppControlSize.compact,
                height: AppControlSize.compact,
              ),
              padding: EdgeInsets.zero,
              onPressed: widget.busy ? null : widget.onRefresh,
              icon: const Icon(Icons.refresh, size: 15),
            ),
          OutlinedButton.icon(
            style: AppButtonStyles.compactOutlined(context),
            onPressed: _openExpanded,
            icon: const Icon(Icons.open_in_full, size: 13),
            label: const Text('Expand'),
          ),
        ];
        if (!compactHeader) {
          return Row(
            children: [
              titleRow,
              const Spacer(),
              for (var i = 0; i < actions.length; i++) ...[
                if (i > 0) const SizedBox(width: 4),
                actions[i],
              ],
            ],
          );
        }
        return Wrap(
          spacing: 6,
          runSpacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          alignment: WrapAlignment.spaceBetween,
          children: [
            titleRow,
            Wrap(
              spacing: 4,
              runSpacing: 4,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: actions,
            ),
          ],
        );
      },
    );

    final logBox = RepaintBoundary(
      child: LogBox(
        lines: filtered,
        scrollController: _scrollController,
        emptyText: query.isEmpty
            ? widget.emptyText
            : 'No log lines match "$query".',
        wrapLines: _wrapLines,
      ),
    );

    if (widget.expanded) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          header,
          const SizedBox(height: 6),
          Expanded(child: logBox),
        ],
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        header,
        const SizedBox(height: 6),
        SizedBox(height: _currentHeight, child: logBox),
        MouseRegion(
          cursor: SystemMouseCursors.resizeRow,
          onEnter: (_) => setState(() => _hoverHandle = true),
          onExit: (_) => setState(() => _hoverHandle = false),
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onVerticalDragStart: (_) => setState(() => _dragging = true),
            onVerticalDragUpdate: (details) =>
                _applyHeight(_currentHeight + details.delta.dy),
            onVerticalDragEnd: (_) => setState(() => _dragging = false),
            onVerticalDragCancel: () => setState(() => _dragging = false),
            child: SizedBox(
              height: 10,
              child: Center(
                child: AnimatedContainer(
                  duration: const Duration(milliseconds: 120),
                  width: 36,
                  height: 3,
                  decoration: BoxDecoration(
                    color: _dragging || _hoverHandle
                        ? colors.activeAccent.withValues(alpha: 0.7)
                        : colors.border,
                    borderRadius: AppRadii.radiusFull,
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

Future<void> showLogViewerDialog(
  BuildContext context, {
  required String title,
  List<String> lines = const <String>[],
  Listenable? listenable,
  List<String> Function()? linesBuilder,
  String emptyText = 'No logs captured yet.',
  VoidCallback? onRefresh,
  String initialFilter = '',
  bool initialWrapLines = true,
}) {
  return showDialog<void>(
    context: context,
    builder: (_) => _LogViewerDialog(
      title: title,
      initialLines: lines,
      listenable: listenable,
      linesBuilder: linesBuilder,
      emptyText: emptyText,
      onRefresh: onRefresh,
      initialFilter: initialFilter,
      initialWrapLines: initialWrapLines,
    ),
  );
}

class _LogViewerDialog extends StatefulWidget {
  const _LogViewerDialog({
    required this.title,
    required this.initialLines,
    required this.emptyText,
    this.listenable,
    this.linesBuilder,
    this.onRefresh,
    this.initialFilter = '',
    this.initialWrapLines = true,
  });

  final String title;
  final List<String> initialLines;
  final String emptyText;
  final Listenable? listenable;
  final List<String> Function()? linesBuilder;
  final VoidCallback? onRefresh;
  final String initialFilter;
  final bool initialWrapLines;

  @override
  State<_LogViewerDialog> createState() => _LogViewerDialogState();
}

class _LogViewerDialogState extends State<_LogViewerDialog> {
  final ScrollController _scrollController = ScrollController();
  late final TextEditingController _filterController;
  late bool _wrapLines;
  bool _autoScroll = true;
  String _lastSignature = '';

  @override
  void initState() {
    super.initState();
    _filterController = TextEditingController(text: widget.initialFilter);
    _wrapLines = widget.initialWrapLines;
    widget.listenable?.addListener(_onSourceChanged);
  }

  @override
  void dispose() {
    widget.listenable?.removeListener(_onSourceChanged);
    _filterController.dispose();
    _scrollController.dispose();
    super.dispose();
  }

  void _onSourceChanged() {
    if (mounted) setState(() {});
  }

  String _signature(List<String> lines) {
    if (lines.isEmpty) return '0';
    final tailStart = lines.length > 3 ? lines.length - 3 : 0;
    return '${lines.length}|${lines.first}|${lines.sublist(tailStart).join('\u0000')}';
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final allLines = widget.linesBuilder?.call() ?? widget.initialLines;
    final query = _filterController.text.trim().toLowerCase();
    final filtered = query.isEmpty
        ? allLines
        : allLines
              .where((line) => line.toLowerCase().contains(query))
              .toList(growable: false);

    final signature = _signature(filtered);
    if (_autoScroll && filtered.isNotEmpty && signature != _lastSignature) {
      _lastSignature = signature;
      _scrollToBottom(_scrollController, () => mounted);
    } else if (filtered.isEmpty) {
      _lastSignature = '0';
    }

    return DialogShell(
      title: widget.title,
      subtitle: query.isEmpty
          ? '${allLines.length} lines'
          : '${filtered.length} / ${allLines.length} lines',
      icon: Icons.terminal_outlined,
      maxWidth: 1080,
      maxHeight: 760,
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Wrap(
              spacing: 8,
              runSpacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                SizedBox(
                  width: 260,
                  child: SearchField(
                    controller: _filterController,
                    compact: true,
                    height: AppControlSize.compact,
                    hintText: 'Filter logs…',
                    onChanged: (_) => setState(() {}),
                  ),
                ),
                Text(
                  '${filtered.length} / ${allLines.length}',
                  style: AppTypography.monoStyle(
                    12.0,
                    color: colors.mutedForeground,
                  ),
                ),
                TextButton.icon(
                  style: AppButtonStyles.compactText(context),
                  onPressed: () => setState(() => _wrapLines = !_wrapLines),
                  icon: Icon(
                    _wrapLines ? Icons.wrap_text : Icons.notes,
                    size: 14,
                  ),
                  label: Text(_wrapLines ? 'Wrap' : 'No wrap'),
                ),
                TextButton.icon(
                  style: AppButtonStyles.compactText(context),
                  onPressed: () => setState(() => _autoScroll = !_autoScroll),
                  icon: Icon(
                    _autoScroll
                        ? Icons.vertical_align_bottom
                        : Icons.pause_outlined,
                    size: 14,
                  ),
                  label: Text(_autoScroll ? 'Auto-scroll' : 'Paused'),
                ),
                if (filtered.isNotEmpty)
                  CopyButton(
                    text: filtered.join('\n'),
                    compactLabel: 'Copy',
                    tooltip: 'Copy visible logs',
                    height: AppControlSize.compact,
                    iconSize: 13.5,
                  ),
                if (widget.onRefresh != null)
                  IconButton(
                    tooltip: 'Refresh logs',
                    constraints: const BoxConstraints.tightFor(
                      width: AppControlSize.compact,
                      height: AppControlSize.compact,
                    ),
                    padding: EdgeInsets.zero,
                    onPressed: widget.onRefresh,
                    icon: const Icon(Icons.refresh, size: 15),
                  ),
              ],
            ),
            const SizedBox(height: 10),
            Expanded(
              child: LogBox(
                lines: filtered,
                scrollController: _scrollController,
                emptyText: query.isEmpty
                    ? widget.emptyText
                    : 'No log lines match "$query".',
                wrapLines: _wrapLines,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class SnippetCard extends StatefulWidget {
  const SnippetCard({
    super.key,
    required this.title,
    required this.code,
    required this.onCopy,
  });

  final String title;
  final String code;
  final VoidCallback onCopy;

  @override
  State<SnippetCard> createState() => _SnippetCardState();
}

class _SnippetCardState extends State<SnippetCard> {
  static const int _initialCharCap = 8000;
  bool _showAll = false;

  @override
  void didUpdateWidget(covariant SnippetCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.code != oldWidget.code) {
      _showAll = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = AppColors.of(context);
    final truncated = !_showAll && widget.code.length > _initialCharCap;
    final shownCode = truncated
        ? '${widget.code.substring(0, _initialCharCap)}\n…'
        : widget.code;

    return Container(
      decoration: BoxDecoration(
        color: colors.codeStage,
        borderRadius: AppRadii.radiusLg,
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 7),
            color: Colors.white.withValues(alpha: 0.05),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    widget.title,
                    style: theme.textTheme.labelMedium?.copyWith(
                      fontWeight: FontWeight.w600,
                      color: colors.codeStageForeground.withValues(alpha: 0.85),
                    ),
                  ),
                ),
                CopyButton(
                  text: widget.code,
                  compactLabel: 'Copy',
                  iconSize: 12.5,
                  color: colors.codeStageIcon,
                  copiedColor: colors.codeStageSuccess,
                  onCopied: widget.onCopy,
                ),
              ],
            ),
          ),
          Container(
            width: double.infinity,
            padding: const EdgeInsets.all(14),
            color: colors.codeStage,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                AppSelectionArea(
                  child: Text(
                    shownCode,
                    style: AppTypography.monoStyle(
                      13.5,
                      color: colors.codeStageForeground,
                    ),
                  ),
                ),
                if (widget.code.length > _initialCharCap)
                  Align(
                    alignment: Alignment.centerLeft,
                    child: TextButton(
                      style: AppButtonStyles.compactText(context).copyWith(
                        foregroundColor: WidgetStatePropertyAll<Color>(
                          colors.codeStageLink,
                        ),
                      ),
                      onPressed: () => setState(() => _showAll = !_showAll),
                      child: Text(
                        truncated
                            ? 'Show all (${widget.code.length} chars)'
                            : 'Show less',
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
