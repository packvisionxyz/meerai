import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class DesignCanvasView extends StatefulWidget {
  const DesignCanvasView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialAudit,
  });

  final StudioApiClient? client;
  final String projectId;
  final DesignAuditInfo? initialAudit;

  @override
  State<DesignCanvasView> createState() => _DesignCanvasViewState();
}

class _DesignCanvasViewState extends State<DesignCanvasView> {
  final TextEditingController _docCtrl = TextEditingController(
    text:
        '{"id":"landing_page","artboards":[{"id":"main","name":"Main","width":1280,"height":720,"background":"#0B0F17","root":{"id":"hero","kind":"container","direction":"column","padding":24,"children":[{"id":"cta","kind":"button","label":"Get Started","width":160,"height":48,"interactive":true,"background":"#2563EB","foreground":"#FFFFFF"}]}}]}',
  );
  int _breakpoint = 1280;
  String _wcagTarget = 'aa';
  String _exportTarget = 'flutter';
  DesignAuditInfo? _audit;
  String? _exported;
  String? _error;

  @override
  void initState() {
    super.initState();
    _audit = widget.initialAudit;
  }

  @override
  void dispose() {
    _docCtrl.dispose();
    super.dispose();
  }

  Future<void> _runAudit() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.auditDesign(
        widget.projectId,
        wcagTarget: _wcagTarget,
        rawDesign: _docCtrl.text,
      );
      if (!mounted) return;
      setState(() {
        _audit = res;
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _exportCode() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final code = await client.exportDesignCode(
        widget.projectId,
        target: _exportTarget,
        rawDesign: _docCtrl.text,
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
    final audit = _audit;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            DropdownButton<int>(
              key: const Key('design-breakpoint-dropdown'),
              value: _breakpoint,
              items: const [390, 768, 1280, 1440, 1920]
                  .map((w) => DropdownMenuItem(value: w, child: Text('${w}px')))
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _breakpoint = v);
              },
            ),
            DropdownButton<String>(
              value: _wcagTarget,
              items: const ['aa', 'aaa']
                  .map(
                    (t) => DropdownMenuItem(
                      value: t,
                      child: Text('WCAG ${t.toUpperCase()}'),
                    ),
                  )
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _wcagTarget = v);
              },
            ),
            FilledButton.tonal(
              key: const Key('design-audit-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_runAudit()),
              child: const Text('Audit'),
            ),
            DropdownButton<String>(
              value: _exportTarget,
              items: const ['flutter', 'tailwind_react', 'swift_ui', 'compose', 'threejs_canvas_ui']
                  .map((t) => DropdownMenuItem(value: t, child: Text(t)))
                  .toList(growable: false),
              onChanged: (v) {
                if (v != null) setState(() => _exportTarget = v);
              },
            ),
            FilledButton(
              key: const Key('design-export-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_exportCode()),
              child: const Text('Export Code'),
            ),
          ],
        ),
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(
            _error!,
            style: TextStyle(fontSize: 11.5, color: colors.destructive),
          ),
        ],
        const SizedBox(height: 10),
        Expanded(
          child: Row(
            children: [
              Expanded(
                flex: 3,
                child: TextField(
                  controller: _docCtrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
                  decoration: const InputDecoration(
                    labelText: '.design.json',
                    border: OutlineInputBorder(),
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                flex: 2,
                child: Container(
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: colors.card,
                    border: Border.all(color: colors.hairline),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: ListView(
                    children: [
                      if (audit != null) ...[
                        StatusBadge(
                          label: audit.passed
                              ? 'WCAG ${audit.wcagTarget.toUpperCase()} Passed'
                              : 'Audit Issues (${audit.issues.length})',
                        ),
                        const SizedBox(height: 6),
                        for (final issue in audit.issues)
                          Padding(
                            padding: const EdgeInsets.only(bottom: 4),
                            child: Text(
                              '[${issue.rule}] ${issue.message}',
                              style: TextStyle(
                                fontSize: 11,
                                color: issue.severity == 'error'
                                    ? colors.destructive
                                    : colors.mutedForeground,
                              ),
                            ),
                          ),
                      ],
                      if (_exported != null) ...[
                        const SizedBox(height: 8),
                        SelectableText(
                          _exported!,
                          style: const TextStyle(
                            fontFamily: 'monospace',
                            fontSize: 10.5,
                          ),
                        ),
                      ],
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
