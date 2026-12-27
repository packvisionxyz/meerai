import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_ai_edit_dialog.dart';

class _ParsedToken {
  const _ParsedToken({
    required this.name,
    required this.type,
    required this.value,
    this.color,
  });

  final String name;
  final String type;
  final String value;
  final Color? color;
}

Color? _parseTokenColor(String raw) {
  final trimmed = raw.trim();
  final hexMatch = RegExp(r'^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8}|[0-9a-fA-F]{3})$')
      .firstMatch(trimmed);
  if (hexMatch != null) {
    var hex = hexMatch.group(1)!;
    if (hex.length == 3) {
      hex = '${hex[0]}${hex[0]}${hex[1]}${hex[1]}${hex[2]}${hex[2]}';
    }
    if (hex.length == 6) {
      return Color(int.parse('FF$hex', radix: 16));
    }
    if (hex.length == 8) {
      final rrggbb = hex.substring(0, 6);
      final aa = hex.substring(6, 8);
      return Color(int.parse('$aa$rrggbb', radix: 16));
    }
  }
  final rgbMatch = RegExp(
    r'^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})(?:\s*,\s*([0-9.]+))?\s*\)$',
  ).firstMatch(trimmed);
  if (rgbMatch != null) {
    final r = int.parse(rgbMatch.group(1)!).clamp(0, 255);
    final g = int.parse(rgbMatch.group(2)!).clamp(0, 255);
    final b = int.parse(rgbMatch.group(3)!).clamp(0, 255);
    final aRaw = rgbMatch.group(4);
    final a = aRaw == null
        ? 1.0
        : double.tryParse(aRaw)?.clamp(0.0, 1.0) ?? 1.0;
    return Color.fromRGBO(r, g, b, a);
  }
  return null;
}

List<_ParsedToken> _extractDesignTokens(String raw) {
  final out = <_ParsedToken>[];
  dynamic decoded;
  try {
    decoded = jsonDecode(raw);
  } catch (_) {
    return out;
  }
  void walk(dynamic node, String prefix, String? inheritedType) {
    if (node is! Map) return;
    final nodeType = node[r'$type']?.toString() ?? inheritedType;
    if (node.containsKey(r'$value')) {
      final value = node[r'$value']?.toString() ?? '';
      final inferredType =
          nodeType ??
          (_parseTokenColor(value) != null ||
                  value.startsWith('oklch(') ||
                  value.startsWith('color(')
              ? 'color'
              : 'token');
      out.add(
        _ParsedToken(
          name: prefix.isEmpty ? 'token' : prefix,
          type: inferredType,
          value: value,
          color: inferredType == 'color' ? _parseTokenColor(value) : null,
        ),
      );
      return;
    }
    for (final entry in node.entries) {
      final key = entry.key.toString();
      if (key.startsWith(r'$')) continue;
      final nextPrefix = prefix.isEmpty ? key : '$prefix.$key';
      walk(entry.value, nextPrefix, nodeType);
    }
  }

  walk(decoded, '', null);
  return out;
}

class DesignTokensView extends StatefulWidget {
  const DesignTokensView({
    super.key,
    required this.client,
    required this.projectId,
    this.initialExport,
    this.initialContent,
    this.filePath,
    this.onContentChanged,
    this.showRawEditor = true,
    this.onRequestAiEdit,
  });

  final StudioApiClient? client;
  final String projectId;
  final String? initialExport;
  final String? initialContent;
  final String? filePath;
  final ValueChanged<String>? onContentChanged;
  final bool showRawEditor;
  final void Function(String prompt, {String? roleId, String? contextLabel})?
  onRequestAiEdit;

  @override
  State<DesignTokensView> createState() => _DesignTokensViewState();
}

class _DesignTokensViewState extends State<DesignTokensView> {
  static const _defaultTokens =
      '{"color":{"\$type":"color","bg":{"\$value":"#0B0F17"},"fg":{"\$value":"oklch(0.95 0.01 240)"},"accent":{"\$value":"color(display-p3 0.25 0.55 1.0)"}}}';
  late final TextEditingController _tokensCtrl;
  String _target = 'flutter';
  String? _exported;
  String? _error;
  bool _syncing = false;

  @override
  void initState() {
    super.initState();
    _tokensCtrl = TextEditingController(
      text: widget.initialContent ?? _defaultTokens,
    );
    _tokensCtrl.addListener(_handleChanged);
    _exported = widget.initialExport;
  }

  @override
  void didUpdateWidget(covariant DesignTokensView oldWidget) {
    super.didUpdateWidget(oldWidget);
    final next = widget.initialContent;
    if (next != null && next != _tokensCtrl.text) {
      _syncing = true;
      _tokensCtrl.text = next;
      _syncing = false;
    }
  }

  void _handleChanged() {
    if (_syncing) return;
    widget.onContentChanged?.call(_tokensCtrl.text);
    if (mounted) setState(() {});
  }

  @override
  void dispose() {
    _tokensCtrl.removeListener(_handleChanged);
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

  Widget _buildVisualPreview(AppColors colors) {
    final tokens = _extractDesignTokens(_tokensCtrl.text);
    final colorTokens = tokens
        .where((t) => t.type == 'color')
        .toList(growable: false);
    final otherTokens = tokens
        .where((t) => t.type != 'color')
        .toList(growable: false);
    return Container(
      key: const Key('design-tokens-preview-panel'),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.card,
        border: Border.all(color: colors.hairline),
        borderRadius: BorderRadius.circular(8),
      ),
      child: ListView(
        children: [
          if (tokens.isEmpty)
            Text(
              'No valid W3C DTCG tokens detected. Define entries with "\$value".',
              style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
            ),
          if (colorTokens.isNotEmpty) ...[
            Text(
              'Colors (${colorTokens.length})',
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: FontWeight.w600,
                color: colors.mutedForeground,
              ),
            ),
            const SizedBox(height: 8),
            Wrap(
              spacing: 10,
              runSpacing: 10,
              children: [
                for (final token in colorTokens)
                  Container(
                    key: Key('design-token-swatch-${token.name}'),
                    width: 170,
                    padding: const EdgeInsets.all(8),
                    decoration: BoxDecoration(
                      color: colors.background,
                      border: Border.all(color: colors.hairline),
                      borderRadius: BorderRadius.circular(6),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Container(
                          height: 36,
                          width: double.infinity,
                          decoration: BoxDecoration(
                            color: token.color ?? colors.accent,
                            borderRadius: BorderRadius.circular(4),
                            border: Border.all(color: colors.hairline),
                          ),
                          alignment: Alignment.center,
                          child: token.color == null
                              ? Text(
                                  token.value.startsWith('oklch(')
                                      ? 'OKLCH'
                                      : 'WIDE GAMUT',
                                  style: TextStyle(
                                    fontSize: 11.5,
                                    fontWeight: FontWeight.w600,
                                    color: colors.mutedForeground,
                                  ),
                                )
                              : null,
                        ),
                        const SizedBox(height: 6),
                        Text(
                          token.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 12.5,
                            fontWeight: FontWeight.w600,
                            color: colors.foregroundStrong,
                          ),
                        ),
                        Text(
                          token.value,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.monoStyle(
                            11.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          ],
          if (otherTokens.isNotEmpty) ...[
            if (colorTokens.isNotEmpty) const SizedBox(height: 14),
            Text(
              'Other Tokens (${otherTokens.length})',
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: FontWeight.w600,
                color: colors.mutedForeground,
              ),
            ),
            const SizedBox(height: 6),
            for (final token in otherTokens)
              Padding(
                padding: const EdgeInsets.only(bottom: 4),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        token.name,
                        style: TextStyle(
                          fontSize: 13.0,
                          color: colors.foregroundStrong,
                        ),
                      ),
                    ),
                    StatusBadge(label: token.type),
                    const SizedBox(width: 8),
                    Text(
                      token.value,
                      style: AppTypography.monoStyle(
                        12.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
          ],
          if (_exported != null) ...[
            const SizedBox(height: 14),
            Text(
              'Generated Code',
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: FontWeight.w600,
                color: colors.mutedForeground,
              ),
            ),
            const SizedBox(height: 6),
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.background,
                border: Border.all(color: colors.hairline),
                borderRadius: BorderRadius.circular(6),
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
    final label = widget.filePath != null
        ? 'Design Tokens · ${widget.filePath}'
        : 'W3C DTCG 2025.10 Design Tokens';
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(
              label,
              style: TextStyle(
                fontSize: 13.5,
                fontWeight: FontWeight.w600,
                color: colors.foregroundStrong,
              ),
            ),
            SizedBox(
              width: 165,
              child: Select<String>(
                dense: true,
                value: _target,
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
                  if (v != null) setState(() => _target = v);
                },
              ),
            ),
            FilledButton(
              key: const Key('design-tokens-export-btn'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_exportTokens()),
              child: const Text('Export Tokens'),
            ),
            if (widget.onRequestAiEdit != null)
              OutlinedButton.icon(
                key: const Key('design-tokens-ai-edit-btn'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () async {
                  final instruction = await showStudioAiEditDialog(
                    context,
                    title: 'Generate / Edit Tokens with AI',
                    hintText: 'Describe palette, typography, or contrast token updates…',
                    roleId: 'ui-designer',
                    targetPath: widget.filePath ?? 'assets/design/tokens.json',
                  );
                  if (instruction != null && mounted) {
                    widget.onRequestAiEdit!(
                      instruction,
                      roleId: 'ui-designer',
                      contextLabel: widget.filePath ?? 'Design Tokens',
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
                      child: TextField(
                        controller: _tokensCtrl,
                        maxLines: null,
                        expands: true,
                        textAlignVertical: TextAlignVertical.top,
                        style: const TextStyle(
                          fontFamily: 'monospace',
                          fontSize: 12.5,
                        ),
                        decoration: const InputDecoration(
                          labelText: '.tokens.json (OKLCH / Display-P3 / Hex)',
                          border: OutlineInputBorder(),
                        ),
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(child: _buildVisualPreview(colors)),
                  ],
                )
              : _buildVisualPreview(colors),
        ),
      ],
    );
  }
}
