import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../config/desktop_config.dart';
import '../config/server_config.dart';
import '../theme/meerai_theme.dart';
import 'settings_window.dart';
import 'widgets/meerai_card.dart';
import 'widgets/meerai_field.dart';
import 'widgets/meerai_page_body.dart';
import 'widgets/meerai_section_header.dart';
import 'widgets/meerai_segmented_control.dart';
import 'widgets/meerai_switch_row.dart';

class GeneralTab extends StatefulWidget {
  const GeneralTab({
    super.key,
    required this.config,
    required this.onChanged,
    required this.pickDirectory,
    this.themeMode = DesktopThemeMode.system,
    this.onThemeModeChanged,
  });

  final ServerConfig config;
  final ValueChanged<ServerConfig> onChanged;
  final PickDirectoryCallback pickDirectory;
  final DesktopThemeMode themeMode;
  final ValueChanged<DesktopThemeMode>? onThemeModeChanged;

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
    final colors = MeeraiColors.of(context);

    return MeeraiPageBody(
      children: [
        const MeeraiSectionHeader(
          title: 'General',
          description:
              'Configure server port, default Agent workspace, and desktop startup behavior.',
          icon: Icons.tune_outlined,
        ),
        const SizedBox(height: MeeraiSpacing.lg),
        MeeraiCard(
          title: 'Server & Workspace',
          subtitle: 'Port binding and default working folder for local sessions.',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              MeeraiField(
                label: 'Listen port',
                helperText:
                    'Default is 28860. Changing the port requires restart.',
                child: TextField(
                  controller: _portController,
                  style: MeeraiTypography.monoStyle(
                    12.5,
                    color: colors.foreground,
                  ),
                  decoration: const InputDecoration(hintText: '28860'),
                  keyboardType: TextInputType.number,
                  inputFormatters: [FilteringTextInputFormatter.digitsOnly],
                  onChanged: (raw) {
                    final parsed = int.tryParse(raw.trim());
                    if (parsed != null) {
                      widget.onChanged(widget.config.copyWith(port: parsed));
                    }
                  },
                ),
              ),
              const SizedBox(height: MeeraiSpacing.lg),
              MeeraiField(
                label: 'Default Agent workspace',
                helperText:
                    'Opened automatically when starting the background daemon.',
                trailing: OutlinedButton.icon(
                  style: MeeraiButtonStyles.fieldOutlined(context),
                  onPressed: _browseWorkspace,
                  icon: const Icon(Icons.folder_open_outlined, size: 15),
                  label: const Text('Browse…'),
                ),
                child: TextField(
                  controller: _workspaceController,
                  style: MeeraiTypography.monoStyle(
                    12.5,
                    color: colors.foreground,
                  ),
                  decoration: InputDecoration(
                    hintText: '/path/to/workspace',
                    suffixIcon: widget.config.defaultWorkspace != null
                        ? IconButton(
                            tooltip: 'Clear workspace',
                            icon: const Icon(Icons.clear, size: 14),
                            onPressed: () {
                              widget.onChanged(
                                widget.config.copyWith(
                                  clearDefaultWorkspace: true,
                                ),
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
            ],
          ),
        ),
        const SizedBox(height: MeeraiSpacing.lg),
        MeeraiCard(
          title: 'Desktop Behavior',
          subtitle: 'Appearance, login integration, and quit lifecycle.',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              MeeraiSwitchRow(
                title: 'Auto-start server when tray opens',
                subtitle:
                    'Start the headless Agent and Hub server automatically when Meerai launches.',
                value: widget.config.autostartServer,
                onChanged: (val) {
                  widget.onChanged(
                    widget.config.copyWith(autostartServer: val),
                  );
                },
              ),
              Divider(color: colors.border),
              MeeraiSwitchRow(
                title: 'Launch Meerai at OS login',
                subtitle:
                    'Register Meerai Desktop to start automatically when you sign in.',
                value: widget.config.launchAtLogin,
                onChanged: (val) {
                  widget.onChanged(widget.config.copyWith(launchAtLogin: val));
                },
              ),
              Divider(color: colors.border),
              const SizedBox(height: MeeraiSpacing.md),
              Wrap(
                spacing: MeeraiSpacing.xxl,
                runSpacing: MeeraiSpacing.lg,
                children: [
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        'Quit behavior',
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w500,
                          color: colors.foreground,
                        ),
                      ),
                      const SizedBox(height: 6),
                      MeeraiSegmentedControl<QuitBehavior>(
                        value: widget.config.quitBehavior,
                        onChanged: (val) {
                          widget.onChanged(
                            widget.config.copyWith(quitBehavior: val),
                          );
                        },
                        options: const [
                          MeeraiSegmentOption(
                            value: QuitBehavior.stopServer,
                            label: 'Stop server on quit',
                          ),
                          MeeraiSegmentOption(
                            value: QuitBehavior.detachServer,
                            label: 'Keep server running',
                          ),
                        ],
                      ),
                    ],
                  ),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        'Appearance',
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w500,
                          color: colors.foreground,
                        ),
                      ),
                      const SizedBox(height: 6),
                      MeeraiSegmentedControl<DesktopThemeMode>(
                        value: widget.themeMode,
                        onChanged: (mode) =>
                            widget.onThemeModeChanged?.call(mode),
                        options: const [
                          MeeraiSegmentOption(
                            value: DesktopThemeMode.system,
                            label: 'System',
                            icon: Icons.brightness_auto_outlined,
                          ),
                          MeeraiSegmentOption(
                            value: DesktopThemeMode.light,
                            label: 'Light',
                            icon: Icons.light_mode_outlined,
                          ),
                          MeeraiSegmentOption(
                            value: DesktopThemeMode.dark,
                            label: 'Dark',
                            icon: Icons.dark_mode_outlined,
                          ),
                        ],
                      ),
                    ],
                  ),
                ],
              ),
            ],
          ),
        ),
      ],
    );
  }
}
