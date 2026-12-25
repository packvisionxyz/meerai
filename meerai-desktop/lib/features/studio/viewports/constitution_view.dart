import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';

class ConstitutionView extends StatefulWidget {
  const ConstitutionView({
    super.key,
    required this.client,
    required this.projectId,
    this.manifest,
  });

  final StudioApiClient? client;
  final String projectId;
  final StudioManifestDoc? manifest;

  @override
  State<ConstitutionView> createState() => _ConstitutionViewState();
}

class _ConstitutionViewState extends State<ConstitutionView> {
  final TextEditingController _ctrl = TextEditingController();
  bool _showManifest = false;
  String? _sha256;
  String? _status;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void didUpdateWidget(covariant ConstitutionView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId) {
      unawaited(_load());
    }
  }

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final doc = await client.getConstitution(widget.projectId);
      if (!mounted) return;
      _ctrl.text = doc.content;
      setState(() {
        _sha256 = doc.sha256;
        _status = null;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _status = err.toString());
    }
  }

  Future<void> _save() async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _saving = true;
      _status = null;
    });
    try {
      final saved = await client.updateConstitution(
        widget.projectId,
        content: _ctrl.text,
        baseSha256: _sha256,
      );
      if (!mounted) return;
      setState(() {
        _sha256 = saved.sha256;
        _status = 'Saved';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _status = err.toString());
    } finally {
      if (mounted) setState(() => _saving = false);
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
            ChoiceChip(
              label: const Text('Constitution'),
              selected: !_showManifest,
              onSelected: (_) => setState(() => _showManifest = false),
            ),
            const SizedBox(width: 8),
            ChoiceChip(
              label: const Text('Manifest (.jsonc)'),
              selected: _showManifest,
              onSelected: (_) => setState(() => _showManifest = true),
            ),
            const Spacer(),
            if (_status != null)
              Padding(
                padding: const EdgeInsets.only(right: 10),
                child: Text(
                  _status!,
                  style: TextStyle(fontSize: 11.5, color: colors.mutedForeground),
                ),
              ),
            if (!_showManifest)
              FilledButton(
                onPressed: _saving || widget.client == null
                    ? null
                    : () => unawaited(_save()),
                child: const Text('Save'),
              ),
          ],
        ),
        const SizedBox(height: 10),
        Expanded(
          child: _showManifest
              ? Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: colors.card,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: colors.hairline),
                  ),
                  child: SingleChildScrollView(
                    child: SelectableText(
                      widget.manifest?.content ?? 'No .meerai/studio.jsonc found.',
                      style: TextStyle(
                        fontFamily: 'monospace',
                        fontSize: 11.5,
                        color: colors.foreground,
                      ),
                    ),
                  ),
                )
              : TextField(
                  controller: _ctrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 12,
                    color: colors.foreground,
                  ),
                  decoration: const InputDecoration(
                    border: OutlineInputBorder(),
                    hintText: '# Project Constitution',
                  ),
                ),
        ),
      ],
    );
  }
}
