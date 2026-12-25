import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/status_badge.dart';

class StudioMcpVaultPanel extends StatefulWidget {
  const StudioMcpVaultPanel({
    super.key,
    required this.client,
    this.projectId,
    this.daemonRunning = true,
  });

  final StudioApiClient client;
  final String? projectId;
  final bool daemonRunning;

  @override
  State<StudioMcpVaultPanel> createState() => _StudioMcpVaultPanelState();
}

class _StudioMcpVaultPanelState extends State<StudioMcpVaultPanel> {
  List<StudioMcpPresetInfo> _presets = const [];
  bool _loading = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    if (widget.daemonRunning) {
      unawaited(_reload());
    }
  }

  @override
  void didUpdateWidget(covariant StudioMcpVaultPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId && widget.daemonRunning) {
      unawaited(_reload());
    }
  }

  Future<void> _reload() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final list = await widget.client.fetchMcpCatalog(
        projectId: widget.projectId,
      );
      if (!mounted) return;
      setState(() => _presets = list);
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _storeBearer(StudioMcpPresetInfo preset) async {
    final projectId = widget.projectId;
    if (projectId == null) return;
    final ctrl = TextEditingController();
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: Text('Store token for ${preset.name}'),
        content: TextField(
          controller: ctrl,
          obscureText: true,
          decoration: const InputDecoration(labelText: 'Bearer token'),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogContext).pop(true),
            child: const Text('Save'),
          ),
        ],
      ),
    );
    final token = ctrl.text.trim();
    ctrl.dispose();
    if (saved != true || token.isEmpty || !mounted) return;
    await widget.client.storeMcpCredentials(
      preset.id,
      projectId: projectId,
      bearerToken: token,
    );
    await _reload();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final groups = <(String, String)>[
      ('design_2d', '2D & Design'),
      ('spatial_3d', '3D & Spatial'),
      ('video_stt', 'Video & STT'),
      ('audio_voice', 'Audio & Voice'),
      ('ai_dev_web', 'AI Dev & Web'),
      ('custom', 'Custom'),
    ];
    return Padding(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      'Studio MCP Vault',
                      style: TextStyle(
                        fontSize: 16,
                        fontWeight: FontWeight.w600,
                        color: colors.foregroundStrong,
                      ),
                    ),
                    Text(
                      'Presets start disabled. Credentials stay encrypted inside Studio\'s isolated vault.',
                      style: TextStyle(
                        fontSize: 11.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ],
                ),
              ),
              OutlinedButton.icon(
                onPressed: _loading ? null : () => unawaited(_reload()),
                icon: const Icon(Icons.refresh, size: 14),
                label: const Text('Refresh'),
              ),
            ],
          ),
          if (_error != null) ...[
            const SizedBox(height: 8),
            Text(
              _error!,
              style: TextStyle(fontSize: 11.5, color: colors.destructive),
            ),
          ],
          const SizedBox(height: 12),
          Expanded(
            child: _loading && _presets.isEmpty
                ? const Center(child: CircularProgressIndicator())
                : ListView(
                    children: [
                      for (final (catId, label) in groups) ...[
                        if (_presets.any((p) => p.category == catId)) ...[
                          Padding(
                            padding: const EdgeInsets.only(top: 8, bottom: 6),
                            child: Text(
                              label.toUpperCase(),
                              style: TextStyle(
                                fontSize: 10,
                                fontWeight: FontWeight.w600,
                                letterSpacing: 0.7,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ),
                          for (final preset in _presets.where(
                            (p) => p.category == catId,
                          ))
                            Container(
                              key: Key('studio-mcp-row-${preset.id}'),
                              margin: const EdgeInsets.only(bottom: 6),
                              padding: const EdgeInsets.symmetric(
                                horizontal: 10,
                                vertical: 8,
                              ),
                              decoration: BoxDecoration(
                                color: colors.card,
                                borderRadius: BorderRadius.circular(8),
                                border: Border.all(color: colors.hairline),
                              ),
                              child: Row(
                                children: [
                                  Expanded(
                                    child: Wrap(
                                      spacing: 6,
                                      runSpacing: 4,
                                      crossAxisAlignment:
                                          WrapCrossAlignment.center,
                                      children: [
                                        Text(
                                          preset.name,
                                          style: TextStyle(
                                            fontSize: 12.5,
                                            fontWeight: FontWeight.w600,
                                            color: colors.foregroundStrong,
                                          ),
                                        ),
                                        if (preset.isOpenWeights)
                                          const StatusBadge(
                                            label: 'Open-Weights',
                                          ),
                                        if (preset.requiresExplicitApproval)
                                          const StatusBadge(
                                            label: 'Editor · Ask',
                                          ),
                                        StatusBadge(label: preset.status),
                                      ],
                                    ),
                                  ),
                                  if (widget.projectId != null) ...[
                                    OutlinedButton(
                                      onPressed: () =>
                                          unawaited(_storeBearer(preset)),
                                      child: Text(
                                        preset.hasCredentials
                                            ? 'Update Key'
                                            : 'Set Key',
                                      ),
                                    ),
                                    if (preset.hasCredentials) ...[
                                      const SizedBox(width: 6),
                                      TextButton(
                                        onPressed: () => unawaited(
                                          widget.client
                                              .clearMcpCredentials(
                                                preset.id,
                                                projectId: widget.projectId!,
                                              )
                                              .then((_) => _reload()),
                                        ),
                                        child: const Text('Clear'),
                                      ),
                                    ],
                                  ],
                                ],
                              ),
                            ),
                        ],
                      ],
                    ],
                  ),
          ),
        ],
      ),
    );
  }
}
