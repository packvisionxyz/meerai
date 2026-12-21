import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import 'app_icons.dart';
import 'popup_menu.dart';
import 'tap_surface.dart';

class OpenIdeButton extends StatefulWidget {
  const OpenIdeButton({
    super.key,
    this.buttonKey,
    required this.targetPath,
    this.line,
    this.launcher,
    this.compact = false,
  });

  final Key? buttonKey;
  final String? targetPath;
  final int? line;
  final IdeLauncher? launcher;
  final bool compact;

  @override
  State<OpenIdeButton> createState() => _OpenIdeButtonState();
}

class _OpenIdeButtonState extends State<OpenIdeButton> {
  IdeLauncher get _effectiveLauncher => widget.launcher ?? IdeLauncher.instance;

  @override
  void initState() {
    super.initState();
    unawaited(_effectiveLauncher.ensureDetected());
  }

  @override
  void didUpdateWidget(covariant OpenIdeButton oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.launcher != widget.launcher) {
      unawaited(_effectiveLauncher.ensureDetected());
    }
  }

  @override
  Widget build(BuildContext context) {
    final launcher = _effectiveLauncher;
    return ListenableBuilder(
      listenable: launcher,
      builder: (context, _) {
        final colors = AppColors.of(context);
        final trimmedPath = widget.targetPath?.trim() ?? '';
        final installed = launcher.installed;
        final preferred = launcher.preferredIde;
        final enabled = installed.isNotEmpty && trimmedPath.isNotEmpty;
        final height = widget.compact ? 26.0 : 28.0;
        final fontSize = widget.compact ? 12.0 : 12.5;
        final iconColor = enabled
            ? colors.foreground
            : colors.mutedForeground.withValues(alpha: 0.42);
        final labelColor = enabled
            ? colors.foreground
            : colors.mutedForeground.withValues(alpha: 0.48);

        final String tooltip = !enabled
            ? (installed.isEmpty
                  ? 'No supported IDE detected'
                  : 'No workspace open')
            : (installed.length == 1
                  ? 'Open in ${installed.first.label}'
                  : 'Open in IDE (${preferred?.label ?? installed.first.label})');

        Widget buildFace({required bool showChevron}) {
          return Container(
            key: enabled && installed.length > 1 ? null : widget.buttonKey,
            height: height,
            padding: EdgeInsets.symmetric(horizontal: widget.compact ? 8 : 9),
            decoration: BoxDecoration(
              color: Colors.transparent,
              borderRadius: AppRadii.radiusMd,
              border: Border.all(
                color: enabled ? colors.border : colors.hairline,
              ),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(Icons.code, size: 14, color: iconColor),
                const SizedBox(width: 5),
                Text(
                  'Open IDE',
                  style: TextStyle(
                    fontSize: fontSize,
                    fontWeight: FontWeight.w500,
                    color: labelColor,
                  ),
                ),
                if (showChevron) ...[
                  const SizedBox(width: 2),
                  ChevronIcon(
                    direction: ChevronDirection.down,
                    size: 14,
                    color: iconColor,
                  ),
                ],
              ],
            ),
          );
        }

        if (!enabled) {
          return Tooltip(
            message: tooltip,
            waitDuration: const Duration(milliseconds: 350),
            child: Semantics(
              button: true,
              enabled: false,
              label: 'Open IDE',
              child: buildFace(showChevron: false),
            ),
          );
        }

        if (installed.length == 1) {
          final targetIde = installed.first;
          return TapSurface(
            borderRadius: AppRadii.radiusMd,
            tooltip: tooltip,
            onTap: () {
              unawaited(
                launcher.openPath(
                  trimmedPath,
                  ide: targetIde,
                  line: widget.line,
                ),
              );
            },
            child: buildFace(showChevron: false),
          );
        }

        return PopupMenu<InstalledIde>(
          key: widget.buttonKey,
          tooltip: tooltip,
          menuWidth: 210,
          onSelected: (ide) {
            unawaited(
              launcher.openPath(trimmedPath, ide: ide, line: widget.line),
            );
          },
          items: [
            for (final ide in installed)
              MenuItem<InstalledIde>(
                value: ide,
                label: ide.label,
                icon: Icons.code,
                selected: ide.kind == preferred?.kind,
              ),
          ],
          child: MouseRegion(
            cursor: SystemMouseCursors.click,
            child: buildFace(showChevron: true),
          ),
        );
      },
    );
  }
}
