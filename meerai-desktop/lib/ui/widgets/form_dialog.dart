import 'package:material_ui/material_ui.dart';

import '../../theme/app_theme.dart';
import 'app_divider.dart';
import 'shells.dart';

class FormDialog extends StatelessWidget {
  const FormDialog({
    super.key,
    required this.title,
    this.subtitle,
    this.icon,
    this.iconTone = AppTone.neutral,
    required this.body,
    this.footerLeading,
    this.actions = const <Widget>[],
    this.maxWidth = 420,
    this.showCloseButton = false,
  });

  final String title;
  final String? subtitle;
  final IconData? icon;
  final AppTone iconTone;
  final Widget body;
  final Widget? footerLeading;
  final List<Widget> actions;
  final double maxWidth;
  final bool showCloseButton;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final viewport = MediaQuery.sizeOf(context);
    final isNarrow = viewport.width < 960;
    final inset = isNarrow ? 16.0 : 28.0;
    final clampedWidth = maxWidth
        .clamp(0.0, viewport.width - inset * 2)
        .floorToDouble();
    final clampedHeight = (viewport.height - inset * 2).clamp(0.0, 720.0);
    final isNeutral = iconTone == AppTone.neutral;
    final (Color accent, _) = colors.toneColors(iconTone);

    return Dialog(
      insetPadding: EdgeInsets.all(inset),
      backgroundColor: colors.popover,
      elevation: 16,
      shape: RoundedRectangleBorder(
        borderRadius: AppRadii.radiusXl,
        side: BorderSide(color: colors.modalEdge),
      ),
      child: ConstrainedBox(
        constraints: BoxConstraints(
          maxWidth: clampedWidth,
          maxHeight: clampedHeight,
        ),
        child: ClipRRect(
          borderRadius: AppRadii.radiusXl,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(22, 18, 18, 12),
                child: Row(
                  children: [
                    if (icon != null) ...[
                      Container(
                        width: 32,
                        height: 32,
                        decoration: BoxDecoration(
                          color: isNeutral
                              ? colors.secondary
                              : colors.tintFill(accent),
                          borderRadius: AppRadii.radiusMd,
                        ),
                        child: Icon(
                          icon,
                          size: 16.5,
                          color: isNeutral ? colors.foreground : accent,
                        ),
                      ),
                      const SizedBox(width: 10),
                    ],
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Text(
                            title,
                            style: AppTypography.dialogTitle(
                              colors.foreground,
                            ),
                          ),
                          if (subtitle != null && subtitle!.isNotEmpty) ...[
                            const SizedBox(height: 2),
                            Text(
                              subtitle!,
                              style: AppTypography.bodySecondary(
                                colors.mutedForeground,
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                    if (showCloseButton) ...[
                      const SizedBox(width: 8),
                      ModalCloseButton(
                        onPressed: () => Navigator.of(context).pop(),
                      ),
                    ],
                  ],
                ),
              ),
              Flexible(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.fromLTRB(22, 0, 22, 18),
                  child: body,
                ),
              ),
              if (footerLeading != null || actions.isNotEmpty) ...[
                const AppDivider(),
                Container(
                  color: colors.bandFooter,
                  padding: AppInsets.dialogFooter,
                  child: footerLeading != null
                      ? Row(
                          children: [
                            footerLeading!,
                            const SizedBox(width: AppSpacing.sm),
                            Expanded(
                              child: Wrap(
                                alignment: WrapAlignment.end,
                                crossAxisAlignment: WrapCrossAlignment.center,
                                spacing: AppSpacing.sm,
                                runSpacing: AppSpacing.xs,
                                children: actions,
                              ),
                            ),
                          ],
                        )
                      : Align(
                          alignment: Alignment.centerRight,
                          heightFactor: 1.0,
                          child: Wrap(
                            alignment: WrapAlignment.end,
                            crossAxisAlignment: WrapCrossAlignment.center,
                            spacing: AppSpacing.sm,
                            runSpacing: AppSpacing.xs,
                            children: actions,
                          ),
                        ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

Future<String?> showTextPromptDialog(
  BuildContext context, {
  required String title,
  String? message,
  String? label,
  String? hintText,
  String initialValue = '',
  TextSelection? initialSelection,
  required String confirmLabel,
  String cancelLabel = 'Cancel',
  bool obscureText = false,
  int maxLines = 1,
  Key? inputKey,
  Key? confirmKey,
  IconData? icon,
  String? Function(String value)? validator,
  double maxWidth = 420,
}) async {
  final result = await showDialog<String>(
    context: context,
    builder: (_) => _TextPromptDialog(
      title: title,
      message: message,
      label: label,
      hintText: hintText,
      initialValue: initialValue,
      initialSelection: initialSelection,
      confirmLabel: confirmLabel,
      cancelLabel: cancelLabel,
      obscureText: obscureText,
      maxLines: maxLines,
      inputKey: inputKey,
      confirmKey: confirmKey,
      icon: icon,
      validator: validator,
      maxWidth: maxWidth,
    ),
  );
  return result;
}

class _TextPromptDialog extends StatefulWidget {
  const _TextPromptDialog({
    required this.title,
    this.message,
    this.label,
    this.hintText,
    required this.initialValue,
    this.initialSelection,
    required this.confirmLabel,
    required this.cancelLabel,
    required this.obscureText,
    required this.maxLines,
    this.inputKey,
    this.confirmKey,
    this.icon,
    this.validator,
    required this.maxWidth,
  });

  final String title;
  final String? message;
  final String? label;
  final String? hintText;
  final String initialValue;
  final TextSelection? initialSelection;
  final String confirmLabel;
  final String cancelLabel;
  final bool obscureText;
  final int maxLines;
  final Key? inputKey;
  final Key? confirmKey;
  final IconData? icon;
  final String? Function(String value)? validator;
  final double maxWidth;

  @override
  State<_TextPromptDialog> createState() =>
      _TextPromptDialogState();
}

class _TextPromptDialogState extends State<_TextPromptDialog> {
  late final TextEditingController _ctrl = TextEditingController(
    text: widget.initialValue,
  );
  String? _errorText;

  @override
  void initState() {
    super.initState();
    final sel = widget.initialSelection;
    if (sel != null) {
      final len = widget.initialValue.length;
      _ctrl.selection = TextSelection(
        baseOffset: sel.baseOffset.clamp(0, len),
        extentOffset: sel.extentOffset.clamp(0, len),
      );
    }
  }

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  void _submit() {
    final value = _ctrl.text;
    final err = widget.validator?.call(value);
    if (err != null) {
      setState(() => _errorText = err);
      return;
    }
    Navigator.of(context).pop(value);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return FormDialog(
      title: widget.title,
      icon: widget.icon,
      maxWidth: widget.maxWidth,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (widget.message != null && widget.message!.isNotEmpty) ...[
            Text(
              widget.message!,
              style: AppTypography.bodySecondary(
                colors.foreground.withValues(alpha: 0.85),
              ),
            ),
            const SizedBox(height: AppSpacing.md),
          ],
          if (widget.label != null && widget.label!.isNotEmpty) ...[
            Text(
              widget.label!,
              style: AppTypography.fieldLabel(colors.mutedForeground),
            ),
            const SizedBox(height: 6),
          ],
          TextField(
            key: widget.inputKey,
            controller: _ctrl,
            autofocus: true,
            obscureText: widget.obscureText,
            minLines: 1,
            maxLines: widget.obscureText ? 1 : widget.maxLines,
            decoration: InputDecoration(
              hintText: widget.hintText,
              errorText: _errorText,
            ),
            onChanged: (_) {
              if (_errorText != null) setState(() => _errorText = null);
            },
            onSubmitted: (_) => _submit(),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(widget.cancelLabel),
        ),
        FilledButton(
          key: widget.confirmKey,
          onPressed: _submit,
          child: Text(widget.confirmLabel),
        ),
      ],
    );
  }
}
