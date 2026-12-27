import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/workspace_vcs_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/field.dart';
import '../widgets/form_dialog.dart';

class PromptDiffApplyDialog extends StatefulWidget {
  const PromptDiffApplyDialog({
    super.key,
    required this.adapter,
    required this.title,
    this.inputLabel = 'Rule or instruction to add',
    this.inputHint = 'Describe the change you want to apply…',
    this.keyPrefix = 'doc',
  });

  final WorkspaceDocProposalAdapter adapter;
  final String title;
  final String inputLabel;
  final String inputHint;
  final String keyPrefix;

  static Future<WorkspaceDocApplyResultInfo?> show(
    BuildContext context, {
    required WorkspaceDocProposalAdapter adapter,
    required String title,
    String inputLabel = 'Rule or instruction to add',
    String inputHint = 'Describe the change you want to apply…',
    String keyPrefix = 'doc',
  }) {
    return showDialog<WorkspaceDocApplyResultInfo>(
      context: context,
      builder: (_) => PromptDiffApplyDialog(
        adapter: adapter,
        title: title,
        inputLabel: inputLabel,
        inputHint: inputHint,
        keyPrefix: keyPrefix,
      ),
    );
  }

  @override
  State<PromptDiffApplyDialog> createState() => _PromptDiffApplyDialogState();
}

class _PromptDiffApplyDialogState extends State<PromptDiffApplyDialog> {
  final TextEditingController _promptCtrl = TextEditingController();
  WorkspaceDocProposalInfo? _proposal;
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _promptCtrl.dispose();
    super.dispose();
  }

  Future<void> _propose() async {
    final prompt = _promptCtrl.text.trim();
    if (prompt.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final proposal = await widget.adapter.propose(prompt);
      if (!mounted) return;
      setState(() {
        _proposal = proposal;
        _busy = false;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _busy = false;
      });
    }
  }

  Future<void> _apply() async {
    final proposal = _proposal;
    if (proposal == null) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final saved = await widget.adapter.apply(
        content: proposal.proposedContent,
        baseSha256: proposal.baseSha256,
      );
      if (!mounted) return;
      Navigator.of(context).pop(saved);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _busy = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final proposal = _proposal;
    return FormDialog(
      title: widget.title,
      icon: Icons.difference_outlined,
      maxWidth: 620,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Field(
            label: widget.inputLabel,
            child: TextField(
              key: Key('${widget.keyPrefix}-prompt-input'),
              controller: _promptCtrl,
              autofocus: true,
              minLines: 2,
              maxLines: 4,
              decoration: InputDecoration(hintText: widget.inputHint),
            ),
          ),
          if (_error != null) ...[
            const SizedBox(height: AppSpacing.md),
            AppBanner(
              tone: AppTone.destructive,
              message: _error!,
              selectable: true,
            ),
          ],
          if (proposal != null) ...[
            const SizedBox(height: AppSpacing.md),
            Text(
              proposal.subtitle ?? 'Proposed Diff (${proposal.relPath})',
              style: AppTypography.caption(colors.mutedForeground),
            ),
            const SizedBox(height: 6),
            Container(
              constraints: const BoxConstraints(maxHeight: 240),
              padding: const EdgeInsets.all(8),
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.border),
              ),
              child: SingleChildScrollView(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (final line in proposal.diffLines)
                      Container(
                        color: switch (line.kind) {
                          'added' => colors.tintFill(colors.success),
                          'removed' => colors.tintFill(colors.destructive),
                          _ => Colors.transparent,
                        },
                        padding: const EdgeInsets.symmetric(
                          horizontal: 4,
                          vertical: 1,
                        ),
                        child: Text(
                          switch (line.kind) {
                            'added' => '+${line.text}',
                            'removed' => '-${line.text}',
                            _ => ' ${line.text}',
                          },
                          style: AppTypography.monoStyle(
                            13.0,
                            color: switch (line.kind) {
                              'added' => colors.successText,
                              'removed' => colors.destructiveText,
                              _ => colors.foreground,
                            },
                          ),
                        ),
                      ),
                  ],
                ),
              ),
            ),
          ],
        ],
      ),
      actions: [
        TextButton(
          onPressed: _busy ? null : () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        if (proposal != null) ...[
          OutlinedButton(
            key: Key('${widget.keyPrefix}-preview-btn'),
            onPressed: _busy ? null : () => unawaited(_propose()),
            child: Text(_busy ? 'Generating…' : 'Preview Diff'),
          ),
          FilledButton(
            key: Key('${widget.keyPrefix}-apply-btn'),
            onPressed: _busy ? null : () => unawaited(_apply()),
            child: const Text('Apply Proposal'),
          ),
        ] else
          FilledButton(
            key: Key('${widget.keyPrefix}-preview-btn'),
            onPressed: _busy ? null : () => unawaited(_propose()),
            child: Text(_busy ? 'Generating…' : 'Preview Diff'),
          ),
      ],
    );
  }
}
