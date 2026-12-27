import 'package:material_ui/material_ui.dart';

import '../daemon/daemon_controller.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import '../theme/app_theme.dart';
import 'widgets/app_banner.dart';
import 'widgets/app_card.dart';
import 'widgets/page_body.dart';
import 'widgets/settings_group.dart';
import 'widgets/status_badge.dart';
import 'widgets/app_switch.dart';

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
    final colors = AppColors.of(context);
    final manager = pluginManager;

    if (manager == null) {
      return const PageBody(
        maxWidth: AppLayout.settingsContentMaxWidth,
        children: [
          SettingsPageHeader(
            title: 'Plugins',
            subtitle:
                'Optional desktop integrations. Plugin manager is not initialized.',
          ),
        ],
      );
    }

    return PageBody(
      maxWidth: AppLayout.settingsContentMaxWidth,
      children: [
        const SettingsPageHeader(
          title: 'Plugins',
          subtitle:
              'Optional desktop integrations. All plugins are disabled by default and stored in desktop.yml.',
        ),
        if (manager.lastError != null) ...[
          const SizedBox(height: AppSpacing.xl),
          AppBanner(
            tone: AppTone.destructive,
            message: manager.lastError!,
          ),
        ],
        const SizedBox(height: AppSpacing.xl),
        for (var i = 0; i < manager.plugins.length; i++) ...[
          if (i > 0) const SizedBox(height: AppSpacing.xl),
          AppCard(
            title: manager.plugins[i].displayName,
            subtitle: manager.plugins[i].summary,
            trailing: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                _PluginStatusBadge(status: manager.plugins[i].runtimeStatus),
                const SizedBox(width: AppSpacing.md),
                AppSwitch(
                  value: manager.plugins[i].isEnabled,
                  onChanged: (enabled) => manager.setPluginEnabled(
                    manager.plugins[i].id,
                    enabled,
                  ),
                ),
              ],
            ),
            child: manager.plugins[i].isEnabled
                ? manager.plugins[i].buildSettingsPanel(
                    context,
                    daemon: controller,
                    manager: manager,
                    onNavigateTab: onNavigateTab,
                    pickFile: pickFile,
                  )
                : Text(
                    'Enable this plugin to configure and supervise it with Meerai.',
                    style: TextStyle(
                      fontSize: 13.5,
                      color: colors.mutedForeground,
                    ),
                  ),
          ),
        ],
      ],
    );
  }
}

class _PluginStatusBadge extends StatelessWidget {
  const _PluginStatusBadge({required this.status});

  final PluginRuntimeStatus status;

  @override
  Widget build(BuildContext context) {
    final (AppTone tone, bool pulse) = switch (status) {
      PluginRuntimeStatus.disabled => (AppTone.neutral, false),
      PluginRuntimeStatus.ready => (AppTone.info, false),
      PluginRuntimeStatus.starting => (AppTone.warning, true),
      PluginRuntimeStatus.running => (AppTone.success, true),
      PluginRuntimeStatus.error => (AppTone.destructive, false),
    };

    return StatusBadge(
      label: status.label,
      tone: tone,
      pulse: pulse,
    );
  }
}
