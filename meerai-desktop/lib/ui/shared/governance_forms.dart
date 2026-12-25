import 'package:material_ui/material_ui.dart';

import '../widgets/field.dart';
import '../widgets/form_dialog.dart';

class CustomToolFormResult {
  const CustomToolFormResult({
    required this.id,
    required this.description,
    required this.command,
  });

  final String id;
  final String description;
  final String command;
}

Future<CustomToolFormResult?> showCustomToolFormDialog(
  BuildContext context, {
  String title = 'Add Custom Tool',
  String confirmLabel = 'Save Tool',
  String initialId = '',
  String initialDescription = '',
  String initialCommand = '',
}) {
  return showDialog<CustomToolFormResult>(
    context: context,
    builder: (_) => _CustomToolFormDialog(
      title: title,
      confirmLabel: confirmLabel,
      initialId: initialId,
      initialDescription: initialDescription,
      initialCommand: initialCommand,
    ),
  );
}

class _CustomToolFormDialog extends StatefulWidget {
  const _CustomToolFormDialog({
    required this.title,
    required this.confirmLabel,
    required this.initialId,
    required this.initialDescription,
    required this.initialCommand,
  });

  final String title;
  final String confirmLabel;
  final String initialId;
  final String initialDescription;
  final String initialCommand;

  @override
  State<_CustomToolFormDialog> createState() => _CustomToolFormDialogState();
}

class _CustomToolFormDialogState extends State<_CustomToolFormDialog> {
  late final TextEditingController _idCtrl = TextEditingController(
    text: widget.initialId,
  );
  late final TextEditingController _descCtrl = TextEditingController(
    text: widget.initialDescription,
  );
  late final TextEditingController _cmdCtrl = TextEditingController(
    text: widget.initialCommand,
  );

  @override
  void dispose() {
    _idCtrl.dispose();
    _descCtrl.dispose();
    _cmdCtrl.dispose();
    super.dispose();
  }

  void _submit() {
    final id = _idCtrl.text.trim();
    final cmd = _cmdCtrl.text.trim();
    if (id.isEmpty || cmd.isEmpty) return;
    Navigator.of(context).pop(
      CustomToolFormResult(
        id: id,
        description: _descCtrl.text.trim(),
        command: cmd,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: widget.title,
      icon: Icons.build_outlined,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Field(
            label: 'Tool ID',
            child: TextField(
              controller: _idCtrl,
              decoration: const InputDecoration(hintText: 'e.g. build-check'),
            ),
          ),
          const SizedBox(height: 12),
          Field(
            label: 'Description',
            child: TextField(
              controller: _descCtrl,
              decoration: const InputDecoration(
                hintText: 'What does this tool do?',
              ),
            ),
          ),
          const SizedBox(height: 12),
          Field(
            label: 'Command',
            child: TextField(
              controller: _cmdCtrl,
              decoration: const InputDecoration(
                hintText: 'e.g. cargo test --workspace',
              ),
            ),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(onPressed: _submit, child: Text(widget.confirmLabel)),
      ],
    );
  }
}

class CustomRoleFormResult {
  const CustomRoleFormResult({
    required this.id,
    required this.label,
    required this.instructions,
  });

  final String id;
  final String label;
  final String instructions;
}

Future<CustomRoleFormResult?> showCustomRoleFormDialog(
  BuildContext context, {
  String title = 'Add Custom Role',
  String confirmLabel = 'Save Role',
  String idLabel = 'Role ID',
  String labelFieldTitle = 'Label',
  String initialId = '',
  String initialLabel = '',
  String initialInstructions = '',
}) {
  return showDialog<CustomRoleFormResult>(
    context: context,
    builder: (_) => _CustomRoleFormDialog(
      title: title,
      confirmLabel: confirmLabel,
      idLabel: idLabel,
      labelFieldTitle: labelFieldTitle,
      initialId: initialId,
      initialLabel: initialLabel,
      initialInstructions: initialInstructions,
    ),
  );
}

class _CustomRoleFormDialog extends StatefulWidget {
  const _CustomRoleFormDialog({
    required this.title,
    required this.confirmLabel,
    required this.idLabel,
    required this.labelFieldTitle,
    required this.initialId,
    required this.initialLabel,
    required this.initialInstructions,
  });

  final String title;
  final String confirmLabel;
  final String idLabel;
  final String labelFieldTitle;
  final String initialId;
  final String initialLabel;
  final String initialInstructions;

  @override
  State<_CustomRoleFormDialog> createState() => _CustomRoleFormDialogState();
}

class _CustomRoleFormDialogState extends State<_CustomRoleFormDialog> {
  late final TextEditingController _idCtrl = TextEditingController(
    text: widget.initialId,
  );
  late final TextEditingController _labelCtrl = TextEditingController(
    text: widget.initialLabel,
  );
  late final TextEditingController _instructionsCtrl = TextEditingController(
    text: widget.initialInstructions,
  );

  @override
  void dispose() {
    _idCtrl.dispose();
    _labelCtrl.dispose();
    _instructionsCtrl.dispose();
    super.dispose();
  }

  void _submit() {
    final id = _idCtrl.text.trim();
    if (id.isEmpty) return;
    Navigator.of(context).pop(
      CustomRoleFormResult(
        id: id,
        label: _labelCtrl.text.trim(),
        instructions: _instructionsCtrl.text.trim(),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: widget.title,
      icon: Icons.badge_outlined,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Field(
            label: widget.idLabel,
            child: TextField(
              controller: _idCtrl,
              decoration: const InputDecoration(hintText: 'e.g. reviewer'),
            ),
          ),
          const SizedBox(height: 12),
          Field(
            label: widget.labelFieldTitle,
            child: TextField(
              controller: _labelCtrl,
              decoration: const InputDecoration(
                hintText: 'Short display name or description',
              ),
            ),
          ),
          const SizedBox(height: 12),
          Field(
            label: 'Instructions',
            child: TextField(
              controller: _instructionsCtrl,
              maxLines: 5,
              decoration: const InputDecoration(
                hintText: 'Describe role responsibilities and guardrails…',
              ),
            ),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(onPressed: _submit, child: Text(widget.confirmLabel)),
      ],
    );
  }
}
