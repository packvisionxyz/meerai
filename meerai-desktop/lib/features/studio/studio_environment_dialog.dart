import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_banner.dart';
import '../../ui/widgets/shells.dart';

Future<void> showStudioEnvironmentDialog({
  required BuildContext context,
  required StudioApiClient client,
  required String projectId,
}) {
  return showDialog<void>(
    context: context,
    builder: (_) =>
        StudioEnvironmentDialog(client: client, projectId: projectId),
  );
}

class StudioEnvironmentDialog extends StatefulWidget {
  const StudioEnvironmentDialog({
    super.key,
    required this.client,
    required this.projectId,
  });

  final StudioApiClient client;
  final String projectId;

  @override
  State<StudioEnvironmentDialog> createState() =>
      _StudioEnvironmentDialogState();
}

class _StudioEnvironmentDialogState extends State<StudioEnvironmentDialog> {
  StudioEnvironmentReportInfo? _report;
  List<StudioServiceRunStatusInfo> _runs = const [];
  final Set<String> _selectedIds = <String>{};
  bool _loading = true;
  bool _busy = false;
  String? _error;
  Timer? _pollTimer;

  @override
  void initState() {
    super.initState();
    unawaited(_refresh());
  }

  @override
  void dispose() {
    _pollTimer?.cancel();
    super.dispose();
  }

  void _syncPolling() {
    final anyRunning = _runs.any((r) => r.running);
    if (anyRunning && _pollTimer == null) {
      _pollTimer = Timer.periodic(const Duration(seconds: 2), (_) {
        if (mounted) unawaited(_refreshRunsOnly());
      });
    } else if (!anyRunning && _pollTimer != null) {
      _pollTimer?.cancel();
      _pollTimer = null;
    }
  }

  Future<void> _refresh() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final results = await Future.wait([
        widget.client.inspectEnvironment(widget.projectId),
        widget.client.listServiceRuns(widget.projectId),
      ]);
      if (!mounted) return;
      final report = results[0] as StudioEnvironmentReportInfo;
      final runs = results[1] as StudioServiceRunsInfo;
      setState(() {
        _report = report;
        _runs = runs.runs;
        _loading = false;
      });
      _syncPolling();
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _loading = false;
      });
    }
  }

  Future<void> _refreshRunsOnly() async {
    try {
      final runs = await widget.client.listServiceRuns(widget.projectId);
      if (!mounted) return;
      setState(() => _runs = runs.runs);
      _syncPolling();
    } catch (_) {}
  }

  Future<void> _startSelected() async {
    final report = _report;
    if (report == null || _busy) return;
    final chosen = report.services
        .where((s) => _selectedIds.contains(s.id) && !s.destructive)
        .toList(growable: false);
    if (chosen.isEmpty) return;

    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final runs = await widget.client.startServiceStack(
        widget.projectId,
        services: chosen,
        operatorConfirmed: true,
      );
      if (!mounted) return;
      setState(() {
        _runs = runs.runs;
        _busy = false;
      });
      _syncPolling();
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _busy = false;
      });
    }
  }

  Future<void> _stopOne(StudioServiceRunStatusInfo run) async {
    if (_busy || !run.running) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.client.stopService(widget.projectId, run.runId);
      await _refreshRunsOnly();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _stopAll() async {
    if (_busy) return;
    final running = _runs.where((r) => r.running).toList(growable: false);
    if (running.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      for (final run in running) {
        await widget.client.stopService(widget.projectId, run.runId);
      }
      await _refreshRunsOnly();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final report = _report;
    final anyRunning = _runs.any((r) => r.running);

    return DialogShell(
      title: 'Environment & Services',
      icon: Icons.developer_board_outlined,
      maxWidth: 780,
      maxHeight: 680,
      trailing: IconButton(
        tooltip: 'Rescan environment',
        icon: const Icon(Icons.refresh, size: 17),
        onPressed: _loading || _busy ? null : () => unawaited(_refresh()),
      ),
      footer: Row(
        children: [
          if (anyRunning)
            TextButton.icon(
              key: const Key('studio-env-stop-all'),
              onPressed: _busy ? null : () => unawaited(_stopAll()),
              icon: Icon(Icons.stop, size: 16, color: colors.destructive),
              label: Text(
                'Stop All',
                style: TextStyle(color: colors.destructive),
              ),
            ),
          const Spacer(),
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Close'),
          ),
          const SizedBox(width: 8),
          FilledButton.icon(
            key: const Key('studio-env-start-selected'),
            onPressed: _busy || _selectedIds.isEmpty
                ? null
                : () => unawaited(_startSelected()),
            icon: const Icon(Icons.play_arrow, size: 16),
            label: Text('Start selected (${_selectedIds.length})'),
          ),
        ],
      ),
      child: _loading
          ? const Center(child: CircularProgressIndicator())
          : SingleChildScrollView(
              padding: const EdgeInsets.all(20),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_error != null) ...[
                    AppBanner(tone: AppTone.destructive, message: _error!),
                    const SizedBox(height: 12),
                  ],
                  if (report != null) ...[
                    AppBanner(
                      tone: AppTone.warning,
                      message: report.disclosure,
                    ),
                    const SizedBox(height: 14),
                    _EnvSectionCard(
                      icon: Icons.inventory_2_outlined,
                      title: 'Docker Daemon & Prerequisites',
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          _statusRow(
                            colors,
                            ok: report.docker.daemonRunning,
                            label: report.docker.daemonRunning
                                ? 'Docker daemon running${report.docker.serverVersion != null ? ' (v${report.docker.serverVersion})' : ''}'
                                : (report.docker.cliInstalled
                                      ? 'Docker CLI installed, daemon stopped'
                                      : 'Docker CLI not found'),
                            detail: report.docker.error ?? '',
                          ),
                          for (final pre in report.prerequisites)
                            _statusRow(
                              colors,
                              ok: pre.satisfied,
                              label: pre.label,
                              detail: pre.detail,
                            ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 12),
                    _EnvSectionCard(
                      icon: Icons.build_outlined,
                      title: 'Host Toolchains',
                      child: Wrap(
                        spacing: 6,
                        runSpacing: 6,
                        children: [
                          for (final tc in report.toolchains)
                            Tooltip(
                              message: tc.installed
                                  ? (tc.version ?? tc.resolvedPath ?? tc.label)
                                  : tc.installHint,
                              child: Chip(
                                visualDensity: VisualDensity.compact,
                                avatar: Icon(
                                  tc.installed
                                      ? Icons.check_circle
                                      : Icons.cancel_outlined,
                                  size: 14,
                                  color: tc.installed
                                      ? colors.success
                                      : colors.mutedForeground,
                                ),
                                label: Text(
                                  tc.label,
                                  style: const TextStyle(fontSize: 12),
                                ),
                              ),
                            ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 12),
                    _EnvSectionCard(
                      icon: Icons.play_circle_outline,
                      title: 'Detected Services & Commands',
                      child: report.services.isEmpty
                          ? Text(
                              'No runnable manifests detected in this repository.',
                              style: TextStyle(
                                fontSize: 12.5,
                                color: colors.mutedForeground,
                              ),
                            )
                          : Column(
                              children: [
                                for (final svc in report.services)
                                  CheckboxListTile(
                                    dense: true,
                                    controlAffinity:
                                        ListTileControlAffinity.leading,
                                    contentPadding: EdgeInsets.zero,
                                    value:
                                        !svc.destructive &&
                                        _selectedIds.contains(svc.id),
                                    onChanged: svc.destructive || _busy
                                        ? null
                                        : (checked) {
                                            setState(() {
                                              if (checked == true) {
                                                _selectedIds.add(svc.id);
                                              } else {
                                                _selectedIds.remove(svc.id);
                                              }
                                            });
                                          },
                                    title: Text(
                                      svc.label,
                                      style: const TextStyle(fontSize: 13),
                                    ),
                                    subtitle: Text(
                                      svc.destructive
                                          ? 'Blocked: ${svc.blockedReason ?? 'destructive command'} (${svc.command})'
                                          : '${svc.command}  ·  cwd: ${svc.cwdRel}',
                                      style: TextStyle(
                                        fontSize: 11.5,
                                        fontFamily: 'monospace',
                                        color: svc.destructive
                                            ? colors.destructive
                                            : colors.mutedForeground,
                                      ),
                                    ),
                                  ),
                              ],
                            ),
                    ),
                    if (_runs.isNotEmpty) ...[
                      const SizedBox(height: 12),
                      _EnvSectionCard(
                        icon: Icons.terminal_outlined,
                        title: 'Started Runs',
                        child: Column(
                          children: [
                            for (final run in _runs)
                              Container(
                                width: double.infinity,
                                margin: const EdgeInsets.only(bottom: 8),
                                padding: const EdgeInsets.all(8),
                                decoration: BoxDecoration(
                                  color: colors.background,
                                  borderRadius: AppRadii.radiusSm,
                                  border: Border.all(color: colors.hairline),
                                ),
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Row(
                                      children: [
                                        Icon(
                                          run.running
                                              ? Icons.circle
                                              : Icons.stop_circle_outlined,
                                          size: 10,
                                          color: run.running
                                              ? colors.success
                                              : colors.mutedForeground,
                                        ),
                                        const SizedBox(width: 6),
                                        Expanded(
                                          child: Text(
                                            '${run.label} · ${run.running ? 'running' : 'exited (${run.exitCode ?? 'stopped'})'}',
                                            style: const TextStyle(
                                              fontSize: 12.5,
                                              fontWeight: FontWeight.w600,
                                            ),
                                          ),
                                        ),
                                        if (run.running)
                                          TextButton.icon(
                                            key: Key(
                                              'studio-env-stop-${run.id}',
                                            ),
                                            onPressed: _busy
                                                ? null
                                                : () =>
                                                      unawaited(_stopOne(run)),
                                            icon: Icon(
                                              Icons.stop,
                                              size: 14,
                                              color: colors.destructive,
                                            ),
                                            label: Text(
                                              'Stop',
                                              style: TextStyle(
                                                fontSize: 12,
                                                color: colors.destructive,
                                              ),
                                            ),
                                          ),
                                      ],
                                    ),
                                    if (run.logs.isNotEmpty) ...[
                                      const SizedBox(height: 6),
                                      Container(
                                        width: double.infinity,
                                        constraints: const BoxConstraints(
                                          maxHeight: 110,
                                        ),
                                        padding: const EdgeInsets.all(6),
                                        color: colors.muted.withValues(
                                          alpha: 0.4,
                                        ),
                                        child: SingleChildScrollView(
                                          reverse: true,
                                          child: SelectableText(
                                            run.logs.join('\n'),
                                            style: const TextStyle(
                                              fontSize: 11,
                                              fontFamily: 'monospace',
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
                      ),
                    ],
                  ],
                ],
              ),
            ),
    );
  }

  Widget _statusRow(
    AppColors colors, {
    required bool ok,
    required String label,
    required String detail,
  }) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(
            ok ? Icons.check_circle : Icons.warning_amber_rounded,
            size: 15,
            color: ok ? colors.success : colors.warning,
          ),
          const SizedBox(width: 6),
          Expanded(
            child: Text(
              detail.isEmpty ? label : '$label — $detail',
              style: const TextStyle(fontSize: 12.5),
            ),
          ),
        ],
      ),
    );
  }
}

class _EnvSectionCard extends StatelessWidget {
  const _EnvSectionCard({
    required this.icon,
    required this.title,
    required this.child,
  });

  final IconData icon;
  final String title;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusMd,
        border: Border.all(color: colors.hairline),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Icon(icon, size: 15, color: colors.foregroundStrong),
              const SizedBox(width: 7),
              Text(
                title,
                style: TextStyle(
                  fontSize: 13.5,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ],
          ),
          const SizedBox(height: 10),
          child,
        ],
      ),
    );
  }
}
