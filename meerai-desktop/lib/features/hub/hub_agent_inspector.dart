import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/format/relative_time.dart';
import '../../ui/shared/brain_panel.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/field.dart';
import '../../ui/widgets/segmented_control.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';
import 'hub_controller.dart';
import 'hub_dialogs.dart';
import 'hub_inline_cards.dart';
import 'hub_settings_sections.dart';

enum HubInspectorTab { sessions, behaviors, memory }

class HubAgentInspectorPanel extends StatefulWidget {
  const HubAgentInspectorPanel({
    super.key,
    required this.controller,
    required this.agent,
    required this.tab,
    required this.onTabChanged,
    required this.onClose,
  });

  final HubController controller;
  final HubAgent agent;
  final HubInspectorTab tab;
  final ValueChanged<HubInspectorTab> onTabChanged;
  final VoidCallback onClose;

  @override
  State<HubAgentInspectorPanel> createState() => _HubAgentInspectorPanelState();
}

class _HubAgentInspectorPanelState extends State<HubAgentInspectorPanel> {
  String _memoryViewScope = '';

  String get _defaultMemoryScope {
    final wt = widget.agent.workerType?.trim() ?? '';
    if (!widget.agent.isOrchestrator && wt.isNotEmpty) {
      return 'worker_type:$wt';
    }
    return 'workspace';
  }

  String get _effectiveMemoryScope {
    if (widget.agent.isOrchestrator) return 'workspace';
    if (_memoryViewScope == 'workspace' ||
        _memoryViewScope == _defaultMemoryScope) {
      return _memoryViewScope;
    }
    return _defaultMemoryScope;
  }

  @override
  void initState() {
    super.initState();
    _memoryViewScope = _defaultMemoryScope;
    unawaited(widget.controller.loadMemories(scope: _effectiveMemoryScope));
    unawaited(widget.controller.loadProviders());
  }

  @override
  void didUpdateWidget(covariant HubAgentInspectorPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.agent.id != widget.agent.id) {
      _memoryViewScope = _defaultMemoryScope;
      unawaited(widget.controller.loadMemories(scope: _effectiveMemoryScope));
    } else if (oldWidget.tab != widget.tab &&
        widget.tab == HubInspectorTab.memory) {
      unawaited(widget.controller.loadMemories(scope: _effectiveMemoryScope));
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final agent = widget.agent;
    final roleLabel = agent.isOrchestrator
        ? 'Assistant'
        : friendlyWorkerRole(agent.workerType);
    final (statusLabel, statusTone, pulse) = friendlyWorkerStatus(
      agent.isTerminated ? 'terminated' : agent.state,
    );

    return Container(
      key: const Key('hub-agent-inspector'),
      color: Colors.transparent,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 40,
            padding: const EdgeInsets.fromLTRB(AppSpacing.md, 4, AppSpacing.md, 0),
            color: Colors.transparent,
            child: Row(
              children: [
                Icon(
                  agent.isOrchestrator
                      ? Icons.auto_awesome_outlined
                      : Icons.smart_toy_outlined,
                  size: 16,
                  color: colors.mutedForeground,
                ),
                const SizedBox(width: 7),
                Expanded(
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        agent.isOrchestrator ? 'Assistant' : agent.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 6),
                Flexible(
                  child: StatusBadge(
                    label: agent.isOrchestrator
                        ? statusLabel
                        : '$roleLabel · $statusLabel',
                    tone: statusTone,
                    pulse: pulse,
                  ),
                ),
                const SizedBox(width: 4),
                IconButton(
                  key: const Key('close-agent-inspector-button'),
                  tooltip: 'Close',
                  onPressed: widget.onClose,
                  icon: const Icon(Icons.close, size: 16),
                  constraints: const BoxConstraints.tightFor(
                    width: 28,
                    height: 28,
                  ),
                  padding: EdgeInsets.zero,
                ),
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(
              AppSpacing.sm,
              AppSpacing.sm,
              AppSpacing.sm,
              AppSpacing.xs,
            ),
            child: SegmentedControl<HubInspectorTab>(
              value: widget.tab,
              onChanged: (next) {
                widget.onTabChanged(next);
                if (next == HubInspectorTab.memory) {
                  unawaited(
                    widget.controller.loadMemories(
                      scope: _effectiveMemoryScope,
                    ),
                  );
                }
              },
              options: const [
                SegmentOption(
                  value: HubInspectorTab.sessions,
                  label: 'Sessions',
                ),
                SegmentOption(
                  value: HubInspectorTab.behaviors,
                  label: 'Behaviors',
                ),
                SegmentOption(
                  value: HubInspectorTab.memory,
                  label: 'Memory',
                ),
              ],
            ),
          ),
          Expanded(
            child: switch (widget.tab) {
              HubInspectorTab.sessions => _SessionsTab(
                controller: widget.controller,
                agent: agent,
              ),
              HubInspectorTab.behaviors => _BehaviorsTab(
                controller: widget.controller,
                agent: agent,
              ),
              HubInspectorTab.memory => _MemoryTab(
                controller: widget.controller,
                agent: agent,
                defaultScope: _defaultMemoryScope,
                activeScope: _effectiveMemoryScope,
                onScopeChanged: (scope) {
                  setState(() => _memoryViewScope = scope);
                  unawaited(widget.controller.loadMemories(scope: scope));
                },
              ),
            },
          ),
        ],
      ),
    );
  }
}

class _SessionsTab extends StatelessWidget {
  const _SessionsTab({required this.controller, required this.agent});

  final HubController controller;
  final HubAgent agent;

  Future<void> _removeSession(
    BuildContext context,
    HubThreadSummary thread,
    String title,
  ) async {
    final wt = agent.workerType?.trim() ?? '';
    final choice = await showHubRemoveSessionDialog(
      context,
      title: title,
      isWorker: !agent.isOrchestrator,
      workerRoleLabel: friendlyWorkerRole(wt),
      workerScope: (!agent.isOrchestrator && wt.isNotEmpty)
          ? 'worker_type:$wt'
          : null,
    );
    if (choice == null) return;
    if (choice.action == HubRemoveSessionAction.summarizeAndDelete) {
      await controller.summarizeAndDeleteThread(
        thread.sessionId,
        focus: choice.focus,
        scope: choice.scope,
      );
    } else {
      await controller.deleteThreadInWorkspace(
        agent.workspace,
        thread.sessionId,
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final sessions = controller.threadsForAgent(agent.id);
    final activeSid = controller.activeSessionId;

    final headerRow = Padding(
      padding: const EdgeInsets.fromLTRB(
        AppSpacing.md,
        AppSpacing.md,
        AppSpacing.md,
        0,
      ),
      child: Row(
        children: [
          Expanded(
            child: Text(
              'Sessions (${sessions.length})',
              style: const TextStyle(
                fontSize: 13,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          if (!agent.isTerminated)
            FilledButton.icon(
              key: const Key('inspector-new-session-button'),
              style: AppButtonStyles.compactFilled(context),
              onPressed: () => unawaited(
                controller.createNewChat(
                  workspace: agent.workspace,
                  agentId: agent.id,
                ),
              ),
              icon: const Icon(Icons.add, size: 14),
              label: const Text('New session'),
            ),
        ],
      ),
    );

    if (sessions.isEmpty) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          headerRow,
          Expanded(
            child: SidebarEmptyState(
              icon: Icons.chat_bubble_outline,
              title: 'No sessions yet',
              description: agent.isTerminated
                  ? 'No saved sessions for this helper.'
                  : 'Start a session to begin chatting.',
            ),
          ),
        ],
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        headerRow,
        const SizedBox(height: AppSpacing.sm),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.fromLTRB(
              AppSpacing.md,
              0,
              AppSpacing.md,
              AppSpacing.md,
            ),
            children: [
              for (var i = 0; i < sessions.length; i++)
                Builder(
                  builder: (context) {
                    final thread = sessions[i];
                    final title = (thread.title?.trim().isNotEmpty == true)
                        ? thread.title!.trim()
                        : 'Chat ${i + 1}';
                    final isSelected = thread.sessionId == activeSid;
                    final timeLabel = formatRelativeTime(
                      thread.updatedAtMs,
                    );
                    return _InspectorSessionRow(
                      title: title,
                      timeLabel: timeLabel,
                      isInternalOps: thread.isInternalOps,
                      selected: isSelected,
                      onTap: () => unawaited(
                        controller.selectWorkspaceThread(
                          agent.workspace,
                          thread.sessionId,
                          agentId: agent.id,
                        ),
                      ),
                      onDelete: () =>
                          unawaited(_removeSession(context, thread, title)),
                    );
                  },
                ),
            ],
          ),
        ),
      ],
    );
  }
}

class _InspectorSessionRow extends StatefulWidget {
  const _InspectorSessionRow({
    required this.title,
    required this.timeLabel,
    required this.isInternalOps,
    required this.selected,
    required this.onTap,
    required this.onDelete,
  });

  final String title;
  final String timeLabel;
  final bool isInternalOps;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback onDelete;

  @override
  State<_InspectorSessionRow> createState() => _InspectorSessionRowState();
}

class _InspectorSessionRowState extends State<_InspectorSessionRow> {
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 2),
      child: TapSurface(
        borderRadius: AppRadii.radiusMd,
        selected: widget.selected,
        selectedColor: colors.sidebarAccent,
        tooltip: widget.title,
        onHoverChanged: (v) => setState(() => _hovered = v),
        onTap: widget.onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Flexible(
                          child: Text(
                            widget.title,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 13,
                              fontWeight: widget.selected
                                  ? FontWeight.w600
                                  : FontWeight.w400,
                              color: colors.foreground,
                            ),
                          ),
                        ),
                        if (widget.isInternalOps) ...[
                          const SizedBox(width: 6),
                          const StatusBadge(
                            label: 'Ops',
                            tone: AppTone.info,
                          ),
                        ],
                      ],
                    ),
                    if (widget.timeLabel.isNotEmpty) ...[
                      const SizedBox(height: 1),
                      Text(
                        widget.timeLabel,
                        style: TextStyle(
                          fontSize: 11.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
              AnimatedOpacity(
                duration: const Duration(milliseconds: 120),
                opacity: (_hovered || widget.selected) ? 1.0 : 0.0,
                child: IgnorePointer(
                  ignoring: !(_hovered || widget.selected),
                  child: IconButton(
                    tooltip: 'Delete conversation',
                    onPressed: widget.onDelete,
                    icon: Icon(
                      Icons.delete_outline,
                      size: 14.5,
                      color: colors.mutedForeground,
                    ),
                    constraints: const BoxConstraints.tightFor(
                      width: 24,
                      height: 24,
                    ),
                    padding: EdgeInsets.zero,
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _BehaviorsTab extends StatefulWidget {
  const _BehaviorsTab({required this.controller, required this.agent});

  final HubController controller;
  final HubAgent agent;

  @override
  State<_BehaviorsTab> createState() => _BehaviorsTabState();
}

class _BehaviorsTabState extends State<_BehaviorsTab> {
  final _instructionsCtrl = TextEditingController();
  final _tempCtrl = TextEditingController();
  final _maxCostCtrl = TextEditingController();
  final _maxConcCtrl = TextEditingController();
  final _deadlineCtrl = TextEditingController();
  String? _provider;
  String? _model;
  String? _effort;
  String _approvalMode = 'ask';
  String _toolProfile = 'full';
  String _isolation = 'shared_lock';
  String _notifyMode = 'always';
  String? _syncedAgentId;
  String? _syncedSnapshot;
  bool _dirty = false;
  bool _saving = false;
  bool _advancedExpanded = false;

  @override
  void dispose() {
    _instructionsCtrl.dispose();
    _tempCtrl.dispose();
    _maxCostCtrl.dispose();
    _maxConcCtrl.dispose();
    _deadlineCtrl.dispose();
    super.dispose();
  }

  String _snapshotOf(HubAgent a) =>
      '${a.id}|${a.instructions}|${a.provider}|${a.model}|${a.effort}|${a.temperature}|${a.approvalMode}|${a.toolProfile}|${a.workspaceIsolation}|${a.notifyManager}|${a.maxCostUsd}|${a.maxConcurrency}|${a.runDeadlineSecs}';

  void _syncFromAgent() {
    final agent = widget.agent;
    final snap = _snapshotOf(agent);
    if (_syncedAgentId == agent.id && (_dirty || _syncedSnapshot == snap)) {
      return;
    }
    _syncedAgentId = agent.id;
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

  Future<void> _save() async {
    if (_saving || widget.agent.isTerminated) return;
    final rawTemp = _tempCtrl.text.trim();
    double? temperature;
    if (rawTemp.isNotEmpty) {
      final parsed = double.tryParse(rawTemp);
      if (parsed == null || !parsed.isFinite || parsed < 0 || parsed > 2) {
        widget.controller.showError('Temperature must be a number from 0 to 2.');
        return;
      }
      temperature = parsed;
    }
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
      widget.controller.showError('Deadline must be a positive number of seconds.');
      return;
    }
    setState(() => _saving = true);
    try {
      final ok = await widget.controller.updateAgentBehavior(
        widget.agent.id,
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
        approvalMode: widget.agent.isOrchestrator ? null : _approvalMode,
        toolProfile: widget.agent.isOrchestrator ? null : _toolProfile,
        workspaceIsolation: widget.agent.isOrchestrator ? null : _isolation,
        notifyManager: widget.agent.isOrchestrator ? null : _notifyMode,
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

  Future<void> _saveAsRoleDefault() async {
    if (_saving) return;
    final targetType = widget.agent.isOrchestrator
        ? 'orchestrator'
        : (widget.agent.workerType ?? '');
    if (targetType.isEmpty) return;
    setState(() => _saving = true);
    try {
      await widget.controller.saveWorkerTypePrompt(
        targetType,
        _instructionsCtrl.text,
      );
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    _syncFromAgent();
    final agent = widget.agent;
    final readOnly = agent.isTerminated;
    final providers =
        widget.controller.providersCatalog?.providers ??
        const <ProviderSummary>[];
    final models =
        (widget.controller.providersCatalog?.models ?? const <ModelItem>[])
            .where((m) => _provider == null || m.provider == _provider)
            .toList(growable: false);
    final roleDefaultTarget = agent.isOrchestrator
        ? 'orchestrator'
        : agent.workerType;

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        if (readOnly && !agent.isOrchestrator) ...[
          OutlinedButton.icon(
            style: AppButtonStyles.compactDestructive(context),
            onPressed: () async {
              final ok = await showConfirmDialog(
                context,
                title: 'Delete stopped helper?',
                message: 'Delete "${agent.name}" and its saved sessions?',
                confirmLabel: 'Delete',
              );
              if (ok && mounted) {
                await widget.controller.deleteAgent(agent.id);
              }
            },
            icon: const Icon(Icons.delete_outline, size: 15),
            label: const Text('Delete helper'),
          ),
          const SizedBox(height: AppSpacing.md),
        ],
        if (!readOnly) ...[
          Row(
            children: [
              if (agent.isPaused)
                FilledButton.icon(
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: () =>
                      unawaited(widget.controller.resumeAgent(agent.id)),
                  icon: const Icon(Icons.play_arrow, size: 15),
                  label: const Text('Resume'),
                )
              else
                OutlinedButton.icon(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: () =>
                      unawaited(widget.controller.pauseAgent(agent.id)),
                  icon: const Icon(Icons.pause, size: 15),
                  label: const Text('Pause'),
                ),
              if (!agent.isOrchestrator) ...[
                const SizedBox(width: 8),
                OutlinedButton.icon(
                  style: AppButtonStyles.compactDestructive(context),
                  onPressed: () async {
                    final ok = await showConfirmDialog(
                      context,
                      title: 'Stop helper?',
                      message: 'Stop "${agent.name}" and end active tasks?',
                      confirmLabel: 'Stop',
                    );
                    if (ok) {
                      await widget.controller.terminateWorker(agent.id);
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
        Field(
          label: 'Instructions',
          child: TextField(
            key: const Key('inspector-instructions-input'),
            controller: _instructionsCtrl,
            onChanged: (_) => _dirty = true,
            readOnly: readOnly,
            minLines: 5,
            maxLines: 10,
            style: AppTypography.monoStyle(12),
            decoration: const InputDecoration(
              hintText: 'Inherits workspace/role default instructions.',
            ),
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        Text(
          'MODEL',
          style: AppTypography.sectionLabelStyle(
            AppColors.of(context).mutedForeground,
          ),
        ),
        const SizedBox(height: AppSpacing.xs),
        Field(
          label: 'Provider override',
          child: Select<String>(
            value: _provider ?? '',
            options: [
              const SelectOption(value: '', label: 'Workspace default'),
              for (final p in providers)
                SelectOption(value: p.id, label: p.displayName),
            ],
            onChanged: readOnly
                ? null
                : (next) {
                    final resolved = (next == null || next.isEmpty) ? null : next;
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
          child: Select<String>(
            value: _model ?? '',
            options: [
              const SelectOption(value: '', label: 'Workspace default'),
              for (final m in models)
                SelectOption(value: m.id, label: m.displayName),
            ],
            onChanged: readOnly
                ? null
                : (next) => setState(
                    () => _model = (next == null || next.isEmpty) ? null : next,
                  ),
          ),
        ),
        const SizedBox(height: AppSpacing.sm),
        Field(
          label: 'Effort',
          child: Select<String>(
            value: _effort ?? '',
            options: [
              const SelectOption(value: '', label: 'Default'),
              for (final eff in hubEffortOptions)
                SelectOption(value: eff, label: eff),
            ],
            onChanged: readOnly
                ? null
                : (next) => setState(
                    () =>
                        _effort = (next == null || next.isEmpty) ? null : next,
                  ),
          ),
        ),
        if (!agent.isOrchestrator) ...[
          const SizedBox(height: AppSpacing.lg),
          Text(
            'AUTONOMY & TOOLS',
            style: AppTypography.sectionLabelStyle(
              AppColors.of(context).mutedForeground,
            ),
          ),
          const SizedBox(height: AppSpacing.xs),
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
                              setState(() => _toolProfile = next);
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
                      SelectOption(value: 'ask', label: 'ask'),
                      SelectOption(value: 'auto', label: 'auto'),
                      SelectOption(value: 'plan', label: 'plan'),
                    ],
                    onChanged: readOnly
                        ? null
                        : (next) {
                            if (next != null) {
                              setState(() => _approvalMode = next);
                            }
                          },
                  ),
                ),
              ),
            ],
          ),
        ],
        const SizedBox(height: AppSpacing.md),
        TapSurface(
          borderRadius: AppRadii.radiusSm,
          onTap: () => setState(() => _advancedExpanded = !_advancedExpanded),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 2, vertical: 6),
            child: Row(
              children: [
                ChevronIcon.disclosure(
                  expanded: _advancedExpanded,
                  size: 15,
                  color: AppColors.of(context).mutedForeground,
                ),
                const SizedBox(width: 4),
                Text(
                  'Advanced options',
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w500,
                    color: AppColors.of(context).mutedForeground,
                  ),
                ),
              ],
            ),
          ),
        ),
        if (_advancedExpanded) ...[
          const SizedBox(height: AppSpacing.xs),
          Field(
            label: 'Temperature',
            child: TextField(
              controller: _tempCtrl,
              onChanged: (_) => _dirty = true,
              readOnly: readOnly,
              style: AppTypography.monoStyle(12),
              decoration: const InputDecoration(hintText: 'default'),
            ),
          ),
          const SizedBox(height: AppSpacing.sm),
          Field(
            label: 'Max cost (USD)',
            child: TextField(
              controller: _maxCostCtrl,
              onChanged: (_) => _dirty = true,
              readOnly: readOnly,
              style: AppTypography.monoStyle(12),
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
                    style: AppTypography.monoStyle(12),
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
                    style: AppTypography.monoStyle(12),
                    decoration: const InputDecoration(hintText: 'none'),
                  ),
                ),
              ),
            ],
          ),
          if (!agent.isOrchestrator) ...[
            const SizedBox(height: AppSpacing.sm),
            Row(
              children: [
                Expanded(
                  child: Field(
                    label: 'Isolation',
                    child: Select<String>(
                      value: _isolation,
                      options: const [
                        SelectOption(
                          value: 'shared_lock',
                          label: 'Shared lock',
                        ),
                        SelectOption(
                          value: 'git_worktree',
                          label: 'Git worktree',
                        ),
                      ],
                      onChanged: readOnly
                          ? null
                          : (next) {
                              if (next != null) {
                                setState(() => _isolation = next);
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
                                setState(() => _notifyMode = next);
                              }
                            },
                    ),
                  ),
                ),
              ],
            ),
          ],
        ],
        if (readOnly && !agent.isOrchestrator) ...[
          OutlinedButton.icon(
            style: AppButtonStyles.compactDestructive(context),
            onPressed: () async {
              final ok = await showConfirmDialog(
                context,
                title: 'Delete stopped helper?',
                message: 'Delete "${agent.name}" and its saved sessions?',
                confirmLabel: 'Delete',
              );
              if (ok && mounted) {
                await widget.controller.deleteAgent(agent.id);
              }
            },
            icon: const Icon(Icons.delete_outline, size: 15),
            label: const Text('Delete helper'),
          ),
          const SizedBox(height: AppSpacing.md),
        ],
        if (!readOnly) ...[
          const SizedBox(height: AppSpacing.lg),
          FilledButton(
            key: const Key('inspector-save-behaviors-button'),
            onPressed: _saving ? null : _save,
            child: Text(_saving ? 'Saving…' : 'Save behaviors'),
          ),
          if (roleDefaultTarget != null && roleDefaultTarget.isNotEmpty) ...[
            const SizedBox(height: 8),
            OutlinedButton(
              onPressed: _saving ? null : () => unawaited(_saveAsRoleDefault()),
              child: Text(
                agent.isOrchestrator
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

class _MemoryTab extends StatefulWidget {
  const _MemoryTab({
    required this.controller,
    required this.agent,
    required this.defaultScope,
    required this.activeScope,
    required this.onScopeChanged,
  });

  final HubController controller;
  final HubAgent agent;
  final String defaultScope;
  final String activeScope;
  final ValueChanged<String> onScopeChanged;

  @override
  State<_MemoryTab> createState() => _MemoryTabState();
}

class _MemoryTabState extends State<_MemoryTab> {
  String _kind = 'fact';
  final _titleCtrl = TextEditingController();
  final _bodyCtrl = TextEditingController();
  final _searchCtrl = TextEditingController();
  bool _saving = false;
  bool _compacting = false;

  @override
  void dispose() {
    _titleCtrl.dispose();
    _bodyCtrl.dispose();
    _searchCtrl.dispose();
    super.dispose();
  }

  Future<void> _add() async {
    if (_saving) return;
    final title = _titleCtrl.text.trim();
    final body = _bodyCtrl.text.trim();
    if (title.isEmpty || body.isEmpty) return;
    setState(() => _saving = true);
    try {
      final ok = await widget.controller.saveMemory(
        scope: widget.activeScope,
        kind: _kind,
        title: title,
        body: body,
      );
      if (ok && mounted) {
        _titleCtrl.clear();
        _bodyCtrl.clear();
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  Future<void> _compact() async {
    if (_compacting) return;
    final ok = await showConfirmDialog(
      context,
      title: 'Summarize notes?',
      message:
          'Condense unpinned notes in this memory scope into a shorter summary?',
      confirmLabel: 'Summarize',
    );
    if (!ok || !mounted) return;
    setState(() => _compacting = true);
    try {
      await widget.controller.compactMemories(widget.activeScope);
    } finally {
      if (mounted) setState(() => _compacting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final q = _searchCtrl.text.trim().toLowerCase();
    final allMemories = widget.controller.memoriesForScope(widget.activeScope);
    final memories = q.isEmpty
        ? allMemories
        : allMemories
              .where(
                (m) =>
                    m.title.toLowerCase().contains(q) ||
                    m.body.toLowerCase().contains(q) ||
                    m.kind.toLowerCase().contains(q),
              )
              .toList(growable: false);
    final byId = {for (final m in memories) m.id: m};
    final isWorkerWithOwnScope =
        !widget.agent.isOrchestrator && widget.defaultScope != 'workspace';
    final roleLabel = friendlyWorkerRole(widget.agent.workerType);

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        if (isWorkerWithOwnScope) ...[
          Select<String>(
            key: const Key('inspector-memory-scope-select'),
            value: widget.activeScope,
            options: [
              SelectOption(
                value: widget.defaultScope,
                label: '$roleLabel memory',
              ),
              const SelectOption(
                value: 'workspace',
                label: 'Hub Brain (workspace)',
              ),
            ],
            onChanged: (next) {
              if (next != null) widget.onScopeChanged(next);
            },
          ),
          const SizedBox(height: AppSpacing.sm),
        ],
        TextField(
          controller: _searchCtrl,
          onChanged: (_) => setState(() {}),
          decoration: const InputDecoration(
            hintText: 'Filter notes…',
            prefixIcon: Icon(Icons.search, size: 15),
          ),
        ),
        const SizedBox(height: AppSpacing.sm),
        BrainPanel(
          showHeader: false,
          title: 'Memory',
          description: '',
          emptyMessage: widget.activeScope == 'workspace'
              ? 'No notes saved in Hub Brain yet.'
              : 'No notes saved for $roleLabel yet.',
          entries: [for (final m in memories) BrainMemoryEntry.fromHub(m)],
          onPin: (entry) {
            final memory = byId[entry.id];
            if (memory != null) {
              unawaited(widget.controller.pinMemory(memory, !memory.pinned));
            }
          },
          onEdit: (entry) {
            final memory = byId[entry.id];
            if (memory != null) {
              unawaited(
                showEditHubMemoryDialog(
                  context,
                  controller: widget.controller,
                  memory: memory,
                ),
              );
            }
          },
          onDelete: (entry) async {
            final memory = byId[entry.id];
            if (memory == null) return;
            final ok = await showConfirmDialog(
              context,
              title: 'Delete note?',
              message: 'Delete "${memory.title}"?',
              confirmLabel: 'Delete',
            );
            if (ok) await widget.controller.deleteMemory(memory);
          },
          footer: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Row(
                children: [
                  SizedBox(
                    width: 112,
                    child: Select<String>(
                      value: _kind,
                      options: [
                        for (final k in brainMemoryKinds)
                          SelectOption(value: k, label: k),
                      ],
                      onChanged: (next) {
                        if (next != null) setState(() => _kind = next);
                      },
                    ),
                  ),
                  const Spacer(),
                  OutlinedButton(
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: _compacting ? null : _compact,
                    child: Text(_compacting ? 'Summarizing…' : 'Summarize'),
                  ),
                ],
              ),
              const SizedBox(height: 6),
              TextField(
                key: const Key('inspector-memory-title-input'),
                controller: _titleCtrl,
                decoration: const InputDecoration(hintText: 'Title'),
              ),
              const SizedBox(height: 6),
              TextField(
                key: const Key('inspector-memory-body-input'),
                controller: _bodyCtrl,
                minLines: 2,
                maxLines: 4,
                decoration: const InputDecoration(hintText: 'Note'),
              ),
              const SizedBox(height: 6),
              Align(
                alignment: Alignment.centerRight,
                child: FilledButton(
                  key: const Key('inspector-memory-add-button'),
                  style: AppButtonStyles.compactFilled(context),
                  onPressed: _saving ? null : () => unawaited(_add()),
                  child: Text(_saving ? 'Adding…' : 'Add note'),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
