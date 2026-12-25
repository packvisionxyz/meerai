import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import '../pick_directory.dart';
import 'form_dialog.dart';

Future<String?> showPathPickerDialog(
  BuildContext context, {
  required String title,
  required String confirmLabel,
  required String hintText,
  required Key inputKey,
  required Key confirmKey,
  String initialPath = '',
  String browseLabel = 'Browse',
  IconData icon = Icons.folder_open_outlined,
  PickDirectoryCallback? pickDirectory,
}) {
  return showDialog<String>(
    context: context,
    builder: (_) => _PathPickerDialog(
      title: title,
      confirmLabel: confirmLabel,
      hintText: hintText,
      inputKey: inputKey,
      confirmKey: confirmKey,
      initialPath: initialPath,
      browseLabel: browseLabel,
      icon: icon,
      pickDirectory: pickDirectory,
    ),
  );
}

class _PathPickerDialog extends StatefulWidget {
  const _PathPickerDialog({
    required this.title,
    required this.confirmLabel,
    required this.hintText,
    required this.inputKey,
    required this.confirmKey,
    required this.initialPath,
    required this.browseLabel,
    required this.icon,
    required this.pickDirectory,
  });

  final String title;
  final String confirmLabel;
  final String hintText;
  final Key inputKey;
  final Key confirmKey;
  final String initialPath;
  final String browseLabel;
  final IconData icon;
  final PickDirectoryCallback? pickDirectory;

  @override
  State<_PathPickerDialog> createState() =>
      _PathPickerDialogState();
}

class _PathPickerDialogState extends State<_PathPickerDialog> {
  late final TextEditingController _pathCtrl = TextEditingController(
    text: widget.initialPath,
  );

  @override
  void dispose() {
    _pathCtrl.dispose();
    super.dispose();
  }

  void _submit() {
    final trimmed = _pathCtrl.text.trim();
    if (trimmed.isEmpty) return;
    Navigator.of(context).pop(trimmed);
  }

  Future<void> _browse() async {
    final picker = resolvePickDirectory(widget.pickDirectory);
    final current = _pathCtrl.text.trim();
    final picked = await picker(
      initialDirectory: current.isEmpty ? null : current,
    );
    if (picked == null || picked.isEmpty || !mounted) return;
    setState(() => _pathCtrl.text = picked);
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: widget.title,
      icon: widget.icon,
      maxWidth: 440,
      body: Row(
        children: [
          Expanded(
            child: TextField(
              key: widget.inputKey,
              controller: _pathCtrl,
              autofocus: true,
              onSubmitted: (_) => _submit(),
              decoration: InputDecoration(hintText: widget.hintText),
            ),
          ),
          const SizedBox(width: AppSpacing.sm),
          OutlinedButton.icon(
            key: const Key('path-picker-browse'),
            style: AppButtonStyles.fieldOutlined(context),
            onPressed: _browse,
            icon: const Icon(Icons.folder_open_outlined, size: 15),
            label: Text(widget.browseLabel),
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
          onPressed: _submit,
          child: Text(widget.confirmLabel),
        ),
      ],
    );
  }
}
