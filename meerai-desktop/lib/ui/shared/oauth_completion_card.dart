import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../theme/app_theme.dart';
import '../widgets/copy_button.dart';

class OAuthCompletionCard extends StatefulWidget {
  const OAuthCompletionCard({
    super.key,
    required this.authorizeUrl,
    required this.onComplete,
    required this.onCancel,
    this.pollInterval = const Duration(seconds: 2),
    this.onPoll,
    this.busy = false,
    this.hintText = 'Paste callback URL or authorization code…',
    this.title = 'Complete OAuth sign-in',
    this.callbackUrl,
    this.submitLabel = 'Complete',
    this.cancelLabel = 'Cancel',
    this.inputKey,
    this.submitKey,
    this.cancelKey,
  });

  final String authorizeUrl;
  final Future<void> Function(String callbackOrCode) onComplete;
  final VoidCallback onCancel;
  final Duration pollInterval;
  final Future<bool> Function()? onPoll;
  final bool busy;
  final String hintText;
  final String title;
  final String? callbackUrl;
  final String submitLabel;
  final String cancelLabel;
  final Key? inputKey;
  final Key? submitKey;
  final Key? cancelKey;

  @override
  State<OAuthCompletionCard> createState() => _OAuthCompletionCardState();
}

class _OAuthCompletionCardState extends State<OAuthCompletionCard> {
  final TextEditingController _inputCtrl = TextEditingController();
  Timer? _pollTimer;
  bool _polling = false;

  @override
  void initState() {
    super.initState();
    _syncPollTimer();
  }

  @override
  void didUpdateWidget(covariant OAuthCompletionCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.onPoll != widget.onPoll ||
        oldWidget.pollInterval != widget.pollInterval) {
      _syncPollTimer();
    }
  }

  void _syncPollTimer() {
    _pollTimer?.cancel();
    _pollTimer = null;
    final poll = widget.onPoll;
    if (poll == null) return;
    _pollTimer = Timer.periodic(widget.pollInterval, (_) {
      if (_polling || !mounted) return;
      _polling = true;
      unawaited(
        poll().catchError((Object _) => false).whenComplete(() {
          _polling = false;
        }),
      );
    });
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    _inputCtrl.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final value = _inputCtrl.text.trim();
    if (value.isEmpty || widget.busy) return;
    await widget.onComplete(value);
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.surfaceInput,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.hairline),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Icon(Icons.open_in_new, size: 14, color: colors.activeAccent),
              const SizedBox(width: 6),
              Expanded(
                child: Text(
                  widget.title,
                  style: TextStyle(
                    fontSize: 13.5,
                    fontWeight: FontWeight.w600,
                    color: colors.foreground,
                  ),
                ),
              ),
              CopyButton(
                text: widget.authorizeUrl,
                tooltip: 'Copy authorization URL',
              ),
              TextButton(
                style: AppButtonStyles.compactText(context),
                onPressed: () {
                  final uri = Uri.tryParse(widget.authorizeUrl);
                  if (uri != null) {
                    unawaited(
                      launchUrl(uri, mode: LaunchMode.externalApplication),
                    );
                  }
                },
                child: const Text('Open'),
              ),
            ],
          ),
          const SizedBox(height: 6),
          SelectableText(
            widget.authorizeUrl,
            maxLines: 2,
            style: AppTypography.monoStyle(12.5, color: colors.mutedForeground),
          ),
          if (widget.callbackUrl != null && widget.callbackUrl!.isNotEmpty) ...[
            const SizedBox(height: 4),
            Text(
              'Callback URL: ${widget.callbackUrl}',
              style: Theme.of(context).textTheme.bodySmall,
            ),
          ],
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: TextField(
                  key: widget.inputKey,
                  controller: _inputCtrl,
                  enabled: !widget.busy,
                  onSubmitted: (_) => unawaited(_submit()),
                  decoration: InputDecoration(hintText: widget.hintText),
                ),
              ),
              const SizedBox(width: 8),
              FilledButton(
                key: widget.submitKey,
                style: AppButtonStyles.fieldFilled(context),
                onPressed: widget.busy ? null : () => unawaited(_submit()),
                child: Text(widget.submitLabel),
              ),
              const SizedBox(width: 6),
              OutlinedButton(
                key: widget.cancelKey,
                style: AppButtonStyles.fieldOutlined(context),
                onPressed: widget.busy ? null : widget.onCancel,
                child: Text(widget.cancelLabel),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
