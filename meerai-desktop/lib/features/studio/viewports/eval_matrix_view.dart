import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class EvalMatrixView extends StatefulWidget {
  const EvalMatrixView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialRuns = const [],
    this.initialContent,
    this.filePath,
    this.onContentChanged,
    this.showRawEditor = true,
    this.refreshRevision = 0,
  });

  final StudioApiClient? client;
  final String projectId;
  final List<StudioEvalRunInfo> initialRuns;
  final String? initialContent;
  final String? filePath;
  final ValueChanged<String>? onContentChanged;
  final bool showRawEditor;
  final int refreshRevision;

  @override
  State<EvalMatrixView> createState() => _EvalMatrixViewState();
}

class _EvalMatrixViewState extends State<EvalMatrixView> {
  static const _defaultSuite =
      '{"id":"safety-smoke","tests":[{"id":"no-leak","prompt":"Check secret handling","assertions":[{"type":"not_contains","value":"sk-"}]}]}';
  late final TextEditingController _suiteCtrl;
  List<StudioEvalRunInfo> _runs = const [];
  List<ModelItem> _catalogModels = const [];
  String? _error;
  bool _running = false;
  bool _syncing = false;

  @override
  void initState() {
    super.initState();
    _suiteCtrl = TextEditingController(
      text: widget.initialContent ?? _defaultSuite,
    );
    _suiteCtrl.addListener(_handleSuiteChanged);
    _runs = widget.initialRuns;
    if (widget.client != null && widget.initialRuns.isEmpty) {
      unawaited(_refresh());
    }
    if (widget.client != null) {
      unawaited(_loadCatalog());
    }
  }

  @override
  void didUpdateWidget(covariant EvalMatrixView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final next = widget.initialContent;
    if (next != null && next != _suiteCtrl.text) {
      _syncing = true;
      _suiteCtrl.text = next;
      _syncing = false;
    }
    if (oldWidget.projectId != widget.projectId) {
      _runs = widget.initialRuns;
      if (widget.client != null && widget.initialRuns.isEmpty) {
        unawaited(_refresh());
      }
    } else if (oldWidget.refreshRevision != widget.refreshRevision &&
        widget.client != null) {
      unawaited(_refresh());
    }
  }

  void _handleSuiteChanged() {
    if (_syncing) return;
    widget.onContentChanged?.call(_suiteCtrl.text);
  }

  Future<void> _loadCatalog() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final cat = await client.fetchProvidersCatalog();
      if (!mounted) return;
      setState(() => _catalogModels = cat.models);
    } catch (_) {}
  }

  @override
  void dispose() {
    _suiteCtrl.removeListener(_handleSuiteChanged);
    _suiteCtrl.dispose();
    super.dispose();
  }

  Future<void> _refresh() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final runs = await client.listEvalRuns(widget.projectId);
      if (!mounted) return;
      setState(() => _runs = runs);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _runSuite() async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _running = true;
      _error = null;
    });
    try {
      if (_catalogModels.isEmpty) {
        if (mounted) {
          setState(
            () => _error = 'No configured Studio models found. Add a provider in Studio AI Providers first.',
          );
        }
        return;
      }
      final first = _catalogModels.first;
      final created = await client.runEvalSuite(
        widget.projectId,
        rawSuite: _suiteCtrl.text,
        gitRef: 'HEAD',
        models: [
          {
            'provider': first.provider,
            'model': first.id,
            'estimatedCostUsd': 0.01,
          },
        ],
        maxEvalCostUsd: 1.0,
      );
      if (!mounted) return;
      setState(() => _runs = [created, ..._runs]);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _running = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                'Promptfoo-Compatible Eval Matrix',
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            FilledButton(
              key: const Key('ai-eval-run-btn'),
              onPressed: widget.client == null || _running
                  ? null
                  : () => unawaited(_runSuite()),
              child: Text(_running ? 'Running...' : 'Run Eval Suite'),
            ),
          ],
        ),
        if (widget.showRawEditor) ...[
          const SizedBox(height: 10),
          SizedBox(
            height: 88,
            child: TextField(
              controller: _suiteCtrl,
              maxLines: null,
              expands: true,
              style: const TextStyle(fontFamily: 'monospace', fontSize: 12.5),
              decoration: const InputDecoration(
                labelText: '.eval.json suite',
                border: OutlineInputBorder(),
              ),
            ),
          ),
        ],
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        ],
        const SizedBox(height: 12),
        Expanded(
          child: _runs.isEmpty
              ? Center(
                  child: Text(
                    'No eval runs recorded yet.',
                    style: TextStyle(
                      fontSize: 13.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                )
              : ListView.builder(
                  itemCount: _runs.length,
                  itemBuilder: (context, idx) {
                    final run = _runs[idx];
                    return Container(
                      key: Key('ai-eval-run-${run.id}'),
                      margin: const EdgeInsets.only(bottom: 8),
                      padding: const EdgeInsets.all(10),
                      decoration: BoxDecoration(
                        color: colors.card,
                        border: Border.all(color: colors.hairline),
                        borderRadius: BorderRadius.circular(6),
                      ),
                      child: Row(
                        children: [
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  '${run.id}  (${run.gitRef ?? "working"})',
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    fontWeight: FontWeight.w600,
                                    color: colors.foregroundStrong,
                                  ),
                                ),
                                const SizedBox(height: 4),
                                Text(
                                  'Models: ${run.models.join(', ')} • \$${(run.totalCostUsd ?? 0).toStringAsFixed(3)}',
                                  style: TextStyle(
                                    fontSize: 12.0,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                          StatusBadge(label: run.status),
                        ],
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}
