import 'package:material_ui/material_ui.dart';

import '../daemon/daemon_controller.dart';
import '../plugins/desktop_plugin.dart';
import '../plugins/plugin_manager.dart';
import '../theme/meerai_theme.dart';
import 'widgets/meerai_banner.dart';
import 'widgets/meerai_card.dart';
import 'widgets/meerai_page_body.dart';
import 'widgets/meerai_section_header.dart';
import 'widgets/meerai_status_badge.dart';
import 'widgets/meerai_switch.dart';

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
    final colors = MeeraiColors.of(context);
    final manager = pluginManager;

    if (manager == null) {
      return const MeeraiPageBody(
        children: [
          MeeraiSectionHeader(
            title: 'Plugins',
            description:
                'Optional desktop integrations. Plugin manager is not initialized.',
            icon: Icons.extension_outlined,
          ),
        ],
      );
    }

    return MeeraiPageBody(
      children: [
        const MeeraiSectionHeader(
          title: 'Plugins',
          description:
              'Optional desktop integrations. All plugins are disabled by default and stored in desktop.yml.',
          icon: Icons.extension_outlined,
        ),
        if (manager.lastError != null) ...[
          const SizedBox(height: MeeraiSpacing.lg),
          MeeraiBanner(
            tone: MeeraiTone.destructive,
            message: manager.lastError!,
          ),
        ],
        const SizedBox(height: MeeraiSpacing.lg),
        for (var i = 0; i < manager.plugins.length; i++) ...[
          if (i > 0) const SizedBox(height: MeeraiSpacing.lg),
          MeeraiCard(
            title: manager.plugins[i].displayName,
            subtitle: manager.plugins[i].summary,
            trailing: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                _PluginStatusBadge(status: manager.plugins[i].runtimeStatus),
                const SizedBox(width: MeeraiSpacing.md),
                MeeraiSwitch(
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
                      fontSize: 12,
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
    final (MeeraiTone tone, bool pulse) = switch (status) {
      PluginRuntimeStatus.disabled => (MeeraiTone.neutral, false),
      PluginRuntimeStatus.ready => (MeeraiTone.info, false),
      PluginRuntimeStatus.starting => (MeeraiTone.warning, true),
      PluginRuntimeStatus.running => (MeeraiTone.success, true),
      PluginRuntimeStatus.error => (MeeraiTone.destructive, false),
    };

    return MeeraiStatusBadge(
      label: status.label,
      tone: tone,
      pulse: pulse,
    );
  }
}
