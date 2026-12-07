import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../config/desktop_config.dart';
import '../../daemon/daemon_controller.dart';
import '../desktop_plugin.dart';
import '../plugin_manager.dart';
import 'cloudflared_plugin.dart';
import 'cloudflared_snippets.dart';
import 'cloudflared_token_store.dart';

class CloudflaredPanel extends StatefulWidget {
  const CloudflaredPanel({
    super.key,
    required this.plugin,
    required this.daemon,
    required this.manager,
    required this.onNavigateTab,
    this.pickFile,
  });

  final CloudflaredPlugin plugin;
  final DaemonController daemon;
  final DesktopPluginManager manager;
  final ValueChanged<int> onNavigateTab;
  final PickFileCallback? pickFile;

  @override
  State<CloudflaredPanel> createState() => _CloudflaredPanelState();
}

class _CloudflaredPanelState extends State<CloudflaredPanel> {
  late final TextEditingController _binaryController;
  late final TextEditingController _configFileController;
  late final TextEditingController _tunnelNameController;
  String? _notice;

  @override
  void initState() {
    super.initState();
    final cfg = widget.plugin.pluginConfig;
    _binaryController = TextEditingController(text: cfg.binaryPath ?? '');
    _configFileController = TextEditingController(text: cfg.configFilePath ?? '');
    _tunnelNameController = TextEditingController(text: cfg.tunnelName ?? '');
  }

  @override
  void didUpdateWidget(covariant CloudflaredPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    final cfg = widget.plugin.pluginConfig;
    if (_binaryController.text != (cfg.binaryPath ?? '')) {
      _binaryController.text = cfg.binaryPath ?? '';
    }
    if (_configFileController.text != (cfg.configFilePath ?? '')) {
      _configFileController.text = cfg.configFilePath ?? '';
    }
    if (_tunnelNameController.text != (cfg.tunnelName ?? '')) {
      _tunnelNameController.text = cfg.tunnelName ?? '';
    }
  }

  @override
  void dispose() {
    _binaryController.dispose();
    _configFileController.dispose();
    _tunnelNameController.dispose();
    super.dispose();
  }

  Future<String?> _pickFile({List<String> allowedExtensions = const []}) async {
    if (widget.pickFile != null) {
      return widget.pickFile!(allowedExtensions: allowedExtensions);
    }
    final groups = allowedExtensions.isEmpty
        ? const <XTypeGroup>[]
        : <XTypeGroup>[XTypeGroup(extensions: allowedExtensions)];
    final picked = await openFile(acceptedTypeGroups: groups);
    return picked?.path;
  }

  Future<void> _savePluginConfig(CloudflaredPluginConfig next) async {
    await widget.manager.updateConfig(
      widget.manager.config.copyWith(cloudflared: next),
    );
  }

  Future<void> _browseBinary() async {
    final path = await _pickFile();
    if (!mounted || path == null || path.trim().isEmpty) return;
    _binaryController.text = path.trim();
    await _savePluginConfig(
      widget.plugin.pluginConfig.copyWith(binaryPath: path.trim()),
    );
  }

  Future<void> _browseConfigFile() async {
    final path = await _pickFile(allowedExtensions: const ['yml', 'yaml']);
    if (!mounted || path == null || path.trim().isEmpty) return;
    _configFileController.text = path.trim();
    await _savePluginConfig(
      widget.plugin.pluginConfig.copyWith(configFilePath: path.trim()),
    );
  }

  Future<void> _showSetTokenDialog() async {
    final textController = TextEditingController();
    String? errorText;
    final submitted = await showDialog<String>(
      context: context,
      builder: (ctx) {
        return StatefulBuilder(
          builder: (ctx, setDialogState) {
            return AlertDialog(
              title: const Text('Set Cloudflare Tunnel Token'),
              content: TextField(
                controller: textController,
                obscureText: true,
                autofocus: true,
                decoration: InputDecoration(
                  labelText: 'Tunnel token (stored in OS keychain)',
                  errorText: errorText,
                  border: const OutlineInputBorder(),
                ),
              ),
              actions: [
                TextButton(
                  onPressed: () => Navigator.of(ctx).pop(),
                  child: const Text('Cancel'),
                ),
                FilledButton(
                  onPressed: () {
                    final err = validateCloudflaredToken(textController.text);
                    if (err != null) {
                      setDialogState(() => errorText = err);
                      return;
                    }
                    Navigator.of(ctx).pop(textController.text);
                  },
                  child: const Text('Save'),
                ),
              ],
            );
          },
        );
      },
    );
    textController.dispose();
    if (submitted == null) return;
    await widget.plugin.setToken(submitted);
    if (!mounted) return;
    setState(() {
      _notice = widget.plugin.tokenStatus.keychainAvailable
          ? 'Saved Cloudflare Tunnel token in the OS keychain.'
          : 'Saved Cloudflare Tunnel token in session memory.';
    });
  }

  Future<void> _copySnippet(String label, String text) async {
    await Clipboard.setData(ClipboardData(text: text));
    if (!mounted) return;
    setState(() {
      _notice = '$label copied to clipboard.';
    });
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final plugin = widget.plugin;
    final pluginCfg = plugin.pluginConfig;
    final serverCfg = widget.daemon.config;
    final binary = plugin.binaryInfo;
    final warnings = cloudflaredCompatibilityWarnings(serverCfg);
    final ingressYaml = buildCloudflaredIngressYaml(serverCfg);
    final cliSnippet = buildCloudflaredCliSnippet(
      pluginConfig: pluginCfg,
      serverConfig: serverCfg,
    );
    final bypassNote = buildCloudflareWebhookBypassNote(serverCfg);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const Divider(),
        const SizedBox(height: 12),
        if (warnings.isNotEmpty) ...[
          Card(
            color: scheme.tertiaryContainer,
            child: Padding(
              padding: const EdgeInsets.all(14),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Icon(
                        Icons.warning_amber_rounded,
                        color: scheme.onTertiaryContainer,
                        size: 20,
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          'Access configuration required for Cloudflare Tunnel',
                          style: theme.textTheme.titleSmall?.copyWith(
                            color: scheme.onTertiaryContainer,
                          ),
                        ),
                      ),
                      OutlinedButton(
                        onPressed: () => widget.onNavigateTab(1),
                        child: const Text('Open Access'),
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  for (final warning in warnings)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 4),
                      child: Text(
                        '• $warning',
                        style: theme.textTheme.bodySmall?.copyWith(
                          color: scheme.onTertiaryContainer,
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 16),
        ],
        Text('User-installed cloudflared binary',
            style: theme.textTheme.titleSmall),
        const SizedBox(height: 8),
        if (binary != null)
          Card.outlined(
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text('Detected: ${binary.path}',
                      style: theme.textTheme.bodyMedium),
                  if (binary.version != null) ...[
                    const SizedBox(height: 4),
                    Text(
                      binary.version!,
                      style: theme.textTheme.bodySmall
                          ?.copyWith(color: scheme.onSurfaceVariant),
                    ),
                  ],
                ],
              ),
            ),
          )
        else
          Card.outlined(
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    'cloudflared not found on PATH.',
                    style: theme.textTheme.bodyMedium
                        ?.copyWith(color: scheme.error),
                  ),
                  const SizedBox(height: 6),
                  Text(
                    'Install cloudflared yourself (never bundled by Meerai):\n'
                    '• macOS: brew install cloudflared\n'
                    '• Windows: winget install --id Cloudflare.cloudflared\n'
                    '• Linux: install cloudflared from Cloudflare package repository',
                    style: theme.textTheme.bodySmall,
                  ),
                ],
              ),
            ),
          ),
        const SizedBox(height: 10),
        Row(
          children: [
            Expanded(
              child: TextField(
                controller: _binaryController,
                decoration: const InputDecoration(
                  labelText: 'Custom binary path (optional)',
                  hintText: 'Auto-detect from PATH',
                  border: OutlineInputBorder(),
                ),
                onSubmitted: (raw) {
                  final trimmed = raw.trim();
                  _savePluginConfig(
                    trimmed.isEmpty
                        ? pluginCfg.copyWith(clearBinaryPath: true)
                        : pluginCfg.copyWith(binaryPath: trimmed),
                  );
                },
              ),
            ),
            const SizedBox(width: 8),
            OutlinedButton(
              onPressed: _browseBinary,
              child: const Text('Browse…'),
            ),
            const SizedBox(width: 8),
            OutlinedButton(
              onPressed: plugin.detectBinary,
              child: const Text('Re-check'),
            ),
          ],
        ),
        const SizedBox(height: 16),
        Text('Tunnel run mode', style: theme.textTheme.titleSmall),
        const SizedBox(height: 8),
        SegmentedButton<CloudflaredRunMode>(
          segments: CloudflaredRunMode.values
              .map(
                (m) => ButtonSegment<CloudflaredRunMode>(
                  value: m,
                  label: Text(m.label),
                ),
              )
              .toList(growable: false),
          selected: {pluginCfg.runMode},
          onSelectionChanged: (selection) {
            _savePluginConfig(pluginCfg.copyWith(runMode: selection.first));
          },
        ),
        const SizedBox(height: 12),
        if (pluginCfg.runMode == CloudflaredRunMode.managedToken)
          Card.outlined(
            child: Padding(
              padding: const EdgeInsets.all(14),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Text('Tunnel token', style: theme.textTheme.titleSmall),
                      const Spacer(),
                      Text(
                        plugin.tokenStatus.configured
                            ? (plugin.tokenStatus.keychainAvailable
                                ? 'Stored in OS keychain'
                                : 'Stored in session memory')
                            : 'Not configured',
                        style: theme.textTheme.labelMedium
                            ?.copyWith(color: scheme.onSurfaceVariant),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      FilledButton.tonal(
                        onPressed: _showSetTokenDialog,
                        child: const Text('Set Token…'),
                      ),
                      TextButton(
                        onPressed: plugin.tokenStatus.configured
                            ? () async {
                                await plugin.clearToken();
                                if (!mounted) return;
                                setState(() {
                                  _notice = 'Cleared Cloudflare Tunnel token.';
                                });
                              }
                            : null,
                        child: const Text('Clear Token'),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          )
        else ...[
          Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _configFileController,
                  decoration: const InputDecoration(
                    labelText: 'cloudflared config.yml path',
                    hintText: '~/.cloudflared/config.yml',
                    border: OutlineInputBorder(),
                  ),
                  onSubmitted: (raw) {
                    final trimmed = raw.trim();
                    _savePluginConfig(
                      trimmed.isEmpty
                          ? pluginCfg.copyWith(clearConfigFilePath: true)
                          : pluginCfg.copyWith(configFilePath: trimmed),
                    );
                  },
                ),
              ),
              const SizedBox(width: 8),
              OutlinedButton(
                onPressed: _browseConfigFile,
                child: const Text('Browse…'),
              ),
            ],
          ),
          const SizedBox(height: 10),
          TextField(
            controller: _tunnelNameController,
            decoration: const InputDecoration(
              labelText: 'Tunnel name or UUID (optional)',
              border: OutlineInputBorder(),
            ),
            onSubmitted: (raw) {
              final trimmed = raw.trim();
              _savePluginConfig(
                trimmed.isEmpty
                    ? pluginCfg.copyWith(clearTunnelName: true)
                    : pluginCfg.copyWith(tunnelName: trimmed),
              );
            },
          ),
        ],
        const SizedBox(height: 8),
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          title: const Text('Auto-start tunnel when server starts'),
          subtitle: const Text(
            'Stops the supervised cloudflared process when Meerai stops or quits.',
          ),
          value: pluginCfg.autoStartWithDaemon,
          onChanged: (value) {
            _savePluginConfig(pluginCfg.copyWith(autoStartWithDaemon: value));
          },
        ),
        const SizedBox(height: 8),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            if (plugin.isRunning || plugin.isStarting)
              OutlinedButton.icon(
                onPressed: plugin.stopTunnel,
                icon: const Icon(Icons.stop, size: 16),
                label: const Text('Stop Tunnel'),
              )
            else
              FilledButton.icon(
                onPressed: () => plugin.startTunnel(widget.daemon),
                icon: const Icon(Icons.play_arrow, size: 18),
                label: const Text('Start Tunnel'),
              ),
            if (plugin.logs.isNotEmpty)
              TextButton(
                onPressed: plugin.clearLogs,
                child: const Text('Clear Logs'),
              ),
            if (_notice != null)
              Text(
                _notice!,
                style: theme.textTheme.bodySmall?.copyWith(color: scheme.primary),
              ),
          ],
        ),
        if (plugin.lastError != null) ...[
          const SizedBox(height: 10),
          Card(
            color: scheme.errorContainer,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: SelectableText(
                plugin.lastError!,
                style: theme.textTheme.bodySmall
                    ?.copyWith(color: scheme.onErrorContainer),
              ),
            ),
          ),
        ],
        if (plugin.logs.isNotEmpty) ...[
          const SizedBox(height: 10),
          Container(
            width: double.infinity,
            constraints: const BoxConstraints(maxHeight: 140),
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              color: scheme.surfaceContainerLowest,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: theme.dividerColor),
            ),
            child: ListView.builder(
              shrinkWrap: true,
              itemCount: plugin.logs.length,
              itemBuilder: (context, index) {
                return SelectableText(
                  plugin.logs[index],
                  style: const TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 12,
                    height: 1.35,
                  ),
                );
              },
            ),
          ),
        ],
        const SizedBox(height: 16),
        Text('Setup snippets', style: theme.textTheme.titleSmall),
        const SizedBox(height: 8),
        _SnippetBox(
          title: 'config.yml ingress snippet',
          code: ingressYaml,
          onCopy: () => _copySnippet('Ingress YAML', ingressYaml),
        ),
        const SizedBox(height: 8),
        _SnippetBox(
          title: 'Manual CLI command',
          code: cliSnippet,
          onCopy: () => _copySnippet('CLI command', cliSnippet),
        ),
        const SizedBox(height: 8),
        Text(
          bypassNote,
          style: theme.textTheme.bodySmall
              ?.copyWith(color: scheme.onSurfaceVariant),
        ),
      ],
    );
  }
}

class _SnippetBox extends StatelessWidget {
  const _SnippetBox({
    required this.title,
    required this.code,
    required this.onCopy,
  });

  final String title;
  final String code;
  final VoidCallback onCopy;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card.outlined(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Text(title, style: theme.textTheme.labelMedium),
                const Spacer(),
                TextButton.icon(
                  onPressed: onCopy,
                  icon: const Icon(Icons.copy, size: 14),
                  label: const Text('Copy'),
                ),
              ],
            ),
            SelectableText(
              code,
              style: const TextStyle(
                fontFamily: 'monospace',
                fontSize: 12,
                height: 1.4,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
