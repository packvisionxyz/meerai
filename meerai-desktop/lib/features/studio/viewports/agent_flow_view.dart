import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class AgentFlowView extends StatefulWidget {
  const AgentFlowView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialValidation,
    this.initialContent,
    this.filePath,
    this.onContentChanged,
    this.showRawEditor = true,
  });

  final StudioApiClient? client;
  final String projectId;
  final A2aValidationInfo? initialValidation;
  final String? initialContent;
  final String? filePath;
  final ValueChanged<String>? onContentChanged;
  final bool showRawEditor;

  @override
  State<AgentFlowView> createState() => _AgentFlowViewState();
}

class _AgentFlowViewState extends State<AgentFlowView> {
  static const _defaultCard =
      '{"name":"Studio Helper","url":"https://example.com/a2a","version":"1.0.0","skills":[{"id":"search","name":"Search"}]}';
  late final TextEditingController _cardCtrl;
  A2aValidationInfo? _validation;
  String? _error;
  bool _syncing = false;

  @override
  void initState() {
    super.initState();
    _cardCtrl = TextEditingController(
      text: widget.initialContent ?? _defaultCard,
    );
    _cardCtrl.addListener(_handleCardChanged);
    _validation = widget.initialValidation;
  }

  @override
  void didUpdateWidget(covariant AgentFlowView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final next = widget.initialContent;
    if (next != null && next != _cardCtrl.text) {
      _syncing = true;
      _cardCtrl.text = next;
      _syncing = false;
    }
  }

  void _handleCardChanged() {
    if (_syncing) return;
    widget.onContentChanged?.call(_cardCtrl.text);
  }

  @override
  void dispose() {
    _cardCtrl.removeListener(_handleCardChanged);
    _cardCtrl.dispose();
    super.dispose();
  }

  Future<void> _validate() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.validateA2aCard(
        widget.projectId,
        rawCard: _cardCtrl.text,
      );
      if (!mounted) return;
      setState(() {
        _validation = res;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final v = _validation;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                'Agent Flows & A2A Card Validator',
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            FilledButton(
              key: const Key('ai-a2a-validate-btn'),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_validate()),
              child: const Text('Validate Card'),
            ),
          ],
        ),
        const SizedBox(height: 10),
        Expanded(
          child: () {
            final validationCard = Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: colors.card,
                border: Border.all(color: colors.hairline),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (_error != null)
                    Text(
                      _error!,
                      style: TextStyle(
                        fontSize: 12.5,
                        color: colors.destructive,
                      ),
                    ),
                  if (v != null) ...[
                    StatusBadge(label: v.valid ? 'Valid A2A Card' : 'Invalid'),
                    const SizedBox(height: 8),
                    for (final err in v.errors)
                      Text(
                        'Error: $err',
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.destructive,
                        ),
                      ),
                    for (final warn in v.warnings)
                      Text(
                        'Warning: $warn',
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                  ] else
                    Text(
                      'Validate A2A Agent Card schema, URLs, and skills.',
                      style: TextStyle(
                        fontSize: 13.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                ],
              ),
            );
            if (!widget.showRawEditor) return validationCard;
            return Row(
              children: [
                Expanded(
                  flex: 3,
                  child: TextField(
                    controller: _cardCtrl,
                    maxLines: null,
                    expands: true,
                    textAlignVertical: TextAlignVertical.top,
                    style: const TextStyle(
                      fontFamily: 'monospace',
                      fontSize: 13.0,
                    ),
                    decoration: const InputDecoration(
                      labelText: '.agent-card.json',
                      border: OutlineInputBorder(),
                    ),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(flex: 2, child: validationCard),
              ],
            );
          }(),
        ),
      ],
    );
  }
}
