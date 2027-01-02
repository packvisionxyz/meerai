import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/prompt_diff_apply_dialog.dart';
import '../../../ui/widgets/segmented_control.dart';

class ConstitutionView extends StatefulWidget {
  const ConstitutionView({
    super.key,
    required this.client,
    required this.projectId,
    this.manifest,
    this.refreshRevision = 0,
  });

  final StudioApiClient? client;
  final String projectId;
  final StudioManifestDoc? manifest;
  final int refreshRevision;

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
    if (oldWidget.projectId != widget.projectId ||
        oldWidget.refreshRevision != widget.refreshRevision) {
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

  Future<void> _openProposeDialog() async {
    final client = widget.client;
    if (client == null) return;
    final applied = await PromptDiffApplyDialog.show(
      context,
      adapter: client.toDocProposalAdapter(widget.projectId),
      title: 'Update Constitution with Prompt',
      inputLabel: 'Rule or principle to add',
      inputHint:
          'e.g. Keep 60 FPS frame budget and zero cloud-only dependencies',
      keyPrefix: 'studio-constitution',
    );
    if (applied != null && mounted) {
      _ctrl.text = applied.content;
      setState(() {
        _sha256 = applied.sha256;
        _status = 'Applied prompt update';
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          alignment: WrapAlignment.spaceBetween,
          children: [
            SegmentedControl<bool>(
              value: _showManifest,
              onChanged: (next) => setState(() => _showManifest = next),
              options: const [
                SegmentOption(value: false, label: 'Constitution'),
                SegmentOption(value: true, label: 'Manifest (.jsonc)'),
              ],
            ),
            Wrap(
              spacing: 8,
              runSpacing: 6,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (_status != null)
                  Text(
                    _status!,
                    style: TextStyle(
                      fontSize: 12.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                if (!_showManifest) ...[
                  OutlinedButton.icon(
                    key: const Key('studio-constitution-propose-btn'),
                    onPressed: _saving || widget.client == null
                        ? null
                        : () => unawaited(_openProposeDialog()),
                    icon: const Icon(Icons.auto_awesome_outlined, size: 15),
                    label: const Text('Update with Prompt'),
                  ),
                  FilledButton(
                    onPressed: _saving || widget.client == null
                        ? null
                        : () => unawaited(_save()),
                    child: const Text('Save'),
                  ),
                ],
              ],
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
                      widget.manifest?.content ?? 'No studio.jsonc found.',
                      style: AppTypography.monoStyle(
                        13.0,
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
                  style: AppTypography.monoStyle(
                    13.5,
                    color: colors.foreground,
                  ),
                  decoration: const InputDecoration(
                    hintText: '# Project Constitution',
                  ),
                ),
        ),
      ],
    );
  }
}
