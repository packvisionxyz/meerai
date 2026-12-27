import 'package:material_ui/material_ui.dart';

import '../../../ui/widgets/status_badge.dart';

Future<String?> showStudioAiEditDialog(
  BuildContext context, {
  required String title,
  required String hintText,
  required String roleId,
  String? targetPath,
}) {
  return showDialog<String>(
    context: context,
    builder: (context) => _StudioAiEditDialog(
      title: title,
      hintText: hintText,
      roleId: roleId,
      targetPath: targetPath,
    ),
  );
}

class _StudioAiEditDialog extends StatefulWidget {
  const _StudioAiEditDialog({
    required this.title,
    required this.hintText,
    required this.roleId,
    this.targetPath,
  });

  final String title;
  final String hintText;
  final String roleId;
  final String? targetPath;

  @override
  State<_StudioAiEditDialog> createState() => _StudioAiEditDialogState();
}

class _StudioAiEditDialogState extends State<_StudioAiEditDialog> {
  final TextEditingController _ctrl = TextEditingController();

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  void _submit() {
    final text = _ctrl.text.trim();
    if (text.isEmpty) return;
    Navigator.of(context).pop(text);
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Row(
        children: [
          Expanded(child: Text(widget.title)),
          const SizedBox(width: 8),
          StatusBadge(label: widget.roleId),
        ],
      ),
      content: SizedBox(
        width: 460,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (widget.targetPath != null && widget.targetPath!.isNotEmpty) ...[
              Text(
                'Target: ${widget.targetPath}',
                style: const TextStyle(fontSize: 13.0),
              ),
              const SizedBox(height: 8),
            ],
            TextField(
              key: const Key('studio-ai-edit-input'),
              controller: _ctrl,
              autofocus: true,
              minLines: 3,
              maxLines: 6,
              decoration: InputDecoration(
                hintText: widget.hintText,
                border: const OutlineInputBorder(),
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton.icon(
          key: const Key('studio-ai-edit-submit'),
          onPressed: _submit,
          icon: const Icon(Icons.auto_awesome_outlined, size: 15),
          label: const Text('Send to Worker'),
        ),
      ],
    );
  }
}
