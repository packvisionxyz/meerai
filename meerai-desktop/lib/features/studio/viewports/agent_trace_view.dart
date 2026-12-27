import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';

class AgentTraceView extends StatefulWidget {
  const AgentTraceView({
    super.key,
    required this.client,
    required this.projectId,
    required this.assets,
    this.initialTrace,
    this.initialAssetId,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioAssetInfo> assets;
  final OtelTraceInfo? initialTrace;
  final String? initialAssetId;

  @override
  State<AgentTraceView> createState() => _AgentTraceViewState();
}

class _AgentTraceViewState extends State<AgentTraceView> {
  OtelTraceInfo? _trace;
  String? _selectedTraceId;
  String? _error;

  @override
  void initState() {
    super.initState();
    _trace = widget.initialTrace;
    final initialId = widget.initialAssetId;
    if (initialId != null && initialId.isNotEmpty && widget.initialTrace == null) {
      _selectedTraceId = initialId;
      unawaited(_loadTrace(initialId));
    }
  }

  @override
  void didUpdateWidget(covariant AgentTraceView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final initialId = widget.initialAssetId;
    if (initialId != null &&
        initialId != oldWidget.initialAssetId &&
        initialId != _selectedTraceId) {
      _selectedTraceId = initialId;
      unawaited(_loadTrace(initialId));
    }
  }

  Future<void> _loadTrace(String assetId) async {
    final client = widget.client;
    if (client == null) return;
    try {
      final info = await client.inspectOtelTrace(widget.projectId, assetId);
      if (!mounted) return;
      setState(() {
        _trace = info;
        _selectedTraceId = assetId;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final traceAssets = widget.assets
        .where((a) => a.kind == 'otel_trace')
        .toList(growable: false);
    final t = _trace;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                'OpenTelemetry GenAI Trace Flamegraph',
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            if (traceAssets.isNotEmpty)
              SizedBox(
                width: 180,
                child: Select<String>(
                  dense: true,
                  hint: 'Select trace',
                  value: _selectedTraceId,
                  options: traceAssets
                      .map(
                        (a) => SelectOption(
                          value: a.id,
                          label: a.fileName,
                        ),
                      )
                      .toList(growable: false),
                  onChanged: (id) {
                    if (id != null) unawaited(_loadTrace(id));
                  },
                ),
              ),
          ],
        ),
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        const SizedBox(height: 10),
        if (t != null) ...[
          Text(
            'Duration: ${t.totalDurationMs} ms • Tokens: ${t.inputTokens} in / ${t.outputTokens} out • Cache hit: ${t.cacheHitPct.toStringAsFixed(1)}%',
            style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
          ),
          const SizedBox(height: 10),
          Expanded(
            child: ListView.builder(
              itemCount: t.spans.length,
              itemBuilder: (context, idx) {
                final sp = t.spans[idx];
                final dur = (sp.endTimeMs - sp.startTimeMs).clamp(0, 1 << 30);
                final frac = t.totalDurationMs > 0
                    ? (dur / t.totalDurationMs).clamp(0.05, 1.0)
                    : 1.0;
                return Container(
                  key: Key('ai-trace-span-${sp.spanId}'),
                  margin: const EdgeInsets.only(bottom: 6),
                  padding: const EdgeInsets.all(8),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(5),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        '${sp.name} ($dur ms)',
                        style: TextStyle(
                          fontSize: 12.5,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                      const SizedBox(height: 4),
                      FractionallySizedBox(
                        widthFactor: frac,
                        child: Container(
                          height: 8,
                          decoration: BoxDecoration(
                            color: colors.primary,
                            borderRadius: BorderRadius.circular(4),
                          ),
                        ),
                      ),
                    ],
                  ),
                );
              },
            ),
          ),
        ] else
          Expanded(
            child: Center(
              child: Text(
                'Index a .otel.json file to inspect gen_ai.* spans and cache hit ratios.',
                style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
              ),
            ),
          ),
      ],
    );
  }
}
