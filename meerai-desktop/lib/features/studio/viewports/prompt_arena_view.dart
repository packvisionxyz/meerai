import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';

class PromptArenaView extends StatefulWidget {
  const PromptArenaView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialResult,
    this.initialContent,
    this.filePath,
    this.onContentChanged,
    this.showRawEditor = true,
  });

  final StudioApiClient? client;
  final String projectId;
  final ArenaRunResult? initialResult;
  final String? initialContent;
  final String? filePath;
  final ValueChanged<String>? onContentChanged;
  final bool showRawEditor;

  @override
  State<PromptArenaView> createState() => _PromptArenaViewState();
}

class _PromptArenaViewState extends State<PromptArenaView> {
  static const _defaultPrompt =
      'id: triage\nsystem: "You are a concise assistant."\nuser: "Classify: {{ticket}}"\nvariables:\n  - name: ticket\n    required: true\n';
  late final TextEditingController _promptCtrl;
  final TextEditingController _varCtrl = TextEditingController(
    text: 'User cannot reset password',
  );
  final TextEditingController _budgetCtrl = TextEditingController(text: '0.25');
  ArenaRunResult? _result;
  String? _error;
  bool _running = false;
  bool _syncing = false;
  String _sdkTarget = 'typescript';
  String? _sdkCode;
  List<ModelItem> _catalogModels = const [];

  @override
  void initState() {
    super.initState();
    _promptCtrl = TextEditingController(
      text: widget.initialContent ?? _defaultPrompt,
    );
    _promptCtrl.addListener(_handlePromptChanged);
    _result = widget.initialResult;
    unawaited(_loadCatalog());
  }

  @override
  void didUpdateWidget(covariant PromptArenaView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final next = widget.initialContent;
    if (next != null && next != _promptCtrl.text) {
      _syncing = true;
      _promptCtrl.text = next;
      _syncing = false;
    }
  }

  void _handlePromptChanged() {
    if (_syncing) return;
    widget.onContentChanged?.call(_promptCtrl.text);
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
    _promptCtrl.removeListener(_handlePromptChanged);
    _promptCtrl.dispose();
    _varCtrl.dispose();
    _budgetCtrl.dispose();
    super.dispose();
  }

  Future<void> _runArena() async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _running = true;
      _error = null;
    });
    try {
      final targetModels = _catalogModels.isNotEmpty
          ? _catalogModels
                .take(3)
                .map(
                  (m) => {
                    'provider': m.provider,
                    'model': m.id,
                    'estimatedCostUsd': 0.03,
                  },
                )
                .toList(growable: false)
          : const <Map<String, dynamic>>[];
      if (targetModels.isEmpty) {
        if (mounted) {
          setState(
            () => _error = 'No configured Studio models found. Add a provider in Studio AI Providers first.',
          );
        }
        return;
      }
      final res = await client.runPromptArena(
        widget.projectId,
        rawPromptYaml: _promptCtrl.text,
        variables: {'ticket': _varCtrl.text},
        maxEvalCostUsd: double.tryParse(_budgetCtrl.text),
        models: targetModels,
      );
      if (!mounted) return;
      setState(() => _result = res);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _running = false);
    }
  }

  Future<void> _previewSdk() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final out = await client.previewAiSdkCodegen(
        widget.projectId,
        target: _sdkTarget,
        rawPromptYaml: _promptCtrl.text,
      );
      if (!mounted) return;
      setState(() {
        _sdkCode = out.code;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final res = _result;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                'Prompt Arena (2–6 models side-by-side)',
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            SizedBox(
              width: 110,
              child: TextField(
                controller: _budgetCtrl,
                decoration: const InputDecoration(hintText: 'Max USD'),
              ),
            ),
            const SizedBox(width: 8),
            SizedBox(
              width: 130,
              child: Select<String>(
                value: _sdkTarget,
                options: const [
                  SelectOption(value: 'typescript', label: 'TypeScript'),
                  SelectOption(value: 'python', label: 'Python'),
                  SelectOption(value: 'rust', label: 'Rust'),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _sdkTarget = v);
                },
              ),
            ),
            const SizedBox(width: 6),
            OutlinedButton(
              key: const Key('ai-arena-codegen-btn'),
              style: AppButtonStyles.fieldOutlined(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_previewSdk()),
              child: const Text('Export SDK'),
            ),
            const SizedBox(width: 6),
            FilledButton(
              key: const Key('ai-arena-run-btn'),
              style: AppButtonStyles.fieldFilled(context),
              onPressed: widget.client == null || _running
                  ? null
                  : () => unawaited(_runArena()),
              child: Text(_running ? 'Running...' : 'Run Arena'),
            ),
          ],
        ),
        const SizedBox(height: 10),
        Row(
          children: [
            if (widget.showRawEditor) ...[
              Expanded(
                flex: 2,
                child: SizedBox(
                  height: 108,
                  child: TextField(
                    controller: _promptCtrl,
                    maxLines: null,
                    expands: true,
                    style: const TextStyle(
                      fontFamily: 'monospace',
                      fontSize: 12.5,
                    ),
                    decoration: const InputDecoration(
                      labelText: '.prompt.yaml',
                      border: OutlineInputBorder(),
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 10),
            ],
            Expanded(
              child: SizedBox(
                height: widget.showRawEditor ? 108 : 56,
                child: TextField(
                  controller: _varCtrl,
                  maxLines: null,
                  expands: true,
                  decoration: const InputDecoration(
                    labelText: 'ticket variable',
                    border: OutlineInputBorder(),
                  ),
                ),
              ),
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        ],
        const SizedBox(height: 12),
        if (res != null && res.budgetStopped)
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: StatusBadge(label: 'Budget cap reached — partial results'),
          ),
        Expanded(
          child: _sdkCode != null
              ? Container(
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: SingleChildScrollView(
                    child: SelectableText(
                      _sdkCode!,
                      style: const TextStyle(
                        fontFamily: 'monospace',
                        fontSize: 12.5,
                      ),
                    ),
                  ),
                )
              : res == null
              ? Center(
                  child: Text(
                    'Run Arena to compare outputs, TTFT, tokens, cache reads, and USD cost.',
                    style: TextStyle(
                      fontSize: 13.0,
                      color: colors.mutedForeground,
                    ),
                  ),
                )
              : Row(
                  children: [
                    for (final out in res.outputs)
                      Expanded(
                        child: Container(
                          margin: const EdgeInsets.only(right: 8),
                          padding: const EdgeInsets.all(10),
                          decoration: BoxDecoration(
                            color: colors.card,
                            border: Border.all(color: colors.hairline),
                            borderRadius: BorderRadius.circular(6),
                          ),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                '${out.provider}/${out.model}',
                                style: TextStyle(
                                  fontSize: 13.0,
                                  fontWeight: FontWeight.w600,
                                  color: colors.foregroundStrong,
                                ),
                              ),
                              const SizedBox(height: 4),
                              Text(
                                'TTFT ${out.ttftMs}ms • ${out.inputTokens}/${out.outputTokens} tok • \$${out.costUsd.toStringAsFixed(3)}',
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                              const SizedBox(height: 8),
                              Expanded(
                                child: SingleChildScrollView(
                                  child: SelectableText(
                                    out.outputText,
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
                ),
        ),
      ],
    );
  }
}
