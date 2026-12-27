import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/widgets/app_icons.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/field.dart';
import '../../../ui/widgets/select.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../hub_controller.dart';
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
            style: AppTypography.monoStyle(13.0),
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
                    fontSize: 13.5,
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
              style: AppTypography.monoStyle(13.0),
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

