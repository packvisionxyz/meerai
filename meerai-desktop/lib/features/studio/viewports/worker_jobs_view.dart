import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/status_badge.dart';

class WorkerJobsView extends StatefulWidget {
  const WorkerJobsView({
    super.key,
    required this.client,
    required this.project,
    this.initialWorkers,
    this.initialJobs,
  });

  final StudioApiClient? client;
  final StudioProjectInfo project;
  final List<StudioWorkerInfo>? initialWorkers;
  final List<StudioJobInfo>? initialJobs;

  @override
  State<WorkerJobsView> createState() => _WorkerJobsViewState();
}

class _WorkerJobsViewState extends State<WorkerJobsView> {
  List<StudioWorkerInfo> _workers = const [];
  List<StudioJobInfo> _jobs = const [];
  String? _error;

  @override
  void initState() {
    super.initState();
    _workers = widget.initialWorkers ?? const [];
    _jobs = widget.initialJobs ?? const [];
    if (widget.initialWorkers == null && widget.client != null) {
      unawaited(_reload());
    }
  }

  @override
  void didUpdateWidget(covariant WorkerJobsView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.project.id != widget.project.id &&
        widget.initialWorkers == null &&
        widget.client != null) {
      unawaited(_reload());
    }
  }

  Future<void> _reload() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final workers = await client.listWorkers(widget.project.id);
      final jobs = await client.listJobs(widget.project.id);
      if (!mounted) return;
      setState(() {
        _workers = workers;
        _jobs = jobs;
        _error = null;
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  Future<void> _openDispatch(StudioWorkerInfo worker) async {
    final client = widget.client;
    if (client == null) return;
    final promptCtrl = TextEditingController();
    final seedCtrl = TextEditingController();
    final mcpCtrl = TextEditingController(
      text: worker.mcpServers.isNotEmpty ? worker.mcpServers.first : '',
    );
    var approved = false;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => StatefulBuilder(
        builder: (context, setModalState) => AlertDialog(
          title: Text('Dispatch ${worker.label}'),
          content: SizedBox(
            width: 420,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                TextField(
                  controller: promptCtrl,
                  maxLines: 3,
                  decoration: const InputDecoration(labelText: 'Prompt'),
                ),
                const SizedBox(height: 8),
                TextField(
                  controller: mcpCtrl,
                  decoration: const InputDecoration(
                    labelText: 'MCP server (optional)',
                  ),
                ),
                const SizedBox(height: 8),
                TextField(
                  controller: seedCtrl,
                  decoration: const InputDecoration(
                    labelText: 'Seed (optional)',
                  ),
                ),
                const SizedBox(height: 8),
                CheckboxListTile(
                  value: approved,
                  onChanged: (v) => setModalState(() => approved = v ?? false),
                  contentPadding: EdgeInsets.zero,
                  title: const Text(
                    'Approve Editor MCP execution',
                    style: TextStyle(fontSize: 12),
                  ),
                ),
              ],
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(dialogContext).pop(false),
              child: const Text('Cancel'),
            ),
            FilledButton(
              onPressed: () => Navigator.of(dialogContext).pop(true),
              child: const Text('Dispatch'),
            ),
          ],
        ),
      ),
    );
    final prompt = promptCtrl.text.trim();
    final mcp = mcpCtrl.text.trim();
    final seed = seedCtrl.text.trim();
    promptCtrl.dispose();
    seedCtrl.dispose();
    mcpCtrl.dispose();
    if (confirmed != true || prompt.isEmpty || !mounted) return;
    try {
      await client.dispatchWorker(
        widget.project.id,
        worker.roleId,
        jobKind: 'generate',
        promptText: prompt,
        mcpServer: mcp.isEmpty ? null : mcp,
        seed: seed.isEmpty ? null : seed,
        approvedByOperator: approved,
      );
      await _reload();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ListView(
      children: [
        if (_error != null) ...[
          Text(
            _error!,
            style: TextStyle(fontSize: 11.5, color: colors.destructive),
          ),
          const SizedBox(height: 8),
        ],
        Row(
          children: [
            Text(
              'SPECIALIST WORKERS',
              style: TextStyle(
                fontSize: 10,
                fontWeight: FontWeight.w600,
                letterSpacing: 0.7,
                color: colors.mutedForeground,
              ),
            ),
            const Spacer(),
            TextButton.icon(
              onPressed: widget.client == null ? null : () => unawaited(_reload()),
              icon: const Icon(Icons.refresh, size: 13),
              label: const Text('Refresh'),
            ),
          ],
        ),
        const SizedBox(height: 6),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            for (final worker in _workers)
              Container(
                key: Key('studio-worker-${worker.roleId}'),
                width: 250,
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: colors.card,
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(color: colors.hairline),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            worker.label,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 12.5,
                              fontWeight: FontWeight.w600,
                              color: colors.foregroundStrong,
                            ),
                          ),
                        ),
                        StatusBadge(label: worker.approvalMode),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Text(
                      'Spend: \$${worker.spentUsd.toStringAsFixed(2)}'
                      '${worker.maxCostUsd != null ? ' / \$${worker.maxCostUsd!.toStringAsFixed(2)}' : ''}',
                      style: TextStyle(
                        fontSize: 11,
                        color: colors.mutedForeground,
                      ),
                    ),
                    if (worker.mcpServers.isNotEmpty) ...[
                      const SizedBox(height: 4),
                      Text(
                        worker.mcpServers.join(', '),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 10.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                    const SizedBox(height: 8),
                    Align(
                      alignment: Alignment.centerRight,
                      child: OutlinedButton(
                        onPressed: widget.client == null
                            ? null
                            : () => unawaited(_openDispatch(worker)),
                        child: const Text('Dispatch'),
                      ),
                    ),
                  ],
                ),
              ),
          ],
        ),
        const SizedBox(height: 18),
        Text(
          'GENERATION & RENDER JOBS',
          style: TextStyle(
            fontSize: 10,
            fontWeight: FontWeight.w600,
            letterSpacing: 0.7,
            color: colors.mutedForeground,
          ),
        ),
        const SizedBox(height: 6),
        if (_jobs.isEmpty)
          Text(
            'No jobs recorded yet.',
            style: TextStyle(fontSize: 12, color: colors.mutedForeground),
          )
        else
          for (final job in _jobs)
            Container(
              key: Key('studio-job-${job.id}'),
              margin: const EdgeInsets.only(bottom: 6),
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: colors.hairline),
              ),
              child: Row(
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          job.promptText,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 12,
                            fontWeight: FontWeight.w500,
                            color: colors.foregroundStrong,
                          ),
                        ),
                        Text(
                          '${job.workerRole} · ${job.jobKind}'
                          '${job.seed != null ? ' · seed ${job.seed}' : ''}'
                          '${job.costUsd != null ? ' · \$${job.costUsd!.toStringAsFixed(2)}' : ''}',
                          style: TextStyle(
                            fontSize: 10.5,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ],
                    ),
                  ),
                  StatusBadge(label: job.status),
                  if (job.status == 'queued' || job.status == 'running') ...[
                    const SizedBox(width: 6),
                    TextButton(
                      onPressed: widget.client == null
                          ? null
                          : () => unawaited(
                              widget.client!
                                  .cancelJob(widget.project.id, job.id)
                                  .then((_) => _reload()),
                            ),
                      child: const Text('Cancel'),
                    ),
                  ],
                ],
              ),
            ),
      ],
    );
  }
}
