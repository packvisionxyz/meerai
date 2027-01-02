import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../api/studio_api_client.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/local_servers_panel.dart';
import '../../../ui/shared/provider_model_controls.dart';
import '../../../ui/widgets/app_banner.dart';
import '../../../ui/widgets/app_card.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/field.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/settings_group.dart';
import '../../../ui/widgets/shells.dart';
import '../../../ui/widgets/status_badge.dart';
import '../drawer/studio_runs_tab.dart';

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
  SelectOption(value: 'coordinator', label: 'Coordinator (non-coding)'),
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
    this.onStartDirectorChat,
    this.onOpenStudioDefaults,
    this.onOpenProviders,
    this.onOpenMcpVault,
    this.showLaunchpad = true,
    this.showJobs = true,
    this.runsRevision = 0,
    this.workersRevision = 0,
    this.mcpRevision = 0,
    this.providersRevision = 0,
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
  final ValueChanged<String>? onStartDirectorChat;
  final VoidCallback? onOpenStudioDefaults;
  final VoidCallback? onOpenProviders;
  final VoidCallback? onOpenMcpVault;
  final bool showLaunchpad;
  final bool showJobs;
  final int runsRevision;
  final int workersRevision;
  final int mcpRevision;
  final int providersRevision;

  @override
  State<WorkerJobsView> createState() => _WorkerJobsViewState();
}

class _WorkerJobsViewState extends State<WorkerJobsView> {
  final TextEditingController _quickPromptCtrl = TextEditingController();
  List<StudioWorkerInfo> _workers = const [];
  List<StudioJobInfo> _jobs = const [];
  List<StudioChangeRequestInfo> _changeRequests = const [];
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
    } else if (widget.client != null &&
        (oldWidget.workersRevision != widget.workersRevision ||
            oldWidget.mcpRevision != widget.mcpRevision ||
            oldWidget.providersRevision != widget.providersRevision ||
            !identical(oldWidget.client, widget.client))) {
      unawaited(_reload());
    } else if (widget.showJobs &&
        widget.client != null &&
        widget.initialJobs == null &&
        oldWidget.runsRevision != widget.runsRevision) {
      unawaited(_reloadJobsOnly());
    }
  }

  @override
  void dispose() {
    _stopJobPolling();
    _quickPromptCtrl.dispose();
    super.dispose();
  }

  void _syncJobPolling() {
    if (!widget.showJobs) {
      _stopJobPolling();
      return;
    }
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

  int _reloadSeq = 0;
  int _jobsPollSeq = 0;
  bool _jobsPollInFlight = false;

  Future<void> _reloadJobsOnly() async {
    final client = widget.client;
    if (client == null || !widget.showJobs || _jobsPollInFlight) return;
    final reqProjectId = widget.project.id;
    final seq = ++_jobsPollSeq;
    _jobsPollInFlight = true;
    try {
      final jobs = await client.listJobs(reqProjectId);
      if (!mounted ||
          seq != _jobsPollSeq ||
          widget.project.id != reqProjectId) {
        return;
      }
      setState(() => _jobs = jobs);
      _syncJobPolling();
    } catch (_) {
      _syncJobPolling();
    } finally {
      _jobsPollInFlight = false;
    }
  }

  Future<void> _reload() async {
    final client = widget.client;
    if (client == null) return;
    final reqProjectId = widget.project.id;
    final seq = ++_reloadSeq;

    Future<T?> safe<T>(Future<T> Function() fn) async {
      try {
        return await fn();
      } catch (_) {
        return null;
      }
    }

    try {
      final workersFuture = client.listWorkers(reqProjectId);
      final jobsFuture = widget.showJobs
          ? safe(() => client.listJobs(reqProjectId))
          : Future<List<StudioJobInfo>?>.value(null);
      final crsFuture = widget.showJobs
          ? safe(() => client.listChangeRequests(reqProjectId))
          : Future<List<StudioChangeRequestInfo>?>.value(null);
      final catalogFuture = safe(client.fetchProvidersCatalog);
      final mcpFuture = safe(
        () => client.fetchMcpCatalog(projectId: reqProjectId),
      );
      final results = await Future.wait<Object?>([
        workersFuture,
        jobsFuture,
        crsFuture,
        catalogFuture,
        mcpFuture,
      ]);
      if (!mounted || seq != _reloadSeq || widget.project.id != reqProjectId) {
        return;
      }
      final workers = results[0] as List<StudioWorkerInfo>;
      final jobs = results[1] as List<StudioJobInfo>?;
      final changeRequests = results[2] as List<StudioChangeRequestInfo>?;
      final catalog = results[3] as ProvidersCatalog?;
      final mcpCatalog = results[4] as List<StudioMcpPresetInfo>?;
      setState(() {
        _workers = workers;
        if (widget.showJobs) {
          if (jobs != null) _jobs = jobs;
          if (changeRequests != null) _changeRequests = changeRequests;
        }
        if (catalog != null) _providersCatalog = catalog;
        if (mcpCatalog != null) _mcpCatalog = mcpCatalog;
        _syncDefaultQuickRole();
        _error = null;
      });
      _syncJobPolling();
    } catch (err) {
      if (!mounted || seq != _reloadSeq || widget.project.id != reqProjectId) {
        return;
      }
      setState(() => _error = err.toString());
    }
  }

  String get _effectiveRuntime =>
      (widget.project.targetRuntime ?? widget.manifest?.targetRuntime ?? '')
          .trim();

  bool get _usesThreeJsBindings =>
      _effectiveRuntime.isEmpty || _effectiveRuntime == 'ts_webgpu';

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
        _launchpadStatus = _usesThreeJsBindings
            ? 'Generated $count idempotent Three.js TypeScript modules.'
            : 'Generated $count runtime adapter manifest(s).';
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
      message: 'External preview/playtest runs as a supervised host process inheriting your OS user policy. It is NOT a sandbox.',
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
        _mcpCatalog = await client.fetchMcpCatalog(
          projectId: widget.project.id,
        );
      } catch (_) {}
    }
    if (!mounted) return;
    final saved = await showDialog<bool>(
      context: context,
      builder: (_) => _WorkerConfigDialog(
        client: client,
        projectId: widget.project.id,
        worker: worker,
        manifest: widget.manifest,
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
      'dev' => 'Dev',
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
      final key = raw.isEmpty ? 'shared' : raw;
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

  bool _isAcpWorker(StudioWorkerInfo worker) {
    final preset = worker.acpPreset;
    return preset != null && preset.trim().isNotEmpty;
  }

  bool _canUseAcp(StudioWorkerInfo worker) {
    return worker.roleId != 'director' &&
        worker.roleId != 'critic-qa' &&
        worker.roleId != 'code-reviewer';
  }

  String _groupBackendSummary(List<StudioWorkerInfo> workers) {
    final acpCount = workers.where(_isAcpWorker).length;
    final nativeCount = workers.length - acpCount;
    if (acpCount == 0) return '$nativeCount MeerAI Native';
    if (nativeCount == 0) return '$acpCount ACP';
    return '$acpCount ACP · $nativeCount MeerAI Native';
  }

  Future<void> _openGroupBackendDialog(
    String groupKey,
    List<StudioWorkerInfo> workers,
  ) async {
    final client = widget.client;
    if (client == null) return;
    final saved = await showDialog<bool>(
      context: context,
      builder: (_) => _WorkerGroupBackendDialog(
        client: client,
        projectId: widget.project.id,
        groupLabel: _groupLabel(groupKey),
        workers: workers,
        canUseAcp: _canUseAcp,
        isAcpWorker: _isAcpWorker,
      ),
    );
    if (saved == true && mounted) {
      await _reload();
    }
  }

  String _workerModelLabel(StudioWorkerInfo worker) {
    if (_isAcpWorker(worker)) {
      return 'External ACP (${worker.acpPreset!.trim()})';
    }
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

  Widget _buildLaunchpad(BuildContext context) {
    final colors = AppColors.of(context);
    final isGame =
        widget.project.studioKind == 'game' ||
        widget.project.modules.contains('game');
    final gameSubtitle = switch (_effectiveRuntime) {
      'rust_gpu' => 'Start in Studio Chat, build Rust wgpu 24 + WASM WebGL2, launch a playtest, or jump into 3D, sprites, rigs, and physics.',
      'c_webgl' => 'Start in Studio Chat, build C99 + GLSL ES 3.00 / Emscripten WebGL2, launch a playtest, or jump into 3D, sprites, rigs, and physics.',
      'none' => 'Start in Studio Chat, configure your custom runtime, launch a playtest, or jump into 3D, sprites, rigs, and physics.',
      _ => 'Start in Studio Chat, generate Three.js WebGPU bindings, launch a playtest, or jump into 3D, sprites, rigs, and physics.',
    };
    final (title, subtitle) = switch (widget.project.studioKind) {
      'game' => ('Game Studio Launchpad', gameSubtitle),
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
        'Coordinate frontend, backend, APIs, design tokens, tests, and optional AI evals or MCP tools.',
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
                if (_usesThreeJsBindings)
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
                    label: Text(label, style: const TextStyle(fontSize: 12.5)),
                    onPressed: () => widget.onNavigateTab!(tabId),
                  ),
              ],
            ),
          ],
          if (_launchpadStatus != null) ...[
            const SizedBox(height: 8),
            Text(
              _launchpadStatus!,
              style: TextStyle(fontSize: 12.5, color: colors.foregroundStrong),
            ),
          ],
        ],
      ),
    );
  }

  void _startDirectorChat() {
    final handler = widget.onStartDirectorChat;
    if (handler == null) return;
    final prompt = _quickPromptCtrl.text.trim();
    _quickPromptCtrl.clear();
    handler(prompt);
  }

  Widget _buildQuickOrchestrate(BuildContext context) {
    final roleOptions = _workers
        .map((w) => SelectOption(value: w.roleId, label: w.label))
        .toList(growable: false);
    final useDirectorChat =
        _quickRole == 'director' && widget.onStartDirectorChat != null;

    return AppCard(
      title: 'Quick Orchestrate',
      subtitle: useDirectorChat
          ? 'Start a new chat session with Director.'
          : 'Run a task on any specialist worker using its LLM and tools.',
      padding: AppInsets.card,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              SizedBox(
                width: 170,
                child: Select<String>(
                  dropdownKey: const Key('studio-quick-dispatch-worker'),
                  value: _quickRole,
                  options: roleOptions,
                  onChanged: (next) {
                    if (next != null) setState(() => _quickRole = next);
                  },
                ),
              ),
              if (!useDirectorChat)
                SizedBox(
                  width: 120,
                  child: Select<String>(
                    dropdownKey: const Key('studio-quick-dispatch-kind'),
                    value: _quickJobKind,
                    options: _kJobKindOptions,
                    onChanged: (next) {
                      if (next != null) setState(() => _quickJobKind = next);
                    },
                  ),
                ),
            ],
          ),
          const SizedBox(height: 10),
          TextField(
            key: const Key('studio-quick-dispatch-prompt'),
            controller: _quickPromptCtrl,
            minLines: 3,
            maxLines: 6,
            keyboardType: TextInputType.multiline,
            textInputAction: TextInputAction.newline,
            decoration: InputDecoration(
              hintText: useDirectorChat
                  ? 'Describe what you want Director to plan, set up, or build…'
                  : 'Describe the task to run…',
              alignLabelWithHint: true,
              border: const OutlineInputBorder(),
            ),
          ),
          const SizedBox(height: 10),
          Align(
            alignment: Alignment.centerLeft,
            child: useDirectorChat
                ? FilledButton.icon(
                    key: const Key('studio-quick-director-chat-btn'),
                    onPressed: widget.client == null
                        ? null
                        : _startDirectorChat,
                    icon: const Icon(Icons.chat_bubble_outline, size: 15),
                    label: const Text('New Director Chat'),
                  )
                : FilledButton(
                    key: const Key('studio-quick-dispatch-btn'),
                    style: AppButtonStyles.fieldFilled(context),
                    onPressed: widget.client == null || _quickDispatchBusy
                        ? null
                        : () => unawaited(_runQuickDispatch()),
                    child: Text(_quickDispatchBusy ? 'Running…' : 'Run'),
                  ),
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
      padding: AppInsets.settingsRow,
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
                      fontSize: 13.5,
                      fontWeight: FontWeight.w600,
                      color: colors.foregroundStrong,
                    ),
                  ),
                  if (_isAcpWorker(worker))
                    StatusBadge(
                      key: Key('studio-worker-backend-${worker.roleId}'),
                      label: 'ACP · ${worker.acpPreset!.trim()}',
                      tone: AppTone.warning,
                    )
                  else
                    StatusBadge(
                      key: Key('studio-worker-backend-${worker.roleId}'),
                      label: 'MeerAI Native',
                      tone: AppTone.primary,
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
                    fontSize: 12.5,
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
                      fontSize: 12.0,
                      fontWeight: FontWeight.w500,
                      color: colors.foreground,
                    ),
                  ),
                  Text(
                    'Spend: \$${worker.spentUsd.toStringAsFixed(2)}'
                    '${worker.maxCostUsd != null ? ' / \$${worker.maxCostUsd!.toStringAsFixed(2)}' : ''}',
                    style: TextStyle(
                      fontSize: 12.0,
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
                      StatusBadge(label: mcp),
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
          AppBanner(
            tone: AppTone.destructive,
            message: _error!,
            selectable: true,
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
                style: AppTypography.settingsHeadingStyle(colors.foreground),
              ),
            ),
            TextButton.icon(
              onPressed: widget.client == null
                  ? null
                  : () => unawaited(_reload()),
              icon: const Icon(Icons.refresh, size: 13),
              label: const Text('Refresh'),
            ),
          ],
        ),
        const SizedBox(height: 6),
        for (final (groupKey, workers) in grouped) ...[
          SettingsGroup(
            title: _groupLabel(groupKey),
            subtitle: _groupBackendSummary(workers),
            trailing: workers.any(_canUseAcp)
                ? OutlinedButton(
                    key: Key('studio-worker-group-backend-$groupKey'),
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: widget.client == null
                        ? null
                        : () => unawaited(
                            _openGroupBackendDialog(groupKey, workers),
                          ),
                    child: const Text('Set backend'),
                  )
                : null,
            children: [
              for (final worker in workers) _buildWorkerRow(context, worker),
            ],
          ),
          const SizedBox(height: 12),
        ],
        if (widget.showJobs) ...[
          const SizedBox(height: 4),
          Row(
            children: [
              Expanded(
                child: Text(
                  'Worker Runs',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppTypography.settingsHeadingStyle(colors.foreground),
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          StudioRunsList(
            jobs: _jobs,
            workersByRole: {for (final w in _workers) w.roleId: w},
            crsById: {for (final cr in _changeRequests) cr.id: cr},
            shrinkWrap: true,
            onCancelJob: widget.client == null
                ? null
                : (job) async {
                    await widget.client!.cancelJob(widget.project.id, job.id);
                    await _reload();
                  },
            onOpenBoard: widget.onNavigateTab == null
                ? null
                : () => widget.onNavigateTab!('board'),
          ),
        ],
      ],
    );
  }
}

class _WorkerConfigDialog extends StatefulWidget {
  const _WorkerConfigDialog({
    required this.client,
    required this.projectId,
    required this.worker,
    this.manifest,
    this.catalog,
    this.mcpCatalog = const [],
    this.onOpenProviders,
    this.onOpenMcpVault,
  });

  final StudioApiClient client;
  final String projectId;
  final StudioWorkerInfo worker;
  final StudioManifestDoc? manifest;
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
  late String _acpPreset;
  late String _approvalMode;
  late String _toolProfile;
  late final Set<String> _selectedMcps;
  late final TextEditingController _customMcpCtrl;
  late final TextEditingController _maxCostCtrl;
  ProvidersCatalog? _catalog;
  LlamaServerStatus? _llamaStatus;
  MlxServerStatus? _mlxStatus;
  bool _probing = false;
  bool _saving = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _catalog = widget.catalog;
    _provider = widget.worker.provider ?? '';
    _model = widget.worker.model ?? '';
    _effort = widget.worker.effort ?? '';
    _acpPreset = widget.worker.acpPreset ?? '';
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
    if (_provider == 'llama-cpp' || _provider == 'mlx') {
      unawaited(_refreshLocalServerStatus());
    }
  }

  Future<void> _refreshLocalServerStatus() async {
    try {
      if (_provider == 'llama-cpp') {
        final s = await widget.client.fetchLlamaServerStatus();
        if (mounted) setState(() => _llamaStatus = s);
      } else if (_provider == 'mlx') {
        final s = await widget.client.fetchMlxServerStatus();
        if (mounted) setState(() => _mlxStatus = s);
      }
    } catch (_) {}
  }

  Future<void> _probeLocalProvider() async {
    if (_probing || _provider.isEmpty) return;
    setState(() {
      _probing = true;
      _error = null;
    });
    try {
      final res = await widget.client.probeProviderModels(_provider);
      if (!mounted) return;
      setState(() {
        if (res.providers.providers.isNotEmpty) {
          _catalog = res.providers;
        }
        if (!res.reachable) {
          _error = res.error ?? '$_provider is not reachable.';
        }
      });
      await _refreshLocalServerStatus();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _probing = false);
    }
  }

  Future<void> _openLocalServers() async {
    await showLocalServersDialog(
      context,
      api: widget.client,
      onCatalogUpdated: (updated) {
        if (mounted) setState(() => _catalog = updated);
      },
    );
    if (!mounted) return;
    await _refreshLocalServerStatus();
    try {
      final next = await widget.client.fetchProvidersCatalog();
      if (mounted) setState(() => _catalog = next);
    } catch (_) {}
  }

  String _normalizeApproval(String raw) {
    return switch (raw) {
      'plan' || 'ask' || 'auto' => raw,
      _ => 'ask',
    };
  }

  String _normalizeToolProfile(String raw) {
    return switch (raw) {
      'readonly' || 'coordinator' || 'creative' || 'full' => raw,
      _ => 'creative',
    };
  }

  @override
  void dispose() {
    _customMcpCtrl.dispose();
    _maxCostCtrl.dispose();
    super.dispose();
  }

  List<ModelItem> _modelsFor(String providerId) {
    final all = _catalog?.models ?? const <ModelItem>[];
    if (providerId.isEmpty) return all;
    return all.where((m) => m.provider == providerId).toList(growable: false);
  }

  Future<void> _save() async {
    final effectiveModel = _model.trim().isEmpty ? null : _model.trim();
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
        provider: _acpPreset.isNotEmpty
            ? null
            : (_provider.isEmpty ? null : _provider),
        model: _acpPreset.isNotEmpty ? null : effectiveModel,
        effort: _acpPreset.isNotEmpty
            ? null
            : (_effort.isEmpty ? null : _effort),
        acpPreset: _acpPreset.isEmpty ? null : _acpPreset,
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
    final providers = _catalog?.providers ?? const <ProviderSummary>[];
    final models = _modelsFor(_provider);
    final hasProjectProvider =
        widget.manifest?.defaultProvider?.isNotEmpty == true;
    final hasProjectModel = widget.manifest?.defaultModel?.isNotEmpty == true;
    final hasProjectEffort = widget.manifest?.defaultEffort?.isNotEmpty == true;
    final inheritedSourceLabel = (hasProjectProvider || hasProjectModel)
        ? 'Project default'
        : 'Studio default';
    final inheritedProviderId = hasProjectProvider
        ? widget.manifest!.defaultProvider!
        : (_catalog?.defaultProvider ?? '');
    final inheritedProviderName = providerDisplayName(
      _catalog,
      inheritedProviderId,
    );
    final inheritedModelId = hasProjectModel
        ? widget.manifest!.defaultModel!
        : (_catalog?.defaultModel ?? '');
    final inheritedEffort = hasProjectEffort
        ? widget.manifest!.defaultEffort
        : _catalog?.defaultEffort;
    ProviderSummary? selectedProvider;
    if (_provider.isNotEmpty) {
      for (final p in providers) {
        if (p.id == _provider) {
          selectedProvider = p;
          break;
        }
      }
    }
    final effectiveProviderId = _provider.isNotEmpty
        ? _provider
        : inheritedProviderId;
    final effectiveModelId = _model.isNotEmpty
        ? _model
        : (_provider.isNotEmpty
              ? (selectedProvider?.defaultModel ?? '')
              : inheritedModelId);
    final effectiveEffort = _effort.isNotEmpty ? _effort : inheritedEffort;
    final hasOverride =
        _provider.isNotEmpty || _model.isNotEmpty || _effort.isNotEmpty;
    final isLocalManaged = _provider == 'llama-cpp' || _provider == 'mlx';
    final localRunning = _provider == 'llama-cpp'
        ? _llamaStatus?.isRunning == true
        : _mlxStatus?.isRunning == true;
    final localStatusLabel = _provider == 'llama-cpp'
        ? switch (_llamaStatus?.state) {
            'running_managed' => 'Running',
            'running_external' => 'Running (external)',
            'starting' => 'Starting…',
            'failed' => 'Failed',
            _ => 'Not running',
          }
        : switch (_mlxStatus?.state) {
            'running_managed' => 'Running',
            'running_external' => 'Running (external)',
            'starting' => 'Starting…',
            'failed' => 'Failed',
            _ => 'Not running',
          };
    final modelEmptyLabel = isLocalManaged && models.isEmpty
        ? (localRunning
              ? 'No models probed — click Probe'
              : '$_provider not running — open Local Servers')
        : (_provider.isNotEmpty
              ? formatInheritedOptionLabel(
                  'Provider default',
                  selectedProvider?.defaultModel,
                )
              : formatInheritedOptionLabel(
                  inheritedSourceLabel,
                  inheritedModelId,
                ));
    final providerOptions = <SelectOption<String>>[
      SelectOption(
        value: '',
        label: formatInheritedOptionLabel(
          inheritedSourceLabel,
          inheritedProviderName,
        ),
      ),
      for (final p in providers)
        SelectOption(value: p.id, label: p.displayName),
      if (_provider.isNotEmpty && !providers.any((p) => p.id == _provider))
        SelectOption(value: _provider, label: _provider),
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
          if ((widget.worker.roleId != 'director' &&
                  widget.worker.roleId != 'product-manager' &&
                  widget.worker.roleId != 'critic-qa' &&
                  widget.worker.roleId != 'code-reviewer' &&
                  _toolProfile != 'coordinator') ||
              _acpPreset.isNotEmpty) ...[
            Field(
              label: 'Execution backend',
              child: Select<String>(
                dropdownKey: const Key('studio-worker-config-acp-preset'),
                value: _acpPreset,
                options: const [
                  SelectOption(value: '', label: 'Native MeerAI'),
                  SelectOption(value: 'agy', label: 'ACP: agy'),
                  SelectOption(value: 'claude', label: 'ACP: claude'),
                  SelectOption(value: 'codex', label: 'ACP: codex'),
                ],
                onChanged: (next) {
                  setState(() {
                    _acpPreset = next ?? '';
                    if (_acpPreset.isNotEmpty) {
                      if (_toolProfile == 'readonly') {
                        _toolProfile = 'creative';
                      }
                      if (_approvalMode == 'plan') {
                        _approvalMode = 'auto';
                      }
                    }
                  });
                },
              ),
            ),
            if (_acpPreset.isNotEmpty) ...[
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: colors.warning.withValues(alpha: 0.12),
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(
                    color: colors.warning.withValues(alpha: 0.4),
                  ),
                ),
                child: Text(
                  'External ACP agent: meerai permissions, plan mode, path guards, redaction, and sandbox do not apply. Requires Creative/Full tool profile and Ask/Auto approval mode.',
                  style: TextStyle(fontSize: 13.0, color: colors.foreground),
                ),
              ),
            ],
            const SizedBox(height: 12),
          ],
          if (_acpPreset.isEmpty) ...[
            EffectiveModelSummaryBar(
              catalog: _catalog,
              effectiveProviderId: effectiveProviderId,
              effectiveModelId: effectiveModelId,
              effectiveEffort: effectiveEffort,
              isOverride: hasOverride,
              inheritedSourceLabel: inheritedSourceLabel,
              compact: true,
              onReset: hasOverride
                  ? () => setState(() {
                      _provider = '';
                      _model = '';
                      _effort = '';
                    })
                  : null,
            ),
            const SizedBox(height: 12),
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
                  if (_provider == 'llama-cpp' || _provider == 'mlx') {
                    unawaited(_refreshLocalServerStatus());
                  }
                },
              ),
            ),
            if (isLocalManaged) ...[
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 10,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: colors.card,
                  borderRadius: AppRadii.radiusMd,
                  border: Border.all(color: colors.border),
                ),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 6,
                  alignment: WrapAlignment.spaceBetween,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    Wrap(
                      spacing: 6,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Icon(
                          Icons.dns_outlined,
                          size: 14,
                          color: localRunning
                              ? colors.success
                              : colors.mutedForeground,
                        ),
                        StatusBadge(
                          label: localStatusLabel,
                          tone: localRunning
                              ? AppTone.success
                              : AppTone.neutral,
                        ),
                      ],
                    ),
                    Wrap(
                      spacing: 6,
                      children: [
                        OutlinedButton.icon(
                          key: const Key('studio-worker-config-probe'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _probing
                              ? null
                              : () => unawaited(_probeLocalProvider()),
                          icon: const Icon(Icons.radar, size: 13),
                          label: Text(_probing ? 'Probing…' : 'Probe'),
                        ),
                        OutlinedButton.icon(
                          key: const Key('studio-worker-config-local-servers'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: () => unawaited(_openLocalServers()),
                          icon: const Icon(Icons.tune_outlined, size: 13),
                          label: const Text('Local Servers'),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ],
            const SizedBox(height: 12),
            Field(
              label: 'Model',
              child: ModelAutocompleteField(
                fieldKey: const Key('studio-worker-config-model'),
                models: models,
                value: _model,
                emptyOptionLabel: modelEmptyLabel,
                allowCustomValue: true,
                hint: 'Search or enter model ID…',
                onChanged: (next) => setState(() => _model = next),
              ),
            ),
            const SizedBox(height: 12),
          ],
          Row(
            children: [
              if (_acpPreset.isEmpty) ...[
                Expanded(
                  child: Field(
                    label: 'Effort',
                    child: Select<String>(
                      dropdownKey: const Key('studio-worker-config-effort'),
                      value: _effort,
                      options: [
                        SelectOption(
                          value: '',
                          label: formatInheritedOptionLabel(
                            inheritedSourceLabel,
                            formatEffortDisplay(inheritedEffort),
                          ),
                        ),
                        for (final opt in _kEffortOptions.where(
                          (o) => o.value.isNotEmpty,
                        ))
                          opt,
                      ],
                      onChanged: (next) => setState(() => _effort = next ?? ''),
                    ),
                  ),
                ),
                const SizedBox(width: 12),
              ],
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
                        style: const TextStyle(fontSize: 12.5),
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
              style: TextStyle(fontSize: 13.0, color: colors.destructive),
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
                hintText:
                    'Leave empty for built-in LLM, Three.js & shell tools',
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
              style: TextStyle(fontSize: 13.0),
            ),
          ),
          if (_error != null) ...[
            const SizedBox(height: 8),
            Text(
              _error!,
              style: TextStyle(fontSize: 13.0, color: colors.destructive),
            ),
          ],
        ],
      ),
    );
  }
}

class _WorkerGroupBackendDialog extends StatefulWidget {
  const _WorkerGroupBackendDialog({
    required this.client,
    required this.projectId,
    required this.groupLabel,
    required this.workers,
    required this.canUseAcp,
    required this.isAcpWorker,
  });

  final StudioApiClient client;
  final String projectId;
  final String groupLabel;
  final List<StudioWorkerInfo> workers;
  final bool Function(StudioWorkerInfo worker) canUseAcp;
  final bool Function(StudioWorkerInfo worker) isAcpWorker;

  @override
  State<_WorkerGroupBackendDialog> createState() =>
      _WorkerGroupBackendDialogState();
}

class _WorkerGroupBackendDialogState extends State<_WorkerGroupBackendDialog> {
  late String _acpPreset;
  bool _saving = false;
  String? _error;

  List<StudioWorkerInfo> get _eligibleWorkers =>
      widget.workers.where(widget.canUseAcp).toList(growable: false);

  List<StudioWorkerInfo> get _excludedWorkers =>
      widget.workers.where((w) => !widget.canUseAcp(w)).toList(growable: false);

  @override
  void initState() {
    super.initState();
    final eligible = _eligibleWorkers;
    if (eligible.isNotEmpty) {
      final presets = eligible.map((w) => (w.acpPreset ?? '').trim()).toSet();
      _acpPreset = presets.length == 1 && presets.first.isNotEmpty
          ? presets.first
          : '';
    } else {
      _acpPreset = '';
    }
  }

  Future<void> _save() async {
    final targets = _acpPreset.isNotEmpty
        ? _eligibleWorkers
        : widget.workers.where(widget.isAcpWorker).toList(growable: false);
    if (targets.isEmpty) {
      Navigator.of(context).pop(false);
      return;
    }
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      for (final worker in targets) {
        if (_acpPreset.isNotEmpty) {
          await widget.client.updateWorker(
            widget.projectId,
            worker.roleId,
            provider: null,
            model: null,
            effort: null,
            acpPreset: _acpPreset,
            mcpServers: worker.mcpServers,
            toolProfile: worker.toolProfile == 'readonly'
                ? 'creative'
                : worker.toolProfile,
            approvalMode: worker.approvalMode == 'plan'
                ? 'auto'
                : worker.approvalMode,
            maxCostUsd: worker.maxCostUsd,
          );
        } else {
          await widget.client.updateWorker(
            widget.projectId,
            worker.roleId,
            provider: worker.provider,
            model: worker.model,
            effort: worker.effort,
            acpPreset: null,
            mcpServers: worker.mcpServers,
            toolProfile: worker.toolProfile,
            approvalMode: worker.approvalMode,
            maxCostUsd: worker.maxCostUsd,
          );
        }
      }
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
    final eligible = _eligibleWorkers;
    final excluded = _excludedWorkers;
    final nativeTargets = widget.workers
        .where(widget.isAcpWorker)
        .toList(growable: false);

    return DialogShell(
      title: 'Set ${widget.groupLabel} Backend',
      subtitle:
          'Apply MeerAI Native or an ACP preset to workers in this group.',
      icon: Icons.layers_outlined,
      maxWidth: 520,
      maxHeight: 520,
      footer: Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
          OutlinedButton(
            onPressed: _saving ? null : () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          const SizedBox(width: 8),
          FilledButton(
            key: const Key('studio-group-backend-save'),
            onPressed: _saving ? null : () => unawaited(_save()),
            child: Text(_saving ? 'Applying…' : 'Apply'),
          ),
        ],
      ),
      child: ListView(
        padding: AppInsets.dialogContent,
        children: [
          Field(
            label: 'Execution backend',
            child: Select<String>(
              dropdownKey: const Key('studio-group-backend-select'),
              value: _acpPreset,
              options: const [
                SelectOption(value: '', label: 'MeerAI Native'),
                SelectOption(value: 'agy', label: 'ACP: agy'),
                SelectOption(value: 'claude', label: 'ACP: claude'),
                SelectOption(value: 'codex', label: 'ACP: codex'),
              ],
              onChanged: (next) => setState(() => _acpPreset = next ?? ''),
            ),
          ),
          const SizedBox(height: 12),
          if (_acpPreset.isNotEmpty) ...[
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: colors.warning.withValues(alpha: 0.12),
                borderRadius: BorderRadius.circular(8),
                border: Border.all(
                  color: colors.warning.withValues(alpha: 0.4),
                ),
              ),
              child: Text(
                'External ACP agent: meerai permissions, plan mode, path guards, redaction, and sandbox do not apply. Eligible read-only/plan workers switch to Creative + Auto.',
                style: TextStyle(fontSize: 13.0, color: colors.foreground),
              ),
            ),
            const SizedBox(height: 12),
            Text(
              'Updates ${eligible.length} worker(s): ${eligible.map((w) => w.label).join(', ')}',
              style: TextStyle(fontSize: 13.0, color: colors.foreground),
            ),
            if (excluded.isNotEmpty) ...[
              const SizedBox(height: 6),
              Text(
                'Stays on MeerAI Native: ${excluded.map((w) => w.label).join(', ')}',
                style: TextStyle(fontSize: 12.5, color: colors.mutedForeground),
              ),
            ],
          ] else ...[
            Text(
              nativeTargets.isEmpty
                  ? 'All eligible workers already use MeerAI Native.'
                  : 'Switches ${nativeTargets.length} worker(s) to MeerAI Native: ${nativeTargets.map((w) => w.label).join(', ')}',
              style: TextStyle(fontSize: 13.0, color: colors.foreground),
            ),
          ],
          if (_error != null) ...[
            const SizedBox(height: 10),
            Text(
              _error!,
              style: TextStyle(fontSize: 13.0, color: colors.destructive),
            ),
          ],
        ],
      ),
    );
  }
}
