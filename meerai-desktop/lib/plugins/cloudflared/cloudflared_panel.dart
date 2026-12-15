import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../config/desktop_config.dart';
import '../../daemon/daemon_controller.dart';
import '../../theme/meerai_theme.dart';
import '../../ui/widgets/meerai_banner.dart';
import '../../ui/widgets/meerai_code_box.dart';
import '../../ui/widgets/meerai_field.dart';
import '../../ui/widgets/meerai_segmented_control.dart';
import '../../ui/widgets/meerai_switch_row.dart';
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
    _configFileController =
        TextEditingController(text: cfg.configFilePath ?? '');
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

  Future<String?> _pickFile({
    List<String> allowedExtensions = const [],
  }) async {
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
              contentPadding: const EdgeInsets.fromLTRB(20, 12, 20, 16),
              actionsPadding: const EdgeInsets.fromLTRB(20, 0, 20, 16),
              content: SizedBox(
                width: 360,
                child: MeeraiField(
                  label: 'Tunnel token (stored in OS keychain)',
                  child: TextField(
                    controller: textController,
                    obscureText: true,
                    autofocus: true,
                    decoration: InputDecoration(
                      hintText: 'Paste token',
                      errorText: errorText,
                    ),
                  ),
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
    final colors = MeeraiColors.of(context);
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
        if (warnings.isNotEmpty) ...[
          MeeraiBanner(
            tone: MeeraiTone.warning,
            title: 'Access configuration required for Cloudflare Tunnel',
            message: '',
            bullets: warnings,
            trailing: OutlinedButton(
              onPressed: () => widget.onNavigateTab(1),
              child: const Text('Open Access'),
            ),
          ),
          const SizedBox(height: MeeraiSpacing.lg),
        ],
        if (binary != null)
          MeeraiBanner(
            tone: MeeraiTone.success,
            title: 'Detected: ${binary.path}',
            message: binary.version ?? '',
          )
        else
          const MeeraiBanner(
            tone: MeeraiTone.destructive,
            title: 'cloudflared not found on PATH.',
            message: 'Install cloudflared yourself (never bundled by Meerai):',
            bullets: [
              'macOS: brew install cloudflared',
              'Windows: winget install --id Cloudflare.cloudflared',
              'Linux: install cloudflared from Cloudflare package repository',
            ],
          ),
        const SizedBox(height: MeeraiSpacing.lg),
        MeeraiField(
          label: 'Custom cloudflared binary path (optional)',
          trailing: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              OutlinedButton(
                style: MeeraiButtonStyles.fieldOutlined(context),
                onPressed: _browseBinary,
                child: const Text('Browse…'),
              ),
              const SizedBox(width: MeeraiSpacing.sm),
              OutlinedButton(
                style: MeeraiButtonStyles.fieldOutlined(context),
                onPressed: plugin.detectBinary,
                child: const Text('Re-check'),
              ),
            ],
          ),
          child: TextField(
            controller: _binaryController,
            style: MeeraiTypography.monoStyle(12.5, color: colors.foreground),
            decoration: const InputDecoration(hintText: 'Auto-detect from PATH'),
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
        const SizedBox(height: MeeraiSpacing.lg),
        Text(
          'Tunnel run mode',
          style: TextStyle(
            fontSize: 12,
            fontWeight: FontWeight.w500,
            color: colors.foreground,
          ),
        ),
        const SizedBox(height: 6),
        MeeraiSegmentedControl<CloudflaredRunMode>(
          value: pluginCfg.runMode,
          onChanged: (mode) {
            _savePluginConfig(pluginCfg.copyWith(runMode: mode));
          },
          options: CloudflaredRunMode.values
              .map(
                (m) => MeeraiSegmentOption<CloudflaredRunMode>(
                  value: m,
                  label: m.label,
                ),
              )
              .toList(growable: false),
        ),
        const SizedBox(height: MeeraiSpacing.md),
        if (pluginCfg.runMode == CloudflaredRunMode.managedToken)
          Container(
            padding: const EdgeInsets.all(MeeraiSpacing.md),
            decoration: BoxDecoration(
              color: colors.background,
              borderRadius: MeeraiRadii.radiusLg,
              border: Border.all(color: colors.border),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Text(
                      'Tunnel token',
                      style: TextStyle(
                        fontSize: 12,
                        fontWeight: FontWeight.w600,
                        color: colors.foreground,
                      ),
                    ),
                    const Spacer(),
                    Text(
                      plugin.tokenStatus.configured
                          ? (plugin.tokenStatus.keychainAvailable
                              ? 'Stored in OS keychain'
                              : 'Stored in session memory')
                          : 'Not configured',
                      style: TextStyle(
                        fontSize: 11.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: MeeraiSpacing.sm),
                Wrap(
                  spacing: MeeraiSpacing.sm,
                  runSpacing: MeeraiSpacing.sm,
                  children: [
                    OutlinedButton(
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
          )
        else ...[
          MeeraiField(
            label: 'cloudflared config.yml path',
            trailing: OutlinedButton(
              style: MeeraiButtonStyles.fieldOutlined(context),
              onPressed: _browseConfigFile,
              child: const Text('Browse…'),
            ),
            child: TextField(
              controller: _configFileController,
              style: MeeraiTypography.monoStyle(12.5, color: colors.foreground),
              decoration:
                  const InputDecoration(hintText: '~/.cloudflared/config.yml'),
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
          const SizedBox(height: MeeraiSpacing.md),
          MeeraiField(
            label: 'Tunnel name or UUID (optional)',
            child: TextField(
              controller: _tunnelNameController,
              decoration: const InputDecoration(hintText: 'meerai-hub'),
              onSubmitted: (raw) {
                final trimmed = raw.trim();
                _savePluginConfig(
                  trimmed.isEmpty
                      ? pluginCfg.copyWith(clearTunnelName: true)
                      : pluginCfg.copyWith(tunnelName: trimmed),
                );
              },
            ),
          ),
        ],
        const SizedBox(height: MeeraiSpacing.sm),
        MeeraiSwitchRow(
          title: 'Auto-start tunnel when server starts',
          subtitle:
              'Stops the supervised cloudflared process when Meerai stops or quits.',
          value: pluginCfg.autoStartWithDaemon,
          onChanged: (value) {
            _savePluginConfig(pluginCfg.copyWith(autoStartWithDaemon: value));
          },
        ),
        const SizedBox(height: MeeraiSpacing.sm),
        Wrap(
          spacing: MeeraiSpacing.sm,
          runSpacing: MeeraiSpacing.sm,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            if (plugin.isRunning || plugin.isStarting)
              OutlinedButton.icon(
                onPressed: plugin.stopTunnel,
                icon: const Icon(Icons.stop, size: 15),
                label: const Text('Stop Tunnel'),
              )
            else
              FilledButton.icon(
                onPressed: () => plugin.startTunnel(widget.daemon),
                icon: const Icon(Icons.play_arrow, size: 15),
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
                style: TextStyle(
                  fontSize: 12,
                  fontWeight: FontWeight.w500,
                  color: colors.info,
                ),
              ),
          ],
        ),
        if (plugin.lastError != null) ...[
          const SizedBox(height: MeeraiSpacing.md),
          MeeraiBanner(
            tone: MeeraiTone.destructive,
            message: plugin.lastError!,
            selectable: true,
          ),
        ],
        if (plugin.logs.isNotEmpty) ...[
          const SizedBox(height: MeeraiSpacing.md),
          MeeraiLogBox(
            lines: plugin.logs,
            maxHeight: 140,
            padding: const EdgeInsets.all(MeeraiSpacing.md),
          ),
        ],
        const SizedBox(height: MeeraiSpacing.lg),
        Text(
          'Setup snippets',
          style: TextStyle(
            fontSize: 12,
            fontWeight: FontWeight.w600,
            color: colors.foreground,
          ),
        ),
        const SizedBox(height: MeeraiSpacing.sm),
        MeeraiSnippetCard(
          title: 'config.yml ingress snippet',
          code: ingressYaml,
          onCopy: () => _copySnippet('Ingress YAML', ingressYaml),
        ),
        const SizedBox(height: MeeraiSpacing.sm),
        MeeraiSnippetCard(
          title: 'Manual CLI command',
          code: cliSnippet,
          onCopy: () => _copySnippet('CLI command', cliSnippet),
        ),
        const SizedBox(height: MeeraiSpacing.sm),
        Text(
          bypassNote,
          style: TextStyle(
            fontSize: 11.5,
            height: 1.4,
            color: colors.mutedForeground,
          ),
        ),
      ],
    );
  }
}
