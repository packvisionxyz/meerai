import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/status_badge.dart';
import 'studio_preview_launcher.dart';

final RegExp _localhostUrlPattern = RegExp(
  r'http://(?:localhost|127\.0\.0\.1):\d+[^\s]*',
);

class CodeWiringView extends StatefulWidget {
  const CodeWiringView({
    super.key,
    required this.client,
    required this.projectId,
    this.studioKind = 'game',
    this.targetRuntime,
  });

  final StudioApiClient? client;
  final String projectId;
  final String studioKind;
  final String? targetRuntime;

  @override
  State<CodeWiringView> createState() => _CodeWiringViewState();
}

class _CodeWiringViewState extends State<CodeWiringView> {
  late final TextEditingController _commandCtrl = TextEditingController(
    text: switch (widget.targetRuntime) {
      'rust_gpu' => 'just dev',
      'c_webgl' => 'just web',
      _ => 'npm run dev',
    },
  );
  Timer? _logTimer;
  String? _activeRunId;
  List<String> _logLines = const [];
  String? _detectedUrl;
  int _moduleCount = 0;
  String? _status;
  String? _error;

  @override
  void didUpdateWidget(covariant CodeWiringView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.projectId != widget.projectId) {
      _logTimer?.cancel();
      _logTimer = null;
      _activeRunId = null;
      _logLines = const [];
      _detectedUrl = null;
      _status = null;
      _error = null;
    }
  }

  @override
  void dispose() {
    _logTimer?.cancel();
    _commandCtrl.dispose();
    super.dispose();
  }

  void _startLogPolling(String runId) {
    _logTimer?.cancel();
    unawaited(_pollLogs(runId));
    _logTimer = Timer.periodic(
      const Duration(milliseconds: 1500),
      (_) => unawaited(_pollLogs(runId)),
    );
  }

  Future<void> _pollLogs(String runId) async {
    final client = widget.client;
    if (client == null || _activeRunId != runId) return;
    try {
      final lines = await client.getPlaytestLogs(widget.projectId, runId);
      if (!mounted || _activeRunId != runId) return;
      String? url = _detectedUrl;
      for (final line in lines) {
        final match = _localhostUrlPattern.firstMatch(line);
        if (match != null) {
          url = match.group(0);
          break;
        }
      }
      setState(() {
        _logLines = lines;
        _detectedUrl = url;
      });
    } catch (_) {}
  }

  String get _effectiveRuntime => (widget.targetRuntime ?? '').trim();

  bool get _usesThreeJsBindings =>
      _effectiveRuntime.isEmpty || _effectiveRuntime == 'ts_webgpu';

  Future<void> _generate() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final count = await client.applyGameCodegen(widget.projectId);
      if (!mounted) return;
      setState(() {
        _moduleCount = count;
        _status = _usesThreeJsBindings
            ? 'Generated $count idempotent Three.js TypeScript modules.'
            : 'Generated $count runtime adapter manifest(s).';
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _confirmPlaytest() async {
    final client = widget.client;
    if (client == null) return;
    final command = _commandCtrl.text.trim().isEmpty
        ? 'npm run dev'
        : _commandCtrl.text.trim();
    final ok = await showConfirmDialog(
      context,
      title: 'Start non-sandboxed playtest?',
      message:
          'External preview/playtest runs "$command" as a supervised host process inheriting your OS user policy. It is NOT a sandbox.',
      confirmLabel: 'Launch',
    );
    if (!ok || !mounted) return;
    try {
      final runId = await client.startPlaytest(
        widget.projectId,
        commandDisplay: command,
        operatorConfirmed: true,
      );
      if (!mounted) return;
      setState(() {
        _activeRunId = runId;
        _logLines = const [];
        _detectedUrl = null;
        _status = 'Playtest started (non-sandboxed): $runId';
        _error = null;
      });
      _startLogPolling(runId);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _stopPlaytest() async {
    final client = widget.client;
    final runId = _activeRunId;
    if (client == null || runId == null) return;
    _logTimer?.cancel();
    _logTimer = null;
    try {
      await client.stopPlaytest(widget.projectId, runId);
      if (!mounted) return;
      setState(() {
        _activeRunId = null;
        _status = 'Playtest stopped: $runId';
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _openInBrowser(String url) async {
    try {
      await Process.run(Platform.isMacOS ? 'open' : 'xdg-open', [url]);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final url = _detectedUrl;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            StatusBadge(
              label: switch (widget.studioKind) {
                'game' => switch (_effectiveRuntime) {
                  'rust_gpu' => 'Rust wgpu 24 + WASM WebGL2',
                  'c_webgl' => 'C99 + GLSL ES 3.00 (Emscripten)',
                  'none' => 'Custom Game Runtime',
                  _ => 'Three.js Tier-1 (9 Modules)',
                },
                'design' => 'Design Tokens & Component Exports',
                'video' => 'Timeline & Media Exports',
                'audio' => 'Audio Stem & Master Exports',
                'dev' => 'Fullstack, Token & SDK Exports',
                'architecture' => 'IFC, DXF, GLB & BOQ Deliverables',
                'civil' => 'GeoJSON, DXF, Calcs & BOQ Deliverables',
                'eda' => 'KiCad, Gerber, SPICE & BOM Deliverables',
                'hdl' => 'RTL, SDC, VCD & LEF/DEF Deliverables',
                _ => 'Project Exports',
              },
            ),
            if ((widget.studioKind == 'game' && _usesThreeJsBindings) ||
                widget.studioKind == 'spatial_3d')
              FilledButton(
                key: const Key('studio-generate-bindings-btn'),
                style: AppButtonStyles.fieldFilled(context),
                onPressed: widget.client == null
                    ? null
                    : () => unawaited(_generate()),
                child: const Text('Generate Bindings'),
              ),
            SizedBox(
              width: 200,
              child: TextField(
                key: const Key('studio-playtest-command-field'),
                controller: _commandCtrl,
                decoration: const InputDecoration(hintText: 'Playtest command'),
              ),
            ),
            OutlinedButton(
              key: const Key('studio-playtest-btn'),
              style: AppButtonStyles.fieldOutlined(context),
              onPressed: widget.client == null || _activeRunId != null
                  ? null
                  : () => unawaited(_confirmPlaytest()),
              child: const Text('Run Playtest (non-sandboxed)'),
            ),
            if (_activeRunId != null)
              OutlinedButton.icon(
                key: const Key('studio-playtest-stop-btn'),
                style: AppButtonStyles.fieldOutlined(context),
                onPressed: () => unawaited(_stopPlaytest()),
                icon: const Icon(Icons.stop, size: 15),
                label: const Text('Stop'),
              ),
            if (widget.client != null)
              OutlinedButton.icon(
                key: const Key('studio-scene-open-preview-btn'),
                style: AppButtonStyles.fieldOutlined(context),
                onPressed: () => unawaited(
                  launchStudioPreview(
                    widget.client!,
                    widget.projectId,
                    kind: 'scene',
                    sceneUrl: _detectedUrl,
                  ),
                ),
                icon: const Icon(Icons.open_in_new, size: 14),
                label: const Text('Open Scene Preview'),
              ),
            if (url != null)
              FilledButton.tonalIcon(
                key: const Key('studio-playtest-open-browser-btn'),
                style: AppButtonStyles.fieldFilled(context),
                onPressed: () => unawaited(_openInBrowser(url)),
                icon: const Icon(Icons.open_in_browser, size: 15),
                label: const Text('Open in Browser'),
              ),
          ],
        ),
        const SizedBox(height: 10),
        Text(
          'Modules: assets.ts (incl. GaussianSplatLoader), animations.ts, vfx.ts, audio.ts, maps.ts, narrative.ts, screens.ts, physics.ts, world-bootstrap.ts.',
          style: TextStyle(fontSize: 13.0, color: colors.mutedForeground),
        ),
        if (_error != null) ...[
          const SizedBox(height: 6),
          Text(
            _error!,
            style: TextStyle(fontSize: 12.5, color: colors.destructive),
          ),
        ],
        if (_status != null || _moduleCount > 0) ...[
          const SizedBox(height: 8),
          Text(
            _status ?? 'Ready ($_moduleCount modules).',
            style: TextStyle(fontSize: 13.0, color: colors.foregroundStrong),
          ),
        ],
        if (_logLines.isNotEmpty) ...[
          const SizedBox(height: 10),
          Expanded(
            child: Container(
              key: const Key('studio-playtest-logs'),
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.card,
                border: Border.all(color: colors.hairline),
                borderRadius: BorderRadius.circular(6),
              ),
              child: SingleChildScrollView(
                child: SelectableText(
                  _logLines.join('\n'),
                  style: const TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 12.5,
                  ),
                ),
              ),
            ),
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
    this.onOpenPreview,
  });

  final String title;
  final String subtitle;
  final String badge;
  final VoidCallback? onOpenPreview;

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
            if (onOpenPreview != null) ...[
              OutlinedButton.icon(
                key: const Key('studio-simple-tool-open-preview-btn'),
                onPressed: onOpenPreview,
                icon: const Icon(Icons.open_in_new, size: 14),
                label: const Text('Open Preview'),
              ),
              const SizedBox(width: 8),
            ],
            StatusBadge(label: badge),
          ],
        ),
        const SizedBox(height: 8),
        Text(
          subtitle,
          style: TextStyle(fontSize: 13.5, color: colors.mutedForeground),
        ),
      ],
    );
  }
}
