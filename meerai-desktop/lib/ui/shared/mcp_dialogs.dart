import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import '../widgets/field.dart';
import '../widgets/form_dialog.dart';
import '../widgets/select.dart';
import '../widgets/switch_row.dart';

class McpServerFormResult {
  const McpServerFormResult({
    required this.serverId,
    required this.transport,
    this.command,
    this.args = const [],
    this.url,
    this.enabled = true,
  });

  final String serverId;
  final String transport;
  final String? command;
  final List<String> args;
  final String? url;
  final bool enabled;
}

Future<McpServerFormResult?> showMcpServerFormDialog(
  BuildContext context, {
  String title = 'Add MCP Server',
  String confirmLabel = 'Save',
  String initialId = '',
  String initialTransport = 'stdio',
  String initialCommand = '',
  String initialArgs = '',
  String initialUrl = '',
  bool initialEnabled = true,
  bool idReadOnly = false,
  Key? idKey,
  Key? commandKey,
  Key? urlKey,
  Key? saveKey,
}) {
  return showDialog<McpServerFormResult>(
    context: context,
    builder: (_) => _McpServerFormDialog(
      title: title,
      confirmLabel: confirmLabel,
      initialId: initialId,
      initialTransport: initialTransport,
      initialCommand: initialCommand,
      initialArgs: initialArgs,
      initialUrl: initialUrl,
      initialEnabled: initialEnabled,
      idReadOnly: idReadOnly,
      idKey: idKey,
      commandKey: commandKey,
      urlKey: urlKey,
      saveKey: saveKey,
    ),
  );
}

class _McpServerFormDialog extends StatefulWidget {
  const _McpServerFormDialog({
    required this.title,
    required this.confirmLabel,
    required this.initialId,
    required this.initialTransport,
    required this.initialCommand,
    required this.initialArgs,
    required this.initialUrl,
    required this.initialEnabled,
    required this.idReadOnly,
    this.idKey,
    this.commandKey,
    this.urlKey,
    this.saveKey,
  });

  final String title;
  final String confirmLabel;
  final String initialId;
  final String initialTransport;
  final String initialCommand;
  final String initialArgs;
  final String initialUrl;
  final bool initialEnabled;
  final bool idReadOnly;
  final Key? idKey;
  final Key? commandKey;
  final Key? urlKey;
  final Key? saveKey;

  @override
  State<_McpServerFormDialog> createState() => _McpServerFormDialogState();
}

class _McpServerFormDialogState extends State<_McpServerFormDialog> {
  late final TextEditingController _idCtrl = TextEditingController(
    text: widget.initialId,
  );
  late final TextEditingController _cmdCtrl = TextEditingController(
    text: widget.initialCommand,
  );
  late final TextEditingController _argsCtrl = TextEditingController(
    text: widget.initialArgs,
  );
  late final TextEditingController _urlCtrl = TextEditingController(
    text: widget.initialUrl,
  );
  late String _transport = widget.initialTransport == 'http' ? 'http' : 'stdio';
  late bool _enabled = widget.initialEnabled;

  @override
  void dispose() {
    _idCtrl.dispose();
    _cmdCtrl.dispose();
    _argsCtrl.dispose();
    _urlCtrl.dispose();
    super.dispose();
  }

  void _submit() {
    final id = _idCtrl.text.trim();
    if (id.isEmpty) return;
    final args = _argsCtrl.text
        .trim()
        .split(RegExp(r'\s+'))
        .where((s) => s.isNotEmpty)
        .toList(growable: false);
    Navigator.of(context).pop(
      McpServerFormResult(
        serverId: id,
        transport: _transport,
        command: _transport == 'stdio' ? _cmdCtrl.text.trim() : null,
        args: _transport == 'stdio' ? args : const [],
        url: _transport == 'http' ? _urlCtrl.text.trim() : null,
        enabled: _enabled,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: widget.title,
      icon: Icons.extension_outlined,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Field(
            label: 'Server ID',
            child: TextField(
              key: widget.idKey,
              controller: _idCtrl,
              readOnly: widget.idReadOnly,
              enabled: !widget.idReadOnly,
              decoration: const InputDecoration(hintText: 'e.g. github'),
            ),
          ),
          const SizedBox(height: 12),
          Field(
            label: 'Transport',
            child: Select<String>(
              value: _transport,
              options: const [
                SelectOption(value: 'stdio', label: 'stdio (local command)'),
                SelectOption(value: 'http', label: 'HTTP / Streamable'),
              ],
              onChanged: (next) {
                if (next != null) setState(() => _transport = next);
              },
            ),
          ),
          const SizedBox(height: 12),
          if (_transport == 'stdio') ...[
            Field(
              label: 'Command',
              child: TextField(
                key: widget.commandKey,
                controller: _cmdCtrl,
                decoration: const InputDecoration(hintText: 'e.g. npx'),
              ),
            ),
            const SizedBox(height: 12),
            Field(
              label: 'Arguments (space-separated)',
              child: TextField(
                controller: _argsCtrl,
                decoration: const InputDecoration(
                  hintText: 'e.g. -y @modelcontextprotocol/server-filesystem',
                ),
              ),
            ),
          ] else
            Field(
              label: 'Endpoint URL',
              child: TextField(
                key: widget.urlKey,
                controller: _urlCtrl,
                decoration: const InputDecoration(
                  hintText: 'https://example.com/mcp',
                ),
              ),
            ),
          const SizedBox(height: 12),
          SwitchRow(
            title: 'Enabled',
            value: _enabled,
            onChanged: (v) => setState(() => _enabled = v),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: widget.saveKey,
          onPressed: _submit,
          child: Text(widget.confirmLabel),
        ),
      ],
    );
  }
}

Future<String?> showMcpBearerTokenDialog(
  BuildContext context, {
  required String serverId,
  String title = 'Set MCP Bearer Token',
  String hintText = 'Paste bearer token…',
}) {
  return showTextPromptDialog(
    context,
    title: title,
    message: 'Enter bearer token for "$serverId".',
    label: 'Bearer Token',
    hintText: hintText,
    confirmLabel: 'Save Token',
    icon: Icons.key_outlined,
  );
}

bool isMcpUnauthorizedStatus(String status) {
  final lower = status.trim().toLowerCase();
  return lower == 'needs_auth' ||
      lower == 'needs auth' ||
      lower == 'needsauth' ||
      lower == 'oauth_required' ||
      lower == 'unauthorized' ||
      lower == 'expired';
}

String mcpStatusLabel(String status) {
  final trimmed = status.trim();
  if (trimmed.isEmpty) return 'Configured';
  if (isMcpUnauthorizedStatus(trimmed)) return 'Unauthorized';
  return switch (trimmed.toLowerCase()) {
    'connected' => 'Connected',
    'authenticated' => 'Authenticated',
    'ready' => 'Ready',
    'ok' => 'OK',
    'configured' => 'Configured',
    'pending' => 'Pending',
    'connecting' => 'Connecting',
    'untrusted' || 'needs trust' => 'Needs Trust',
    'undeclared' => 'Undeclared',
    'disabled' => 'Disabled',
    'failed' || 'error' => 'Failed',
    'disconnected' => 'Disconnected',
    _ => trimmed,
  };
}

AppTone mcpStatusTone(String status) {
  final lower = status.trim().toLowerCase();
  if (isMcpUnauthorizedStatus(lower)) return AppTone.warning;
  return switch (lower) {
    'connected' || 'ready' || 'ok' || 'authenticated' => AppTone.success,
    'pending' ||
    'connecting' ||
    'untrusted' ||
    'needs trust' => AppTone.warning,
    'error' || 'failed' || 'disconnected' => AppTone.destructive,
    _ => AppTone.neutral,
  };
}
