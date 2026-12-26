import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'review_card.dart';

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
    this.headerTrailing,
    this.metaBadges = const [],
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
  final Widget? headerTrailing;
  final List<Widget> metaBadges;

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
    return ReviewCard(
      cardKey: widget.cardKey,
      tone: AppTone.info,
      icon: Icons.help_outline,
      busy: _isBusy,
      title: widget.title,
      headerTrailing: widget.headerTrailing,
      metaBadges: widget.metaBadges,
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (var i = 0; i < widget.questions.length; i++) ...[
            if (widget.questions[i].header.trim().isNotEmpty) ...[
              Text(
                widget.questions[i].header.trim(),
                style: AppTypography.sectionLabelStyle(colors.mutedForeground),
              ),
              const SizedBox(height: 3),
            ],
            Text(
              widget.questions[i].question,
              style: const TextStyle(
                fontSize: 13.5,
                fontWeight: FontWeight.w500,
              ),
            ),
            if (widget.questions[i].options.isNotEmpty) ...[
              const SizedBox(height: 6),
              Wrap(
                spacing: 6,
                runSpacing: 6,
                children: [
                  for (final opt in widget.questions[i].options)
                    Tooltip(
                      message: opt.description ?? '',
                      child: FilterChip(
                        label: Text(opt.label),
                        selected:
                            _selected[widget.questions[i].header]?.contains(
                              opt.label,
                            ) ==
                            true,
                        onSelected: _isBusy
                            ? null
                            : (selected) {
                                final q = widget.questions[i];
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
              key: widget.questions[i].inputKey,
              controller: _ctrlFor(widget.questions[i].header),
              enabled: !_isBusy,
              onChanged: (_) {
                if (_validationError != null || widget.requireAllAnswers) {
                  setState(() => _validationError = null);
                }
              },
              decoration: const InputDecoration(hintText: 'Other (optional)…'),
            ),
            if (i < widget.questions.length - 1) const SizedBox(height: 10),
          ],
          if (_validationError != null) ...[
            const SizedBox(height: 8),
            Text(
              _validationError!,
              style: TextStyle(fontSize: 12.5, color: colors.destructive),
            ),
          ],
        ],
      ),
      footer: Row(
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
                (_isBusy || (widget.requireAllAnswers && !_allAnswered))
                ? null
                : _submit,
            child: Text(widget.submitLabel),
          ),
        ],
      ),
    );
  }
}
