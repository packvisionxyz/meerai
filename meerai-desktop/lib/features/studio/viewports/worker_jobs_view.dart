import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/app_card.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/field.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/settings_group.dart';
import '../../../ui/widgets/shells.dart';
import '../../../ui/widgets/status_badge.dart';

const List<SelectOption<String>> _kJobKindOptions = [
  SelectOption(value: 'generate', label: 'Generate'),
  SelectOption(value: 'render', label: 'Render'),
  SelectOption(value: 'master', label: 'Master'),
  SelectOption(value: 'eval', label: 'Eval'),
  SelectOption(value: 'transcribe', label: 'Transcribe'),
  SelectOption(value: 'convert', label: 'Convert'),
];

const List<SelectOption<String>> _kEffortOptions = [
  SelectOption(value: '', label: 'Default'),
  SelectOption(value: 'low', label: 'Low'),
  SelectOption(value: 'medium', label: 'Medium'),
  SelectOption(value: 'high', label: 'High'),
  SelectOption(value: 'extrahigh', label: 'Extra High'),
  SelectOption(value: 'max', label: 'Max'),
];

const List<SelectOption<String>> _kApprovalOptions = [
  SelectOption(value: 'ask', label: 'Ask before actions'),
  SelectOption(value: 'auto', label: 'Auto-approve'),
  SelectOption(value: 'plan', label: 'Plan only'),
];

const List<SelectOption<String>> _kToolProfileOptions = [
  SelectOption(value: 'full', label: 'Full'),
  SelectOption(value: 'creative', label: 'Creative'),
  SelectOption(value: 'readonly', label: 'Read-only'),
];

class WorkerJobsView extends StatefulWidget {
  const WorkerJobsView({
    super.key,
    required this.client,
    required this.project,
    this.manifest,
    this.initialWorkers,
    this.initialJobs,
    this.onOpenFiles,
    this.onOpenConstitution,
    this.onOpenFolder,
    this.onNavigateTab,
    this.onOpenStudioDefaults,
    this.onOpenProviders,
    this.onOpenMcpVault,
    this.showLaunchpad = true,
  });

  final StudioApiClient? client;
  final StudioProjectInfo project;
  final StudioManifestDoc? manifest;
  final List<StudioWorkerInfo>? initialWorkers;
  final List<StudioJobInfo>? initialJobs;
  final VoidCallback? onOpenFiles;
  final VoidCallback? onOpenConstitution;
  final VoidCallback? onOpenFolder;
  final ValueChanged<String>? onNavigateTab;
  final VoidCallback? onOpenStudioDefaults;
  final VoidCallback? onOpenProviders;
  final VoidCallback? onOpenMcpVault;
  final bool showLaunchpad;

  @override
  State<WorkerJobsView> createState() => _WorkerJobsViewState();
}

class _WorkerJobsViewState extends State<WorkerJobsView> {
  final TextEditingController _quickPromptCtrl = TextEditingController();
  List<StudioWorkerInfo> _workers = const [];
  List<StudioJobInfo> _jobs = const [];
  ProvidersCatalog? _providersCatalog;
  List<StudioMcpPresetInfo> _mcpCatalog = const [];
  String? _quickRole;
  String _quickJobKind = 'generate';
  String? _launchpadStatus;
  bool _launchpadBusy = false;
  bool _quickDispatchBusy = false;
  String? _error;
  Timer? _jobPollTimer;

  @override
  void initState() {
    super.initState();
    _workers = widget.initialWorkers ?? const [];
    _jobs = widget.initialJobs ?? const [];
    _syncDefaultQuickRole();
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
      _stopJobPolling();
      unawaited(_reload());
    }
  }

  @override
  void dispose() {
    _stopJobPolling();
    _quickPromptCtrl.dispose();
    super.dispose();
  }

  void _syncJobPolling() {
    final hasActive = _jobs.any(
      (j) => j.status == 'queued' || j.status == 'running',
    );
    if (hasActive && widget.client != null && widget.initialJobs == null) {
      _jobPollTimer ??= Timer.periodic(
        const Duration(milliseconds: 1200),
        (_) => unawaited(_reloadJobsOnly()),
      );
    } else {
      _stopJobPolling();
    }
  }

  void _stopJobPolling() {
    _jobPollTimer?.cancel();
    _jobPollTimer = null;
  }

  void _syncDefaultQuickRole() {
    if (_workers.isEmpty) {
      _quickRole = null;
      return;
    }
    if (_quickRole != null && _workers.any((w) => w.roleId == _quickRole)) {
      return;
    }
    if (_workers.any((w) => w.roleId == 'director')) {
      _quickRole = 'director';
    } else if (_workers.any((w) => w.roleId == 'dev')) {
      _quickRole = 'dev';
    } else {
      _quickRole = _workers.first.roleId;
    }
  }

  Future<void> _reloadJobsOnly() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final jobs = await client.listJobs(widget.project.id);
      if (!mounted) return;
      setState(() => _jobs = jobs);
      _syncJobPolling();
    } catch (_) {
      _stopJobPolling();
    }
  }

  Future<void> _reload() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final workers = await client.listWorkers(widget.project.id);
      final jobs = await client.listJobs(widget.project.id);
      ProvidersCatalog? catalog = _providersCatalog;
      try {
        catalog = await client.fetchProvidersCatalog();
      } catch (_) {}
      var mcpCatalog = _mcpCatalog;
      try {
        mcpCatalog = await client.fetchMcpCatalog(projectId: widget.project.id);
      } catch (_) {}
      if (!mounted) return;
      setState(() {
        _workers = workers;
        _jobs = jobs;
        _providersCatalog = catalog;
        _mcpCatalog = mcpCatalog;
        _syncDefaultQuickRole();
        _error = null;
      });
      _syncJobPolling();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    }
  }

  Future<void> _runGameCodegen() async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _launchpadBusy = true;
      _error = null;
    });
    try {
      final count = await client.applyGameCodegen(widget.project.id);
      if (!mounted) return;
      setState(() {
        _launchpadStatus =
            'Generated $count idempotent Three.js TypeScript modules.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _launchpadBusy = false);
    }
  }

  Future<void> _runGamePlaytest() async {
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
    setState(() {
      _launchpadBusy = true;
      _error = null;
    });
    try {
      final runId = await client.startPlaytest(
        widget.project.id,
        commandDisplay: 'pnpm dev',
        operatorConfirmed: true,
      );
      if (!mounted) return;
      setState(() {
        _launchpadStatus = 'Playtest started (non-sandboxed): $runId';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _launchpadBusy = false);
    }
  }

  Future<void> _runQuickDispatch() async {
    final client = widget.client;
    final roleId = _quickRole;
    final prompt = _quickPromptCtrl.text.trim();
    if (client == null || roleId == null || prompt.isEmpty) return;
    setState(() {
      _quickDispatchBusy = true;
      _error = null;
    });
    try {
      await client.dispatchWorker(
        widget.project.id,
        roleId,
        jobKind: _quickJobKind,
        promptText: prompt,
      );
      _quickPromptCtrl.clear();
      await _reload();
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _quickDispatchBusy = false);
    }
  }

  Future<void> _openConfigureWorker(StudioWorkerInfo worker) async {
    final client = widget.client;
    if (client == null) return;
    if (_providersCatalog == null) {
      try {
        _providersCatalog = await client.fetchProvidersCatalog();
      } catch (_) {}
    }
    if (_mcpCatalog.isEmpty) {
      try {
        _mcpCatalog = await client.fetchMcpCatalog(projectId: widget.project.id);
      } catch (_) {}
    }
    if (!mounted) return;
    final saved = await showDialog<bool>(
      context: context,
      builder: (_) => _WorkerConfigDialog(
        client: client,
        projectId: widget.project.id,
        worker: worker,
        catalog: _providersCatalog,
        mcpCatalog: _mcpCatalog,
        onOpenProviders: widget.onOpenProviders,
        onOpenMcpVault: widget.onOpenMcpVault,
      ),
    );
    if (saved == true && mounted) {
      await _reload();
    }
  }

  Future<void> _openDispatch(StudioWorkerInfo worker) async {
    final client = widget.client;
    if (client == null) return;
    final submitted = await showDialog<bool>(
      context: context,
      builder: (_) => _WorkerDispatchDialog(
        client: client,
        projectId: widget.project.id,
        worker: worker,
      ),
    );
    if (submitted == true && mounted) {
      await _reload();
    }
  }

  static const List<String> _groupOrder = [
    'shared',
    'dev',
    'design',
    'game',
    'video',
    'audio',
    'motion',
    'extended',
  ];

  String _groupLabel(String group) {
    return switch (group) {
      'shared' => 'Shared',
      'dev' || 'ai_dev' => 'Dev',
      'design' => 'Design',
      'game' => 'Game',
      'video' => 'Video',
      'audio' => 'Audio',
      'motion' => 'Motion',
      'extended' => 'Extended',
      _ => group,
    };
  }

  List<(String, List<StudioWorkerInfo>)> _groupedWorkers() {
    final buckets = <String, List<StudioWorkerInfo>>{};
    for (final worker in _workers) {
      final raw = worker.disciplineGroup.trim().toLowerCase();
      final key = raw == 'ai_dev' ? 'dev' : (raw.isEmpty ? 'shared' : raw);
      buckets.putIfAbsent(key, () => []).add(worker);
    }
    final ordered = <(String, List<StudioWorkerInfo>)>[];
    for (final key in _groupOrder) {
      final items = buckets.remove(key);
      if (items != null && items.isNotEmpty) {
        ordered.add((key, items));
      }
    }
    final extraKeys = buckets.keys.toList()..sort();
    for (final key in extraKeys) {
      ordered.add((key, buckets[key]!));
    }
    return ordered;
  }

  List<(String, String, IconData)> _quickJumpLinks() {
    final kind = widget.project.studioKind;
    final modules = widget.project.modules.toSet();
    if (kind == 'game' || modules.contains('game')) {
      return const [
        ('game_3d', '3D Stage', Icons.view_in_ar_outlined),
        ('game_2d', 'Sprites', Icons.grid_view_outlined),
        ('game_spine', 'Spine', Icons.accessibility_new_outlined),
        ('game_physics', 'Physics', Icons.science_outlined),
        ('game_screens', 'Screens', Icons.screenshot_monitor_outlined),
        ('exports', 'Exports', Icons.outbox_outlined),
      ];
    }
    if (kind == 'video' || modules.contains('video')) {
      return const [
        ('video_timeline', 'Timeline NLE', Icons.movie_edit),
        ('motion_graphics', 'Motion', Icons.animation_outlined),
        ('audio_daw', 'DAW & Mix', Icons.graphic_eq_outlined),
      ];
    }
    if (kind == 'audio' || modules.contains('audio')) {
      return const [
        ('audio_daw', 'DAW & Mix', Icons.graphic_eq_outlined),
        ('audio_sfx', 'SFX Bank', Icons.volume_up_outlined),
      ];
    }
    if (kind == 'design' || modules.contains('design')) {
      return const [
        ('design_canvas', 'Design Canvas', Icons.design_services_outlined),
        ('design_tokens', 'Design Tokens', Icons.palette_outlined),
      ];
    }
    return const [
      ('ai_prompt_arena', 'Prompt Arena', Icons.compare_outlined),
      ('ai_eval_matrix', 'Eval Matrix', Icons.grid_on_outlined),
      ('ai_agent_flows', 'Agent Flows', Icons.account_tree_outlined),
      ('ai_mcp_lab', 'MCP Lab', Icons.extension_outlined),
    ];
  }

  String _projectModelSummary() {
    final m = widget.manifest;
    if (m?.defaultModel != null && m!.defaultModel!.isNotEmpty) {
      final prov = m.defaultProvider != null && m.defaultProvider!.isNotEmpty
          ? '${m.defaultProvider} / '
          : '';
      return 'Project default: $prov${m.defaultModel}';
    }
    final cat = _providersCatalog;
    if (cat?.defaultModel != null && cat!.defaultModel!.isNotEmpty) {
      final prov =
          cat.defaultProvider != null && cat.defaultProvider!.isNotEmpty
          ? '${cat.defaultProvider} / '
          : '';
      return 'Studio default: $prov${cat.defaultModel}';
    }
    return 'Model: Studio default';
  }

  String _workerModelLabel(StudioWorkerInfo worker) {
    if (worker.provider != null || worker.model != null) {
      final provider = worker.provider ?? 'default';
      final model = worker.model ?? 'default';
      final effort = worker.effort != null && worker.effort!.isNotEmpty
          ? ' · ${worker.effort}'
          : '';
      return '$provider / $model$effort';
    }
    final m = widget.manifest;
    if (m?.defaultModel != null && m!.defaultModel!.isNotEmpty) {
      final prov = m.defaultProvider != null && m.defaultProvider!.isNotEmpty
          ? '${m.defaultProvider} / '
          : '';
      return 'Inherits: $prov${m.defaultModel}';
    }
    return 'Model: Studio default';
  }

  String? _assistantOutputFromParams(String paramsJson) {
    try {
      final decoded = jsonDecode(paramsJson);
      if (decoded is Map) {
        final out = decoded['assistantOutput']?.toString().trim();
        if (out != null && out.isNotEmpty) return out;
      }
    } catch (_) {}
    return null;
  }

  Widget _buildLaunchpad(BuildContext context) {
    final colors = AppColors.of(context);
    final isGame =
        widget.project.studioKind == 'game' ||
        widget.project.modules.contains('game');
    final (title, subtitle) = switch (widget.project.studioKind) {
      'game' => (
        'Game Studio Launchpad',
        'Start in Studio Chat, generate Three.js WebGPU bindings, launch a playtest, or jump into 3D, sprites, rigs, and physics.',
      ),
      'video' => (
        'Video & Motion Launchpad',
        'Start in Studio Chat, edit timelines, sync audio, animate motion graphics, and export OTIO/MP4.',
      ),
      'audio' => (
        'Audio & Podcast Launchpad',
        'Start in Studio Chat, mix multitrack stems, generate Foley/SFX, and bounce -14 LUFS masters.',
      ),
      'design' => (
        'Design & Tokens Launchpad',
        'Start in Studio Chat, build GPU artboards, audit WCAG contrast, manage DTCG tokens, and export UI code.',
      ),
      'dev' => (
        'Dev Studio Launchpad',
        'Coordinate fullstack engineering, Prompt Arena comparisons, eval suites, and MCP tools.',
      ),
      _ => (
        'Studio Launchpad',
        'Orchestrate specialist workers, manage project files, and configure Studio models.',
      ),
    };
    final jumpLinks = _quickJumpLinks();

    return AppCard(
      key: const Key('studio-launchpad'),
      title: title,
      subtitle: subtitle,
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(bottom: 10),
            child: StatusBadge(label: _projectModelSummary()),
          ),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              if (widget.onNavigateTab != null)
                FilledButton.icon(
                  key: const Key('studio-launchpad-chat-btn'),
                  onPressed: () => widget.onNavigateTab!('chat'),
                  icon: const Icon(Icons.chat_bubble_outline, size: 15),
                  label: const Text('Open Studio Chat'),
                ),
              if (isGame) ...[
                OutlinedButton.icon(
                  key: const Key('studio-launchpad-codegen-btn'),
                  onPressed: widget.client == null || _launchpadBusy
                      ? null
                      : () => unawaited(_runGameCodegen()),
                  icon: const Icon(Icons.code_outlined, size: 15),
                  label: const Text('Generate Three.js Bindings'),
                ),
                OutlinedButton.icon(
                  key: const Key('studio-launchpad-playtest-btn'),
                  onPressed: widget.client == null || _launchpadBusy
                      ? null
                      : () => unawaited(_runGamePlaytest()),
                  icon: const Icon(Icons.play_arrow_outlined, size: 16),
                  label: const Text('Run Playtest'),
                ),
              ],
              if (widget.onOpenFiles != null)
                OutlinedButton.icon(
                  onPressed: widget.onOpenFiles,
                  icon: const Icon(Icons.folder_outlined, size: 14),
                  label: const Text('Browse Files'),
                ),
              if (widget.onOpenConstitution != null)
                OutlinedButton.icon(
                  onPressed: widget.onOpenConstitution,
                  icon: const Icon(Icons.description_outlined, size: 14),
                  label: const Text('Constitution'),
                ),
              if (widget.onOpenStudioDefaults != null)
                OutlinedButton.icon(
                  key: const Key('studio-launchpad-defaults-btn'),
                  onPressed: widget.onOpenStudioDefaults,
                  icon: const Icon(Icons.tune_outlined, size: 14),
                  label: const Text('Default Model'),
                ),
              if (widget.onOpenProviders != null)
                OutlinedButton.icon(
                  key: const Key('studio-launchpad-providers-btn'),
                  onPressed: widget.onOpenProviders,
                  icon: const Icon(Icons.key_outlined, size: 14),
                  label: const Text('Studio Providers'),
                ),
              if (widget.onOpenMcpVault != null)
                OutlinedButton.icon(
                  key: const Key('studio-launchpad-mcp-btn'),
                  onPressed: widget.onOpenMcpVault,
                  icon: const Icon(Icons.extension_outlined, size: 14),
                  label: const Text('MCP Vault'),
                ),
              if (widget.onOpenFolder != null)
                OutlinedButton.icon(
                  onPressed: widget.onOpenFolder,
                  icon: const Icon(Icons.open_in_new, size: 14),
                  label: const Text('Open Folder'),
                ),
            ],
          ),
          if (widget.onNavigateTab != null && jumpLinks.isNotEmpty) ...[
            const SizedBox(height: 10),
            Wrap(
              spacing: 6,
              runSpacing: 6,
              children: [
                for (final (tabId, label, icon) in jumpLinks)
                  ActionChip(
                    avatar: Icon(icon, size: 14, color: colors.mutedForeground),
                    label: Text(label, style: const TextStyle(fontSize: 11.5)),
                    onPressed: () => widget.onNavigateTab!(tabId),
                  ),
              ],
            ),
          ],
          if (_launchpadStatus != null) ...[
            const SizedBox(height: 8),
            Text(
              _launchpadStatus!,
              style: TextStyle(fontSize: 11.5, color: colors.foregroundStrong),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildQuickOrchestrate(BuildContext context) {
    final roleOptions = _workers
        .map((w) => SelectOption(value: w.roleId, label: w.label))
        .toList(growable: false);

    return AppCard(
      title: 'Quick Orchestrate',
      subtitle: 'Run a background task on any specialist worker using its LLM and tools.',
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 14),
      child: Wrap(
        spacing: 8,
        runSpacing: 8,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          SizedBox(
            width: 170,
            child: Select<String>(
              dropdownKey: const Key('studio-quick-dispatch-worker'),
              dense: true,
              value: _quickRole,
              options: roleOptions,
              onChanged: (next) {
                if (next != null) setState(() => _quickRole = next);
              },
            ),
          ),
          SizedBox(
            width: 120,
            child: Select<String>(
              dropdownKey: const Key('studio-quick-dispatch-kind'),
              dense: true,
              value: _quickJobKind,
              options: _kJobKindOptions,
              onChanged: (next) {
                if (next != null) setState(() => _quickJobKind = next);
              },
            ),
          ),
          SizedBox(
            width: 280,
            child: TextField(
              key: const Key('studio-quick-dispatch-prompt'),
              controller: _quickPromptCtrl,
              decoration: const InputDecoration(
                hintText: 'Describe the task to run…',
                isDense: true,
              ),
              onSubmitted: (_) => unawaited(_runQuickDispatch()),
            ),
          ),
          FilledButton(
            key: const Key('studio-quick-dispatch-btn'),
            onPressed: widget.client == null || _quickDispatchBusy
                ? null
                : () => unawaited(_runQuickDispatch()),
            child: Text(_quickDispatchBusy ? 'Running…' : 'Run'),
          ),
        ],
      ),
    );
  }

  Widget _buildWorkerRow(BuildContext context, StudioWorkerInfo worker) {
    final colors = AppColors.of(context);
    final configBtn = OutlinedButton(
      key: Key('studio-worker-config-${worker.roleId}'),
      style: AppButtonStyles.compactOutlined(context),
      onPressed: widget.client == null
          ? null
          : () => unawaited(_openConfigureWorker(worker)),
      child: const Text('Configure'),
    );
    final dispatchBtn = OutlinedButton(
      key: Key('studio-worker-dispatch-${worker.roleId}'),
      style: AppButtonStyles.compactOutlined(context),
      onPressed: widget.client == null
          ? null
          : () => unawaited(_openDispatch(worker)),
      child: const Text('Dispatch'),
    );

    return Container(
      key: Key('studio-worker-${worker.roleId}'),
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
      child: LayoutBuilder(
        builder: (context, constraints) {
          final infoColumn = Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Wrap(
                spacing: 6,
                runSpacing: 4,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(
                    worker.label,
                    style: TextStyle(
                      fontSize: 13,
                      fontWeight: FontWeight.w600,
                      color: colors.foregroundStrong,
                    ),
                  ),
                  StatusBadge(label: worker.toolProfile),
                  StatusBadge(label: worker.approvalMode),
                ],
              ),
              if (worker.summary.isNotEmpty) ...[
                const SizedBox(height: 4),
                Text(
                  worker.summary,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11.5,
                    color: colors.mutedForeground,
                  ),
                ),
              ],
              const SizedBox(height: 6),
              Wrap(
                spacing: 12,
                runSpacing: 2,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  Text(
                    _workerModelLabel(worker),
                    style: TextStyle(
                      fontSize: 11,
                      fontWeight: FontWeight.w500,
                      color: colors.foreground,
                    ),
                  ),
                  Text(
                    'Spend: \$${worker.spentUsd.toStringAsFixed(2)}'
                    '${worker.maxCostUsd != null ? ' / \$${worker.maxCostUsd!.toStringAsFixed(2)}' : ''}',
                    style: TextStyle(
                      fontSize: 11,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
              if (worker.mcpServers.isNotEmpty) ...[
                const SizedBox(height: 6),
                Wrap(
                  spacing: 4,
                  runSpacing: 4,
                  children: [
                    for (final mcp in worker.mcpServers)
                      Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 5,
                          vertical: 1.5,
                        ),
                        decoration: BoxDecoration(
                          color: colors.muted,
                          borderRadius: BorderRadius.circular(4),
                          border: Border.all(color: colors.hairline),
                        ),
                        child: Text(
                          mcp,
                          style: TextStyle(
                            fontSize: 10,
                            color: colors.foreground,
                          ),
                        ),
                      ),
                  ],
                ),
              ],
            ],
          );

          if (constraints.maxWidth >= 480) {
            return Row(
              crossAxisAlignment: CrossAxisAlignment.center,
              children: [
                Expanded(child: infoColumn),
                const SizedBox(width: 12),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [configBtn, const SizedBox(width: 6), dispatchBtn],
                ),
              ],
            );
          }

          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              infoColumn,
              const SizedBox(height: 10),
              Align(
                alignment: Alignment.centerRight,
                child: Wrap(
                  alignment: WrapAlignment.end,
                  spacing: 6,
                  runSpacing: 6,
                  children: [configBtn, dispatchBtn],
                ),
              ),
            ],
          );
        },
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final grouped = _groupedWorkers();
    return ListView(
      children: [
        if (_error != null) ...[
          Text(
            _error!,
            style: TextStyle(fontSize: 11.5, color: colors.destructive),
          ),
          const SizedBox(height: 8),
        ],
        if (widget.showLaunchpad) _buildLaunchpad(context),
        if (_workers.isNotEmpty) ...[
          if (widget.showLaunchpad) const SizedBox(height: 12),
          _buildQuickOrchestrate(context),
        ],
        const SizedBox(height: 16),
        Row(
          children: [
            Expanded(
              child: Text(
                'Specialist Workers',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 14,
                  fontWeight: FontWeight.w600,
                  color: colors.foregroundStrong,
                ),
              ),
            ),
            TextButton.icon(
              onPressed: widget.client == null ? null : () => unawaited(_reload()),
              icon: const Icon(Icons.refresh, size: 13),
              label: const Text('Refresh'),
            ),
          ],
        ),
        const SizedBox(height: 6),
        for (final (groupKey, workers) in grouped) ...[
          SettingsGroup(
            title: _groupLabel(groupKey),
            children: [
              for (final worker in workers) _buildWorkerRow(context, worker),
            ],
          ),
          const SizedBox(height: 12),
        ],
        const SizedBox(height: 4),
        SettingsGroup(
          title: 'Generation & Render Jobs',
          children: [
            if (_jobs.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 14,
                  vertical: 12,
                ),
                child: Text(
                  'No jobs recorded yet.',
                  style: TextStyle(fontSize: 12, color: colors.mutedForeground),
                ),
              )
            else
              for (final job in _jobs)
                Builder(
                  builder: (context) {
                    final output = _assistantOutputFromParams(job.paramsJson);
                    return Container(
                      key: Key('studio-job-${job.id}'),
                      padding: const EdgeInsets.symmetric(
                        horizontal: 14,
                        vertical: 10,
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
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
                              StatusBadge(
                                label: job.status,
                                tone: job.status == 'failed'
                                    ? AppTone.destructive
                                    : job.status == 'completed'
                                    ? AppTone.success
                                    : job.status == 'running'
                                    ? AppTone.info
                                    : AppTone.neutral,
                                pulse: job.status == 'running',
                              ),
                              if (job.status == 'queued' ||
                                  job.status == 'running') ...[
                                const SizedBox(width: 6),
                                TextButton(
                                  onPressed: widget.client == null
                                      ? null
                                      : () => unawaited(
                                          widget.client!
                                              .cancelJob(
                                                widget.project.id,
                                                job.id,
                                              )
                                              .then((_) => _reload()),
                                        ),
                                  child: const Text('Cancel'),
                                ),
                              ],
                            ],
                          ),
                          if (job.errorMessage != null &&
                              job.errorMessage!.isNotEmpty) ...[
                            const SizedBox(height: 6),
                            Text(
                              job.errorMessage!,
                              style: TextStyle(
                                fontSize: 11,
                                color: colors.destructive,
                              ),
                            ),
                          ],
                          if (output != null) ...[
                            const SizedBox(height: 6),
                            SelectableText(
                              output,
                              style: TextStyle(
                                fontSize: 11.5,
                                color: colors.foreground,
                              ),
                            ),
                          ],
                        ],
                      ),
                    );
                  },
                ),
          ],
        ),
      ],
    );
  }
}

class _WorkerConfigDialog extends StatefulWidget {
  const _WorkerConfigDialog({
    required this.client,
    required this.projectId,
    required this.worker,
    this.catalog,
    this.mcpCatalog = const [],
    this.onOpenProviders,
    this.onOpenMcpVault,
  });

  final StudioApiClient client;
  final String projectId;
  final StudioWorkerInfo worker;
  final ProvidersCatalog? catalog;
  final List<StudioMcpPresetInfo> mcpCatalog;
  final VoidCallback? onOpenProviders;
  final VoidCallback? onOpenMcpVault;

  @override
  State<_WorkerConfigDialog> createState() => _WorkerConfigDialogState();
}

class _WorkerConfigDialogState extends State<_WorkerConfigDialog> {
  late String _provider;
  late String _model;
  late String _effort;
  late String _approvalMode;
  late String _toolProfile;
  late final Set<String> _selectedMcps;
  late final TextEditingController _customModelCtrl;
  late final TextEditingController _customMcpCtrl;
  late final TextEditingController _maxCostCtrl;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _provider = widget.worker.provider ?? '';
    _effort = widget.worker.effort ?? '';
    _approvalMode = _normalizeApproval(widget.worker.approvalMode);
    _toolProfile = _normalizeToolProfile(widget.worker.toolProfile);
    _selectedMcps = widget.worker.mcpServers.toSet();
    _maxCostCtrl = TextEditingController(
      text: widget.worker.maxCostUsd != null
          ? widget.worker.maxCostUsd!.toStringAsFixed(2)
          : '',
    );
    final knownIds = widget.mcpCatalog.map((m) => m.id).toSet();
    final extraMcps = widget.worker.mcpServers
        .where((id) => !knownIds.contains(id))
        .toList(growable: false);
    _customMcpCtrl = TextEditingController(
      text: widget.mcpCatalog.isEmpty
          ? widget.worker.mcpServers.join(', ')
          : extraMcps.join(', '),
    );
    final existingModel = widget.worker.model ?? '';
    final matchingIds = _modelsFor(_provider).map((m) => m.id).toSet();
    if (existingModel.isEmpty || matchingIds.contains(existingModel)) {
      _model = existingModel;
      _customModelCtrl = TextEditingController();
    } else {
      _model = '';
      _customModelCtrl = TextEditingController(text: existingModel);
    }
  }

  String _normalizeApproval(String raw) {
    return switch (raw) {
      'plan' || 'ask' || 'auto' => raw,
      _ => 'ask',
    };
  }

  String _normalizeToolProfile(String raw) {
    return switch (raw) {
      'readonly' || 'creative' || 'full' => raw,
      _ => 'creative',
    };
  }

  @override
  void dispose() {
    _customModelCtrl.dispose();
    _customMcpCtrl.dispose();
    _maxCostCtrl.dispose();
    super.dispose();
  }

  List<ModelItem> _modelsFor(String providerId) {
    final all = widget.catalog?.models ?? const <ModelItem>[];
    if (providerId.isEmpty) return all;
    return all.where((m) => m.provider == providerId).toList(growable: false);
  }

  Future<void> _save() async {
    final customModel = _customModelCtrl.text.trim();
    final effectiveModel = customModel.isNotEmpty
        ? customModel
        : (_model.isEmpty ? null : _model);
    final costRaw = _maxCostCtrl.text.trim();
    double? maxCostUsd;
    if (costRaw.isNotEmpty) {
      maxCostUsd = double.tryParse(costRaw);
      if (maxCostUsd == null || maxCostUsd < 0) {
        setState(() => _error = 'Enter a valid non-negative USD spend cap.');
        return;
      }
    }
    final customMcps = _customMcpCtrl.text
        .split(',')
        .map((s) => s.trim())
        .where((s) => s.isNotEmpty);
    final mergedMcps = <String>{
      ..._selectedMcps.where(
        (id) =>
            widget.mcpCatalog.isEmpty ||
            widget.mcpCatalog.any((m) => m.id == id),
      ),
      ...customMcps,
    }.toList(growable: false);
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.client.updateWorker(
        widget.projectId,
        widget.worker.roleId,
        provider: _provider.isEmpty ? null : _provider,
        model: effectiveModel,
        effort: _effort.isEmpty ? null : _effort,
        mcpServers: mergedMcps,
        toolProfile: _toolProfile,
        approvalMode: _approvalMode,
        maxCostUsd: maxCostUsd,
      );
      if (!mounted) return;
      Navigator.of(context).pop(true);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _saving = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final providers = widget.catalog?.providers ?? const <ProviderSummary>[];
    final models = _modelsFor(_provider);
    final providerOptions = <SelectOption<String>>[
      const SelectOption(value: '', label: 'Project / Studio default'),
      for (final p in providers)
        SelectOption(value: p.id, label: p.displayName),
      if (_provider.isNotEmpty && !providers.any((p) => p.id == _provider))
        SelectOption(value: _provider, label: _provider),
    ];
    final modelOptions = <SelectOption<String>>[
      const SelectOption(value: '', label: 'Provider default'),
      for (final m in models) SelectOption(value: m.id, label: m.displayName),
    ];

    return DialogShell(
      title: 'Configure ${widget.worker.label}',
      subtitle: widget.worker.summary.isNotEmpty
          ? widget.worker.summary
          : 'Role ID: ${widget.worker.roleId}',
      icon: Icons.tune_outlined,
      maxWidth: 580,
      maxHeight: 650,
      footer: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 8,
        runSpacing: 8,
        children: [
          Wrap(
            spacing: 4,
            children: [
              if (widget.onOpenProviders != null)
                TextButton.icon(
                  onPressed: () {
                    Navigator.of(context).pop(false);
                    widget.onOpenProviders!();
                  },
                  icon: const Icon(Icons.key_outlined, size: 14),
                  label: const Text('Providers'),
                ),
              if (widget.onOpenMcpVault != null)
                TextButton.icon(
                  onPressed: () {
                    Navigator.of(context).pop(false);
                    widget.onOpenMcpVault!();
                  },
                  icon: const Icon(Icons.extension_outlined, size: 14),
                  label: const Text('MCP Vault'),
                ),
            ],
          ),
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              OutlinedButton(
                onPressed: _saving
                    ? null
                    : () => Navigator.of(context).pop(false),
                child: const Text('Cancel'),
              ),
              const SizedBox(width: 8),
              FilledButton(
                key: const Key('studio-worker-config-save'),
                onPressed: _saving ? null : () => unawaited(_save()),
                child: Text(_saving ? 'Saving…' : 'Save'),
              ),
            ],
          ),
        ],
      ),
      child: ListView(
        padding: AppInsets.dialogContent,
        children: [
          Field(
            label: 'Provider',
            child: Select<String>(
              dropdownKey: const Key('studio-worker-config-provider'),
              value: _provider,
              options: providerOptions,
              onChanged: (next) {
                setState(() {
                  _provider = next ?? '';
                  _model = '';
                });
              },
            ),
          ),
          const SizedBox(height: 12),
          Field(
            label: 'Model',
            child: Select<String>(
              dropdownKey: const Key('studio-worker-config-model'),
              value: _model,
              options: modelOptions,
              onChanged: (next) => setState(() => _model = next ?? ''),
            ),
          ),
          const SizedBox(height: 8),
          Field(
            label: 'Custom model ID (optional override)',
            child: TextField(
              key: const Key('studio-worker-config-custom-model'),
              controller: _customModelCtrl,
              decoration: const InputDecoration(
                hintText: 'Leave blank to use selected model',
                isDense: true,
              ),
            ),
          ),
          const SizedBox(height: 12),
          Row(
            children: [
              Expanded(
                child: Field(
                  label: 'Effort',
                  child: Select<String>(
                    dropdownKey: const Key('studio-worker-config-effort'),
                    value: _effort,
                    options: _kEffortOptions,
                    onChanged: (next) => setState(() => _effort = next ?? ''),
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Field(
                  label: 'Tool profile',
                  child: Select<String>(
                    dropdownKey: const Key('studio-worker-config-tool-profile'),
                    value: _toolProfile,
                    options: _kToolProfileOptions,
                    onChanged: (next) {
                      if (next != null) setState(() => _toolProfile = next);
                    },
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 12),
          Row(
            children: [
              Expanded(
                child: Field(
                  label: 'Approval mode',
                  child: Select<String>(
                    dropdownKey: const Key('studio-worker-config-approval'),
                    value: _approvalMode,
                    options: _kApprovalOptions,
                    onChanged: (next) {
                      if (next != null) setState(() => _approvalMode = next);
                    },
                  ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Field(
                  label: 'Max spend cap (USD)',
                  child: TextField(
                    key: const Key('studio-worker-config-max-cost'),
                    controller: _maxCostCtrl,
                    decoration: const InputDecoration(
                      hintText: 'e.g. 5.00',
                      isDense: true,
                    ),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 12),
          if (widget.mcpCatalog.isNotEmpty) ...[
            Field(
              label: 'MCP tools (from Studio MCP Vault)',
              child: Wrap(
                spacing: 6,
                runSpacing: 6,
                children: [
                  for (final preset in widget.mcpCatalog)
                    FilterChip(
                      key: Key('studio-worker-mcp-${preset.id}'),
                      avatar: Icon(
                        Icons.circle,
                        size: 8,
                        color: preset.configured
                            ? colors.success
                            : colors.mutedForeground,
                      ),
                      label: Text(
                        preset.name,
                        style: const TextStyle(fontSize: 11.5),
                      ),
                      selected: _selectedMcps.contains(preset.id),
                      onSelected: (selected) {
                        setState(() {
                          if (selected) {
                            _selectedMcps.add(preset.id);
                          } else {
                            _selectedMcps.remove(preset.id);
                          }
                        });
                      },
                    ),
                ],
              ),
            ),
            const SizedBox(height: 8),
          ],
          Field(
            label: widget.mcpCatalog.isEmpty
                ? 'MCP servers (comma-separated)'
                : 'Additional MCP servers (optional, comma-separated)',
            child: TextField(
              key: const Key('studio-worker-config-mcps'),
              controller: _customMcpCtrl,
              decoration: const InputDecoration(
                hintText: 'e.g. context7, playwright',
                isDense: true,
              ),
            ),
          ),
          if (_error != null) ...[
            const SizedBox(height: 10),
            Text(
              _error!,
              style: TextStyle(fontSize: 12, color: colors.destructive),
            ),
          ],
        ],
      ),
    );
  }
}

class _WorkerDispatchDialog extends StatefulWidget {
  const _WorkerDispatchDialog({
    required this.client,
    required this.projectId,
    required this.worker,
  });

  final StudioApiClient client;
  final String projectId;
  final StudioWorkerInfo worker;

  @override
  State<_WorkerDispatchDialog> createState() => _WorkerDispatchDialogState();
}

class _WorkerDispatchDialogState extends State<_WorkerDispatchDialog> {
  final TextEditingController _promptCtrl = TextEditingController();
  final TextEditingController _seedCtrl = TextEditingController();
  late final TextEditingController _mcpCtrl;
  String _jobKind = 'generate';
  bool _approved = false;
  bool _submitting = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _mcpCtrl = TextEditingController();
  }

  @override
  void dispose() {
    _promptCtrl.dispose();
    _seedCtrl.dispose();
    _mcpCtrl.dispose();
    super.dispose();
  }

  Future<void> _dispatch() async {
    final prompt = _promptCtrl.text.trim();
    if (prompt.isEmpty) {
      setState(() => _error = 'Prompt is required.');
      return;
    }
    setState(() {
      _submitting = true;
      _error = null;
    });
    try {
      final mcp = _mcpCtrl.text.trim();
      final seed = _seedCtrl.text.trim();
      await widget.client.dispatchWorker(
        widget.projectId,
        widget.worker.roleId,
        jobKind: _jobKind,
        promptText: prompt,
        mcpServer: mcp.isEmpty ? null : mcp,
        seed: seed.isEmpty ? null : seed,
        approvedByOperator: _approved,
      );
      if (!mounted) return;
      Navigator.of(context).pop(true);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _submitting = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return DialogShell(
      title: 'Dispatch ${widget.worker.label}',
      subtitle: 'Role ID: ${widget.worker.roleId}',
      icon: Icons.play_arrow_outlined,
      maxWidth: 460,
      maxHeight: 500,
      footer: Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
          OutlinedButton(
            onPressed: _submitting
                ? null
                : () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          const SizedBox(width: 8),
          FilledButton(
            onPressed: _submitting ? null : () => unawaited(_dispatch()),
            child: Text(_submitting ? 'Dispatching…' : 'Dispatch'),
          ),
        ],
      ),
      child: ListView(
        padding: AppInsets.dialogContent,
        children: [
          Field(
            label: 'Job kind',
            child: Select<String>(
              value: _jobKind,
              options: _kJobKindOptions,
              onChanged: (next) {
                if (next != null) setState(() => _jobKind = next);
              },
            ),
          ),
          const SizedBox(height: 10),
          Field(
            label: 'Prompt',
            child: TextField(
              controller: _promptCtrl,
              maxLines: 3,
              decoration: const InputDecoration(
                hintText: 'Describe the task for this worker…',
              ),
            ),
          ),
          const SizedBox(height: 10),
          Field(
            label: 'External MCP server (optional)',
            child: TextField(
              controller: _mcpCtrl,
              decoration: const InputDecoration(
                isDense: true,
                hintText: 'Leave empty for built-in LLM, Three.js & shell tools',
              ),
            ),
          ),
          const SizedBox(height: 10),
          Field(
            label: 'Seed (optional)',
            child: TextField(
              controller: _seedCtrl,
              decoration: const InputDecoration(isDense: true),
            ),
          ),
          const SizedBox(height: 8),
          CheckboxListTile(
            value: _approved,
            onChanged: (v) => setState(() => _approved = v ?? false),
            contentPadding: EdgeInsets.zero,
            title: const Text(
              'Approve Editor MCP execution',
              style: TextStyle(fontSize: 12),
            ),
          ),
          if (_error != null) ...[
            const SizedBox(height: 8),
            Text(
              _error!,
              style: TextStyle(fontSize: 12, color: colors.destructive),
            ),
          ],
        ],
      ),
    );
  }
}
