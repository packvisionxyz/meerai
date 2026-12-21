import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import 'copy_button.dart';
import 'app_divider.dart';

class ContextStats {
  const ContextStats({
    this.estimatedTokens,
    this.windowTokens,
    this.instructionsTokens = 0,
    this.conversationTokens = 0,
    this.lastPromptCachedTokens,
  });

  final int? estimatedTokens;
  final int? windowTokens;
  final int instructionsTokens;
  final int conversationTokens;
  final int? lastPromptCachedTokens;

  double? get fraction {
    final est = estimatedTokens;
    final win = windowTokens;
    if (est == null || win == null || win <= 0) return null;
    return (est / win).clamp(0.0, 1.0);
  }

  int get freeTokens {
    final win = windowTokens;
    if (win == null || win <= 0) return 0;
    final used = estimatedTokens ?? (instructionsTokens + conversationTokens);
    return math.max(0, win - used);
  }

  static int? _readInt(
    Map<String, dynamic> ctx,
    String camelKey,
    String snakeKey,
  ) {
    return (ctx[camelKey] as num?)?.toInt() ??
        (ctx[snakeKey] as num?)?.toInt();
  }

  static ContextStats fromBreakdown(Map<String, dynamic>? breakdown) {
    final ctx = breakdown ?? const <String, dynamic>{};
    final win = _readInt(ctx, 'contextWindowTokens', 'context_window_tokens');
    final est = _readInt(
      ctx,
      'estimatedTotalTokens',
      'estimated_total_tokens',
    );
    final instructions =
        (_readInt(ctx, 'systemPromptTokens', 'system_prompt_tokens') ?? 0) +
        (_readInt(ctx, 'toolSchemasTokens', 'tool_schemas_tokens') ?? 0) +
        (_readInt(ctx, 'memoryTokens', 'memory_tokens') ?? 0);
    final rawConversation =
        (_readInt(ctx, 'userMessagesTokens', 'user_messages_tokens') ?? 0) +
        (_readInt(ctx, 'assistantTokens', 'assistant_tokens') ?? 0) +
        (_readInt(ctx, 'toolResultsTokens', 'tool_results_tokens') ?? 0) +
        (_readInt(ctx, 'reasoningTokens', 'reasoning_tokens') ?? 0) +
        (_readInt(
              ctx,
              'compactionSummaryTokens',
              'compaction_summary_tokens',
            ) ??
            0);
    final conversation = rawConversation > 0
        ? rawConversation
        : (est != null ? math.max(0, est - instructions) : 0);
    final cached = _readInt(
      ctx,
      'lastPromptCachedTokens',
      'last_prompt_cached_tokens',
    );
    return ContextStats(
      estimatedTokens: est,
      windowTokens: win,
      instructionsTokens: instructions,
      conversationTokens: conversation,
      lastPromptCachedTokens: cached,
    );
  }

  static String formatTokens(int value) {
    if (value >= 1000) {
      return '${(value / 1000).toStringAsFixed(value >= 100000 ? 0 : 1)}k';
    }
    return '$value';
  }

  static String formatCompactTokens(int value) {
    if (value >= 1000) {
      final tenths = (value / 100).round();
      if (tenths % 10 == 0) {
        return '${tenths ~/ 10}k';
      }
      return '${(tenths / 10).toStringAsFixed(1)}k';
    }
    return '$value';
  }
}

class ContextPopoverButton extends StatefulWidget {
  const ContextPopoverButton({
    super.key,
    this.buttonKey,
    required this.contextBreakdown,
    this.metrics,
    this.isRunning = false,
    this.title = 'Context Window',
    this.onOpenFullDiagnostics,
  });

  final Key? buttonKey;
  final Map<String, dynamic>? contextBreakdown;
  final AgentTurnMetrics? metrics;
  final bool isRunning;
  final String title;
  final VoidCallback? onOpenFullDiagnostics;

  @override
  State<ContextPopoverButton> createState() =>
      _ContextPopoverButtonState();
}

class _ContextPopoverButtonState
    extends State<ContextPopoverButton> {
  static const double _popoverWidth = 292.0;
  static const double _popoverGap = 10.0;
  static const double _viewportMargin = 8.0;

  final FocusNode _popoverFocusNode = FocusNode(debugLabel: 'context-popover');
  OverlayEntry? _overlayEntry;
  bool _rebuildScheduled = false;

  @override
  void didUpdateWidget(covariant ContextPopoverButton oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_overlayEntry != null &&
        (oldWidget.contextBreakdown != widget.contextBreakdown ||
            oldWidget.metrics != widget.metrics ||
            oldWidget.isRunning != widget.isRunning ||
            oldWidget.title != widget.title ||
            oldWidget.onOpenFullDiagnostics != widget.onOpenFullDiagnostics)) {
      _scheduleOverlayRebuild();
    }
  }

  @override
  void dispose() {
    _removeOverlay();
    _popoverFocusNode.dispose();
    super.dispose();
  }

  void _scheduleOverlayRebuild() {
    if (_rebuildScheduled) return;
    _rebuildScheduled = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _rebuildScheduled = false;
      if (mounted) {
        _overlayEntry?.markNeedsBuild();
      }
    });
  }

  void _toggle() {
    if (_overlayEntry != null) {
      _close();
    } else {
      _open();
    }
  }

  void _open() {
    if (_overlayEntry != null) return;
    final overlay = Overlay.maybeOf(context, rootOverlay: true);
    if (overlay == null) return;
    _overlayEntry = OverlayEntry(
      builder: (overlayContext) => _buildOverlay(overlayContext, overlay),
    );
    overlay.insert(_overlayEntry!);
    setState(() {});
  }

  void _close() {
    if (_overlayEntry == null) return;
    _removeOverlay();
    if (mounted) {
      setState(() {});
    }
  }

  void _removeOverlay() {
    _overlayEntry?.remove();
    _overlayEntry = null;
  }

  Widget _buildOverlay(BuildContext overlayContext, OverlayState overlay) {
    if (!mounted || !overlay.mounted) {
      return const SizedBox.shrink();
    }
    MediaQuery.sizeOf(overlayContext);

    var cardWidth = _popoverWidth;
    var maxHeight = 520.0;
    var openAbove = true;
    double? leftPos;
    double? rightPos = _viewportMargin;
    double? topPos;
    double? bottomPos = _viewportMargin;

    final targetRender = context.findRenderObject();
    final overlayRender = overlay.context.findRenderObject();
    if (targetRender is RenderBox &&
        overlayRender is RenderBox &&
        targetRender.hasSize &&
        overlayRender.hasSize) {
      final overlaySize = overlayRender.size;
      cardWidth = math.min(
        _popoverWidth,
        math.max(200.0, overlaySize.width - _viewportMargin * 2),
      );
      final topRight = targetRender.localToGlobal(
        Offset(targetRender.size.width, 0),
        ancestor: overlayRender,
      );
      final bottomRight = targetRender.localToGlobal(
        Offset(targetRender.size.width, targetRender.size.height),
        ancestor: overlayRender,
      );
      final baseLeft = topRight.dx - cardWidth;
      final maxLeft = math.max(
        _viewportMargin,
        overlaySize.width - cardWidth - _viewportMargin,
      );
      leftPos = baseLeft.clamp(_viewportMargin, maxLeft);
      rightPos = null;

      final spaceAbove = topRight.dy - _popoverGap - _viewportMargin;
      final spaceBelow =
          overlaySize.height - bottomRight.dy - _popoverGap - _viewportMargin;
      if (spaceAbove < 220.0 && spaceBelow > spaceAbove) {
        openAbove = false;
        topPos = bottomRight.dy + _popoverGap;
        bottomPos = null;
        maxHeight = math.max(120.0, spaceBelow);
      } else {
        openAbove = true;
        topPos = null;
        bottomPos = overlaySize.height - topRight.dy + _popoverGap;
        maxHeight = math.max(120.0, spaceAbove);
      }
    }

    return CallbackShortcuts(
      bindings: <ShortcutActivator, VoidCallback>{
        const SingleActivator(LogicalKeyboardKey.escape): _close,
      },
      child: Focus(
        focusNode: _popoverFocusNode,
        autofocus: true,
        child: Stack(
          children: [
            Positioned.fill(
              child: GestureDetector(
                key: const Key('diagnose-popover-barrier'),
                behavior: HitTestBehavior.opaque,
                onTap: _close,
                child: const SizedBox.expand(),
              ),
            ),
            Positioned(
              left: leftPos,
              right: rightPos,
              top: openAbove ? null : topPos,
              bottom: openAbove ? bottomPos : null,
              child: _ContextPopoverCard(
                width: cardWidth,
                maxHeight: maxHeight,
                title: widget.title,
                contextBreakdown: widget.contextBreakdown,
                metrics: widget.metrics,
                isRunning: widget.isRunning,
                onClose: _close,
                onOpenFullDiagnostics: widget.onOpenFullDiagnostics == null
                    ? null
                    : () {
                        final callback = widget.onOpenFullDiagnostics;
                        _close();
                        callback?.call();
                      },
              ),
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ContextProgressButton(
      buttonKey: widget.buttonKey,
      contextBreakdown: widget.contextBreakdown,
      onTap: _toggle,
    );
  }
}

class _ContextPopoverCard extends StatelessWidget {
  const _ContextPopoverCard({
    required this.width,
    required this.maxHeight,
    required this.title,
    required this.contextBreakdown,
    required this.metrics,
    required this.isRunning,
    required this.onClose,
    this.onOpenFullDiagnostics,
  });

  final double width;
  final double maxHeight;
  final String title;
  final Map<String, dynamic>? contextBreakdown;
  final AgentTurnMetrics? metrics;
  final bool isRunning;
  final VoidCallback onClose;
  final VoidCallback? onOpenFullDiagnostics;

  String _snapshotText(ContextStats stats) {
    final buf = StringBuffer()
      ..writeln(title)
      ..writeln('status: ${isRunning ? "running" : "idle"}');
    final win = stats.windowTokens;
    final est = stats.estimatedTokens;
    final frac = stats.fraction;
    if (win != null && win > 0 && est != null && frac != null) {
      buf
        ..writeln(
          'context: ${(frac * 100).round()}% ($est / $win tokens)',
        )
        ..writeln('instructions_and_tools: ${stats.instructionsTokens}')
        ..writeln('conversation: ${stats.conversationTokens}')
        ..writeln('free: ${stats.freeTokens}');
    }
    final cached = stats.lastPromptCachedTokens;
    if (cached != null && cached > 0) {
      buf.writeln('cached_prompt_tokens: $cached');
    }
    final m = metrics;
    if (m != null) {
      buf
        ..writeln('turns: ${m.turnCount}')
        ..writeln('tool_calls: ${m.toolCalls}')
        ..writeln('prompt_tokens: ${m.sessionPromptTokens}')
        ..writeln('completion_tokens: ${m.sessionCompletionTokens}')
        ..writeln('total_tokens: ${m.sessionTotalTokens}')
        ..writeln(
          'output_speed: ${m.tokensPerSec != null ? "${m.tokensPerSec!.toStringAsFixed(1)} tok/s" : "n/a"}',
        )
        ..writeln(
          'last_turn_ms: ${m.lastTurnMs != null ? "${m.lastTurnMs} ms" : "n/a"}',
        );
    }
    return buf.toString().trimRight();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final stats = ContextStats.fromBreakdown(contextBreakdown);
    final win = stats.windowTokens;
    final est = stats.estimatedTokens;
    final frac = stats.fraction;
    final m = metrics;
    final tps = m?.tokensPerSec;
    final lastMs = m?.lastTurnMs;
    final cachedRaw = stats.lastPromptCachedTokens;
    final cached = (cachedRaw != null && cachedRaw > 0) ? cachedRaw : null;

    final pctColor = frac == null
        ? colors.foreground
        : frac >= 0.90
        ? colors.destructiveText
        : frac >= 0.70
        ? colors.warningText
        : colors.foreground;

    final instructionsColor = colors.foreground.withValues(alpha: 0.55);
    final conversationColor = frac == null
        ? colors.foreground.withValues(alpha: 0.30)
        : frac >= 0.90
        ? colors.destructive.withValues(alpha: 0.78)
        : frac >= 0.70
        ? colors.warning.withValues(alpha: 0.78)
        : colors.foreground.withValues(alpha: 0.30);

    final instFrac = (win != null && win > 0 && est != null && frac != null)
        ? (stats.instructionsTokens / win).clamp(0.0, 1.0)
        : 0.0;
    final convFrac = (win != null && win > 0 && est != null && frac != null)
        ? (stats.conversationTokens / win).clamp(0.0, 1.0 - instFrac)
        : 0.0;

    return Container(
      key: const Key('diagnose-popover'),
      width: width,
      constraints: BoxConstraints(maxHeight: maxHeight),
      decoration: BoxDecoration(
        color: colors.popover,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.modalEdge),
        boxShadow: [
          BoxShadow(
            blurRadius: 24,
            offset: const Offset(0, 8),
            color: colors.ambientShadow,
          ),
        ],
      ),
      child: Material(
        color: Colors.transparent,
        borderRadius: AppRadii.radiusLg,
        clipBehavior: Clip.antiAlias,
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(14, 12, 14, 10),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  Expanded(
                    child: Text(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w500,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Tooltip(
                    message: 'Close',
                    child: InkWell(
                      key: const Key('diagnose-popover-close'),
                      customBorder: const CircleBorder(),
                      hoverColor: colors.hoverSurface,
                      onTap: onClose,
                      child: SizedBox(
                        width: 22,
                        height: 22,
                        child: Icon(
                          Icons.close,
                          size: 14,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              if (win != null && win > 0 && est != null && frac != null) ...[
                Row(
                  children: [
                    Text(
                      '${(frac * 100).round()}% used',
                      style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                        color: pctColor,
                        fontFeatures: AppTypography.tabularFeatures,
                      ),
                    ),
                    const SizedBox(width: 6),
                    Expanded(
                      child: Text(
                        '${ContextStats.formatCompactTokens(est)} of '
                        '${ContextStats.formatCompactTokens(win)} tokens',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        textAlign: TextAlign.right,
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.mutedForeground,
                          fontFeatures: AppTypography.tabularFeatures,
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 10),
                ClipRRect(
                  borderRadius: AppRadii.radiusFull,
                  child: SizedBox(
                    height: 5,
                    child: ColoredBox(
                      color: colors.foreground.withValues(alpha: 0.10),
                      child: LayoutBuilder(
                        builder: (context, constraints) {
                          final totalW = constraints.maxWidth;
                          final instW = totalW * instFrac;
                          final convW = math.max(
                            0.0,
                            math.min(totalW * convFrac, totalW - instW),
                          );
                          return Row(
                            children: [
                              if (instW > 0)
                                Container(
                                  width: instW,
                                  height: 5,
                                  color: instructionsColor,
                                ),
                              if (convW > 0)
                                Container(
                                  width: convW,
                                  height: 5,
                                  color: conversationColor,
                                ),
                            ],
                          );
                        },
                      ),
                    ),
                  ),
                ),
                const SizedBox(height: 12),
                _PopoverLegendRow(
                  label: 'Instructions and tools',
                  value: ContextStats.formatCompactTokens(
                    stats.instructionsTokens,
                  ),
                  dotColor: instructionsColor,
                  hollow: false,
                ),
                const SizedBox(height: 6),
                _PopoverLegendRow(
                  label: 'Conversation',
                  value: ContextStats.formatCompactTokens(
                    stats.conversationTokens,
                  ),
                  dotColor: conversationColor,
                  hollow: false,
                ),
                const SizedBox(height: 6),
                _PopoverLegendRow(
                  label: 'Free',
                  value: ContextStats.formatCompactTokens(
                    stats.freeTokens,
                  ),
                  dotColor: colors.foreground.withValues(alpha: 0.32),
                  hollow: true,
                  mutedValue: true,
                ),
              ] else
                Text(
                  'Context window unavailable',
                  style: TextStyle(
                    fontSize: 12.5,
                    color: colors.mutedForeground,
                  ),
                ),
              if (m != null || cached != null) ...[
                const SizedBox(height: 12),
                const AppDivider(),
                const SizedBox(height: 10),
                Text(
                  'Usage',
                  style: TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w500,
                    color: colors.mutedForeground,
                  ),
                ),
                const SizedBox(height: 6),
                if (m != null) ...[
                  _PopoverMetricRow(
                    label: 'Turns / tool calls',
                    value: '${m.turnCount} / ${m.toolCalls}',
                  ),
                  if (tps != null) ...[
                    const SizedBox(height: 5),
                    _PopoverMetricRow(
                      label: 'Output speed',
                      value: '${tps.toStringAsFixed(1)} tok/s',
                    ),
                  ],
                  if (lastMs != null) ...[
                    const SizedBox(height: 5),
                    _PopoverMetricRow(
                      label: 'Last turn',
                      value: '$lastMs ms',
                    ),
                  ],
                  const SizedBox(height: 5),
                  _PopoverMetricRow(
                    label: 'Prompt / completion',
                    value:
                        '${ContextStats.formatCompactTokens(m.sessionPromptTokens)} / '
                        '${ContextStats.formatCompactTokens(m.sessionCompletionTokens)}',
                  ),
                  const SizedBox(height: 5),
                  _PopoverMetricRow(
                    label: 'Total tokens',
                    value: ContextStats.formatCompactTokens(
                      m.sessionTotalTokens,
                    ),
                  ),
                ],
                if (cached != null) ...[
                  if (m != null) const SizedBox(height: 5),
                  _PopoverMetricRow(
                    label: 'Cached prompt',
                    value: ContextStats.formatCompactTokens(cached),
                  ),
                ],
              ],
              const SizedBox(height: 10),
              const AppDivider(),
              const SizedBox(height: 6),
              Row(
                children: [
                  CopyButton(
                    text: _snapshotText(stats),
                    compactLabel: 'Copy diagnostics',
                    iconSize: 13.0,
                  ),
                  const Spacer(),
                  if (onOpenFullDiagnostics != null)
                    InkWell(
                      borderRadius: AppRadii.radiusSm,
                      hoverColor: colors.hoverSurface,
                      onTap: onOpenFullDiagnostics,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 3,
                        ),
                        child: Text(
                          'Details',
                          style: TextStyle(
                            fontSize: 12,
                            fontWeight: FontWeight.w500,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _PopoverLegendRow extends StatelessWidget {
  const _PopoverLegendRow({
    required this.label,
    required this.value,
    required this.dotColor,
    required this.hollow,
    this.mutedValue = false,
  });

  final String label;
  final String value;
  final Color dotColor;
  final bool hollow;
  final bool mutedValue;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Row(
      children: [
        Container(
          width: 7,
          height: 7,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: hollow ? Colors.transparent : dotColor,
            border: hollow ? Border.all(color: dotColor, width: 1.25) : null,
          ),
        ),
        const SizedBox(width: 8),
        Expanded(
          child: Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 12.5,
              color: colors.foreground.withValues(alpha: 0.88),
            ),
          ),
        ),
        const SizedBox(width: 8),
        Text(
          value,
          style: TextStyle(
            fontSize: 12.5,
            color: mutedValue ? colors.mutedForeground : colors.foreground,
            fontFeatures: AppTypography.tabularFeatures,
          ),
        ),
      ],
    );
  }
}

class _PopoverMetricRow extends StatelessWidget {
  const _PopoverMetricRow({
    required this.label,
    required this.value,
  });

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Row(
      children: [
        Expanded(
          child: Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 12,
              color: colors.mutedForeground,
            ),
          ),
        ),
        const SizedBox(width: 8),
        Text(
          value,
          style: TextStyle(
            fontSize: 12,
            color: colors.foreground,
            fontFeatures: AppTypography.tabularFeatures,
          ),
        ),
      ],
    );
  }
}

class ContextProgressButton extends StatefulWidget {
  const ContextProgressButton({
    super.key,
    this.buttonKey,
    this.contextBreakdown,
    required this.onTap,
  });

  final Key? buttonKey;
  final Map<String, dynamic>? contextBreakdown;
  final VoidCallback onTap;

  @override
  State<ContextProgressButton> createState() => _ContextProgressButtonState();
}

class _ContextProgressButtonState extends State<ContextProgressButton> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final stats = ContextStats.fromBreakdown(widget.contextBreakdown);
    final fraction = stats.fraction;
    final est = stats.estimatedTokens;
    final win = stats.windowTokens;
    final tooltip = (fraction != null && est != null && win != null)
        ? 'Context: ${(fraction * 100).round()}% '
              '(${ContextStats.formatTokens(est)} / '
              '${ContextStats.formatTokens(win)}) · Diagnostics'
        : 'Session diagnostics';

    final arcColor = fraction == null
        ? colors.mutedForeground
        : fraction >= 0.90
        ? colors.destructive
        : fraction >= 0.70
        ? colors.warning
        : colors.foreground.withValues(alpha: 0.78);

    return Tooltip(
      message: tooltip,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: GestureDetector(
          key: widget.buttonKey,
          behavior: HitTestBehavior.opaque,
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 120),
            curve: Curves.easeOut,
            width: 28,
            height: 28,
            decoration: BoxDecoration(
              color: _hovered ? colors.hoverSurface : Colors.transparent,
              shape: BoxShape.circle,
            ),
            child: Center(
              child: ContextRing(
                fraction: fraction,
                size: 17,
                strokeWidth: 2.0,
                trackColor: colors.foreground.withValues(alpha: 0.14),
                arcColor: arcColor,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class ContextRing extends StatelessWidget {
  const ContextRing({
    super.key,
    required this.fraction,
    required this.size,
    required this.strokeWidth,
    required this.trackColor,
    required this.arcColor,
    this.centerDotColor,
  });

  final double? fraction;
  final double size;
  final double strokeWidth;
  final Color trackColor;
  final Color arcColor;
  final Color? centerDotColor;

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      size: Size.square(size),
      painter: _ContextRingPainter(
        fraction: fraction,
        strokeWidth: strokeWidth,
        trackColor: trackColor,
        arcColor: arcColor,
        centerDotColor: centerDotColor,
      ),
    );
  }
}

class _ContextRingPainter extends CustomPainter {
  const _ContextRingPainter({
    required this.fraction,
    required this.strokeWidth,
    required this.trackColor,
    required this.arcColor,
    this.centerDotColor,
  });

  final double? fraction;
  final double strokeWidth;
  final Color trackColor;
  final Color arcColor;
  final Color? centerDotColor;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width / 2, size.height / 2);
    final radius = (math.min(size.width, size.height) - strokeWidth) / 2;

    final trackPaint = Paint()
      ..color = trackColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth;
    canvas.drawCircle(center, radius, trackPaint);

    final f = fraction;
    if (f == null) {
      if (centerDotColor != null) {
        final dotPaint = Paint()
          ..color = centerDotColor!
          ..style = PaintingStyle.fill;
        canvas.drawCircle(center, 1.5, dotPaint);
      }
      return;
    }

    if (f > 0) {
      final arcPaint = Paint()
        ..color = arcColor
        ..style = PaintingStyle.stroke
        ..strokeWidth = strokeWidth
        ..strokeCap = StrokeCap.round;
      canvas.drawArc(
        Rect.fromCircle(center: center, radius: radius),
        -math.pi / 2,
        2 * math.pi * f.clamp(0.0, 1.0),
        false,
        arcPaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant _ContextRingPainter oldDelegate) {
    return oldDelegate.fraction != fraction ||
        oldDelegate.strokeWidth != strokeWidth ||
        oldDelegate.trackColor != trackColor ||
        oldDelegate.arcColor != arcColor ||
        oldDelegate.centerDotColor != centerDotColor;
  }
}
