import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class McpLabView extends StatefulWidget {
  const McpLabView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialProbe,
    this.refreshRevision = 0,
  });

  final StudioApiClient? client;
  final String projectId;
  final McpLabProbeInfo? initialProbe;
  final int refreshRevision;

  @override
  State<McpLabView> createState() => _McpLabViewState();
}

class _McpLabViewState extends State<McpLabView> {
  final TextEditingController _toolDescCtrl = TextEditingController(
    text: 'Search indexed project docs.',
  );
  final TextEditingController _appCtrl = TextEditingController(
    text: '<div class="card">Hello MCP App</div>',
  );
  McpLabProbeInfo? _probe;
  String? _error;

  @override
  void initState() {
    super.initState();
    _probe = widget.initialProbe;
  }

  @override
  void didUpdateWidget(covariant McpLabView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId ||
        oldWidget.refreshRevision != widget.refreshRevision) {
      setState(() {
        _probe = widget.initialProbe;
        _error = null;
      });
    }
  }

  @override
  void dispose() {
    _toolDescCtrl.dispose();
    _appCtrl.dispose();
    super.dispose();
  }

  Future<void> _runProbe() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.probeMcpLab(
        widget.projectId,
        server: 'lab-preview',
        tokenBudget: 1000,
        tools: [
          {
            'name': 'search_docs',
            'description': _toolDescCtrl.text,
            'schema_json': '{}',
          },
        ],
        appPayload: _appCtrl.text,
      );
      if (!mounted) return;
      setState(() {
        _probe = res;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final p = _probe;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                'MCP Lab & MCP Apps Sandbox',
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            FilledButton(
              key: const Key('ai-mcp-probe-btn'),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_runProbe()),
              child: const Text('Audit & Sanitize'),
            ),
          ],
        ),
        const SizedBox(height: 10),
        TextField(
          controller: _toolDescCtrl,
          decoration: const InputDecoration(
            labelText: 'Tool description (max 160 bytes)',
            border: OutlineInputBorder(),
            isDense: true,
          ),
        ),
        const SizedBox(height: 8),
        SizedBox(
          height: 84,
          child: TextField(
            controller: _appCtrl,
            maxLines: null,
            expands: true,
            style: const TextStyle(fontFamily: 'monospace', fontSize: 12.5),
            decoration: const InputDecoration(
              labelText: 'MCP Apps HTML payload',
              border: OutlineInputBorder(),
            ),
          ),
        ),
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        ],
        const SizedBox(height: 12),
        Expanded(
          child: Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: colors.card,
              border: Border.all(color: colors.hairline),
              borderRadius: BorderRadius.circular(6),
            ),
            child: p == null
                ? Text(
                    'Run Audit & Sanitize to check LazyToolset token budgets and strip unsafe scripts.',
                    style: TextStyle(
                      fontSize: 13.0,
                      color: colors.mutedForeground,
                    ),
                  )
                : Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          StatusBadge(
                            label: p.withinBudget
                                ? 'Within Budget'
                                : 'Budget Warning',
                          ),
                          const SizedBox(width: 8),
                          Flexible(
                            child: Text(
                              '${p.totalEstimatedTokens} / ${p.tokenBudget} est tokens • Stripped ${p.strippedItems} unsafe items',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 12.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      if (p.flaggedTools.isNotEmpty)
                        Text(
                          'Flagged tools: ${p.flaggedTools.join(', ')}',
                          style: TextStyle(
                            fontSize: 12.5,
                            color: colors.destructive,
                          ),
                        ),
                      const SizedBox(height: 8),
                      Expanded(
                        child: SingleChildScrollView(
                          child: SelectableText(
                            p.sanitizedAppPayload ?? '',
                            style: const TextStyle(
                              fontFamily: 'monospace',
                              fontSize: 12.5,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
          ),
        ),
      ],
    );
  }
}
