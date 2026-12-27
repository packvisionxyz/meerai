import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_ai_edit_dialog.dart';

Color? _parseHexColor(String? raw, Color fallback) {
  if (raw == null) return fallback;
  final m = RegExp(r'^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$')
      .firstMatch(raw.trim());
  if (m == null) return fallback;
  final hex = m.group(1)!;
  if (hex.length == 6) {
    return Color(int.parse('FF$hex', radix: 16));
  }
  return Color(
    int.parse('${hex.substring(6, 8)}${hex.substring(0, 6)}', radix: 16),
  );
}

class DesignCanvasView extends StatefulWidget {
  const DesignCanvasView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialAudit,
    this.initialContent,
    this.filePath,
    this.onContentChanged,
    this.showRawEditor = true,
    this.onRequestAiEdit,
  });

  final StudioApiClient? client;
  final String projectId;
  final DesignAuditInfo? initialAudit;
  final String? initialContent;
  final String? filePath;
  final ValueChanged<String>? onContentChanged;
  final bool showRawEditor;
  final void Function(String prompt, {String? roleId, String? contextLabel})?
  onRequestAiEdit;

  @override
  State<DesignCanvasView> createState() => _DesignCanvasViewState();
}

class _DesignCanvasViewState extends State<DesignCanvasView> {
  static const _defaultDesign =
      '{"id":"landing_page","artboards":[{"id":"main","name":"Main","width":1280,"height":720,"background":"#0B0F17","root":{"id":"hero","kind":"container","direction":"column","padding":24,"children":[{"id":"cta","kind":"button","label":"Get Started","width":160,"height":48,"interactive":true,"background":"#2563EB","foreground":"#FFFFFF"}]}}]}';
  late final TextEditingController _docCtrl;
  int _breakpoint = 1280;
  String _wcagTarget = 'aa';
  String _exportTarget = 'flutter';
  DesignAuditInfo? _audit;
  String? _exported;
  String? _error;
  bool _syncing = false;

  @override
  void initState() {
    super.initState();
    _docCtrl = TextEditingController(
      text: widget.initialContent ?? _defaultDesign,
    );
    _docCtrl.addListener(_handleChanged);
    _audit = widget.initialAudit;
  }

  @override
  void didUpdateWidget(covariant DesignCanvasView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final next = widget.initialContent;
    if (next != null && next != _docCtrl.text) {
      _syncing = true;
      _docCtrl.text = next;
      _syncing = false;
    }
  }

  void _handleChanged() {
    if (_syncing) return;
    widget.onContentChanged?.call(_docCtrl.text);
    if (mounted) setState(() {});
  }

  @override
  void dispose() {
    _docCtrl.removeListener(_handleChanged);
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

  Widget _buildDesignNode(Map<String, dynamic> node, AppColors colors) {
    final kind = node['kind']?.toString() ?? 'container';
    final label = node['label']?.toString() ?? node['text']?.toString();
    final bg = _parseHexColor(
      node['background']?.toString(),
      Colors.transparent,
    );
    final fg = _parseHexColor(
      node['foreground']?.toString(),
      colors.foregroundStrong,
    )!;
    final padding = (node['padding'] as num?)?.toDouble() ?? 8.0;
    final children = (node['children'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .toList(growable: false);
    final isRow = node['direction']?.toString() == 'row';
    if (kind == 'button') {
      return Container(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
        decoration: BoxDecoration(
          color: bg == Colors.transparent ? colors.primary : bg,
          borderRadius: BorderRadius.circular(6),
        ),
        child: Text(
          label ?? 'Button',
          style: TextStyle(
            fontSize: 13.0,
            fontWeight: FontWeight.w600,
            color: fg,
          ),
        ),
      );
    }
    if (kind == 'text') {
      return Text(
        label ?? node['id']?.toString() ?? 'Text',
        style: TextStyle(fontSize: 13.5, color: fg),
      );
    }
    if (kind == 'input') {
      return Container(
        height: 34,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        alignment: Alignment.centerLeft,
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(6),
          border: Border.all(color: colors.hairline),
        ),
        child: Text(
          label ?? node['placeholder']?.toString() ?? 'Input',
          style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
        ),
      );
    }
    if (kind == 'image') {
      return Container(
        height: 64,
        width: 96,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: colors.accent,
          borderRadius: BorderRadius.circular(6),
          border: Border.all(color: colors.hairline),
        ),
        child: Icon(
          Icons.image_outlined,
          size: 18,
          color: colors.mutedForeground,
        ),
      );
    }
    return Container(
      padding: EdgeInsets.all(padding.clamp(4.0, 28.0)),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: colors.hairline.withValues(alpha: 0.7)),
      ),
      child: children.isEmpty
          ? Text(
              label ?? node['id']?.toString() ?? kind,
              style: TextStyle(fontSize: 12.5, color: fg),
            )
          : (isRow
                ? Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      for (final child in children)
                        _buildDesignNode(child, colors),
                    ],
                  )
                : Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      for (var i = 0; i < children.length; i++) ...[
                        if (i > 0) const SizedBox(height: 8),
                        _buildDesignNode(children[i], colors),
                      ],
                    ],
                  )),
    );
  }

  Widget _buildArtboardPreview(AppColors colors) {
    Map<String, dynamic>? decoded;
    try {
      final raw = jsonDecode(_docCtrl.text);
      if (raw is Map<String, dynamic>) decoded = raw;
    } catch (_) {}
    final artboards = (decoded?['artboards'] as List<dynamic>? ?? const [])
        .whereType<Map<String, dynamic>>()
        .toList(growable: false);
    if (artboards.isEmpty) {
      return Container(
        key: const Key('design-canvas-preview-panel'),
        padding: const EdgeInsets.all(14),
        decoration: BoxDecoration(
          color: colors.card,
          border: Border.all(color: colors.hairline),
          borderRadius: BorderRadius.circular(8),
        ),
        child: Text(
          'No valid artboards found in JSON.',
          style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
        ),
      );
    }
    return Container(
      key: const Key('design-canvas-preview-panel'),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.card,
        border: Border.all(color: colors.hairline),
        borderRadius: BorderRadius.circular(8),
      ),
      child: ListView(
        children: [
          for (final board in artboards) ...[
            Builder(
              builder: (context) {
                final boardName =
                    board['name']?.toString() ??
                    board['id']?.toString() ??
                    'Artboard';
                final bw = (board['width'] as num?)?.toInt() ?? _breakpoint;
                final bh = (board['height'] as num?)?.toInt() ?? 720;
                final bg = _parseHexColor(
                  board['background']?.toString(),
                  colors.background,
                )!;
                final root = board['root'];
                return Container(
                  margin: const EdgeInsets.only(bottom: 12),
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: bg,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: colors.hairline),
                  ),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Wrap(
                        spacing: 8,
                        runSpacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Text(
                            boardName,
                            style: TextStyle(
                              fontSize: 13.0,
                              fontWeight: FontWeight.w600,
                              color: colors.foregroundStrong,
                            ),
                          ),
                          StatusBadge(
                            label: '${_breakpoint}px preview ($bw×$bh)',
                          ),
                        ],
                      ),
                      const SizedBox(height: 10),
                      if (root is Map<String, dynamic>)
                        _buildDesignNode(root, colors),
                    ],
                  ),
                );
              },
            ),
          ],
          if (_audit != null) ...[
            const SizedBox(height: 4),
            StatusBadge(
              label: _audit!.passed
                  ? 'WCAG ${_audit!.wcagTarget.toUpperCase()} Passed'
                  : 'Audit Issues (${_audit!.issues.length})',
            ),
            const SizedBox(height: 6),
            for (final issue in _audit!.issues)
              Padding(
                padding: const EdgeInsets.only(bottom: 4),
                child: Text(
                  '[${issue.rule}] ${issue.message}',
                  style: TextStyle(
                    fontSize: 12.0,
                    color: issue.severity == 'error'
                        ? colors.destructive
                        : colors.mutedForeground,
                  ),
                ),
              ),
          ],
          if (_exported != null) ...[
            const SizedBox(height: 10),
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.background,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: colors.hairline),
              ),
              child: SelectableText(
                _exported!,
                style: AppTypography.monoStyle(12.5, color: colors.foreground),
              ),
            ),
          ],
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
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
            OutlinedButton(
              key: const Key('design-audit-btn'),
              style: AppButtonStyles.compactOutlined(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_runAudit()),
              child: const Text('Audit'),
            ),
            SizedBox(
              width: 165,
              child: Select<String>(
                dense: true,
                value: _exportTarget,
                options: const [
                  SelectOption(value: 'flutter', label: 'Flutter'),
                  SelectOption(
                    value: 'tailwind_react',
                    label: 'Tailwind / React',
                  ),
                  SelectOption(value: 'swift_ui', label: 'SwiftUI'),
                  SelectOption(value: 'compose', label: 'Compose'),
                  SelectOption(
                    value: 'threejs_canvas_ui',
                    label: 'Three.js Canvas UI',
                  ),
                ],
                onChanged: (v) {
                  if (v != null) setState(() => _exportTarget = v);
                },
              ),
            ),
            FilledButton(
              key: const Key('design-export-btn'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_exportCode()),
              child: const Text('Export Code'),
            ),
            if (widget.onRequestAiEdit != null)
              OutlinedButton.icon(
                key: const Key('design-canvas-ai-edit-btn'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () async {
                  final instruction = await showStudioAiEditDialog(
                    context,
                    title: 'Edit Design Canvas with AI',
                    hintText:
                        'Describe layout, component, or accessibility changes…',
                    roleId: 'ui-designer',
                    targetPath: widget.filePath ?? 'assets/design/',
                  );
                  if (instruction != null && mounted) {
                    widget.onRequestAiEdit!(
                      instruction,
                      roleId: 'ui-designer',
                      contextLabel: widget.filePath ?? 'Design Canvas',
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
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        ],
        const SizedBox(height: 10),
        Expanded(
          child: widget.showRawEditor
              ? Row(
                  children: [
                    Expanded(
                      flex: 3,
                      child: TextField(
                        controller: _docCtrl,
                        maxLines: null,
                        expands: true,
                        textAlignVertical: TextAlignVertical.top,
                        style: const TextStyle(
                          fontFamily: 'monospace',
                          fontSize: 12.5,
                        ),
                        decoration: const InputDecoration(
                          labelText: '.design.json',
                          border: OutlineInputBorder(),
                        ),
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(flex: 2, child: _buildArtboardPreview(colors)),
                  ],
                )
              : _buildArtboardPreview(colors),
        ),
      ],
    );
  }
}
