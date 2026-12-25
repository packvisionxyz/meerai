import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';

class DesignTokensView extends StatefulWidget {
  const DesignTokensView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialExport,
  });

  final StudioApiClient? client;
  final String projectId;
  final String? initialExport;

  @override
  State<DesignTokensView> createState() => _DesignTokensViewState();
}

class _DesignTokensViewState extends State<DesignTokensView> {
  final TextEditingController _tokensCtrl = TextEditingController(
    text:
        '{"color":{"\$type":"color","bg":{"\$value":"#0B0F17"},"fg":{"\$value":"oklch(0.95 0.01 240)"},"accent":{"\$value":"color(display-p3 0.25 0.55 1.0)"}}}',
  );
  String _target = 'flutter';
  String? _exported;
  String? _error;

  @override
  void initState() {
    super.initState();
    _exported = widget.initialExport;
  }

  @override
  void dispose() {
    _tokensCtrl.dispose();
    super.dispose();
  }

  Future<void> _exportTokens() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final code = await client.exportDesignTokens(
        widget.projectId,
        target: _target,
        rawTokens: _tokensCtrl.text,
      );
      if (!mounted) return;
      setState(() {
        _exported = code;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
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
                'W3C DTCG 2025.10 Design Tokens',
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            DropdownButton<String>(
              value: _target,
              items: const ['flutter', 'tailwind_react', 'swift_ui', 'compose', 'threejs_canvas_ui']
                  .map((t) => DropdownMenuItem(value: t, child: Text(t)))
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _target = v);
              },
            ),
            const SizedBox(width: 8),
            FilledButton(
              key: const Key('design-tokens-export-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_exportTokens()),
              child: const Text('Export Tokens'),
            ),
          ],
        ),
        if (_error != null)
          Text(
            _error!,
            style: TextStyle(fontSize: 11.5, color: colors.destructive),
          ),
        const SizedBox(height: 10),
        Expanded(
          child: Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _tokensCtrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
                  decoration: const InputDecoration(
                    labelText: '.tokens.json (OKLCH / Display-P3 / Hex)',
                    border: OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Container(
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: SingleChildScrollView(
                    child: SelectableText(
                      _exported ?? 'Export tokens to preview generated code.',
                      style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
                    ),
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
