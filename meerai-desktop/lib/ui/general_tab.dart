import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../config/desktop_config.dart';
import '../config/server_config.dart';
import '../theme/app_theme.dart';
import 'settings_window.dart';
import 'widgets/page_body.dart';
import 'widgets/segmented_control.dart';
import 'widgets/settings_group.dart';
import 'widgets/switch_row.dart';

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
  final FocusNode _portFocus = FocusNode();
  final FocusNode _workspaceFocus = FocusNode();

  @override
  void initState() {
    super.initState();
    _portController = TextEditingController(text: widget.config.port.toString());
    _workspaceController = TextEditingController(
      text: widget.config.defaultWorkspace ?? '',
    );
    _portFocus.addListener(_onPortFocusChanged);
    _workspaceFocus.addListener(_onWorkspaceFocusChanged);
  }

  void _onPortFocusChanged() {
    if (_portFocus.hasFocus) return;
    final portStr = widget.config.port.toString();
    if (_portController.text != portStr) {
      _portController.text = portStr;
    }
  }

  void _onWorkspaceFocusChanged() {
    if (_workspaceFocus.hasFocus) return;
    final wsStr = widget.config.defaultWorkspace ?? '';
    if (_workspaceController.text != wsStr) {
      _workspaceController.text = wsStr;
    }
  }

  @override
  void didUpdateWidget(covariant GeneralTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    final portStr = widget.config.port.toString();
    if (!_portFocus.hasFocus && _portController.text != portStr) {
      _portController.text = portStr;
    }
    final wsStr = widget.config.defaultWorkspace ?? '';
    if (!_workspaceFocus.hasFocus && _workspaceController.text != wsStr) {
      _workspaceController.text = wsStr;
    }
  }

  @override
  void dispose() {
    _portFocus.removeListener(_onPortFocusChanged);
    _workspaceFocus.removeListener(_onWorkspaceFocusChanged);
    _portFocus.dispose();
    _workspaceFocus.dispose();
    _portController.dispose();
    _workspaceController.dispose();
    super.dispose();
  }

  Future<void> _browseWorkspace() async {
    final chosen = await widget.pickDirectory(
      initialDirectory: widget.config.defaultWorkspace,
    );
    if (chosen == null || chosen.trim().isEmpty) return;
    final trimmed = chosen.trim();
    _workspaceController.text = trimmed;
    widget.onChanged(
      widget.config.copyWith(defaultWorkspace: trimmed),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);

    return PageBody(
      maxWidth: 880,
      children: [
        const SettingsPageHeader(
          title: 'General',
          subtitle:
              'Configure appearance, desktop behavior, and local server defaults.',
        ),
        const SizedBox(height: 16),
        Text(
          'Appearance',
          style: TextStyle(
            fontFamilyFallback: AppTypography.sansFallback,
            fontSize: 14,
            fontWeight: FontWeight.w600,
            letterSpacing: -0.1,
            color: colors.foreground,
          ),
        ),
        const SizedBox(height: 8),
        LayoutBuilder(
          builder: (context, constraints) {
            final cards = [
              OptionCard(
                cardKey: const Key('settings-theme-host'),
                icon: Icons.palette_outlined,
                title: 'Host',
                selected: widget.themeMode == DesktopThemeMode.host,
                onTap: () =>
                    widget.onThemeModeChanged?.call(DesktopThemeMode.host),
              ),
              OptionCard(
                cardKey: const Key('settings-theme-system'),
                icon: Icons.brightness_auto_outlined,
                title: 'System',
                selected: widget.themeMode == DesktopThemeMode.system,
                onTap: () =>
                    widget.onThemeModeChanged?.call(DesktopThemeMode.system),
              ),
              OptionCard(
                cardKey: const Key('settings-theme-light'),
                icon: Icons.light_mode_outlined,
                title: 'Light',
                selected: widget.themeMode == DesktopThemeMode.light,
                onTap: () =>
                    widget.onThemeModeChanged?.call(DesktopThemeMode.light),
              ),
              OptionCard(
                cardKey: const Key('settings-theme-dark'),
                icon: Icons.dark_mode_outlined,
                title: 'Dark',
                selected: widget.themeMode == DesktopThemeMode.dark,
                onTap: () =>
                    widget.onThemeModeChanged?.call(DesktopThemeMode.dark),
              ),
            ];
            if (constraints.maxWidth < 540) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    children: [
                      Expanded(child: cards[0]),
                      const SizedBox(width: 10),
                      Expanded(child: cards[1]),
                    ],
                  ),
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      Expanded(child: cards[2]),
                      const SizedBox(width: 10),
                      Expanded(child: cards[3]),
                    ],
                  ),
                ],
              );
            }
            return Row(
              children: [
                for (var i = 0; i < cards.length; i++) ...[
                  if (i > 0) const SizedBox(width: 10),
                  Expanded(child: cards[i]),
                ],
              ],
            );
          },
        ),
        const SizedBox(height: 16),
        SettingsGroup(
          title: 'Desktop',
          children: [
            SwitchRow(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              title: 'Auto-start server on launch',
              subtitle:
                  'Local mode always starts and connects automatically on desktop launch.',
              value: widget.config.autostartServer,
              onChanged: (val) {
                widget.onChanged(widget.config.copyWith(autostartServer: val));
              },
            ),
            SwitchRow(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              title: 'Launch Meerai at OS login',
              subtitle: 'Open Meerai automatically when you sign in.',
              value: widget.config.launchAtLogin,
              onChanged: (val) {
                widget.onChanged(widget.config.copyWith(launchAtLogin: val));
              },
            ),
            SettingsRow(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              title: 'Quit behavior',
              subtitle: 'Choose what happens to the local server on exit.',
              trailing: SegmentedControl<QuitBehavior>(
                value: widget.config.quitBehavior,
                onChanged: (val) {
                  widget.onChanged(widget.config.copyWith(quitBehavior: val));
                },
                options: const [
                  SegmentOption(
                    value: QuitBehavior.stopServer,
                    label: 'Stop server',
                  ),
                  SegmentOption(
                    value: QuitBehavior.detachServer,
                    label: 'Keep running',
                  ),
                ],
              ),
            ),
          ],
        ),
        const SizedBox(height: 16),
        SettingsGroup(
          title: 'Server',
          children: [
            SettingsRow(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              title: 'Listen port',
              subtitle: 'Default 28860. Restart required to apply.',
              trailing: SizedBox(
                width: 96,
                child: TextField(
                  controller: _portController,
                  focusNode: _portFocus,
                  style: AppTypography.monoStyle(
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
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              child: LayoutBuilder(
                builder: (context, constraints) {
                  final stacked = constraints.maxWidth < 500;
                  final label = Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        'Default Agent workspace',
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w500,
                          color: colors.foreground,
                        ),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        'Folder opened automatically for new Agent sessions.',
                        style: TextStyle(
                          fontSize: 12.0,
                          height: 1.38,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  );
                  final controls = Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (stacked)
                        Expanded(child: _buildWorkspaceField(colors))
                      else
                        SizedBox(
                          width: 240,
                          child: _buildWorkspaceField(colors),
                        ),
                      const SizedBox(width: AppSpacing.sm),
                      OutlinedButton.icon(
                        style: AppButtonStyles.fieldOutlined(context),
                        onPressed: _browseWorkspace,
                        icon: const Icon(Icons.folder_open_outlined, size: 15),
                        label: const Text('Browse…'),
                      ),
                    ],
                  );
                  if (stacked) {
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        label,
                        const SizedBox(height: 8),
                        controls,
                      ],
                    );
                  }
                  return Row(
                    children: [
                      Expanded(child: label),
                      const SizedBox(width: AppSpacing.md),
                      controls,
                    ],
                  );
                },
              ),
            ),
          ],
        ),
      ],
    );
  }

  Widget _buildWorkspaceField(AppColors colors) {
    return TextField(
      controller: _workspaceController,
      focusNode: _workspaceFocus,
      style: AppTypography.monoStyle(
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
                  _workspaceController.clear();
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
    );
  }
}
