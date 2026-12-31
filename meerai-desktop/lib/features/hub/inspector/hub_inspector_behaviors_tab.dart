import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/provider_model_controls.dart';
import '../../../ui/widgets/app_icons.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/field.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/status_badge.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../hub_controller.dart';
import '../hub_dialogs.dart';
import '../hub_inline_cards.dart';
import '../hub_settings_sections.dart';

class HubInspectorBehaviorsTab extends StatefulWidget {
  const HubInspectorBehaviorsTab({
    super.key,
    required this.controller,
    required this.agent,
  });

  final HubController controller;
  final HubAgent agent;

  @override
  State<HubInspectorBehaviorsTab> createState() => _BehaviorsTabState();
}

class _BehaviorsTabState extends State<HubInspectorBehaviorsTab> {
  final _instructionsCtrl = TextEditingController();
  final _tempCtrl = TextEditingController();
  final _maxCostCtrl = TextEditingController();
  final _maxConcCtrl = TextEditingController();
  final _deadlineCtrl = TextEditingController();
  String? _selectedTarget;
  String? _lastHostAgentId;
  String? _provider;
  String? _model;
  String? _effort;
  String _approvalMode = 'ask';
  String _toolProfile = 'full';
  String _isolation = 'shared_lock';
  String _notifyMode = 'always';
  String? _syncedTarget;
  String? _syncedSnapshot;
  bool _dirty = false;
  bool _saving = false;
  bool _limitsExpanded = false;

  @override
  void dispose() {
    _instructionsCtrl.dispose();
    _tempCtrl.dispose();
    _maxCostCtrl.dispose();
    _maxConcCtrl.dispose();
    _deadlineCtrl.dispose();
    super.dispose();
  }

  String get _effectiveTarget => _selectedTarget ?? widget.agent.id;

  bool get _isRoleTarget => _effectiveTarget.startsWith('role:');

  String? get _roleId => _isRoleTarget ? _effectiveTarget.substring(5) : null;

  HubAgent? _findAgent(String id) {
    if (widget.agent.id == id) return widget.agent;
    for (final a in widget.controller.agents) {
      if (a.id == id) return a;
    }
    return widget.agent;
  }

  WorkerTypeSummary? _findRole(String id) {
    for (final r in widget.controller.workerTypes) {
      if (r.id == id) return r;
    }
    return null;
  }

  String _agentSnapshot(HubAgent a) =>
      'agent:${a.id}|${a.instructions}|${a.provider}|${a.model}|${a.effort}|${a.temperature}|${a.approvalMode}|${a.toolProfile}|${a.workspaceIsolation}|${a.notifyManager}|${a.maxCostUsd}|${a.maxConcurrency}|${a.runDeadlineSecs}';

  String _roleSnapshot(WorkerTypeSummary r) =>
      'role:${r.id}|${r.instructions}|${r.provider}|${r.model}|${r.effort}|${r.temperature}|${r.approvalMode}|${r.toolProfile}|${r.workspaceIsolation}|${r.notifyManager}';

  void _syncSelection() {
    if (_lastHostAgentId != widget.agent.id) {
      _lastHostAgentId = widget.agent.id;
      if (_selectedTarget == null || !_selectedTarget!.startsWith('role:')) {
        _selectedTarget = widget.agent.id;
      }
    }
    final target = _effectiveTarget;
    if (_isRoleTarget) {
      final role = _findRole(_roleId!);
      if (role == null) return;
      final snap = _roleSnapshot(role);
      if (_syncedTarget == target && (_dirty || _syncedSnapshot == snap)) {
        return;
      }
      _syncedTarget = target;
      _syncedSnapshot = snap;
      _dirty = false;
      _instructionsCtrl.text = role.instructions;
      _tempCtrl.text = role.temperature?.toString() ?? '';
      _provider = role.provider;
      _model = role.model;
      _effort = role.effort;
      _approvalMode = role.approvalMode;
      _toolProfile = role.toolProfile;
      _isolation = role.workspaceIsolation;
      _notifyMode = role.notifyManager;
      return;
    }
    final agent = _findAgent(target);
    if (agent == null) return;
    final snap = _agentSnapshot(agent);
    if (_syncedTarget == target && (_dirty || _syncedSnapshot == snap)) {
      return;
    }
    _syncedTarget = target;
    _syncedSnapshot = snap;
    _dirty = false;
    _instructionsCtrl.text = agent.instructions ?? '';
    _tempCtrl.text = agent.temperature?.toString() ?? '';
    _maxCostCtrl.text = agent.maxCostUsd?.toString() ?? '';
    _maxConcCtrl.text = agent.maxConcurrency?.toString() ?? '';
    _deadlineCtrl.text = agent.runDeadlineSecs?.toString() ?? '';
    _provider = agent.provider;
    _model = agent.model;
    _effort = agent.effort;
    _approvalMode = agent.approvalMode;
    _toolProfile = agent.toolProfile;
    _isolation = agent.workspaceIsolation;
    _notifyMode = agent.notifyManager;
  }

  double? _parseTemp() {
    final raw = _tempCtrl.text.trim();
    if (raw.isEmpty) return null;
    final parsed = double.tryParse(raw);
    if (parsed == null || !parsed.isFinite || parsed < 0 || parsed > 2) {
      widget.controller.showError('Temperature must be a number from 0 to 2.');
      return double.nan;
    }
    return parsed;
  }

  Future<void> _saveAgent(HubAgent agent) async {
    if (_saving || agent.isTerminated) return;
    final temperature = _parseTemp();
    if (temperature != null && temperature.isNaN) return;
    final rawCost = _maxCostCtrl.text.trim();
    double? maxCostUsd;
    if (rawCost.isNotEmpty) {
      final parsed = double.tryParse(rawCost);
      if (parsed == null || !parsed.isFinite || parsed < 0) {
        widget.controller.showError('Max cost must be 0 or greater.');
        return;
      }
      maxCostUsd = parsed;
    }
    final rawConc = _maxConcCtrl.text.trim();
    final maxConc = rawConc.isEmpty ? null : int.tryParse(rawConc);
    if (rawConc.isNotEmpty && (maxConc == null || maxConc < 1)) {
      widget.controller.showError('Concurrency must be a positive integer.');
      return;
    }
    final rawDeadline = _deadlineCtrl.text.trim();
    final deadlineSecs = rawDeadline.isEmpty ? null : int.tryParse(rawDeadline);
    if (rawDeadline.isNotEmpty && (deadlineSecs == null || deadlineSecs < 1)) {
      widget.controller.showError(
        'Deadline must be a positive number of seconds.',
      );
      return;
    }
    setState(() => _saving = true);
    try {
      final ok = await widget.controller.updateAgentBehavior(
        agent.id,
        instructions: _instructionsCtrl.text,
        updateInstructions: true,
        provider: _provider,
        updateProvider: true,
        model: _model,
        updateModel: true,
        effort: _effort,
        updateEffort: true,
        temperature: temperature,
        updateTemperature: true,
        approvalMode: agent.isOrchestrator ? null : _approvalMode,
        toolProfile: agent.isOrchestrator ? null : _toolProfile,
        workspaceIsolation: agent.isOrchestrator ? null : _isolation,
        notifyManager: agent.isOrchestrator ? null : _notifyMode,
        maxCostUsd: maxCostUsd,
        updateMaxCostUsd: true,
        maxConcurrency: maxConc,
        updateMaxConcurrency: true,
        runDeadlineSecs: deadlineSecs,
        updateRunDeadlineSecs: deadlineSecs != null,
      );
      if (ok) _dirty = false;
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  Future<void> _saveRole(WorkerTypeSummary role) async {
    if (_saving) return;
    final temperature = _parseTemp();
    if (temperature != null && temperature.isNaN) return;
    setState(() => _saving = true);
    try {
      final ok = await widget.controller.saveWorkerTypePrompt(
        role.id,
        _instructionsCtrl.text,
        updateConfig: true,
        provider: _provider,
        model: _model,
        effort: _effort,
        temperature: temperature,
        toolProfile: _toolProfile,
        approvalMode: _approvalMode,
        workspaceIsolation: _isolation,
        notifyManager: _notifyMode,
      );
      if (ok) _dirty = false;
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  Future<void> _resetRole(WorkerTypeSummary role) async {
    if (_saving) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Reset ${role.title} defaults?',
      message:
          'Restore default permissions, model, and instructions for ${role.title}?',
      confirmLabel: 'Reset defaults',
    );
    if (!confirmed || !mounted) return;
    setState(() => _saving = true);
    try {
      final ok = await widget.controller.saveWorkerTypePrompt(
        role.id,
        null,
        resetConfig: true,
      );
      if (ok) {
        _dirty = false;
        _syncedTarget = null;
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  Future<void> _saveAsRoleDefault(HubAgent agent) async {
    if (_saving) return;
    final targetType = agent.isOrchestrator
        ? 'orchestrator'
        : (agent.workerType ?? '');
    if (targetType.isEmpty) return;
    final temperature = _parseTemp();
    if (temperature != null && temperature.isNaN) return;
    setState(() => _saving = true);
    try {
      await widget.controller.saveWorkerTypePrompt(
        targetType,
        _instructionsCtrl.text,
        updateConfig: !agent.isOrchestrator,
        provider: agent.isOrchestrator ? null : _provider,
        model: agent.isOrchestrator ? null : _model,
        effort: agent.isOrchestrator ? null : _effort,
        temperature: agent.isOrchestrator ? null : temperature,
        toolProfile: agent.isOrchestrator ? null : _toolProfile,
        approvalMode: agent.isOrchestrator ? null : _approvalMode,
        workspaceIsolation: agent.isOrchestrator ? null : _isolation,
        notifyManager: agent.isOrchestrator ? null : _notifyMode,
      );
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    _syncSelection();
    final colors = AppColors.of(context);
    final providers =
        widget.controller.providersCatalog?.providers ??
        const <ProviderSummary>[];
    final models =
        (widget.controller.providersCatalog?.models ?? const <ModelItem>[])
            .where((m) => _provider == null || m.provider == _provider)
            .toList(growable: false);
    final wsPath = widget.controller.currentWorkspace?.workspace ?? '';
    final wsAgents = widget.controller.agents
        .where((a) => wsPath.isEmpty || a.workspace == wsPath)
        .toList(growable: false);
    final roles = widget.controller.workerTypes;

    final targetOptions = <SelectOption<String>>[
      for (final a in wsAgents)
        SelectOption<String>(
          value: a.id,
          label: a.isOrchestrator
              ? 'Assistant (Orchestrator)'
              : '${a.name} · ${friendlyWorkerRole(a.workerType)}',
          leading: Icon(
            a.isOrchestrator
                ? Icons.auto_awesome_outlined
                : Icons.smart_toy_outlined,
            size: 13.5,
            color: colors.mutedForeground,
          ),
        ),
      if (!wsAgents.any((a) => a.id == widget.agent.id))
        SelectOption<String>(
          value: widget.agent.id,
          label: widget.agent.isOrchestrator
              ? 'Assistant (Orchestrator)'
              : widget.agent.name,
        ),
      for (final r in roles)
        SelectOption<String>(
          value: 'role:${r.id}',
          label: 'Role: ${r.title}',
          leading: Icon(
            Icons.badge_outlined,
            size: 13.5,
            color: colors.mutedForeground,
          ),
        ),
    ];

    final activeRole = _isRoleTarget ? _findRole(_roleId!) : null;
    final activeAgent = _isRoleTarget ? null : _findAgent(_effectiveTarget);
    final readOnly = activeAgent?.isTerminated == true;
    final showPermissionControls =
        activeRole != null ||
        (activeAgent != null && !activeAgent.isOrchestrator);
    final roleDefaultTarget = activeAgent == null
        ? null
        : (activeAgent.isOrchestrator
              ? 'orchestrator'
              : activeAgent.workerType);

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        Field(
          label: 'Configure target',
          child: Select<String>(
            dropdownKey: const Key('hub-behaviors-target-select'),
            value: _effectiveTarget,
            options: targetOptions,
            onChanged: (next) {
              if (next == null) return;
              setState(() {
                _selectedTarget = next;
                _dirty = false;
                _syncedTarget = null;
              });
            },
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        if (activeRole != null) ...[
          Container(
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: AppRadii.radiusMd,
              border: Border.all(color: colors.hairline),
            ),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        activeRole.title,
                        style: TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                          color: colors.foregroundStrong,
                        ),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        activeRole.summary,
                        style: AppTypography.caption(colors.mutedForeground),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 6),
                StatusBadge(
                  label: activeRole.activeWorkers > 0
                      ? '${activeRole.activeWorkers} active'
                      : (activeRole.builtin ? 'Built-in' : 'Custom'),
                  tone: activeRole.activeWorkers > 0
                      ? AppTone.info
                      : AppTone.neutral,
                ),
              ],
            ),
          ),
          const SizedBox(height: AppSpacing.md),
        ] else if (activeAgent != null && !readOnly) ...[
          Row(
            children: [
              if (activeAgent.isPaused)
                FilledButton.icon(
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: () =>
                      unawaited(widget.controller.resumeAgent(activeAgent.id)),
                  icon: const Icon(Icons.play_arrow, size: 15),
                  label: const Text('Resume'),
                )
              else
                OutlinedButton.icon(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () =>
                      unawaited(widget.controller.pauseAgent(activeAgent.id)),
                  icon: const Icon(Icons.pause, size: 15),
                  label: const Text('Pause'),
                ),
              if (!activeAgent.isOrchestrator) ...[
                const SizedBox(width: 8),
                OutlinedButton.icon(
                  style: AppButtonStyles.compactDestructive(context),
                  onPressed: () async {
                    final ok = await showConfirmDialog(
                      context,
                      title: 'Stop worker?',
                      message:
                          'Stop "${activeAgent.name}" and end active tasks?',
                      confirmLabel: 'Stop',
                    );
                    if (ok) {
                      await widget.controller.terminateWorker(activeAgent.id);
                    }
                  },
                  icon: const Icon(Icons.stop, size: 15),
                  label: const Text('Stop'),
                ),
              ],
            ],
          ),
          const SizedBox(height: AppSpacing.md),
        ],
        Text(
          'MODEL & SAMPLING',
          style: AppTypography.sectionLabelStyle(colors.mutedForeground),
        ),
        const SizedBox(height: AppSpacing.xs),
        Builder(
          builder: (context) {
            final cat = widget.controller.providersCatalog;
            final ws = widget.controller.currentWorkspace;
            final wsProviderId =
                ws?.defaultProvider ?? cat?.defaultProvider ?? '';
            final wsProviderName = providerDisplayName(cat, wsProviderId);
            final wsModelId = ws?.defaultModel ?? cat?.defaultModel ?? '';
            final wsEffort = ws?.defaultEffort ?? cat?.defaultEffort;
            ProviderSummary? selectedProvider;
            if (_provider != null && _provider!.isNotEmpty) {
              for (final p in providers) {
                if (p.id == _provider) {
                  selectedProvider = p;
                  break;
                }
              }
            }
            final hasProvOverride = _provider != null && _provider!.isNotEmpty;
            final hasModelOverride = _model != null && _model!.isNotEmpty;
            final hasEffortOverride = _effort != null && _effort!.isNotEmpty;
            final effectiveProviderId = hasProvOverride
                ? _provider!
                : wsProviderId;
            final effectiveModelId = hasModelOverride
                ? _model!
                : (hasProvOverride
                      ? (selectedProvider?.defaultModel ?? '')
                      : wsModelId);
            final effectiveEffort = hasEffortOverride ? _effort : wsEffort;
            final hasOverride =
                hasProvOverride || hasModelOverride || hasEffortOverride;
            final modelEmptyLabel = hasProvOverride
                ? formatInheritedOptionLabel(
                    'Provider default',
                    selectedProvider?.defaultModel,
                  )
                : formatInheritedOptionLabel('Workspace default', wsModelId);
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                EffectiveModelSummaryBar(
                  catalog: cat,
                  effectiveProviderId: effectiveProviderId,
                  effectiveModelId: effectiveModelId,
                  effectiveEffort: effectiveEffort,
                  isOverride: hasOverride,
                  inheritedSourceLabel: 'Workspace default',
                  compact: true,
                  onReset: (!readOnly && hasOverride)
                      ? () => setState(() {
                          _dirty = true;
                          _provider = null;
                          _model = null;
                          _effort = null;
                        })
                      : null,
                ),
                const SizedBox(height: AppSpacing.sm),
                Field(
                  label: 'Provider override',
                  child: Select<String>(
                    value: _provider ?? '',
                    options: [
                      SelectOption(
                        value: '',
                        label: formatInheritedOptionLabel(
                          'Workspace default',
                          wsProviderName,
                        ),
                      ),
                      for (final p in providers)
                        SelectOption(
                          value: p.id,
                          label: p.displayName,
                          leading: ProviderStatusDot(configured: p.configured),
                        ),
                    ],
                    onChanged: readOnly
                        ? null
                        : (next) {
                            final resolved = (next == null || next.isEmpty)
                                ? null
                                : next;
                            setState(() {
                              _dirty = true;
                              _provider = resolved;
                              _model = null;
                            });
                          },
                  ),
                ),
                const SizedBox(height: AppSpacing.sm),
                Field(
                  label: 'Model override',
                  child: ModelAutocompleteField(
                    models: models,
                    value: _model ?? '',
                    emptyOptionLabel: modelEmptyLabel,
                    allowCustomValue: true,
                    enabled: !readOnly,
                    hint: 'Search models…',
                    onChanged: (next) => setState(() {
                      _dirty = true;
                      _model = next.isEmpty ? null : next;
                    }),
                  ),
                ),
                const SizedBox(height: AppSpacing.sm),
                Row(
                  children: [
                    Expanded(
                      child: Field(
                        label: 'Effort',
                        child: Select<String>(
                          value: _effort ?? '',
                          options: [
                            SelectOption(
                              value: '',
                              label: formatInheritedOptionLabel(
                                'Workspace default',
                                formatEffortDisplay(wsEffort),
                              ),
                            ),
                            for (final eff in hubEffortOptions)
                              SelectOption(value: eff, label: eff),
                          ],
                          onChanged: readOnly
                              ? null
                              : (next) => setState(() {
                                  _dirty = true;
                                  _effort = (next == null || next.isEmpty)
                                      ? null
                                      : next;
                                }),
                        ),
                      ),
                    ),
                    const SizedBox(width: AppSpacing.sm),
                    Expanded(
                      child: Field(
                        label: 'Temperature',
                        child: TextField(
                          controller: _tempCtrl,
                          onChanged: (_) => _dirty = true,
                          readOnly: readOnly,
                          style: AppTypography.monoStyle(13.0),
                          decoration: const InputDecoration(
                            hintText: 'Auto (0–2)',
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              ],
            );
          },
        ),
        const SizedBox(height: AppSpacing.lg),
        Text(
          'PERMISSIONS & AUTONOMY',
          style: AppTypography.sectionLabelStyle(colors.mutedForeground),
        ),
        const SizedBox(height: AppSpacing.xs),
        if (showPermissionControls) ...[
          Row(
            children: [
              Expanded(
                child: Field(
                  label: 'Tool profile',
                  child: Select<String>(
                    value: _toolProfile,
                    options: const [
                      SelectOption(value: 'full', label: 'Full'),
                      SelectOption(value: 'content', label: 'Content'),
                      SelectOption(value: 'support', label: 'Support'),
                      SelectOption(value: 'readonly', label: 'Read-only'),
                    ],
                    onChanged: readOnly
                        ? null
                        : (next) {
                            if (next != null) {
                              setState(() {
                                _dirty = true;
                                _toolProfile = next;
                              });
                            }
                          },
                  ),
                ),
              ),
              const SizedBox(width: AppSpacing.sm),
              Expanded(
                child: Field(
                  label: 'Approval mode',
                  child: Select<String>(
                    value: _approvalMode,
                    options: const [
                      SelectOption(value: 'ask', label: 'Ask'),
                      SelectOption(value: 'auto', label: 'Auto'),
                      SelectOption(value: 'plan', label: 'Plan'),
                    ],
                    onChanged: readOnly
                        ? null
                        : (next) {
                            if (next != null) {
                              setState(() {
                                _dirty = true;
                                _approvalMode = next;
                              });
                            }
                          },
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: AppSpacing.sm),
          Row(
            children: [
              Expanded(
                child: Field(
                  label: 'Isolation',
                  child: Select<String>(
                    value: _isolation,
                    options: const [
                      SelectOption(value: 'shared_lock', label: 'Shared lock'),
                      SelectOption(
                        value: 'git_worktree',
                        label: 'Git worktree',
                      ),
                    ],
                    onChanged: readOnly
                        ? null
                        : (next) {
                            if (next != null) {
                              setState(() {
                                _dirty = true;
                                _isolation = next;
                              });
                            }
                          },
                  ),
                ),
              ),
              const SizedBox(width: AppSpacing.sm),
              Expanded(
                child: Field(
                  label: 'Notify',
                  child: Select<String>(
                    value: _notifyMode,
                    options: const [
                      SelectOption(value: 'always', label: 'Always'),
                      SelectOption(
                        value: 'on_exception',
                        label: 'On exception',
                      ),
                      SelectOption(value: 'never', label: 'Never'),
                    ],
                    onChanged: readOnly
                        ? null
                        : (next) {
                            if (next != null) {
                              setState(() {
                                _dirty = true;
                                _notifyMode = next;
                              });
                            }
                          },
                  ),
                ),
              ),
            ],
          ),
        ] else if (activeAgent != null) ...[
          Container(
            padding: const EdgeInsets.all(10),
            decoration: BoxDecoration(
              color: colors.card,
              borderRadius: AppRadii.radiusMd,
              border: Border.all(color: colors.hairline),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: [
                    StatusBadge(
                      label: 'Tools: ${activeAgent.toolProfile}',
                      tone: AppTone.neutral,
                    ),
                    StatusBadge(
                      label: 'Approval: ${activeAgent.approvalMode}',
                      tone: AppTone.info,
                    ),
                  ],
                ),
                const SizedBox(height: 6),
                Text(
                  'Workers spawned by Assistant cannot exceed these ceilings.',
                  style: AppTypography.caption(colors.mutedForeground),
                ),
              ],
            ),
          ),
        ],
        const SizedBox(height: AppSpacing.lg),
        Row(
          children: [
            Expanded(
              child: Text(
                'Instructions',
                style: Theme.of(context).textTheme.labelMedium?.copyWith(
                  color: colors.foregroundStrong,
                  fontWeight: FontWeight.w500,
                ),
              ),
            ),
            if (!readOnly)
              TextButton.icon(
                key: const Key('inspector-write-instructions-ai-btn'),
                style: AppButtonStyles.compactText(context),
                onPressed: _saving
                    ? null
                    : () async {
                        final roleLabel = activeRole != null
                            ? activeRole.title
                            : (activeAgent?.name ?? 'this worker');
                        final workerRole =
                            activeRole?.id ??
                            activeAgent?.workerType ??
                            (activeAgent?.isOrchestrator == true
                                ? 'orchestrator'
                                : activeAgent?.name);
                        final generated =
                            await showGenerateWorkerInstructionsDialog(
                              context,
                              controller: widget.controller,
                              roleLabel: roleLabel,
                              workerRole: workerRole,
                              existingInstructions: _instructionsCtrl.text,
                              provider: _provider,
                              model: _model,
                            );
                        if (generated != null && mounted) {
                          setState(() {
                            _instructionsCtrl.text = generated;
                            _dirty = true;
                          });
                        }
                      },
                icon: const Icon(Icons.auto_fix_high_outlined, size: 14),
                label: const Text('Write with AI'),
              ),
          ],
        ),
        const SizedBox(height: 6),
        TextField(
          key: const Key('inspector-instructions-input'),
          controller: _instructionsCtrl,
          onChanged: (_) => _dirty = true,
          readOnly: readOnly,
          minLines: 5,
          maxLines: 10,
          style: AppTypography.monoStyle(13.0),
          decoration: const InputDecoration(
            hintText: 'Inherits workspace/role default instructions.',
          ),
        ),
        if (activeAgent != null) ...[
          const SizedBox(height: AppSpacing.md),
          TapSurface(
            borderRadius: AppRadii.radiusSm,
            onTap: () => setState(() => _limitsExpanded = !_limitsExpanded),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 2, vertical: 6),
              child: Row(
                children: [
                  ChevronIcon.disclosure(
                    expanded: _limitsExpanded,
                    size: 15,
                    color: colors.mutedForeground,
                  ),
                  const SizedBox(width: 4),
                  Text(
                    'Limits & budget',
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w500,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
            ),
          ),
          if (_limitsExpanded) ...[
            const SizedBox(height: AppSpacing.xs),
            Field(
              label: 'Max cost (USD)',
              child: TextField(
                controller: _maxCostCtrl,
                onChanged: (_) => _dirty = true,
                readOnly: readOnly,
                style: AppTypography.monoStyle(13.0),
                decoration: const InputDecoration(hintText: 'unlimited'),
              ),
            ),
            const SizedBox(height: AppSpacing.sm),
            Row(
              children: [
                Expanded(
                  child: Field(
                    label: 'Concurrency',
                    child: TextField(
                      controller: _maxConcCtrl,
                      onChanged: (_) => _dirty = true,
                      readOnly: readOnly,
                      style: AppTypography.monoStyle(13.0),
                      decoration: const InputDecoration(hintText: 'default'),
                    ),
                  ),
                ),
                const SizedBox(width: AppSpacing.sm),
                Expanded(
                  child: Field(
                    label: 'Deadline (secs)',
                    child: TextField(
                      controller: _deadlineCtrl,
                      onChanged: (_) => _dirty = true,
                      readOnly: readOnly,
                      style: AppTypography.monoStyle(13.0),
                      decoration: const InputDecoration(hintText: 'none'),
                    ),
                  ),
                ),
              ],
            ),
          ],
        ],
        if (readOnly && activeAgent != null && !activeAgent.isOrchestrator) ...[
          const SizedBox(height: AppSpacing.md),
          OutlinedButton.icon(
            style: AppButtonStyles.compactDestructive(context),
            onPressed: () async {
              final ok = await showConfirmDialog(
                context,
                title: 'Delete stopped worker?',
                message: 'Delete "${activeAgent.name}" and its saved sessions?',
                confirmLabel: 'Delete',
              );
              if (ok && mounted) {
                await widget.controller.deleteAgent(activeAgent.id);
              }
            },
            icon: const Icon(Icons.delete_outline, size: 15),
            label: const Text('Delete worker'),
          ),
        ],
        if (activeRole != null) ...[
          const SizedBox(height: AppSpacing.lg),
          FilledButton(
            key: const Key('inspector-save-behaviors-button'),
            onPressed: _saving ? null : () => unawaited(_saveRole(activeRole)),
            child: Text(_saving ? 'Saving…' : 'Save role defaults'),
          ),
          if (activeRole.builtin) ...[
            const SizedBox(height: 8),
            OutlinedButton(
              onPressed: _saving
                  ? null
                  : () => unawaited(_resetRole(activeRole)),
              child: const Text('Reset defaults'),
            ),
          ],
        ] else if (!readOnly && activeAgent != null) ...[
          const SizedBox(height: AppSpacing.lg),
          FilledButton(
            key: const Key('inspector-save-behaviors-button'),
            onPressed: _saving
                ? null
                : () => unawaited(_saveAgent(activeAgent)),
            child: Text(_saving ? 'Saving…' : 'Save behaviors'),
          ),
          if (roleDefaultTarget != null && roleDefaultTarget.isNotEmpty) ...[
            const SizedBox(height: 8),
            OutlinedButton(
              onPressed: _saving
                  ? null
                  : () => unawaited(_saveAsRoleDefault(activeAgent)),
              child: Text(
                activeAgent.isOrchestrator
                    ? 'Save as Assistant default'
                    : 'Save as ${friendlyWorkerRole(roleDefaultTarget)} default',
              ),
            ),
          ],
        ],
      ],
    );
  }
}
