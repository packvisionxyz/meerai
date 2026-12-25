import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_ai_edit_dialog.dart';

class DesignCanvasView extends StatefulWidget {
  const DesignCanvasView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialAudit,
    this.onRequestAiEdit,
  });

  final StudioApiClient? client;
  final String projectId;
  final DesignAuditInfo? initialAudit;
  final void Function(String prompt, {String? roleId, String? contextLabel})?
  onRequestAiEdit;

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
            SizedBox(
              width: 100,
              child: Select<int>(
                dropdownKey: const Key('design-breakpoint-dropdown'),
                dense: true,
                value: _breakpoint,
                options: const [
                  SelectOption(value: 390, label: '390px'),
                  SelectOption(value: 768, label: '768px'),
                  SelectOption(value: 1280, label: '1280px'),
                  SelectOption(value: 1440, label: '1440px'),
                  SelectOption(value: 1920, label: '1920px'),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _breakpoint = v);
                },
              ),
            ),
            SizedBox(
              width: 120,
              child: Select<String>(
                dense: true,
                value: _wcagTarget,
                options: const [
                  SelectOption(value: 'aa', label: 'WCAG AA'),
                  SelectOption(value: 'aaa', label: 'WCAG AAA'),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _wcagTarget = v);
                },
              ),
            ),
            FilledButton.tonal(
              key: const Key('design-audit-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_runAudit()),
              child: const Text('Audit'),
            ),
            SizedBox(
              width: 165,
              child: Select<String>(
                dense: true,
                value: _exportTarget,
                options: const [
                  SelectOption(value: 'flutter', label: 'Flutter'),
                  SelectOption(value: 'tailwind_react', label: 'Tailwind / React'),
                  SelectOption(value: 'swift_ui', label: 'SwiftUI'),
                  SelectOption(value: 'compose', label: 'Compose'),
                  SelectOption(value: 'threejs_canvas_ui', label: 'Three.js Canvas UI'),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _exportTarget = v);
                },
              ),
            ),
            FilledButton(
              key: const Key('design-export-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_exportCode()),
              child: const Text('Export Code'),
            ),
            if (widget.onRequestAiEdit != null)
              OutlinedButton.icon(
                key: const Key('design-canvas-ai-edit-btn'),
                onPressed: () async {
                  final instruction = await showStudioAiEditDialog(
                    context,
                    title: 'Edit Design Canvas with AI',
                    hintText: 'Describe layout, component, or accessibility changes…',
                    roleId: 'ui-designer',
                    targetPath: 'assets/design/',
                  );
                  if (instruction != null && mounted) {
                    widget.onRequestAiEdit!(
                      instruction,
                      roleId: 'ui-designer',
                      contextLabel: 'Design Canvas',
                    );
                  }
                },
                icon: const Icon(Icons.auto_awesome_outlined, size: 14),
                label: const Text('Edit with AI'),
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
