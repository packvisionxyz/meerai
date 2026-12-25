import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class PhysicsSandboxView extends StatefulWidget {
  const PhysicsSandboxView({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient? client;
  final String projectId;

  @override
  State<PhysicsSandboxView> createState() => _PhysicsSandboxViewState();
}

class _PhysicsSandboxViewState extends State<PhysicsSandboxView> {
  final TextEditingController _physCtrl = TextEditingController(
    text:
        '{"id":"arena","ground_y":0.0,"bodies":[{"id":"crate","position":[0.0,4.0,0.0],"collider":{"type":"box","half_extents":[0.5,0.5,0.5]}}]}',
  );
  String? _result;
  String? _error;

  @override
  void dispose() {
    _physCtrl.dispose();
    super.dispose();
  }

  Future<void> _simulate() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final res = await client.simulatePhysics(
        widget.projectId,
        rawPhysics: _physCtrl.text,
        ticks: 120,
      );
      if (!mounted) return;
      setState(() {
        _result = res;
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
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            const StatusBadge(label: 'Deterministic Physics (120 ticks)'),
            const Spacer(),
            FilledButton(
              key: const Key('physics-simulate-btn'),
              onPressed: widget.client == null ? null : () => unawaited(_simulate()),
              child: const Text('Simulate 120 Ticks'),
            ),
          ],
        ),
        if (_error != null)
          Text(_error!, style: TextStyle(fontSize: 11.5, color: colors.destructive)),
        const SizedBox(height: 10),
        Expanded(
          child: TextField(
            controller: _physCtrl,
            maxLines: null,
            expands: true,
            textAlignVertical: TextAlignVertical.top,
            style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
            decoration: const InputDecoration(
              labelText: '.physics.json',
              border: OutlineInputBorder(),
            ),
          ),
        ),
        if (_result != null) ...[
          const SizedBox(height: 8),
          SelectableText(
            _result!,
            style: const TextStyle(fontFamily: 'monospace', fontSize: 11),
          ),
        ],
      ],
    );
  }
}
