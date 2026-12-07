import 'package:material_ui/material_ui.dart';

import '../daemon/daemon_controller.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';

class PluginsTab extends StatelessWidget {
  const PluginsTab({
    super.key,
    required this.controller,
    required this.onNavigateTab,
    this.pluginManager,
    this.pickFile,
  });

  final DaemonController controller;
  final DesktopPluginManager? pluginManager;
  final ValueChanged<int> onNavigateTab;
  final PickFileCallback? pickFile;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final manager = pluginManager;

    if (manager == null) {
      return ListView(
        padding: const EdgeInsets.all(24),
        children: [
          Text('Plugins', style: theme.textTheme.titleLarge),
          const SizedBox(height: 8),
          Text(
            'Plugin manager is not initialized.',
            style: theme.textTheme.bodyMedium
                ?.copyWith(color: scheme.onSurfaceVariant),
          ),
        ],
      );
    }

    return ListView(
      padding: const EdgeInsets.all(24),
      children: [
        Text('Plugins', style: theme.textTheme.titleLarge),
        const SizedBox(height: 4),
        Text(
          'Optional desktop integrations. All plugins are disabled by default and stored in desktop.yml.',
          style: theme.textTheme.bodyMedium
              ?.copyWith(color: scheme.onSurfaceVariant),
        ),
        if (manager.lastError != null) ...[
          const SizedBox(height: 16),
          Card(
            color: scheme.errorContainer,
            child: Padding(
              padding: const EdgeInsets.all(14),
              child: Text(
                manager.lastError!,
                style: theme.textTheme.bodySmall
                    ?.copyWith(color: scheme.onErrorContainer),
              ),
            ),
          ),
        ],
        const SizedBox(height: 20),
        for (final plugin in manager.plugins) ...[
          Card.outlined(
            child: Padding(
              padding: const EdgeInsets.all(18),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Wrap(
                              spacing: 8,
                              runSpacing: 6,
                              crossAxisAlignment: WrapCrossAlignment.center,
                              children: [
                                Text(
                                  plugin.displayName,
                                  style: theme.textTheme.titleMedium?.copyWith(
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                                _PluginStatusChip(status: plugin.runtimeStatus),
                              ],
                            ),
                            const SizedBox(height: 4),
                            Text(
                              plugin.summary,
                              style: theme.textTheme.bodySmall?.copyWith(
                                color: scheme.onSurfaceVariant,
                              ),
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(width: 12),
                      Switch(
                        value: plugin.isEnabled,
                        onChanged: (enabled) =>
                            manager.setPluginEnabled(plugin.id, enabled),
                      ),
                    ],
                  ),
                  if (plugin.isEnabled) ...[
                    const SizedBox(height: 12),
                    plugin.buildSettingsPanel(
                      context,
                      daemon: controller,
                      manager: manager,
                      onNavigateTab: onNavigateTab,
                      pickFile: pickFile,
                    ),
                  ],
                ],
              ),
            ),
          ),
          const SizedBox(height: 16),
        ],
      ],
    );
  }
}

class _PluginStatusChip extends StatelessWidget {
  const _PluginStatusChip({required this.status});

  final PluginRuntimeStatus status;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final (Color bg, Color fg) = switch (status) {
      PluginRuntimeStatus.disabled => (
          scheme.surfaceContainerHighest,
          scheme.onSurfaceVariant,
        ),
      PluginRuntimeStatus.ready => (
          scheme.secondaryContainer,
          scheme.onSecondaryContainer,
        ),
      PluginRuntimeStatus.starting => (
          scheme.tertiaryContainer,
          scheme.onTertiaryContainer,
        ),
      PluginRuntimeStatus.running => (
          scheme.primaryContainer,
          scheme.onPrimaryContainer,
        ),
      PluginRuntimeStatus.error => (
          scheme.errorContainer,
          scheme.onErrorContainer,
        ),
    };

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(999),
      ),
      child: Text(
        status.label,
        style: Theme.of(context).textTheme.labelSmall?.copyWith(color: fg),
      ),
    );
  }
}
