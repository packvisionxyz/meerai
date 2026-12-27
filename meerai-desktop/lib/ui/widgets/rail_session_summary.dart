import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import '../format/relative_time.dart';
import 'app_icons.dart';
import 'copy_button.dart';
import 'form_dialog.dart';
import 'status_badge.dart';

enum RailSessionStatus {
  working('Working', AppTone.info),
  attention('Needs attention', AppTone.warning),
  idle('Idle', AppTone.neutral);

  const RailSessionStatus(this.label, this.tone);

  final String label;
  final AppTone tone;
}

class RailSessionSummary {
  const RailSessionSummary({
    required this.id,
    required this.title,
    required this.modeLabel,
    required this.status,
    this.statusDetail,
    this.workspaceLabel,
    this.workspacePath,
    this.contextLabel,
    this.roleLabel,
    this.model,
    this.provider,
    this.approvalMode,
    this.createdAtMs = 0,
    this.updatedAtMs = 0,
    this.summaryText,
  });

  final String id;
  final String title;
  final String modeLabel;
  final RailSessionStatus status;
  final String? statusDetail;
  final String? workspaceLabel;
  final String? workspacePath;
  final String? contextLabel;
  final String? roleLabel;
  final String? model;
  final String? provider;
  final String? approvalMode;
  final int createdAtMs;
  final int updatedAtMs;
  final String? summaryText;

  String get effectiveStatusLabel =>
      (statusDetail != null && statusDetail!.trim().isNotEmpty)
          ? statusDetail!.trim()
          : status.label;

  String? get workspaceDisplay {
    final parts = <String>[
      if (workspaceLabel != null && workspaceLabel!.trim().isNotEmpty)
        workspaceLabel!.trim(),
      if (contextLabel != null && contextLabel!.trim().isNotEmpty)
        contextLabel!.trim(),
    ];
    return parts.isEmpty ? null : parts.join(' · ');
  }

  String? get modelDisplay {
    final parts = <String>[
      if (provider != null && provider!.trim().isNotEmpty) provider!.trim(),
      if (model != null && model!.trim().isNotEmpty) model!.trim(),
    ];
    return parts.isEmpty ? null : parts.join(' · ');
  }
}

class RailSessionHoverCard extends StatelessWidget {
  const RailSessionHoverCard({
    super.key,
    required this.summary,
  });

  final RailSessionSummary summary;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final workspace = summary.workspaceDisplay;
    final updatedLabel = formatUpdatedTimestamp(summary.updatedAtMs);
    final role = summary.roleLabel?.trim();

    Widget statusGlyph;
    switch (summary.status) {
      case RailSessionStatus.working:
        statusGlyph = WorkingDotsIndicator(
          size: 11.5,
          color: colors.mutedForeground,
        );
      case RailSessionStatus.attention:
        statusGlyph = SessionStatusDot(
          color: colors.warning,
          outerSize: 13,
          dotSize: 6,
        );
      case RailSessionStatus.idle:
        statusGlyph = Container(
          width: 6,
          height: 6,
          decoration: BoxDecoration(
            color: colors.mutedForeground.withValues(alpha: 0.7),
            shape: BoxShape.circle,
          ),
        );
    }

    return IgnorePointer(
      child: SelectionContainer.disabled(
        child: Material(
          color: Colors.transparent,
          child: ConstrainedBox(
            constraints: const BoxConstraints(minWidth: 210, maxWidth: 280),
            child: Container(
              key: Key('session-hover-summary-${summary.id}'),
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
              decoration: BoxDecoration(
                color: colors.popover,
                borderRadius: AppRadii.radiusLg,
                border: Border.all(color: colors.modalEdge),
                boxShadow: [
                  BoxShadow(
                    color: colors.ambientShadow,
                    blurRadius: 18,
                    offset: const Offset(0, 6),
                  ),
                ],
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    summary.title,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w600,
                      color: colors.foreground,
                      height: 1.25,
                    ),
                  ),
                  if (workspace != null) ...[
                    const SizedBox(height: 8),
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        FolderIcon(size: 13.5, color: colors.mutedForeground),
                        const SizedBox(width: 7),
                        Flexible(
                          child: Text(
                            workspace,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 13.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ],
                  if (updatedLabel.isNotEmpty) ...[
                    const SizedBox(height: 6),
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          Icons.schedule,
                          size: 13.5,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 7),
                        Flexible(
                          child: Text(
                            updatedLabel,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 13.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ],
                  const SizedBox(height: 6),
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      SizedBox(
                        width: 14,
                        height: 14,
                        child: Center(child: statusGlyph),
                      ),
                      const SizedBox(width: 7),
                      Flexible(
                        child: Text(
                          summary.effectiveStatusLabel,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ],
                  ),
                  if (role != null && role.isNotEmpty) ...[
                    const SizedBox(height: 6),
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          Icons.badge_outlined,
                          size: 13.5,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 7),
                        Flexible(
                          child: Text(
                            role,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 13.0,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ],
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

Future<void> showRailSessionSummaryDialog(
  BuildContext context, {
  required RailSessionSummary summary,
  bool selected = false,
  VoidCallback? onOpen,
}) {
  return showDialog<void>(
    context: context,
    builder: (dialogContext) {
      final colors = AppColors.of(dialogContext);
      final updatedFull = formatFullDateTime(summary.updatedAtMs);
      final updatedRel = formatRelativeTime(summary.updatedAtMs);
      final updatedDisplay = updatedFull.isEmpty
          ? ''
          : (updatedRel.isEmpty ? updatedFull : '$updatedFull ($updatedRel)');
      final createdFull = formatFullDateTime(summary.createdAtMs);
      final modelDisplay = summary.modelDisplay;

      final rows = <Widget>[];
      void addRow(
        String label,
        String value, {
        bool monospace = false,
        String? copyText,
      }) {
        if (value.trim().isEmpty) return;
        rows.add(
          _SummaryMetaRow(
            label: label,
            value: value,
            monospace: monospace,
            copyText: copyText,
            showDivider: rows.isNotEmpty,
          ),
        );
      }

      if (summary.workspaceLabel != null &&
          summary.workspaceLabel!.trim().isNotEmpty) {
        addRow('Workspace', summary.workspaceLabel!.trim());
      }
      if (summary.workspacePath != null &&
          summary.workspacePath!.trim().isNotEmpty) {
        addRow(
          'Path',
          summary.workspacePath!.trim(),
          monospace: true,
          copyText: summary.workspacePath!.trim(),
        );
      }
      if (summary.contextLabel != null &&
          summary.contextLabel!.trim().isNotEmpty) {
        addRow('Scope', summary.contextLabel!.trim());
      }
      if (summary.roleLabel != null && summary.roleLabel!.trim().isNotEmpty) {
        addRow('Role', summary.roleLabel!.trim());
      }
      if (modelDisplay != null) {
        addRow('Model', modelDisplay);
      }
      if (summary.approvalMode != null &&
          summary.approvalMode!.trim().isNotEmpty) {
        addRow('Approval', summary.approvalMode!.trim());
      }
      if (updatedDisplay.isNotEmpty) {
        addRow('Updated', updatedDisplay);
      }
      if (createdFull.isNotEmpty) {
        addRow('Created', createdFull);
      }
      addRow(
        'Session ID',
        summary.id,
        monospace: true,
        copyText: summary.id,
      );

      final summaryText = summary.summaryText?.trim();

      return FormDialog(
        key: const Key('session-summary-dialog'),
        maxWidth: 480,
        showCloseButton: true,
        icon: Icons.summarize_outlined,
        title: summary.title,
        subtitle: '${summary.modeLabel} session',
        body: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            Row(
              children: [
                StatusBadge(
                  label: summary.effectiveStatusLabel,
                  tone: summary.status.tone,
                  pulse: false,
                ),
              ],
            ),
            const SizedBox(height: 14),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
              decoration: BoxDecoration(
                color: colors.surfaceElevated,
                borderRadius: AppRadii.radiusMd,
                border: Border.all(color: colors.hairline),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                mainAxisSize: MainAxisSize.min,
                children: rows,
              ),
            ),
            if (summaryText != null && summaryText.isNotEmpty) ...[
              const SizedBox(height: 14),
              Text(
                'Summary',
                style: TextStyle(
                  fontSize: 13.0,
                  fontWeight: FontWeight.w600,
                  color: colors.mutedForeground,
                ),
              ),
              const SizedBox(height: 6),
              Container(
                padding: const EdgeInsets.all(12),
                decoration: BoxDecoration(
                  color: colors.surfaceElevated,
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.hairline),
                ),
                child: SelectableText(
                  summaryText,
                  style: TextStyle(
                    fontSize: 13.5,
                    color: colors.foreground,
                    height: 1.45,
                  ),
                ),
              ),
            ],
          ],
        ),
        actions: [
          OutlinedButton(
            key: const Key('session-summary-close-btn'),
            style: AppButtonStyles.fieldOutlined(dialogContext),
            onPressed: () => Navigator.of(dialogContext).pop(),
            child: const Text('Close'),
          ),
          if (onOpen != null && !selected)
            FilledButton(
              key: const Key('session-summary-open-btn'),
              style: AppButtonStyles.fieldFilled(dialogContext),
              onPressed: () {
                Navigator.of(dialogContext).pop();
                onOpen();
              },
              child: const Text('Open session'),
            ),
        ],
      );
    },
  );
}

class _SummaryMetaRow extends StatelessWidget {
  const _SummaryMetaRow({
    required this.label,
    required this.value,
    this.monospace = false,
    this.copyText,
    this.showDivider = false,
  });

  final String label;
  final String value;
  final bool monospace;
  final String? copyText;
  final bool showDivider;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      padding: const EdgeInsets.symmetric(vertical: 8),
      decoration: showDivider
          ? BoxDecoration(
              border: Border(top: BorderSide(color: colors.hairline)),
            )
          : null,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 96,
            child: Text(
              label,
              style: TextStyle(
                fontSize: 13.5,
                color: colors.mutedForeground,
              ),
            ),
          ),
          Expanded(
            child: SelectableText(
              value,
              style: monospace
                  ? AppTypography.monoStyle(13.0, color: colors.foreground)
                  : TextStyle(
                      fontSize: 13.5,
                      color: colors.foreground,
                      fontFeatures: AppTypography.tabularFeatures,
                    ),
            ),
          ),
          if (copyText != null) ...[
            const SizedBox(width: 6),
            CopyButton(
              text: copyText!,
              tooltip: 'Copy $label',
              iconSize: 13,
            ),
          ],
        ],
      ),
    );
  }
}
