import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../config/server_config.dart';
import 'settings_window.dart';

class GeneralTab extends StatefulWidget {
  const GeneralTab({
    super.key,
    required this.config,
    required this.onChanged,
    required this.pickDirectory,
  });

  final ServerConfig config;
  final ValueChanged<ServerConfig> onChanged;
  final PickDirectoryCallback pickDirectory;

  @override
  State<GeneralTab> createState() => _GeneralTabState();
}

class _GeneralTabState extends State<GeneralTab> {
  late final TextEditingController _portController;
  late final TextEditingController _workspaceController;

  @override
  void initState() {
    super.initState();
    _portController = TextEditingController(text: widget.config.port.toString());
    _workspaceController = TextEditingController(
      text: widget.config.defaultWorkspace ?? '',
    );
  }

  @override
  void didUpdateWidget(covariant GeneralTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    final portStr = widget.config.port.toString();
    if (_portController.text != portStr) {
      _portController.text = portStr;
    }
    final wsStr = widget.config.defaultWorkspace ?? '';
    if (_workspaceController.text != wsStr) {
      _workspaceController.text = wsStr;
    }
  }

  @override
  void dispose() {
    _portController.dispose();
    _workspaceController.dispose();
    super.dispose();
  }

  Future<void> _browseWorkspace() async {
    final chosen = await widget.pickDirectory(
      initialDirectory: widget.config.defaultWorkspace,
    );
    if (chosen == null || chosen.trim().isEmpty) return;
    widget.onChanged(
      widget.config.copyWith(defaultWorkspace: chosen.trim()),
    );
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return ListView(
      padding: const EdgeInsets.all(24),
      children: [
        Text(
          'General',
          style: theme.textTheme.titleLarge,
        ),
        const SizedBox(height: 4),
        Text(
          'Configure server port, default Agent workspace, and desktop startup behavior.',
          style: theme.textTheme.bodyMedium?.copyWith(
            color: theme.colorScheme.onSurfaceVariant,
          ),
        ),
        const SizedBox(height: 20),
        TextField(
          controller: _portController,
          decoration: const InputDecoration(
            labelText: 'Listen port',
            helperText: 'Default is 28860. Changing the port requires restart.',
            border: OutlineInputBorder(),
          ),
          keyboardType: TextInputType.number,
          inputFormatters: [FilteringTextInputFormatter.digitsOnly],
          onChanged: (raw) {
            final parsed = int.tryParse(raw.trim());
            if (parsed != null) {
              widget.onChanged(widget.config.copyWith(port: parsed));
            }
          },
        ),
        const SizedBox(height: 20),
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(
              child: TextField(
                controller: _workspaceController,
                decoration: InputDecoration(
                  labelText: 'Default Agent workspace',
                  helperText:
                      'Opened automatically when starting the background daemon.',
                  border: const OutlineInputBorder(),
                  suffixIcon: widget.config.defaultWorkspace != null
                      ? IconButton(
                          tooltip: 'Clear workspace',
                          icon: const Icon(Icons.clear),
                          onPressed: () {
                            widget.onChanged(
                              widget.config.copyWith(clearDefaultWorkspace: true),
                            );
                          },
                        )
                      : null,
                ),
                onChanged: (raw) {
                  final trimmed = raw.trim();
                  widget.onChanged(
                    trimmed.isEmpty
                        ? widget.config.copyWith(clearDefaultWorkspace: true)
                        : widget.config.copyWith(defaultWorkspace: trimmed),
                  );
                },
              ),
            ),
            const SizedBox(width: 12),
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: OutlinedButton.icon(
                onPressed: _browseWorkspace,
                icon: const Icon(Icons.folder_open_outlined, size: 18),
                label: const Text('Browse…'),
              ),
            ),
          ],
        ),
        const SizedBox(height: 24),
        const Divider(),
        const SizedBox(height: 8),
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          title: const Text('Auto-start server when tray opens'),
          subtitle: const Text(
            'Start the headless Agent and Hub server automatically when Meerai launches.',
          ),
          value: widget.config.autostartServer,
          onChanged: (val) {
            widget.onChanged(widget.config.copyWith(autostartServer: val));
          },
        ),
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          title: const Text('Launch Meerai at OS login'),
          subtitle: const Text(
            'Register Meerai Desktop to start automatically when you sign in.',
          ),
          value: widget.config.launchAtLogin,
          onChanged: (val) {
            widget.onChanged(widget.config.copyWith(launchAtLogin: val));
          },
        ),
        const SizedBox(height: 16),
        Text(
          'Quit behavior',
          style: theme.textTheme.titleSmall,
        ),
        const SizedBox(height: 8),
        SegmentedButton<QuitBehavior>(
          segments: const [
            ButtonSegment<QuitBehavior>(
              value: QuitBehavior.stopServer,
              label: Text('Stop server on quit'),
            ),
            ButtonSegment<QuitBehavior>(
              value: QuitBehavior.detachServer,
              label: Text('Keep server running'),
            ),
          ],
          selected: {widget.config.quitBehavior},
          onSelectionChanged: (selection) {
            widget.onChanged(
              widget.config.copyWith(quitBehavior: selection.first),
            );
          },
        ),
      ],
    );
  }
}
