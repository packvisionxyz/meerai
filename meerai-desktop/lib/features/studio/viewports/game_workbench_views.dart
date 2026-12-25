import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/status_badge.dart';

class CodeWiringView extends StatefulWidget {
  const CodeWiringView({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient? client;
  final String projectId;

  @override
  State<CodeWiringView> createState() => _CodeWiringViewState();
}

class _CodeWiringViewState extends State<CodeWiringView> {
  int _moduleCount = 0;
  String? _status;
  String? _error;

  Future<void> _generate() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final count = await client.applyGameCodegen(widget.projectId);
      if (!mounted) return;
      setState(() {
        _moduleCount = count;
        _status = 'Generated $count idempotent Three.js TypeScript modules.';
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _confirmPlaytest() async {
    final client = widget.client;
    if (client == null) return;
    final ok = await showConfirmDialog(
      context,
      title: 'Start non-sandboxed playtest?',
      message:
          'External preview/playtest runs as a supervised host process inheriting your OS user policy. It is NOT a sandbox.',
      confirmLabel: 'Launch',
    );
    if (!ok || !mounted) return;
    try {
      final runId = await client.startPlaytest(
        widget.projectId,
        commandDisplay: 'pnpm dev',
        operatorConfirmed: true,
      );
      if (!mounted) return;
      setState(() {
        _status = 'Playtest started (non-sandboxed): $runId';
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const StatusBadge(label: 'Three.js Tier-1 (9 Modules)'),
            FilledButton(
              key: const Key('studio-generate-bindings-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_generate()),
              child: const Text('Generate Bindings'),
            ),
            OutlinedButton(
              key: const Key('studio-playtest-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_confirmPlaytest()),
              child: const Text('Run Playtest (non-sandboxed)'),
            ),
          ],
        ),
        const SizedBox(height: 10),
        Text(
          'Modules: assets.ts (incl. GaussianSplatLoader), animations.ts, vfx.ts, audio.ts, maps.ts, narrative.ts, screens.ts, physics.ts, world-bootstrap.ts.',
          style: TextStyle(fontSize: 12, color: colors.mutedForeground),
        ),
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(_error!, style: TextStyle(fontSize: 11.5, color: colors.destructive)),
        ],
        if (_status != null || _moduleCount > 0) ...[
          const SizedBox(height: 8),
          Text(
            _status ?? 'Ready ($_moduleCount modules).',
            style: TextStyle(fontSize: 12, color: colors.foregroundStrong),
          ),
        ],
      ],
    );
  }
}

class SimpleGameToolView extends StatelessWidget {
  const SimpleGameToolView({
    super.key,
    required this.title,
    required this.subtitle,
    required this.badge,
  });

  final String title;
  final String subtitle;
  final String badge;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            Expanded(
              child: Text(
                title,
                style: TextStyle(
                  fontSize: 15,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            StatusBadge(label: badge),
          ],
        ),
        const SizedBox(height: 8),
        Text(
          subtitle,
          style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
        ),
      ],
    );
  }
}
