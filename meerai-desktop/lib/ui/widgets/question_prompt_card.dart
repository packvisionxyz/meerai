import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';

class QuestionOptionSpec {
  const QuestionOptionSpec({
    required this.label,
    this.description,
  });

  final String label;
  final String? description;
}

class QuestionPromptSpec {
  const QuestionPromptSpec({
    required this.header,
    required this.question,
    this.options = const [],
    this.multiSelect = false,
    this.inputKey,
  });

  final String header;
  final String question;
  final List<QuestionOptionSpec> options;
  final bool multiSelect;
  final Key? inputKey;
}

class InteractiveQuestionCard extends StatefulWidget {
  const InteractiveQuestionCard({
    super.key,
    this.cardKey,
    required this.questions,
    required this.onSubmit,
    required this.onCancel,
    this.submitLabel = 'Submit',
    this.cancelLabel = 'Cancel',
    this.submitKey,
    this.cancelKey,
    this.externalBusy = false,
    this.requireAllAnswers = false,
    this.title,
  });

  final Key? cardKey;
  final List<QuestionPromptSpec> questions;
  final Future<void> Function(List<Map<String, dynamic>> answers) onSubmit;
  final Future<void> Function() onCancel;
  final String submitLabel;
  final String cancelLabel;
  final Key? submitKey;
  final Key? cancelKey;
  final bool externalBusy;
  final bool requireAllAnswers;
  final String? title;

  @override
  State<InteractiveQuestionCard> createState() =>
      _InteractiveQuestionCardState();
}

class _InteractiveQuestionCardState extends State<InteractiveQuestionCard> {
  final Map<String, TextEditingController> _otherCtrls = {};
  final Map<String, Set<String>> _selected = {};
  bool _busy = false;
  String? _validationError;

  bool get _isBusy => _busy || widget.externalBusy;

  bool get _allAnswered {
    if (widget.questions.isEmpty) return false;
    for (final q in widget.questions) {
      final selected = _selected[q.header];
      final other = _otherCtrls[q.header]?.text.trim() ?? '';
      if ((selected == null || selected.isEmpty) && other.isEmpty) {
        return false;
      }
    }
    return true;
  }

  TextEditingController _ctrlFor(String header) {
    return _otherCtrls.putIfAbsent(header, TextEditingController.new);
  }

  @override
  void dispose() {
    for (final ctrl in _otherCtrls.values) {
      ctrl.dispose();
    }
    super.dispose();
  }

  Future<void> _submit() async {
    if (_isBusy) return;
    final answers = <Map<String, dynamic>>[];
    for (final q in widget.questions) {
      final chosen = <String>[...?_selected[q.header]];
      final other = _otherCtrls[q.header]?.text.trim() ?? '';
      if (other.isNotEmpty && !chosen.contains(other)) {
        chosen.add(other);
      }
      if (chosen.isNotEmpty) {
        answers.add({'header': q.header, 'selected': chosen});
      }
    }
    if (answers.isEmpty) {
      setState(() => _validationError = 'Select an option or enter a reply.');
      return;
    }
    setState(() {
      _busy = true;
      _validationError = null;
    });
    try {
      await widget.onSubmit(answers);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _cancel() async {
    if (_isBusy) return;
    setState(() {
      _busy = true;
      _validationError = null;
    });
    try {
      await widget.onCancel();
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      key: widget.cardKey,
      decoration: BoxDecoration(
        color: colors.tintFill(colors.info),
        borderRadius: AppRadii.radiusLg,
      ),
      clipBehavior: Clip.antiAlias,
      child: IntrinsicHeight(
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(width: 3, color: colors.info),
            Expanded(
              child: Padding(
                padding: const EdgeInsets.all(AppSpacing.md + 2),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (widget.title != null && widget.title!.isNotEmpty) ...[
                      Row(
                        children: [
                          Icon(
                            Icons.help_outline,
                            size: 16,
                            color: colors.info,
                          ),
                          const SizedBox(width: 7),
                          Expanded(
                            child: Text(
                              widget.title!,
                              style: const TextStyle(
                                fontSize: 13.5,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),
                    ],
                    for (final q in widget.questions) ...[
                      if (q.header.trim().isNotEmpty) ...[
                        Text(
                          q.header.trim(),
                          style: AppTypography.sectionLabelStyle(
                            colors.mutedForeground,
                          ),
                        ),
                        const SizedBox(height: 3),
                      ],
                      Text(
                        q.question,
                        style: const TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                      if (q.options.isNotEmpty) ...[
                        const SizedBox(height: 6),
                        Wrap(
                          spacing: 6,
                          runSpacing: 6,
                          children: [
                            for (final opt in q.options)
                              Tooltip(
                                message: opt.description ?? '',
                                child: FilterChip(
                                  label: Text(opt.label),
                                  selected:
                                      _selected[q.header]?.contains(
                                        opt.label,
                                      ) ==
                                      true,
                                  onSelected: _isBusy
                                      ? null
                                      : (selected) {
                                          setState(() {
                                            _validationError = null;
                                            final set = _selected.putIfAbsent(
                                              q.header,
                                              () => <String>{},
                                            );
                                            if (!q.multiSelect) set.clear();
                                            if (selected) {
                                              set.add(opt.label);
                                            } else {
                                              set.remove(opt.label);
                                            }
                                          });
                                        },
                                ),
                              ),
                          ],
                        ),
                      ],
                      const SizedBox(height: 6),
                      TextField(
                        key: q.inputKey,
                        controller: _ctrlFor(q.header),
                        enabled: !_isBusy,
                        onChanged: (_) {
                          if (_validationError != null) {
                            setState(() => _validationError = null);
                          }
                        },
                        decoration: const InputDecoration(
                          hintText: 'Other (optional)…',
                        ),
                      ),
                      const SizedBox(height: 10),
                    ],
                    if (_validationError != null) ...[
                      Text(
                        _validationError!,
                        style: TextStyle(
                          fontSize: 12.5,
                          color: colors.destructive,
                        ),
                      ),
                      const SizedBox(height: 8),
                    ],
                    Row(
                      mainAxisAlignment: MainAxisAlignment.end,
                      children: [
                        OutlinedButton(
                          key: widget.cancelKey,
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _isBusy ? null : _cancel,
                          child: Text(widget.cancelLabel),
                        ),
                        const SizedBox(width: 8),
                        FilledButton(
                          key: widget.submitKey,
                          style: AppButtonStyles.compactFilled(context),
                          onPressed:
                              (_isBusy ||
                                  (widget.requireAllAnswers && !_allAnswered))
                              ? null
                              : _submit,
                          child: Text(widget.submitLabel),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
