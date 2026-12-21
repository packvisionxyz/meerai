import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../theme/app_theme.dart';
import 'copy_button.dart';
import 'app_divider.dart';
import 'app_icons.dart';
import 'file_language_icon.dart';
import 'status_badge.dart';
import 'tap_surface.dart';
import 'timeline_grouper.dart';
import 'transcript.dart';

typedef TimelineOpenFileCallback = void Function(String path, int? line);

final RegExp _activityWhitespaceRegex = RegExp(r'\s+');

class _CappedMonoText extends StatefulWidget {
  const _CappedMonoText({
    required this.text,
    required this.cap,
    required this.style,
    this.linkColor,
  });

  final String text;
  final int cap;
  final TextStyle style;
  final Color? linkColor;

  @override
  State<_CappedMonoText> createState() => _CappedMonoTextState();
}

class _CappedMonoTextState extends State<_CappedMonoText> {
  bool _showAll = false;

  @override
  void didUpdateWidget(covariant _CappedMonoText oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.text.length <= widget.cap && _showAll) {
      _showAll = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final truncated = !_showAll && widget.text.length > widget.cap;
    final shown = truncated
        ? '${widget.text.substring(0, widget.cap)}\n…'
        : widget.text;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(shown, style: widget.style),
        if (widget.text.length > widget.cap)
          SelectionContainer.disabled(
            child: Align(
              alignment: Alignment.centerLeft,
              child: TextButton(
                style: AppButtonStyles.compactText(context).copyWith(
                  foregroundColor: widget.linkColor == null
                      ? null
                      : WidgetStatePropertyAll<Color>(widget.linkColor!),
                ),
                onPressed: () => setState(() => _showAll = !_showAll),
                child: Text(
                  truncated
                      ? 'Show all (${widget.text.length} chars)'
                      : 'Show less',
                ),
              ),
            ),
          ),
      ],
    );
  }
}

class PromptCard extends StatelessWidget {
  const PromptCard({
    super.key,
    required this.text,
    this.pinned = false,
    this.repoBranchLabel,
    this.copyKey,
    this.actions = const <Widget>[],
  });

  final String text;
  final bool pinned;
  final String? repoBranchLabel;
  final Key? copyKey;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final promptText = Text(
      text,
      style: TextStyle(
        fontSize: 14,
        height: 1.45,
        color: colors.foreground,
      ),
    );
    return Container(
      key: pinned ? const Key('pinned-prompt-card') : null,
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusLg,
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          SelectionContainer.disabled(
            child: Container(
              height: 30,
              padding: const EdgeInsets.symmetric(horizontal: AppSpacing.md),
              color: colors.bandFooter,
              child: Row(
                children: [
                  Expanded(
                    child: Row(
                      children: [
                        Icon(
                          pinned
                              ? Icons.push_pin_outlined
                              : Icons.subdirectory_arrow_right,
                          size: 12.5,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 6),
                        Text(
                          pinned ? 'PROMPT' : 'FOLLOW-UP',
                          style: AppTypography.sectionLabelStyle(
                            colors.mutedForeground,
                          ).copyWith(fontSize: 11.5),
                        ),
                        if (repoBranchLabel != null &&
                            repoBranchLabel!.isNotEmpty) ...[
                          const SizedBox(width: 8),
                          Flexible(
                            child: Container(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 6,
                                vertical: 1.5,
                              ),
                              decoration: BoxDecoration(
                                color: colors.secondary,
                                borderRadius: AppRadii.radiusSm,
                              ),
                              child: Text(
                                repoBranchLabel!,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  11.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                  const SizedBox(width: 8),
                  CopyButton(
                    buttonKey: copyKey,
                    text: text,
                    tooltip: 'Copy prompt',
                    iconSize: 12.5,
                  ),
                  ...actions,
                ],
              ),
            ),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: AppSpacing.md,
              vertical: 8,
            ),
            child: pinned
                ? ConstrainedBox(
                    constraints: const BoxConstraints(maxHeight: 140),
                    child: SingleChildScrollView(child: promptText),
                  )
                : promptText,
          ),
        ],
      ),
    );
  }
}

class ExploreGroupRow extends StatefulWidget {
  const ExploreGroupRow({
    super.key,
    required this.item,
    this.onOpenFile,
  });

  final TimelineExploreGroupItem item;
  final TimelineOpenFileCallback? onOpenFile;

  @override
  State<ExploreGroupRow> createState() => _ExploreGroupRowState();
}

class _ExploreGroupRowState extends State<ExploreGroupRow> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final count = widget.item.targets.isNotEmpty
        ? widget.item.targets.length
        : widget.item.entries.length;
    final label = count == 1 ? 'Explored 1 file' : 'Explored $count files';

    return _TimelineRailWrapper(
      dotColor: colors.mutedForeground,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: TapSurface(
              borderRadius: AppRadii.radiusSm,
              onTap: () => setState(() => _expanded = !_expanded),
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 34),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
                  child: Row(
                    children: [
                      ChevronIcon.disclosure(
                        expanded: _expanded,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 4),
                      Icon(
                        Icons.folder_open_outlined,
                        size: 13.5,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 6),
                    Expanded(
                      child: Text(
                        label,
                        style: TextStyle(
                          fontSize: 13,
                          fontWeight: FontWeight.w500,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              ),
            ),
          ),
          if (_expanded)
            Container(
              margin: const EdgeInsets.only(left: 22, top: 2, bottom: 4),
              padding: const EdgeInsets.all(8),
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: AppRadii.radiusMd,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  for (final target in widget.item.targets)
                    InkWell(
                      borderRadius: AppRadii.radiusSm,
                      hoverColor: colors.hoverSurface,
                      onTap: widget.onOpenFile != null
                          ? () => widget.onOpenFile!(target, null)
                          : null,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 6,
                          vertical: 6,
                        ),
                        child: Row(
                          children: [
                            FileLanguageIcon(path: target, size: 13),
                            const SizedBox(width: 6),
                            Expanded(
                              child: Text(
                                target,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  13.0,
                                  color: widget.onOpenFile != null
                                      ? colors.foreground
                                      : colors.mutedForeground,
                                ).copyWith(
                                  decoration: widget.onOpenFile != null
                                      ? TextDecoration.underline
                                      : null,
                                  decorationColor: colors.mutedForeground
                                      .withValues(alpha: 0.5),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class CommandRow extends StatefulWidget {
  const CommandRow({super.key, required this.item});

  final TimelineCommandItem item;

  @override
  State<CommandRow> createState() => _CommandRowState();
}

class _CommandRowState extends State<CommandRow> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final item = widget.item;
    final status = item.statusLabel;
    final isFail = status == 'FAIL';
    final isRunning = status == 'RUNNING';

    return _TimelineRailWrapper(
      dotColor: isFail
          ? colors.destructive
          : isRunning
          ? colors.info
          : colors.mutedForeground.withValues(alpha: 0.55),
      pulse: isRunning,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: TapSurface(
              borderRadius: AppRadii.radiusSm,
              onTap: () => setState(() => _expanded = !_expanded),
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 34),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
                  child: Row(
                    children: [
                      ChevronIcon.disclosure(
                        expanded: _expanded,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 4),
                      Text(
                        'Ran ',
                      style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w500,
                        color: colors.mutedForeground,
                      ),
                    ),
                    Expanded(
                      child: Text(
                        item.command,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.foreground,
                          fontWeight: FontWeight.w400,
                        ),
                      ),
                    ),
                    if (item.durationLabel != null) ...[
                      const SizedBox(width: 8),
                      Text(
                        item.durationLabel!,
                        style: AppTypography.monoStyle(
                          12,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                    const SizedBox(width: 8),
                    Text(
                      status,
                      style: AppTypography.monoStyle(
                        11,
                        color: isFail
                            ? colors.destructiveText
                            : isRunning
                            ? colors.infoText
                            : colors.mutedForeground,
                        fontWeight: isFail ? FontWeight.w600 : FontWeight.w500,
                      ),
                    ),
                  ],
                ),
              ),
              ),
            ),
          ),
          if (_expanded)
            Builder(
              builder: (context) {
                final hasOutput =
                    item.entry.output != null &&
                    item.entry.output!.trim().isNotEmpty;
                return Container(
                  margin: const EdgeInsets.only(left: 22, top: 2, bottom: 4),
                  decoration: BoxDecoration(
                    color: colors.codeStage,
                    borderRadius: AppRadii.radiusMd,
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      SelectionContainer.disabled(
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 10,
                            vertical: 5,
                          ),
                          color: Colors.white.withValues(alpha: 0.04),
                          child: Row(
                            children: [
                              const Spacer(),
                              CopyButton(
                                text: item.command,
                                tooltip: 'Copy command',
                                compactLabel: hasOutput ? 'Command' : 'Copy',
                                iconSize: 12,
                                color: colors.codeStageIcon,
                                copiedColor: colors.codeStageSuccess,
                              ),
                              if (hasOutput) ...[
                                const SizedBox(width: 6),
                                CopyButton(
                                  text: item.entry.output!,
                                  tooltip: 'Copy output',
                                  compactLabel: 'Output',
                                  iconSize: 12,
                                  color: colors.codeStageIcon,
                                  copiedColor: colors.codeStageSuccess,
                                ),
                              ],
                            ],
                          ),
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.fromLTRB(10, 8, 10, 4),
                        child: Text(
                          '\$ ${item.command}',
                          style: AppTypography.monoStyle(
                            13.0,
                            color: colors.codeStageMuted,
                          ),
                        ),
                      ),
                      ConstrainedBox(
                        constraints: const BoxConstraints(maxHeight: 240),
                        child: SingleChildScrollView(
                          padding: const EdgeInsets.fromLTRB(10, 4, 10, 10),
                          child: hasOutput
                              ? _CappedMonoText(
                                  text: item.entry.output!,
                                  cap: 6000,
                                  linkColor: colors.codeStageLink,
                                  style: AppTypography.monoStyle(
                                    13.0,
                                    color: colors.codeStageForeground,
                                  ),
                                )
                              : Text(
                                  'No output captured.',
                                  style: AppTypography.monoStyle(
                                    13.0,
                                    color: colors.codeStageForeground,
                                  ),
                                ),
                        ),
                      ),
                    ],
                  ),
                );
              },
            ),
        ],
      ),
    );
  }
}

class EditGroupRow extends StatefulWidget {
  const EditGroupRow({
    super.key,
    required this.item,
    this.onOpenFile,
  });

  final TimelineEditGroupItem item;
  final TimelineOpenFileCallback? onOpenFile;

  @override
  State<EditGroupRow> createState() => _EditGroupRowState();
}

class _EditGroupRowState extends State<EditGroupRow> {
  static const int _diffLineCap = 120;
  bool _expanded = false;
  final Set<int> _expandedDiffs = <int>{};

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final item = widget.item;
    final count = item.files.length;
    final label = count == 1 ? 'Edited 1 file' : 'Edited $count files';

    return _TimelineRailWrapper(
      dotColor: colors.foreground,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: TapSurface(
              borderRadius: AppRadii.radiusSm,
              onTap: () => setState(() => _expanded = !_expanded),
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 34),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
                  child: Row(
                    children: [
                      ChevronIcon.disclosure(
                        expanded: _expanded,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 4),
                      Icon(
                        Icons.edit_note_outlined,
                      size: 14,
                      color: colors.foreground,
                    ),
                    const SizedBox(width: 6),
                    Text(
                      label,
                      style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w500,
                        color: colors.foreground,
                      ),
                    ),
                    const Spacer(),
                    if (item.totalAdditions > 0 || item.totalDeletions > 0) ...[
                      Text(
                        '+${item.totalAdditions}',
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.successText,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(width: 6),
                      Text(
                        '-${item.totalDeletions}',
                        style: AppTypography.monoStyle(
                          12.5,
                          color: colors.destructiveText,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
              ),
            ),
          ),
          if (_expanded)
            Container(
              margin: const EdgeInsets.only(left: 22, top: 2, bottom: 4),
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: AppRadii.radiusMd,
              ),
              clipBehavior: Clip.antiAlias,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (var i = 0; i < item.files.length; i++) ...[
                    if (i > 0) const AppDivider(),
                    InkWell(
                      hoverColor: colors.hoverSurface,
                      onTap: widget.onOpenFile != null
                          ? () => widget.onOpenFile!(item.files[i].path, null)
                          : null,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 10,
                          vertical: 6,
                        ),
                        child: Row(
                          children: [
                            FileLanguageIcon(
                              path: item.files[i].path,
                              size: 13,
                            ),
                            const SizedBox(width: 6),
                            Expanded(
                              child: Text(
                                item.files[i].path,
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  13.0,
                                  color: widget.onOpenFile != null
                                      ? colors.foreground
                                      : colors.mutedForeground,
                                ).copyWith(
                                  decoration: widget.onOpenFile != null
                                      ? TextDecoration.underline
                                      : null,
                                  decorationColor: colors.mutedForeground
                                      .withValues(alpha: 0.5),
                                ),
                              ),
                            ),
                            if (item.files[i].additions > 0 ||
                                item.files[i].deletions > 0) ...[
                              Text(
                                '+${item.files[i].additions}',
                                style: AppTypography.monoStyle(
                                  12,
                                  color: colors.successText,
                                ),
                              ),
                              const SizedBox(width: 5),
                              Text(
                                '-${item.files[i].deletions}',
                                style: AppTypography.monoStyle(
                                  12,
                                  color: colors.destructiveText,
                                ),
                              ),
                            ],
                          ],
                        ),
                      ),
                    ),
                    if (item.files[i].entry.editDiff.isNotEmpty)
                      Builder(
                        builder: (context) {
                          final diff = item.files[i].entry.editDiff;
                          final showAll = _expandedDiffs.contains(i);
                          final truncated = !showAll && diff.length > _diffLineCap;
                          final visibleCount = truncated ? _diffLineCap : diff.length;
                          return Container(
                            color: colors.background,
                            constraints: const BoxConstraints(maxHeight: 220),
                            child: SingleChildScrollView(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: [
                                  for (var d = 0; d < visibleCount; d++)
                                    Container(
                                      color: switch (diff[d].kind) {
                                        'added' => colors.tintFill(colors.success),
                                        'removed' => colors.tintFill(
                                          colors.destructive,
                                        ),
                                        _ => Colors.transparent,
                                      },
                                      padding: const EdgeInsets.symmetric(
                                        horizontal: 10,
                                        vertical: 1.5,
                                      ),
                                      child: Text(
                                        diff[d].text,
                                        style: AppTypography.monoStyle(
                                          13.0,
                                          color: switch (diff[d].kind) {
                                            'added' => colors.successText,
                                            'removed' => colors.destructiveText,
                                            _ => colors.foreground,
                                          },
                                        ),
                                      ),
                                    ),
                                  if (diff.length > _diffLineCap)
                                    Align(
                                      alignment: Alignment.centerLeft,
                                      child: TextButton(
                                        style: AppButtonStyles.compactText(context),
                                        onPressed: () => setState(() {
                                          if (showAll) {
                                            _expandedDiffs.remove(i);
                                          } else {
                                            _expandedDiffs.add(i);
                                          }
                                        }),
                                        child: Text(
                                          truncated
                                              ? 'Show all (${diff.length} lines)'
                                              : 'Show less',
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            ),
                          );
                        },
                      ),
                  ],
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class OtherToolRow extends StatefulWidget {
  const OtherToolRow({super.key, required this.item});

  final TimelineOtherToolItem item;

  @override
  State<OtherToolRow> createState() => _OtherToolRowState();
}

class _OtherToolRowState extends State<OtherToolRow> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final entry = widget.item.entry;
    if (entry.type == 'question') {
      return QuestionCard(
        questions: entry.questions,
        answers: entry.answers,
        resolved: entry.resolved,
        fallbackText: entry.text,
        fallbackArgs: entry.args,
      );
    }
    if (entry.type == 'subagent') {
      return SubagentCard(
        agent: entry.agent ?? entry.name ?? 'subagent',
        name: entry.name,
        status: entry.status,
        model: entry.model,
        stepsUsed: entry.stepsUsed,
        maxSteps: entry.maxSteps,
        activeTool: entry.activeTool,
        report: entry.report,
        childSessionId: entry.childSessionId,
        args: entry.args,
        output: entry.output,
      );
    }

    final status = timelineCommandStatusLabel(entry.status);
    final tone = status == 'FAIL'
        ? AppTone.destructive
        : status == 'RUNNING'
        ? AppTone.info
        : AppTone.neutral;
    final preview = extractToolTarget(entry);
    final rawArgs = entry.args.replaceAll(_activityWhitespaceRegex, ' ').trim();
    final hasRawArgs = rawArgs.isNotEmpty && rawArgs != '{}' && rawArgs != '[]';
    final hasDetails =
        hasRawArgs ||
        (entry.output != null && entry.output!.trim().isNotEmpty);

    return _TimelineRailWrapper(
      dotColor: colors.mutedForeground,
      pulse: status == 'RUNNING',
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          TapSurface(
            borderRadius: AppRadii.radiusSm,
            onTap: hasDetails
                ? () => setState(() => _expanded = !_expanded)
                : null,
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 34),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
                child: Row(
                  children: [
                    hasDetails
                        ? ChevronIcon.disclosure(
                            expanded: _expanded,
                            size: 14,
                            color: colors.mutedForeground,
                          )
                        : Icon(
                            Icons.circle_outlined,
                            size: 9,
                            color: colors.mutedForeground,
                          ),
                    const SizedBox(width: 4),
                    Icon(
                      Icons.build_outlined,
                      size: 13,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 6),
                    Text(
                      humanizeToolName(entry.name ?? entry.type),
                      style: TextStyle(
                        fontSize: 13,
                        color: colors.foreground,
                        fontWeight: FontWeight.w500,
                      ),
                    ),
                    if (!_expanded && preview.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          preview,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.monoStyle(
                            12,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                    ] else
                      const Spacer(),
                    if (entry.status != null && entry.status!.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      StatusBadge(
                        label: entry.status!,
                        tone: tone,
                        pulse: status == 'RUNNING',
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
          if (_expanded && hasDetails)
            Container(
              margin: const EdgeInsets.only(left: 22, top: 2, bottom: 4),
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: AppRadii.radiusMd,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (hasRawArgs)
                    _CappedMonoText(
                      text: entry.args,
                      cap: 4000,
                      style: AppTypography.monoStyle(
                        13.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                  if (entry.output != null &&
                      entry.output!.trim().isNotEmpty) ...[
                    if (hasRawArgs) const SizedBox(height: 6),
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxHeight: 200),
                      child: SingleChildScrollView(
                        child: _CappedMonoText(
                          text: entry.output!,
                          cap: 6000,
                          style: AppTypography.monoStyle(
                            13.0,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                    ),
                  ],
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class ActivityDigestRow extends StatefulWidget {
  const ActivityDigestRow({
    super.key,
    required this.item,
    this.onOpenFile,
  });

  final TimelineActivityDigestItem item;
  final TimelineOpenFileCallback? onOpenFile;

  @override
  State<ActivityDigestRow> createState() =>
      _ActivityDigestRowState();
}

class _ActivityDigestRowState extends State<ActivityDigestRow> {
  bool _expanded = false;

  String _summaryText(TimelineActivityDigestItem item) {
    final parts = <String>[];
    if (item.hasRunning) {
      parts.add('Working\u2026');
    } else if (item.thoughtCount > 0 &&
        item.commandCount == 0 &&
        item.exploredFileCount == 0 &&
        item.editedFileCount == 0 &&
        item.otherToolCount == 0) {
      parts.add(
        item.thoughtCount == 1
            ? 'Thought'
            : 'Thought ${item.thoughtCount} steps',
      );
    }
    if (item.exploredFileCount > 0) {
      parts.add(
        item.exploredFileCount == 1
            ? 'Explored 1 file'
            : 'Explored ${item.exploredFileCount} files',
      );
    }
    if (item.editedFileCount > 0) {
      parts.add(
        item.editedFileCount == 1
            ? 'Edited 1 file'
            : 'Edited ${item.editedFileCount} files',
      );
    }
    if (item.commandCount > 0) {
      parts.add(
        item.commandCount == 1
            ? 'Ran 1 command'
            : 'Ran ${item.commandCount} commands',
      );
    }
    if (item.otherToolCount > 0) {
      parts.add(
        item.otherToolCount == 1
            ? '1 tool call'
            : '${item.otherToolCount} tool calls',
      );
    }
    if (parts.isEmpty) {
      return 'Activity';
    }
    return parts.join(' \u00b7 ');
  }

  Widget _buildDisplayStep(DigestDisplayStep step) {
    return switch (step) {
      DigestToolBatchStep() => _DigestToolBatchRow(step: step),
      DigestSingleStep(:final item) => switch (item) {
        TimelineThoughtItem() => _DigestThoughtRow(reasoning: item.reasoning),
        TimelineCommandItem() => _DigestCommandRow(item: item),
        TimelineExploreGroupItem() => _DigestExploreFlatSteps(
          item: item,
          onOpenFile: widget.onOpenFile,
        ),
        TimelineEditGroupItem() => _DigestEditFlatSteps(
          item: item,
          onOpenFile: widget.onOpenFile,
        ),
        TimelineOtherToolItem() => _DigestOtherRow(item: item),
        _ => const SizedBox.shrink(),
      },
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final item = widget.item;
    final summary = _summaryText(item);
    final durationText = formatDigestDuration(item.durationMs);
    final phases = _expanded
        ? buildDigestPhases(item.steps)
        : const <DigestActivityPhase>[];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SelectionContainer.disabled(
          child: KeyedSubtree(
            key: const Key('activity-digest-toggle'),
            child: TapSurface(
              borderRadius: AppRadii.radiusSm,
              bleedHorizontal: 8,
              semanticLabel: summary,
              onTap: () => setState(() => _expanded = !_expanded),
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 36),
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 8),
                  child: Row(
                    mainAxisSize: MainAxisSize.max,
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      if (item.hasRunning) ...[
                        PulsingDot(
                          color: colors.info,
                          size: 6,
                          pulse: true,
                        ),
                        const SizedBox(width: 7),
                      ],
                      Flexible(
                        child: Text.rich(
                          TextSpan(
                            text: summary,
                            style: TextStyle(
                              fontSize: 13.5,
                              height: 1.2,
                              fontWeight: FontWeight.w500,
                              color: colors.mutedForeground,
                            ),
                            children: [
                              if (item.failedCount > 0)
                                TextSpan(
                                  text: ' (${item.failedCount} failed)',
                                  style: TextStyle(
                                    fontSize: 13.5,
                                    height: 1.2,
                                    fontWeight: FontWeight.w400,
                                    color: colors.destructiveText.withValues(
                                      alpha: 0.72,
                                    ),
                                    fontFeatures: AppTypography.tabularFeatures,
                                  ),
                                ),
                              if (durationText != null)
                                TextSpan(
                                  text: '  $durationText',
                                  style: TextStyle(
                                    fontSize: 13,
                                    height: 1.2,
                                    fontWeight: FontWeight.w400,
                                    color: colors.mutedForeground.withValues(
                                      alpha: 0.68,
                                    ),
                                    fontFeatures: AppTypography.tabularFeatures,
                                  ),
                                ),
                            ],
                          ),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          textHeightBehavior: const TextHeightBehavior(
                            applyHeightToFirstAscent: false,
                            applyHeightToLastDescent: false,
                          ),
                        ),
                      ),
                      const SizedBox(width: 5),
                      ChevronIcon.disclosure(
                        expanded: _expanded,
                        size: 14,
                        color: colors.mutedForeground.withValues(alpha: 0.75),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
        if (_expanded && phases.length <= 1)
          Container(
            margin: const EdgeInsets.only(left: 1, top: 4, bottom: 4),
            padding: const EdgeInsets.only(left: 14),
            decoration: BoxDecoration(
              border: Border(
                left: BorderSide(color: colors.hairline, width: 1.5),
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (phases.isNotEmpty) ...[
                  if (phases.first.thought != null)
                    _DigestThoughtRow(
                      reasoning: phases.first.thought!.reasoning,
                    ),
                  for (var i = 0; i < phases.first.steps.length; i++) ...[
                    if (phases.first.thought != null || i > 0)
                      const SizedBox(height: 2),
                    _buildDisplayStep(phases.first.steps[i]),
                  ],
                ],
              ],
            ),
          ),
        if (_expanded && phases.length >= 2)
          Padding(
            padding: const EdgeInsets.only(top: 4, bottom: 4),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (var i = 0; i < phases.length; i++) ...[
                  if (i > 0) const SizedBox(height: 6),
                  _DigestPhaseGroup(
                    key: ValueKey('digest-phase-$i'),
                    phase: phases[i],
                    onOpenFile: widget.onOpenFile,
                    stepBuilder: _buildDisplayStep,
                  ),
                ],
              ],
            ),
          ),
      ],
    );
  }
}

class _DigestPhaseGroup extends StatefulWidget {
  const _DigestPhaseGroup({
    super.key,
    required this.phase,
    required this.stepBuilder,
    this.onOpenFile,
  });

  final DigestActivityPhase phase;
  final Widget Function(DigestDisplayStep step) stepBuilder;
  final TimelineOpenFileCallback? onOpenFile;

  @override
  State<_DigestPhaseGroup> createState() => _DigestPhaseGroupState();
}

class _DigestPhaseGroupState extends State<_DigestPhaseGroup> {
  late bool _expanded = widget.phase.hasRunning;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final phase = widget.phase;
    final thought = phase.thought;
    final snippet = thought == null
        ? ''
        : thought.reasoning.replaceAll(_activityWhitespaceRegex, ' ').trim();
    final headline = thought == null ? summarizeDigestPhase(phase) : '';

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SelectionContainer.disabled(
          child: TapSurface(
            borderRadius: AppRadii.radiusMd,
            bleedHorizontal: 8,
            onTap: () => setState(() => _expanded = !_expanded),
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 34),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 7),
                child: Row(
                  children: [
                    ChevronIcon.disclosure(
                      expanded: _expanded,
                      size: 14,
                      color: colors.mutedForeground.withValues(alpha: 0.78),
                    ),
                    const SizedBox(width: 6),
                    if (thought != null) ...[
                      Text(
                        'Thought',
                        style: TextStyle(
                          fontSize: 12.5,
                          fontWeight: FontWeight.w500,
                          color: colors.mutedForeground,
                        ),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          snippet,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                    ] else
                      Expanded(
                        child: Text(
                          headline,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.w500,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                    if (phase.hasRunning) ...[
                      const SizedBox(width: 8),
                      PulsingDot(color: colors.info, size: 6, pulse: true),
                    ],
                    if (phase.failedCount > 0) ...[
                      const SizedBox(width: 8),
                      Text(
                        '${phase.failedCount} failed',
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w500,
                          color: colors.destructiveText,
                          fontFeatures: AppTypography.tabularFeatures,
                        ),
                      ),
                    ],
                    if (phase.stepCount > 0) ...[
                      const SizedBox(width: 8),
                      Text(
                        '${phase.stepCount} ${phase.stepCount == 1 ? 'step' : 'steps'}',
                        style: TextStyle(
                          fontSize: 12,
                          color: colors.mutedForeground.withValues(alpha: 0.72),
                          fontFeatures: AppTypography.tabularFeatures,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
        ),
        if (_expanded)
          Container(
            margin: const EdgeInsets.only(left: 6, top: 4, bottom: 6),
            padding: const EdgeInsets.only(left: 14),
            decoration: BoxDecoration(
              border: Border(
                left: BorderSide(color: colors.hairline, width: 1.5),
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (thought != null && thought.reasoning.trim().isNotEmpty)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(0, 4, 0, 8),
                    child: Text(
                      thought.reasoning,
                      style: TextStyle(
                        fontSize: 12.5,
                        height: 1.48,
                        fontStyle: FontStyle.italic,
                        color: colors.mutedForeground,
                      ),
                    ),
                  ),
                for (var i = 0; i < phase.steps.length; i++) ...[
                  if (i > 0) const SizedBox(height: 2),
                  widget.stepBuilder(phase.steps[i]),
                ],
              ],
            ),
          ),
      ],
    );
  }
}

class _DigestToolBatchRow extends StatefulWidget {
  const _DigestToolBatchRow({required this.step});

  final DigestToolBatchStep step;

  @override
  State<_DigestToolBatchRow> createState() => _DigestToolBatchRowState();
}

class _DigestToolBatchRowState extends State<_DigestToolBatchRow> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final step = widget.step;
    final targetSummary = step.targets.join(', ');

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SelectionContainer.disabled(
          child: TapSurface(
            borderRadius: AppRadii.radiusSm,
            bleedHorizontal: 8,
            tooltip: targetSummary.isNotEmpty ? targetSummary : null,
            onTap: () => setState(() => _expanded = !_expanded),
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 32),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 7),
                child: Row(
                  children: [
                    Text(
                      step.groupLabel,
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w500,
                        color: colors.mutedForeground,
                      ),
                    ),
                    if (targetSummary.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          targetSummary,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.monoStyle(
                            12,
                            color: colors.secondaryForeground,
                          ),
                        ),
                      ),
                    ] else
                      const Spacer(),
                    if (step.hasRunning) ...[
                      const SizedBox(width: 6),
                      PulsingDot(color: colors.info, size: 6, pulse: true),
                    ] else if (step.failedCount > 0) ...[
                      const SizedBox(width: 6),
                      Text(
                        '${step.failedCount} failed',
                        style: TextStyle(
                          fontSize: 11.5,
                          fontWeight: FontWeight.w500,
                          color: colors.destructiveText,
                        ),
                      ),
                    ],
                    const SizedBox(width: 4),
                    ChevronIcon.disclosure(
                      expanded: _expanded,
                      size: 13,
                      color: colors.mutedForeground.withValues(alpha: 0.7),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
        if (_expanded)
          Container(
            margin: const EdgeInsets.only(left: 12, top: 2, bottom: 4),
            padding: const EdgeInsets.only(left: 10),
            decoration: BoxDecoration(
              border: Border(
                left: BorderSide(color: colors.hairline, width: 1.5),
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (var i = 0; i < step.entries.length; i++) ...[
                  if (i > 0) const SizedBox(height: 2),
                  _DigestOtherRow(
                    item: TimelineOtherToolItem(entry: step.entries[i]),
                  ),
                ],
              ],
            ),
          ),
      ],
    );
  }
}

class _DigestThoughtRow extends StatefulWidget {
  const _DigestThoughtRow({required this.reasoning});

  final String reasoning;

  @override
  State<_DigestThoughtRow> createState() => _DigestThoughtRowState();
}

class _DigestThoughtRowState extends State<_DigestThoughtRow> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final snippet = widget.reasoning
        .replaceAll(_activityWhitespaceRegex, ' ')
        .trim();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SelectionContainer.disabled(
          child: TapSurface(
            borderRadius: AppRadii.radiusSm,
            bleedHorizontal: 8,
            onTap: () => setState(() => _expanded = !_expanded),
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 32),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 7),
                child: Row(
                  children: [
                    Text(
                      'Thought',
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w500,
                        color: colors.mutedForeground,
                      ),
                    ),
                    if (!_expanded && snippet.isNotEmpty) ...[
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          snippet,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 12,
                            color: colors.mutedForeground.withValues(alpha: 0.65),
                          ),
                        ),
                      ),
                    ] else
                      const Spacer(),
                    const SizedBox(width: 4),
                    ChevronIcon.disclosure(
                      expanded: _expanded,
                      size: 13,
                      color: colors.mutedForeground.withValues(alpha: 0.7),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
        if (_expanded)
          Padding(
            padding: const EdgeInsets.fromLTRB(0, 4, 0, 8),
            child: Text(
              widget.reasoning,
              style: TextStyle(
                fontSize: 12.5,
                height: 1.48,
                fontStyle: FontStyle.italic,
                color: colors.mutedForeground,
              ),
            ),
          ),
      ],
    );
  }
}

class _DigestCommandRow extends StatefulWidget {
  const _DigestCommandRow({required this.item});

  final TimelineCommandItem item;

  @override
  State<_DigestCommandRow> createState() => _DigestCommandRowState();
}

class _DigestCommandRowState extends State<_DigestCommandRow> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final item = widget.item;
    final isFail = item.statusLabel == 'FAIL';
    final isRunning = item.statusLabel == 'RUNNING';
    final hasOutput =
        item.entry.output != null && item.entry.output!.trim().isNotEmpty;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SelectionContainer.disabled(
          child: TapSurface(
            borderRadius: AppRadii.radiusSm,
            bleedHorizontal: 8,
            tooltip: item.command,
            onTap: () => setState(() => _expanded = !_expanded),
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 32),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 7),
                child: Row(
                  children: [
                    Text(
                      'Ran',
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: FontWeight.w500,
                        color: colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(width: 7),
                    Expanded(
                      child: Text(
                        item.command,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          12,
                          color: isFail
                              ? colors.destructiveText
                              : colors.secondaryForeground,
                        ),
                      ),
                    ),
                    if (item.durationLabel != null) ...[
                      const SizedBox(width: 8),
                      Text(
                        item.durationLabel!,
                        style: TextStyle(
                          fontSize: 11.5,
                          color: colors.mutedForeground.withValues(alpha: 0.72),
                          fontFeatures: AppTypography.tabularFeatures,
                        ),
                      ),
                    ],
                    const SizedBox(width: 6),
                    if (isRunning)
                      PulsingDot(color: colors.info, size: 6, pulse: true)
                    else if (isFail)
                      Text(
                        'Failed',
                        style: TextStyle(
                          fontSize: 11.5,
                          fontWeight: FontWeight.w500,
                          color: colors.destructiveText,
                        ),
                      )
                    else
                      Icon(
                        Icons.check,
                        size: 12.5,
                        color: colors.mutedForeground.withValues(alpha: 0.65),
                      ),
                    const SizedBox(width: 4),
                    ChevronIcon.disclosure(
                      expanded: _expanded,
                      size: 13,
                      color: colors.mutedForeground.withValues(alpha: 0.7),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
        if (_expanded)
          Container(
            margin: const EdgeInsets.fromLTRB(0, 4, 0, 8),
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              color: colors.codeStage,
              borderRadius: AppRadii.radiusMd,
            ),
            constraints: const BoxConstraints(maxHeight: 220),
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(
                    '\$ ${item.command}',
                    style: AppTypography.monoStyle(
                      12,
                      color: colors.codeStageMuted,
                    ),
                  ),
                  if (hasOutput) ...[
                    const SizedBox(height: 6),
                    _CappedMonoText(
                      text: item.entry.output!,
                      cap: 6000,
                      linkColor: colors.codeStageLink,
                      style: AppTypography.monoStyle(
                        12,
                        color: colors.codeStageForeground,
                      ),
                    ),
                  ],
                ],
              ),
            ),
          ),
      ],
    );
  }
}

class _DigestExploreFlatSteps extends StatefulWidget {
  const _DigestExploreFlatSteps({required this.item, this.onOpenFile});

  final TimelineExploreGroupItem item;
  final TimelineOpenFileCallback? onOpenFile;

  @override
  State<_DigestExploreFlatSteps> createState() =>
      _DigestExploreFlatStepsState();
}

class _DigestExploreFlatStepsState extends State<_DigestExploreFlatSteps> {
  static const int _collapseThreshold = 12;
  static const int _collapsedCount = 10;
  bool _showAll = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final rows =
        <({String verb, String target, String display, String? range, bool isSearch, bool isList})>[];
    final seen = <String>{};

    for (final entry in widget.item.entries) {
      final verb = humanizeToolName(entry.name ?? 'read');
      final target = extractToolTarget(entry);
      final lineRange = extractToolLineRange(entry);
      final rangeStr = lineRange?.format();
      final isSearch = verb.startsWith('Searched');
      final isList = verb.startsWith('Listed');
      final display = (target.isEmpty || (isList && target == '.'))
          ? ((verb == 'Listed' || verb == 'Searched') ? 'workspace' : '')
          : (isSearch
                ? target
                : (p.basename(target).isNotEmpty ? p.basename(target) : target));
      final key = '$verb::$display::${rangeStr ?? ""}';
      if (!seen.add(key)) continue;
      rows.add((
        verb: verb,
        target: target,
        display: display,
        range: rangeStr,
        isSearch: isSearch,
        isList: isList,
      ));
    }

    final shouldCollapse = !_showAll && rows.length > _collapseThreshold;
    final visibleRows =
        (shouldCollapse ? rows.take(_collapsedCount) : rows).toList();
    final hiddenCount = rows.length - _collapsedCount;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (var i = 0; i < visibleRows.length; i++) ...[
          if (i > 0) const SizedBox(height: 2),
          Builder(
            builder: (context) {
              final row = visibleRows[i];
              final canOpen =
                  !row.isSearch &&
                  !row.isList &&
                  row.target.isNotEmpty &&
                  widget.onOpenFile != null;
              return SelectionContainer.disabled(
                child: TapSurface(
                  borderRadius: AppRadii.radiusSm,
                  bleedHorizontal: 8,
                  tooltip: row.target.isNotEmpty ? row.target : null,
                  onTap: canOpen ? () => widget.onOpenFile!(row.target, null) : null,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: 32),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(vertical: 7),
                      child: Row(
                        children: [
                          Text(
                            row.verb,
                            style: TextStyle(
                              fontSize: 12.5,
                              color: colors.mutedForeground,
                            ),
                          ),
                          if (row.display.isNotEmpty) ...[
                            const SizedBox(width: 6),
                            row.isSearch
                                ? Icon(
                                    Icons.search,
                                    size: 13,
                                    color: colors.mutedForeground.withValues(
                                      alpha: 0.8,
                                    ),
                                  )
                                : row.isList
                                ? Icon(
                                    Icons.folder_open_outlined,
                                    size: 13,
                                    color: colors.mutedForeground.withValues(
                                      alpha: 0.8,
                                    ),
                                  )
                                : FileLanguageIcon(
                                    path: row.target.isNotEmpty
                                        ? row.target
                                        : row.display,
                                    size: 13,
                                  ),
                            const SizedBox(width: 5),
                            Flexible(
                              child: Text(
                                row.display,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: colors.secondaryForeground,
                                ),
                              ),
                            ),
                          ],
                          if (row.range != null) ...[
                            const SizedBox(width: 5),
                            Text(
                              row.range!,
                              style: AppTypography.monoStyle(
                                11.5,
                                color: colors.mutedForeground.withValues(
                                  alpha: 0.72,
                                ),
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                  ),
                ),
              );
            },
          ),
        ],
        if (rows.length > _collapseThreshold)
          Align(
            alignment: Alignment.centerLeft,
            child: TapSurface(
              borderRadius: AppRadii.radiusSm,
              bleedHorizontal: 8,
              onTap: () => setState(() => _showAll = !_showAll),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 6),
                child: Text(
                  _showAll ? 'Show less' : 'Show $hiddenCount more',
                  style: TextStyle(
                    fontSize: 12,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
            ),
          ),
      ],
    );
  }
}

class _DigestEditFlatSteps extends StatefulWidget {
  const _DigestEditFlatSteps({required this.item, this.onOpenFile});

  final TimelineEditGroupItem item;
  final TimelineOpenFileCallback? onOpenFile;

  @override
  State<_DigestEditFlatSteps> createState() => _DigestEditFlatStepsState();
}

class _DigestEditFlatStepsState extends State<_DigestEditFlatSteps> {
  final Set<int> _expandedDiffs = <int>{};

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final files = widget.item.files;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (var i = 0; i < files.length; i++) ...[
          if (i > 0) const SizedBox(height: 2),
          Builder(
            builder: (context) {
              final f = files[i];
              final basename = p.basename(f.path).isNotEmpty
                  ? p.basename(f.path)
                  : f.path;
              final hasDiff = f.entry.editDiff.isNotEmpty;
              final canOpen = widget.onOpenFile != null;
              final expanded = _expandedDiffs.contains(i);
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  SelectionContainer.disabled(
                    child: TapSurface(
                      borderRadius: AppRadii.radiusSm,
                      bleedHorizontal: 8,
                      tooltip: f.path,
                      onTap: canOpen
                          ? () => widget.onOpenFile!(f.path, null)
                          : (hasDiff
                                ? () => setState(() {
                                    if (expanded) {
                                      _expandedDiffs.remove(i);
                                    } else {
                                      _expandedDiffs.add(i);
                                    }
                                  })
                                : null),
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(minHeight: 32),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(vertical: 7),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.center,
                          children: [
                            Text(
                              'Edited',
                              textHeightBehavior: const TextHeightBehavior(
                                applyHeightToFirstAscent: false,
                                applyHeightToLastDescent: false,
                              ),
                              style: TextStyle(
                                fontSize: 12.5,
                                height: 1.2,
                                color: colors.mutedForeground,
                              ),
                            ),
                            const SizedBox(width: 6),
                            FileLanguageIcon(path: f.path, size: 13),
                            const SizedBox(width: 5),
                            Flexible(
                              child: Text(
                                basename,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                textHeightBehavior: const TextHeightBehavior(
                                  applyHeightToFirstAscent: false,
                                  applyHeightToLastDescent: false,
                                ),
                                style: TextStyle(
                                  fontSize: 12.5,
                                  height: 1.2,
                                  color: colors.secondaryForeground,
                                ),
                              ),
                            ),
                            if (f.additions > 0 || f.deletions > 0) ...[
                              const SizedBox(width: 8),
                              Text(
                                '+${f.additions}',
                                textHeightBehavior: const TextHeightBehavior(
                                  applyHeightToFirstAscent: false,
                                  applyHeightToLastDescent: false,
                                ),
                                style: AppTypography.monoStyle(
                                  11.5,
                                  height: 1.2,
                                  color: colors.successText,
                                ),
                              ),
                              const SizedBox(width: 4),
                              Text(
                                '-${f.deletions}',
                                textHeightBehavior: const TextHeightBehavior(
                                  applyHeightToFirstAscent: false,
                                  applyHeightToLastDescent: false,
                                ),
                                style: AppTypography.monoStyle(
                                  11.5,
                                  height: 1.2,
                                  color: colors.destructiveText,
                                ),
                              ),
                            ],
                          ],
                        ),
                      ),
                    ),
                    ),
                  ),
                  if (expanded && hasDiff)
                    Container(
                      margin: const EdgeInsets.fromLTRB(4, 2, 4, 6),
                      decoration: BoxDecoration(
                        color: colors.card,
                        borderRadius: AppRadii.radiusMd,
                      ),
                      constraints: const BoxConstraints(maxHeight: 200),
                      child: SingleChildScrollView(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            for (final line in f.entry.editDiff.take(120))
                              Container(
                                color: switch (line.kind) {
                                  'added' => colors.tintFill(colors.success),
                                  'removed' => colors.tintFill(
                                    colors.destructive,
                                  ),
                                  _ => Colors.transparent,
                                },
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 8,
                                  vertical: 1.5,
                                ),
                                child: Text(
                                  line.text,
                                  style: AppTypography.monoStyle(
                                    12,
                                    color: switch (line.kind) {
                                      'added' => colors.successText,
                                      'removed' => colors.destructiveText,
                                      _ => colors.foreground,
                                    },
                                  ),
                                ),
                              ),
                          ],
                        ),
                      ),
                    ),
                ],
              );
            },
          ),
        ],
      ],
    );
  }
}

class _DigestOtherRow extends StatefulWidget {
  const _DigestOtherRow({required this.item});

  final TimelineOtherToolItem item;

  @override
  State<_DigestOtherRow> createState() => _DigestOtherRowState();
}

class _DigestOtherRowState extends State<_DigestOtherRow> {
  bool _expanded = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final entry = widget.item.entry;
    if (entry.type == 'question') {
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: QuestionCard(
          questions: entry.questions,
          answers: entry.answers,
          resolved: entry.resolved,
          fallbackText: entry.text,
          fallbackArgs: entry.args,
        ),
      );
    }
    if (entry.type == 'subagent') {
      final agentName = entry.agent?.trim().isNotEmpty == true
          ? entry.agent!.trim()
          : (entry.name?.trim().isNotEmpty == true
                ? entry.name!.trim()
                : 'subagent');
      final reportText = entry.report?.trim() ?? '';
      final outputText = entry.output?.trim() ?? '';
      final detail = reportText.isNotEmpty ? reportText : outputText;
      final statusLower = (entry.status ?? '').toLowerCase();
      final isRunning =
          statusLower == 'running' ||
          statusLower == 'pending' ||
          statusLower == 'in_progress';
      final isError =
          statusLower == 'failed' ||
          statusLower == 'error' ||
          statusLower == 'denied';
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SelectionContainer.disabled(
            child: TapSurface(
              borderRadius: AppRadii.radiusSm,
              bleedHorizontal: 8,
              onTap: detail.isNotEmpty
                  ? () => setState(() => _expanded = !_expanded)
                  : null,
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 32),
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 7),
                  child: Row(
                    children: [
                      Text(
                        'Delegated',
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                      const SizedBox(width: 6),
                      Icon(
                        Icons.account_tree_outlined,
                        size: 13,
                        color: colors.mutedForeground.withValues(alpha: 0.8),
                      ),
                      const SizedBox(width: 5),
                      Flexible(
                        child: Text(
                          agentName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 12.5,
                            color: colors.secondaryForeground,
                          ),
                        ),
                      ),
                      if (entry.stepsUsed != null) ...[
                        const SizedBox(width: 6),
                        Text(
                          '${entry.stepsUsed} steps',
                          style: TextStyle(
                            fontSize: 11.5,
                            color: colors.mutedForeground.withValues(
                              alpha: 0.72,
                            ),
                          ),
                        ),
                      ],
                      const Spacer(),
                      if (isRunning)
                        PulsingDot(
                          color: colors.info,
                          size: 6,
                          pulse: true,
                        )
                      else if (isError)
                        Text(
                          'Failed',
                          style: TextStyle(
                            fontSize: 11.5,
                            color: colors.destructiveText,
                          ),
                        )
                      else if (entry.status?.isNotEmpty == true)
                        Text(
                          entry.status!,
                          style: TextStyle(
                            fontSize: 11.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      if (detail.isNotEmpty) ...[
                        const SizedBox(width: 4),
                        ChevronIcon.disclosure(
                          expanded: _expanded,
                          size: 13,
                          color: colors.mutedForeground.withValues(alpha: 0.7),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            ),
          ),
          if (_expanded && detail.isNotEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(0, 4, 0, 8),
              child: _CappedMonoText(
                text: detail,
                cap: 4000,
                style: AppTypography.monoStyle(
                  12,
                  color: colors.mutedForeground,
                ),
              ),
            ),
        ],
      );
    }

    final hasOutput =
        entry.output != null && entry.output!.trim().isNotEmpty;
    final preview = extractToolTarget(entry);
    final verb = humanizeToolName(entry.name ?? entry.type);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SelectionContainer.disabled(
          child: TapSurface(
            borderRadius: AppRadii.radiusSm,
            bleedHorizontal: 8,
            tooltip: preview.isNotEmpty ? preview : null,
            onTap: hasOutput
                ? () => setState(() => _expanded = !_expanded)
                : null,
            child: ConstrainedBox(
              constraints: const BoxConstraints(minHeight: 32),
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 7),
                child: Row(
                  children: [
                    Text(
                      verb,
                      style: TextStyle(
                        fontSize: 12.5,
                        color: colors.mutedForeground,
                      ),
                    ),
                    if (preview.isNotEmpty && preview != entry.name) ...[
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(
                          preview,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppTypography.monoStyle(
                            12,
                            color: colors.secondaryForeground,
                          ),
                        ),
                      ),
                    ] else
                      const Spacer(),
                    if (hasOutput) ...[
                      const SizedBox(width: 4),
                      ChevronIcon.disclosure(
                        expanded: _expanded,
                        size: 13,
                        color: colors.mutedForeground.withValues(alpha: 0.7),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
        ),
        if (_expanded && hasOutput)
          Container(
            margin: const EdgeInsets.fromLTRB(0, 4, 0, 8),
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              color: colors.codeStage,
              borderRadius: AppRadii.radiusMd,
            ),
            constraints: const BoxConstraints(maxHeight: 220),
            child: SingleChildScrollView(
              child: _CappedMonoText(
                text: entry.output!,
                cap: 6000,
                linkColor: colors.codeStageLink,
                style: AppTypography.monoStyle(
                  12,
                  color: colors.codeStageForeground,
                ),
              ),
            ),
          ),
      ],
    );
  }
}

class _TimelineRailWrapper extends StatelessWidget {
  const _TimelineRailWrapper({
    required this.dotColor,
    required this.child,
    this.pulse = false,
  });

  final Color dotColor;
  final Widget child;
  final bool pulse;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return IntrinsicHeight(
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(
            width: 18,
            child: Stack(
              alignment: Alignment.topCenter,
              children: [
                Positioned(
                  top: 0,
                  bottom: 0,
                  child: Container(width: 1.5, color: colors.hairline),
                ),
                Padding(
                  padding: const EdgeInsets.only(top: 13),
                  child: PulsingDot(color: dotColor, pulse: pulse),
                ),
              ],
            ),
          ),
          Expanded(child: child),
        ],
      ),
    );
  }
}
