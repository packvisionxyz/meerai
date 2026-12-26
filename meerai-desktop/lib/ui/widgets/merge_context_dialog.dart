import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'form_dialog.dart';
import 'select.dart';
import 'tap_surface.dart';

class MergeContextChoice {
  const MergeContextChoice({
    required this.targetId,
    required this.compactFirst,
  });

  final String targetId;
  final bool compactFirst;
}

class MergeContextTarget {
  const MergeContextTarget({required this.id, required this.label});

  final String id;
  final String label;
}

Future<MergeContextChoice?> showMergeContextDialog(
  BuildContext context, {
  required List<MergeContextTarget> targets,
  required String targetLabel,
  required String description,
  required Key confirmKey,
}) {
  if (targets.isEmpty) return Future<MergeContextChoice?>.value();
  return showDialog<MergeContextChoice>(
    context: context,
    builder: (_) => _MergeContextDialog(
      targets: targets,
      targetLabel: targetLabel,
      description: description,
      confirmKey: confirmKey,
    ),
  );
}

class _MergeContextDialog extends StatefulWidget {
  const _MergeContextDialog({
    required this.targets,
    required this.targetLabel,
    required this.description,
    required this.confirmKey,
  });

  final List<MergeContextTarget> targets;
  final String targetLabel;
  final String description;
  final Key confirmKey;

  @override
  State<_MergeContextDialog> createState() =>
      _MergeContextDialogState();
}

class _MergeContextDialogState extends State<_MergeContextDialog> {
  late String _targetId = widget.targets.first.id;
  bool _compactFirst = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return FormDialog(
      title: 'Merge context into…',
      icon: Icons.merge_type_outlined,
      maxWidth: 420,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            widget.description,
            style: AppTypography.bodySecondary(
              colors.foreground.withValues(alpha: 0.85),
            ),
          ),
          const SizedBox(height: AppSpacing.md),
          Text(
            widget.targetLabel,
            style: AppTypography.fieldLabel(colors.mutedForeground),
          ),
          const SizedBox(height: 6),
          Select<String>(
            value: _targetId,
            options: [
              for (final target in widget.targets)
                SelectOption(value: target.id, label: target.label),
            ],
            onChanged: (value) {
              if (value != null) {
                setState(() => _targetId = value);
              }
            },
          ),
          const SizedBox(height: AppSpacing.sm),
          TapSurface(
            borderRadius: AppRadii.radiusSm,
            onTap: () => setState(() => _compactFirst = !_compactFirst),
            child: Row(
              children: [
                Checkbox(
                  value: _compactFirst,
                  onChanged: (value) =>
                      setState(() => _compactFirst = value == true),
                ),
                const Expanded(
                  child: Text(
                    'Compact target first',
                    style: TextStyle(fontSize: 13.0),
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: widget.confirmKey,
          onPressed: () => Navigator.of(context).pop(
            MergeContextChoice(
              targetId: _targetId,
              compactFirst: _compactFirst,
            ),
          ),
          child: const Text('Merge'),
        ),
      ],
    );
  }
}
