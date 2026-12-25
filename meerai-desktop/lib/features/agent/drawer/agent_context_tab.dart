import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/app_card.dart';
import '../../../ui/widgets/app_icons.dart';
import '../../../ui/widgets/key_value_row.dart';
import '../../../ui/widgets/stat_strip.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../agent_controller.dart';

class AgentContextTab extends StatefulWidget {
  const AgentContextTab({super.key, required this.controller});

  final AgentController controller;

  @override
  State<AgentContextTab> createState() => _ContextTabState();
}

class _ContextTabState extends State<AgentContextTab> {
  bool _showRaw = false;

  static const Map<String, String> _knownLabels = {
    'inputTokens': 'Input',
    'input_tokens': 'Input',
    'outputTokens': 'Output',
    'output_tokens': 'Output',
    'totalTokens': 'Total',
    'total_tokens': 'Total',
    'cacheReadTokens': 'Cache read',
    'cache_read_input_tokens': 'Cache read',
    'cache_read_tokens': 'Cache read',
    'cacheWriteTokens': 'Cache write',
    'cache_write_input_tokens': 'Cache write',
    'cache_write_tokens': 'Cache write',
    'systemTokens': 'System prompt',
    'system_prompt_tokens': 'System prompt',
    'system_tokens': 'System prompt',
    'historyTokens': 'Conversation',
    'conversation_tokens': 'Conversation',
    'history_tokens': 'Conversation',
    'toolTokens': 'Tool results',
    'tool_output_tokens': 'Tool results',
    'tool_tokens': 'Tool results',
    'contextWindowTokens': 'Window limit',
    'context_window_tokens': 'Window limit',
    'estimatedTotalTokens': 'Estimated total',
    'estimated_total_tokens': 'Estimated total',
    'estCostUsd': 'Estimated cost',
    'est_cost_usd': 'Estimated cost',
  };

  String _formatTokens(num? raw) {
    if (raw == null) return '0';
    final n = raw.toDouble();
    if (n >= 1000000) return '${(n / 1000000).toStringAsFixed(1)}M';
    if (n >= 1000) return '${(n / 1000).toStringAsFixed(1)}k';
    return raw.round().toString();
  }

  String _formatValue(String key, Object? value) {
    if (key.toLowerCase().contains('cost') && value is num) {
      return '\$${value.toStringAsFixed(4)}';
    }
    if (value is num) return _formatTokens(value);
    return '$value';
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final usage = widget.controller.activeSession?.usage ?? const {};
    final metrics =
        widget.controller.activeSession?.metrics ?? const AgentTurnMetrics();
    final ctx = widget.controller.contextBreakdown ?? const {};
    final ctxWindow =
        (ctx['contextWindowTokens'] as num?)?.toInt() ??
        (ctx['context_window_tokens'] as num?)?.toInt();
    final ctxEst =
        (ctx['estimatedTotalTokens'] as num?)?.toInt() ??
        (ctx['estimated_total_tokens'] as num?)?.toInt();
    final pct = (ctxWindow != null && ctxWindow > 0 && ctxEst != null)
        ? (ctxEst / ctxWindow).clamp(0.0, 1.0)
        : null;
    final barColor = pct == null
        ? colors.activeAccent
        : pct >= 0.9
        ? colors.destructive
        : pct >= 0.7
        ? colors.warning
        : colors.activeAccent;

    final friendlyRows = <({String label, String value})>[];
    final seenLabels = <String>{};
    final rawRows = <({String key, String value})>[];

    void ingest(Map<String, dynamic> map) {
      for (final entry in map.entries) {
        final label = _knownLabels[entry.key];
        final formatted = _formatValue(entry.key, entry.value);
        if (label != null && seenLabels.add(label)) {
          friendlyRows.add((label: label, value: formatted));
        } else if (label == null) {
          rawRows.add((key: entry.key, value: '${entry.value}'));
        }
      }
    }

    ingest(usage);
    ingest(ctx);

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        AppCard(
          title: pct != null
              ? 'Context window · ${(pct * 100).round()}% used'
              : 'Context window',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (pct != null) ...[
                ClipRRect(
                  borderRadius: AppRadii.radiusFull,
                  child: SizedBox(
                    height: 6,
                    child: LinearProgressIndicator(
                      value: pct,
                      backgroundColor: colors.muted,
                      valueColor: AlwaysStoppedAnimation<Color>(barColor),
                    ),
                  ),
                ),
                const SizedBox(height: 8),
                Text(
                  '${_formatTokens(ctxEst)} of ${_formatTokens(ctxWindow)} tokens',
                  style: TextStyle(
                    fontSize: 12.5,
                    color: colors.mutedForeground,
                    fontFeatures: AppTypography.tabularFeatures,
                  ),
                ),
              ] else
                Text(
                  'Send a message to inspect token usage for this session.',
                  style: TextStyle(
                    fontSize: 12.5,
                    color: colors.mutedForeground,
                  ),
                ),
            ],
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        StatStrip(
          items: [
            StatItem(
              label: 'Total tokens',
              value: _formatTokens(metrics.sessionTotalTokens),
            ),
            StatItem(label: 'Turns', value: '${metrics.turnCount}'),
            StatItem(label: 'Tool calls', value: '${metrics.toolCalls}'),
          ],
        ),
        if (friendlyRows.isNotEmpty) ...[
          const SizedBox(height: AppSpacing.md),
          AppCard(
            title: 'Breakdown',
            padding: const EdgeInsets.symmetric(
              horizontal: AppSpacing.md,
              vertical: 6,
            ),
            child: Column(
              children: [
                for (var i = 0; i < friendlyRows.length; i++)
                  KeyValueRow(
                    label: friendlyRows[i].label,
                    value: friendlyRows[i].value,
                    monospace: true,
                    labelWidth: 132,
                    showDivider: i < friendlyRows.length - 1,
                  ),
              ],
            ),
          ),
        ],
        if (rawRows.isNotEmpty) ...[
          const SizedBox(height: AppSpacing.md),
          TapSurface(
            borderRadius: AppRadii.radiusSm,
            onTap: () => setState(() => _showRaw = !_showRaw),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 6),
              child: Row(
                children: [
                  ChevronIcon.disclosure(
                    expanded: _showRaw,
                    size: 15,
                    color: colors.mutedForeground,
                  ),
                  const SizedBox(width: 4),
                  Text(
                    'Raw diagnostics (${rawRows.length})',
                    style: TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w500,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
            ),
          ),
          if (_showRaw) ...[
            const SizedBox(height: AppSpacing.xs),
            AppCard(
              padding: const EdgeInsets.symmetric(
                horizontal: AppSpacing.md,
                vertical: 6,
              ),
              child: Column(
                children: [
                  for (var i = 0; i < rawRows.length; i++)
                    KeyValueRow(
                      label: rawRows[i].key,
                      value: rawRows[i].value,
                      monospace: true,
                      labelWidth: 140,
                      showDivider: i < rawRows.length - 1,
                    ),
                ],
              ),
            ),
          ],
        ],
      ],
    );
  }
}

