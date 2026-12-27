import 'package:material_ui/material_ui.dart';

import '../api/protocol_models.dart';
import '../theme/app_theme.dart';
import '../ui/widgets/context_ring.dart';
import '../ui/widgets/copy_button.dart';
import '../ui/widgets/key_value_row.dart';
import '../ui/widgets/settings_group.dart';
import '../ui/widgets/shells.dart';
import 'shell_shortcuts.dart';

class ProviderInfo {
  const ProviderInfo({
    this.provider,
    this.model,
    this.backendType,
    this.acpPreset,
    this.baseUrl,
    this.adapter,
  });

  final String? provider;
  final String? model;
  final String? backendType;
  final String? acpPreset;
  final String? baseUrl;
  final String? adapter;

  bool get hasAny =>
      provider != null ||
      model != null ||
      backendType != null ||
      baseUrl != null ||
      adapter != null;

  List<(String label, String value)> get rows {
    final result = <(String, String)>[];
    if (provider != null && provider!.isNotEmpty) {
      result.add(('Provider', provider!));
    }
    if (model != null && model!.isNotEmpty) {
      result.add(('Model', model!));
    }
    if (adapter != null && adapter!.isNotEmpty) {
      result.add(('Adapter', adapter!));
    }
    if (backendType != null && backendType != 'native') {
      result.add(('Backend', backendType!));
    }
    if (acpPreset != null && acpPreset!.isNotEmpty) {
      result.add(('ACP preset', acpPreset!));
    }
    if (baseUrl != null && baseUrl!.isNotEmpty) {
      result.add(('Base URL', baseUrl!));
    }
    return result;
  }
}

Future<void> showDiagnoseDialog(
  BuildContext context, {
  required String title,
  String? subtitle,
  required AgentTurnMetrics metrics,
  required Map<String, dynamic>? contextBreakdown,
  required bool isRunning,
  List<(String label, String value)> extraRows = const [],
  ProviderInfo? providerInfo,
}) {
  return showDialog<void>(
    context: context,
    builder: (_) => DiagnoseDialog(
      title: title,
      subtitle: subtitle,
      metrics: metrics,
      contextBreakdown: contextBreakdown,
      isRunning: isRunning,
      extraRows: extraRows,
      providerInfo: providerInfo,
    ),
  );
}

String _diagnoseSnapshotText({
  required String title,
  required bool isRunning,
  required AgentTurnMetrics metrics,
  required int? ctxEst,
  required int? ctxWindow,
  required List<(String label, String value)> extraRows,
  ProviderInfo? providerInfo,
}) {
  final buf = StringBuffer()
    ..writeln(title)
    ..writeln('status: ${isRunning ? "running" : "idle"}')
    ..writeln('turns: ${metrics.turnCount}')
    ..writeln('tool_calls: ${metrics.toolCalls}')
    ..writeln('prompt_tokens: ${metrics.sessionPromptTokens}')
    ..writeln('completion_tokens: ${metrics.sessionCompletionTokens}')
    ..writeln('total_tokens: ${metrics.sessionTotalTokens}')
    ..writeln(
      'output_speed: ${metrics.tokensPerSec != null ? "${metrics.tokensPerSec!.toStringAsFixed(1)} tok/s" : "n/a"}',
    )
    ..writeln(
      'last_turn_ms: ${metrics.lastTurnMs != null ? "${metrics.lastTurnMs} ms" : "n/a"}',
    );
  if (ctxEst != null || ctxWindow != null) {
    buf.writeln('context: ${ctxEst ?? "n/a"} / ${ctxWindow ?? "n/a"}');
  }
  if (providerInfo != null && providerInfo.hasAny) {
    for (final row in providerInfo.rows) {
      buf.writeln('${row.$1}: ${row.$2}');
    }
  }
  for (final row in extraRows) {
    buf.writeln('${row.$1}: ${row.$2}');
  }
  return buf.toString().trimRight();
}

class DiagnoseDialog extends StatelessWidget {
  const DiagnoseDialog({
    super.key,
    required this.title,
    this.subtitle,
    required this.metrics,
    required this.contextBreakdown,
    required this.isRunning,
    this.extraRows = const [],
    this.providerInfo,
  });

  final String title;
  final String? subtitle;
  final AgentTurnMetrics metrics;
  final Map<String, dynamic>? contextBreakdown;
  final bool isRunning;
  final List<(String label, String value)> extraRows;
  final ProviderInfo? providerInfo;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final stats = ContextStats.fromBreakdown(contextBreakdown);
    final pct = stats.fraction;
    final ctxEst = stats.estimatedTokens;
    final ctxWindow = stats.windowTokens;
    final barColor = pct == null
        ? colors.foreground
        : pct >= 0.90
        ? colors.destructive
        : pct >= 0.70
        ? colors.warning
        : colors.foreground;

    final snapshot = _diagnoseSnapshotText(
      title: title,
      isRunning: isRunning,
      metrics: metrics,
      ctxEst: ctxEst,
      ctxWindow: ctxWindow,
      extraRows: extraRows,
      providerInfo: providerInfo,
    );

    final providerRows = providerInfo?.rows ?? const <(String, String)>[];
    final rows = <(String, String)>[
      ('Status', isRunning ? 'running' : 'idle'),
      ('Turns', '${metrics.turnCount}'),
      ('Tool calls', '${metrics.toolCalls}'),
      (
        'Output speed',
        metrics.tokensPerSec != null
            ? '${metrics.tokensPerSec!.toStringAsFixed(1)} tok/s'
            : '—',
      ),
      (
        'Last turn',
        metrics.lastTurnMs != null ? '${metrics.lastTurnMs} ms' : '—',
      ),
      ('Prompt tokens', '${metrics.sessionPromptTokens}'),
      ('Completion tokens', '${metrics.sessionCompletionTokens}'),
      ('Total tokens', '${metrics.sessionTotalTokens}'),
      ...providerRows,
      ...extraRows,
    ];

    return DialogShell(
      key: const Key('diagnose-dialog'),
      title: title,
      subtitle: subtitle,
      icon: Icons.donut_large_outlined,
      maxWidth: 440,
      maxHeight: 540,
      footer: Row(
        children: [
          CopyButton(
            text: snapshot,
            compactLabel: 'Copy diagnostics',
            iconSize: 13.5,
          ),
          const Spacer(),
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
      child: ListView(
        padding: const EdgeInsets.fromLTRB(22, 16, 22, 18),
        children: [
          if (pct != null && ctxEst != null && ctxWindow != null) ...[
            Container(
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: AppRadii.radiusLg,
                border: Border.all(color: colors.hairline),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    children: [
                      ContextRing(
                        fraction: pct,
                        size: 42,
                        strokeWidth: 4,
                        trackColor: colors.foreground.withValues(alpha: 0.12),
                        arcColor: barColor,
                      ),
                      const SizedBox(width: 14),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              '${(pct * 100).round()}%',
                              style: TextStyle(
                                fontSize: 19,
                                fontWeight: FontWeight.w600,
                                letterSpacing: -0.4,
                                color: barColor,
                                fontFeatures: AppTypography.tabularFeatures,
                              ),
                            ),
                            const SizedBox(height: 2),
                            Text(
                              '${ContextStats.formatTokens(ctxEst)} / '
                              '${ContextStats.formatTokens(ctxWindow)} tokens',
                              style: AppTypography.monoStyle(
                                13.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  ClipRRect(
                    borderRadius: AppRadii.radiusFull,
                    child: SizedBox(
                      height: 4,
                      child: LinearProgressIndicator(
                        value: pct,
                        backgroundColor: colors.foreground.withValues(
                          alpha: 0.10,
                        ),
                        valueColor: AlwaysStoppedAnimation<Color>(barColor),
                      ),
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(height: 14),
          ],
          for (var i = 0; i < rows.length; i++)
            KeyValueRow(
              label: rows[i].$1,
              value: rows[i].$2,
              monospace: true,
              labelWidth: 140,
              showDivider: i < rows.length - 1,
            ),
        ],
      ),
    );
  }
}

class ShortcutsHelpDialog extends StatelessWidget {
  const ShortcutsHelpDialog({super.key});

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final groups = shellShortcutGroups();
    return DialogShell(
      title: 'Keyboard Shortcuts',
      icon: Icons.keyboard_outlined,
      maxWidth: 480,
      maxHeight: 520,
      footer: Align(
        alignment: Alignment.centerRight,
        child: TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Close'),
        ),
      ),
      child: ListView(
        padding: const EdgeInsets.all(AppSpacing.lg),
        children: [
          for (var g = 0; g < groups.length; g++) ...[
            if (g > 0) const SizedBox(height: AppSpacing.md),
            Text(
              groups[g].title.toUpperCase(),
              style: AppTypography.sectionLabelStyle(colors.mutedForeground),
            ),
            const SizedBox(height: 6),
            for (final item in groups[g].entries)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 4),
                child: Row(
                  children: [
                    KeycapBadge(keys: item.keys),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Text(
                        item.action,
                        style: const TextStyle(fontSize: 14),
                      ),
                    ),
                  ],
                ),
              ),
          ],
        ],
      ),
    );
  }
}
