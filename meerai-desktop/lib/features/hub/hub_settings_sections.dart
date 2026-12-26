import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/widgets/app_card.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/field.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/list_row.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/settings_group.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/app_switch.dart';
import '../../ui/widgets/switch_row.dart';
import '../../ui/widgets/tap_surface.dart';
import 'hub_controller.dart';

const List<String> hubEffortOptions = [
  'low',
  'medium',
  'high',
  'extrahigh',
  'max',
];

const List<(String label, String spec)> hubSchedulePresets = [
  ('Every hour', '0 * * * *'),
  ('Every day at 9:00', '0 9 * * *'),
  ('Weekdays at 9:00', '0 9 * * 1-5'),
  ('Every Monday at 9:00', '0 9 * * 1'),
];

const Map<String, String> _weekdayNames = {
  '0': 'Sunday',
  '1': 'Monday',
  '2': 'Tuesday',
  '3': 'Wednesday',
  '4': 'Thursday',
  '5': 'Friday',
  '6': 'Saturday',
  '7': 'Sunday',
};

String formatHumanSchedule(String spec) {
  final normalized = spec.trim().replaceAll(RegExp(r'\s+'), ' ');
  if (normalized == '0 * * * *') return 'Every hour';
  final parts = normalized.split(' ');
  if (parts.length != 5) return normalized;
  final minuteRaw = parts[0];
  final hourRaw = parts[1];
  final dayOfMonth = parts[2];
  final month = parts[3];
  final dayOfWeek = parts[4];

  if (minuteRaw.startsWith('*/') &&
      hourRaw == '*' &&
      dayOfMonth == '*' &&
      month == '*' &&
      dayOfWeek == '*') {
    final step = int.tryParse(minuteRaw.substring(2));
    if (step != null && step > 0) {
      return step == 1 ? 'Every minute' : 'Every $step minutes';
    }
  }

  final minute = int.tryParse(minuteRaw);
  final hour = int.tryParse(hourRaw);
  if (minute != null &&
      hour != null &&
      minute >= 0 &&
      minute <= 59 &&
      hour >= 0 &&
      hour <= 23 &&
      dayOfMonth == '*' &&
      month == '*') {
    final timeStr = '$hour:${minute.toString().padLeft(2, '0')}';
    if (dayOfWeek == '*') return 'Every day at $timeStr';
    if (dayOfWeek == '1-5') return 'Weekdays at $timeStr';
    final dayName = _weekdayNames[dayOfWeek];
    if (dayName != null) return 'Every $dayName at $timeStr';
  }

  return normalized;
}

class HubModelDefaultsSection extends StatefulWidget {
  const HubModelDefaultsSection({super.key, required this.controller});

  final HubController controller;

  @override
  State<HubModelDefaultsSection> createState() =>
      _HubModelDefaultsSectionState();
}

class _HubModelDefaultsSectionState extends State<HubModelDefaultsSection> {
  final _tempCtrl = TextEditingController();
  String? _provider;
  String? _model;
  String? _effort;
  bool _applyToAgents = false;
  bool _saving = false;
  String? _tempError;
  String? _syncedWorkspace;
  bool _syncedCatalog = false;

  @override
  void dispose() {
    _tempCtrl.dispose();
    super.dispose();
  }

  void _sync() {
    final ws = widget.controller.currentWorkspace;
    final cat = widget.controller.catalog;
    if (ws == null) return;
    final workspaceChanged = _syncedWorkspace != ws.workspace;
    final catalogArrived = !_syncedCatalog && cat != null;
    if (!workspaceChanged && !catalogArrived) return;
    _syncedWorkspace = ws.workspace;
    _syncedCatalog = cat != null;
    _provider = cat?.defaultProvider ?? ws.defaultProvider;
    _model = cat?.defaultModel ?? ws.defaultModel;
    _effort = cat?.defaultEffort ?? ws.defaultEffort;
    _tempCtrl.text = cat?.defaultTemperature?.toString() ?? '';
    _tempError = null;
  }

  Future<void> _save() async {
    if (_saving) return;
    final rawTemp = _tempCtrl.text.trim();
    double? temperature;
    if (rawTemp.isNotEmpty) {
      final parsed = double.tryParse(rawTemp);
      if (parsed == null || !parsed.isFinite) {
        setState(() => _tempError = 'Enter a valid number (0 to 2).');
        return;
      }
      if (parsed < 0 || parsed > 2.0) {
        setState(() => _tempError = 'Must be between 0 and 2.');
        return;
      }
      temperature = parsed;
    }
    setState(() {
      _tempError = null;
      _saving = true;
    });
    try {
      await widget.controller.updateWorkspaceModels(
        provider: _provider,
        model: _model,
        effort: _effort,
        temperature: temperature,
        applyToAgents: _applyToAgents,
      );
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    _sync();
    final providers = List<ProviderSummary>.from(
      widget.controller.providersCatalog?.providers ??
          const <ProviderSummary>[],
    )..sort((a, b) {
        final aConf = a.configured ? 0 : 1;
        final bConf = b.configured ? 0 : 1;
        if (aConf != bConf) return aConf.compareTo(bConf);
        final byName = a.displayName.toLowerCase().compareTo(
          b.displayName.toLowerCase(),
        );
        return byName != 0 ? byName : a.id.compareTo(b.id);
      });
    final models =
        (widget.controller.providersCatalog?.models ?? const <ModelItem>[])
            .where((m) => _provider == null || m.provider == _provider)
            .toList(growable: false);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(
              child: Field(
                label: 'Provider',
                child: Select<String>(
                  value: _provider,
                  hint: 'Select provider',
                  options: [
                    for (final p in providers)
                      SelectOption(value: p.id, label: p.displayName),
                  ],
                  onChanged: (next) {
                    final nextModel = widget.controller.providersCatalog?.models
                        .where((m) => m.provider == next)
                        .map((m) => m.id)
                        .firstOrNull;
                    setState(() {
                      _provider = next;
                      _model = nextModel;
                    });
                  },
                ),
              ),
            ),
            const SizedBox(width: AppSpacing.md),
            Expanded(
              child: Field(
                label: 'Model',
                child: Select<String>(
                  value: _model,
                  hint: 'Select model',
                  options: [
                    for (final m in models)
                      SelectOption(value: m.id, label: m.displayName),
                  ],
                  onChanged: (next) => setState(() => _model = next),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.md),
        Row(
          children: [
            Expanded(
              child: Field(
                label: 'Effort',
                child: Select<String>(
                  value: _effort,
                  hint: 'Default',
                  options: [
                    for (final eff in hubEffortOptions)
                      SelectOption(value: eff, label: eff),
                  ],
                  onChanged: (next) => setState(() => _effort = next),
                ),
              ),
            ),
            const SizedBox(width: AppSpacing.md),
            Expanded(
              child: Field(
                label: 'Temperature',
                child: TextField(
                  controller: _tempCtrl,
                  onChanged: (_) {
                    if (_tempError != null) {
                      setState(() => _tempError = null);
                    }
                  },
                  style: AppTypography.monoStyle(12.5),
                  decoration: InputDecoration(
                    hintText: 'auto (0-2)',
                    errorText: _tempError,
                  ),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.md),
        Row(
          children: [
            Expanded(
              child: TapSurface(
                borderRadius: AppRadii.radiusSm,
                onTap: () =>
                    setState(() => _applyToAgents = !_applyToAgents),
                child: Row(
                  children: [
                    SizedBox(
                      width: 24,
                      height: 24,
                      child: Checkbox(
                        value: _applyToAgents,
                        onChanged: (v) =>
                            setState(() => _applyToAgents = v == true),
                      ),
                    ),
                    const SizedBox(width: 8),
                    const Flexible(
                      child: Text(
                        'Apply to existing helpers',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(fontSize: 13.5),
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(width: AppSpacing.sm),
            FilledButton(
              style: AppButtonStyles.fieldFilled(context),
              onPressed: _saving ? null : _save,
              child: Text(_saving ? 'Saving…' : 'Save defaults'),
            ),
          ],
        ),
      ],
    );
  }
}

class HubBudgetHoldSection extends StatefulWidget {
  const HubBudgetHoldSection({
    super.key,
    required this.controller,
    this.showHoldToggle = true,
  });

  final HubController controller;
  final bool showHoldToggle;

  @override
  State<HubBudgetHoldSection> createState() => _HubBudgetHoldSectionState();
}

class _HubBudgetHoldSectionState extends State<HubBudgetHoldSection> {
  final _budgetCtrl = TextEditingController();
  String _costWindow = 'lifetime';
  String? _syncedWorkspace;
  bool _syncedCatalog = false;
  String? _budgetError;
  bool _saving = false;

  @override
  void dispose() {
    _budgetCtrl.dispose();
    super.dispose();
  }

  Future<void> _saveBudget() async {
    if (_saving) return;
    final raw = _budgetCtrl.text.trim();
    double? amount;
    if (raw.isNotEmpty) {
      final parsed = double.tryParse(raw);
      if (parsed == null || !parsed.isFinite) {
        setState(() => _budgetError = 'Enter a valid amount.');
        return;
      }
      if (parsed < 0) {
        setState(() => _budgetError = 'Cannot be negative.');
        return;
      }
      amount = parsed;
    }
    setState(() {
      _budgetError = null;
      _saving = true;
    });
    try {
      await widget.controller.updateWorkspaceBudget(
        amount,
        costWindow: _costWindow,
      );
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final ws = widget.controller.currentWorkspace;
    final cat = widget.controller.catalog;
    if (ws != null &&
        (_syncedWorkspace != ws.workspace || (!_syncedCatalog && cat != null))) {
      _syncedWorkspace = ws.workspace;
      _syncedCatalog = cat != null;
      _budgetCtrl.text = cat?.maxCostUsd?.toString() ?? '';
      _costWindow = cat?.costWindow.isNotEmpty == true
          ? cat!.costWindow
          : 'lifetime';
      _budgetError = null;
    }
    final held = cat?.dispatchHeld == true;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: AppSpacing.md,
          runSpacing: AppSpacing.sm,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            ConstrainedBox(
              constraints: const BoxConstraints(minWidth: 160, maxWidth: 320),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    'Maximum spend (USD)',
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w500,
                      color: colors.foreground,
                    ),
                  ),
                  const SizedBox(height: 2),
                  Text(
                    'Leave empty for unlimited.',
                    style: Theme.of(context).textTheme.bodySmall,
                  ),
                ],
              ),
            ),
            SizedBox(
              width: 132,
              child: TextField(
                controller: _budgetCtrl,
                onChanged: (_) {
                  if (_budgetError != null) {
                    setState(() => _budgetError = null);
                  }
                },
                style: AppTypography.monoStyle(12.5),
                decoration: InputDecoration(
                  hintText: 'Unlimited',
                  errorText: _budgetError,
                ),
              ),
            ),
            SizedBox(
              width: 120,
              child: Select<String>(
                value: const ['lifetime', 'daily', 'monthly']
                        .contains(_costWindow)
                    ? _costWindow
                    : 'lifetime',
                options: const [
                  SelectOption(value: 'lifetime', label: 'Lifetime'),
                  SelectOption(value: 'daily', label: 'Daily'),
                  SelectOption(value: 'monthly', label: 'Monthly'),
                ],
                onChanged: (next) {
                  if (next != null) setState(() => _costWindow = next);
                },
              ),
            ),
            FilledButton(
              style: AppButtonStyles.fieldFilled(context),
              onPressed: _saving ? null : _saveBudget,
              child: Text(_saving ? 'Saving…' : 'Save limit'),
            ),
          ],
        ),
        if (widget.showHoldToggle) ...[
          const SizedBox(height: AppSpacing.md),
          SwitchRow(
            title: 'Accepting new tasks',
            subtitle: held
                ? 'Dispatch is paused. Queued work waits until resumed.'
                : 'Your Assistant can assign new tasks to helpers.',
            value: !held,
            onChanged: (active) =>
                widget.controller.updateWorkspaceHold(!active),
          ),
        ],
      ],
    );
  }
}

class HubNetworkPolicySection extends StatefulWidget {
  const HubNetworkPolicySection({super.key, required this.controller});

  final HubController controller;

  @override
  State<HubNetworkPolicySection> createState() =>
      _HubNetworkPolicySectionState();
}

class _HubNetworkPolicySectionState extends State<HubNetworkPolicySection> {
  final _allowlistCtrl = TextEditingController();
  String _networkMode = 'deny';
  String? _syncedWorkspace;
  bool _syncedCatalog = false;
  bool _saving = false;

  @override
  void dispose() {
    _allowlistCtrl.dispose();
    super.dispose();
  }

  Future<void> _saveNetwork() async {
    if (_saving) return;
    if (_networkMode == 'allow_all') {
      final confirmed = await showConfirmDialog(
        context,
        title: 'Allow full internet access?',
        message:
            'Allow agents in this workspace to connect to any external host?',
        confirmLabel: 'Allow all',
      );
      if (!confirmed || !mounted) return;
    }
    final hosts = _allowlistCtrl.text
        .split(',')
        .map((s) => s.trim())
        .where((s) => s.isNotEmpty)
        .toList(growable: false);
    setState(() => _saving = true);
    try {
      await widget.controller.updateWorkspaceNetwork(_networkMode, hosts);
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final ws = widget.controller.currentWorkspace;
    final cat = widget.controller.catalog;
    if (ws != null &&
        (_syncedWorkspace != ws.workspace || (!_syncedCatalog && cat != null))) {
      _syncedWorkspace = ws.workspace;
      _syncedCatalog = cat != null;
      _networkMode = cat?.networkMode ?? 'deny';
      _allowlistCtrl.text = (cat?.networkAllowlist ?? const []).join(', ');
    }

    return LayoutBuilder(
      builder: (context, constraints) {
        final stacked = constraints.maxWidth < 520;
        final modeField = Select<String>(
          value: const ['deny', 'allowlist', 'allow_all'].contains(_networkMode)
              ? _networkMode
              : 'deny',
          options: const [
            SelectOption(value: 'deny', label: 'Private (off)'),
            SelectOption(value: 'allowlist', label: 'Allowed domains'),
            SelectOption(value: 'allow_all', label: 'Full access'),
          ],
          onChanged: (next) {
            if (next != null) setState(() => _networkMode = next);
          },
        );
        final hostsField = TextField(
          controller: _allowlistCtrl,
          enabled: _networkMode == 'allowlist',
          style: AppTypography.monoStyle(12.5),
          decoration: const InputDecoration(
            hintText: 'Domains, e.g. api.github.com',
          ),
        );
        final saveBtn = FilledButton(
          style: AppButtonStyles.fieldFilled(context),
          onPressed: _saving ? null : _saveNetwork,
          child: Text(_saving ? 'Saving…' : 'Save'),
        );

        if (stacked) {
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              modeField,
              const SizedBox(height: AppSpacing.sm),
              hostsField,
              const SizedBox(height: AppSpacing.sm),
              Align(alignment: Alignment.centerRight, child: saveBtn),
            ],
          );
        }

        return Row(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            SizedBox(width: 196, child: modeField),
            const SizedBox(width: AppSpacing.sm),
            Expanded(child: hostsField),
            const SizedBox(width: AppSpacing.sm),
            saveBtn,
          ],
        );
      },
    );
  }
}

class HubBinariesSection extends StatefulWidget {
  const HubBinariesSection({super.key, required this.controller});

  final HubController controller;

  @override
  State<HubBinariesSection> createState() => _HubBinariesSectionState();
}

class _HubBinariesSectionState extends State<HubBinariesSection> {
  String? _busyBinaryId;

  Future<void> _install(String binaryId) async {
    if (_busyBinaryId != null) return;
    setState(() => _busyBinaryId = binaryId);
    try {
      await widget.controller.installWorkspaceBinary(binaryId);
    } finally {
      if (mounted) setState(() => _busyBinaryId = null);
    }
  }

  Future<void> _remove(String binaryId, String label) async {
    if (_busyBinaryId != null) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove $label?',
      message:
          'Remove "$label" from this workspace\'s .meerai/bin/ folder? The Hub cache copy stays intact.',
      confirmLabel: 'Remove',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() => _busyBinaryId = binaryId);
    try {
      await widget.controller.removeWorkspaceBinary(binaryId);
    } finally {
      if (mounted) setState(() => _busyBinaryId = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final binaries = widget.controller.workspaceBinaries;
    if (binaries.isEmpty) {
      return Padding(
        padding: const EdgeInsets.all(14),
        child: Text(
          'No standalone binaries reported for this workspace yet.',
          style: TextStyle(fontSize: 12, color: colors.mutedForeground),
        ),
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final bin in binaries)
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        '${bin.label} (${bin.executable}) · replaces ${bin.replaces}',
                        style: const TextStyle(
                          fontSize: 12.5,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        switch (bin.source) {
                          'workspace' => 'Workspace: ${bin.preferredRelPath}',
                          'hub_cache' => 'Hub cache: ${bin.resolvedPath ?? ''}',
                          'system' => 'System PATH: ${bin.resolvedPath ?? ''}',
                          _ => 'Not installed · target ${bin.preferredRelPath}',
                        },
                        style: AppTypography.monoStyle(
                          11,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 8),
                if (bin.isInstalledInWorkspace)
                  OutlinedButton(
                    key: Key('hub-binary-remove-${bin.id}'),
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: _busyBinaryId != null
                        ? null
                        : () => _remove(bin.id, bin.label),
                    child: Text(
                      _busyBinaryId == bin.id ? 'Removing…' : 'Remove',
                    ),
                  )
                else if (bin.installable)
                  FilledButton(
                    key: Key('hub-binary-install-${bin.id}'),
                    style: AppButtonStyles.compactFilled(context),
                    onPressed:
                        _busyBinaryId != null ? null : () => _install(bin.id),
                    child: Text(
                      _busyBinaryId == bin.id ? 'Installing…' : 'Install',
                    ),
                  ),
              ],
            ),
          ),
      ],
    );
  }
}

class HubTrustSection extends StatefulWidget {
  const HubTrustSection({super.key, required this.controller});

  final HubController controller;

  @override
  State<HubTrustSection> createState() => _HubTrustSectionState();
}

class _HubTrustSectionState extends State<HubTrustSection> {
  final Set<String> _busyKinds = {};

  Future<void> _approve(String label, String kind) async {
    if (_busyKinds.contains(kind)) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Approve $label?',
      message:
          'Trust "$label" configured in this workspace? Unreviewed scripts or servers can execute code or reach external services.',
      confirmLabel: 'Approve',
    );
    if (!confirmed || !mounted) return;
    setState(() => _busyKinds.add(kind));
    try {
      await widget.controller.trustWorkspace(kind);
    } finally {
      if (mounted) setState(() => _busyKinds.remove(kind));
    }
  }

  Future<void> _revoke(String label, String kind) async {
    if (_busyKinds.contains(kind)) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Revoke $label?',
      message:
          'Revoke approval for "$label" in this workspace? It will stop running until you approve it again.',
      confirmLabel: 'Revoke',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    setState(() => _busyKinds.add(kind));
    try {
      await widget.controller.untrustWorkspace(kind);
    } finally {
      if (mounted) setState(() => _busyKinds.remove(kind));
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final discovery = widget.controller.currentWorkspace?.discovery;
    final entries =
        <(String label, String description, String kind, String state)>[
          (
            'Connected tools (MCP)',
            'External tool servers configured inside this folder.',
            'mcp',
            discovery?.mcpTrust ?? 'absent',
          ),
          (
            'Hooks',
            'Scripts that run automatically on workspace events.',
            'hooks',
            discovery?.hooksTrust ?? 'absent',
          ),
          (
            'Custom tools',
            'Local helper scripts defined in this workspace.',
            'tools',
            discovery?.toolsTrust ?? 'absent',
          ),
          (
            'Automations',
            'Scheduled routines found in workspace config.',
            'crons',
            discovery?.cronsTrust ?? 'absent',
          ),
          (
            'Connectors',
            'Integrations connecting this workspace to other apps.',
            'connectors',
            discovery?.connectorsTrust ?? 'absent',
          ),
          (
            'Hub blueprint (hub.yml)',
            'Workspace blueprint configuration file.',
            'hub_yml',
            discovery?.hubYmlTrust ?? 'absent',
          ),
        ];

    final hasActions = entries.any(
      (e) => e.$4 == 'needs_trust' || e.$4 == 'trusted',
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (var i = 0; i < entries.length; i++) ...[
          if (i > 0) const AppDivider(),
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 8),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        entries[i].$1,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          fontSize: 13.5,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                      const SizedBox(height: 1),
                      Text(
                        entries[i].$2,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 8),
                SizedBox(
                  width: 110,
                  child: Align(
                    alignment: hasActions
                        ? Alignment.centerLeft
                        : Alignment.centerRight,
                    child: StatusBadge(
                      label: switch (entries[i].$4) {
                        'trusted' => 'Approved',
                        'needs_trust' => 'Needs review',
                        _ => 'Not used',
                      },
                      tone: switch (entries[i].$4) {
                        'trusted' => AppTone.success,
                        'needs_trust' => AppTone.warning,
                        _ => AppTone.neutral,
                      },
                    ),
                  ),
                ),
                if (hasActions) ...[
                  const SizedBox(width: 8),
                  SizedBox(
                    width: 86,
                    child: switch (entries[i].$4) {
                      'needs_trust' => Align(
                        alignment: Alignment.centerRight,
                        child: FilledButton(
                          key: Key('hub-trust-approve-${entries[i].$3}'),
                          style: AppButtonStyles.compactFilled(context),
                          onPressed: _busyKinds.contains(entries[i].$3)
                              ? null
                              : () => _approve(
                                  entries[i].$1,
                                  entries[i].$3,
                                ),
                          child: const Text('Approve'),
                        ),
                      ),
                      'trusted' => Align(
                        alignment: Alignment.centerRight,
                        child: OutlinedButton(
                          key: Key('hub-trust-revoke-${entries[i].$3}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: _busyKinds.contains(entries[i].$3)
                              ? null
                              : () => _revoke(
                                  entries[i].$1,
                                  entries[i].$3,
                                ),
                          child: const Text('Revoke'),
                        ),
                      ),
                      _ => const SizedBox.shrink(),
                    },
                  ),
                ],
              ],
            ),
          ),
        ],
        if (discovery != null && discovery.warnings.isNotEmpty) ...[
          const Divider(height: 20),
          Text('Warnings', style: Theme.of(context).textTheme.titleSmall),
          const SizedBox(height: 6),
          for (final w in discovery.warnings)
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: Text(
                w,
                style: TextStyle(fontSize: 13, color: colors.warning),
              ),
            ),
        ],
      ],
    );
  }
}

class HubDangerZoneSection extends StatefulWidget {
  const HubDangerZoneSection({
    super.key,
    required this.controller,
    this.onWorkspaceDeleted,
  });

  final HubController controller;
  final VoidCallback? onWorkspaceDeleted;

  @override
  State<HubDangerZoneSection> createState() => _HubDangerZoneSectionState();
}

class _HubDangerZoneSectionState extends State<HubDangerZoneSection> {
  bool _busy = false;

  Future<void> _reset() async {
    if (_busy) return;
    final ok = await showConfirmDialog(
      context,
      title: 'Reset workspace?',
      message: 'Stop active tasks and reset workspace runtime state?',
      confirmLabel: 'Reset',
    );
    if (!ok || !mounted) return;
    setState(() => _busy = true);
    try {
      await widget.controller.resetWorkspace();
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _delete() async {
    if (_busy) return;
    final name = widget.controller.currentWorkspace?.name ?? 'this workspace';
    final ok = await showConfirmDialog(
      context,
      title: 'Delete workspace?',
      message: 'Delete "$name" from Hub? Active helpers will stop and Hub history will be removed. Files on disk are kept.',
      confirmLabel: 'Delete',
      confirmKey: const Key('confirm-delete-workspace-button'),
    );
    if (!ok || !mounted) return;
    setState(() => _busy = true);
    try {
      final deleted = await widget.controller.deleteWorkspace();
      if (deleted && mounted) {
        widget.onWorkspaceDeleted?.call();
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final resetBtn = OutlinedButton(
      key: const Key('reset-workspace-button'),
      onPressed: _busy ? null : _reset,
      child: const Text('Reset Workspace'),
    );
    final deleteBtn = OutlinedButton(
      key: const Key('delete-workspace-button'),
      style: AppButtonStyles.toolbarDestructive(context),
      onPressed: _busy ? null : _delete,
      child: const Text('Delete Workspace'),
    );

    return AppCard(
      tone: AppTone.destructive,
      title: 'Danger Zone',
      subtitle: 'Reset runtime state or remove this workspace from Hub.',
      child: Wrap(
        spacing: AppSpacing.sm,
        runSpacing: AppSpacing.sm,
        children: [resetBtn, deleteBtn],
      ),
    );
  }
}

class HubSchedulesSection extends StatefulWidget {
  const HubSchedulesSection({super.key, required this.controller});

  final HubController controller;

  @override
  State<HubSchedulesSection> createState() => _HubSchedulesSectionState();
}

class _HubSchedulesSectionState extends State<HubSchedulesSection> {
  final _customSpecCtrl = TextEditingController();
  final _timezoneCtrl = TextEditingController(text: 'UTC');
  final _promptCtrl = TextEditingController();
  String _kind = 'schedule';
  String _preset = hubSchedulePresets[1].$2;
  String _authMode = 'bearer';
  String? _workerType;
  bool _busy = false;

  @override
  void dispose() {
    _customSpecCtrl.dispose();
    _timezoneCtrl.dispose();
    _promptCtrl.dispose();
    super.dispose();
  }

  String get _effectiveSpec => _kind == 'webhook'
      ? _customSpecCtrl.text.trim()
      : (_preset == 'custom' ? _customSpecCtrl.text.trim() : _preset);

  Future<void> _showWebhookTokenDialog(
    BuildContext context,
    String title,
    String? url,
    String? token,
  ) async {
    await showDialog<void>(
      context: context,
      builder: (dialogCtx) => FormDialog(
        title: title,
        icon: Icons.webhook_outlined,
        maxWidth: 460,
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (url != null && url.isNotEmpty) ...[
              Field(
                label: 'Webhook URL',
                child: SelectableText(url, style: AppTypography.monoStyle(12)),
              ),
              if (token != null && token.isNotEmpty)
                const SizedBox(height: AppSpacing.md),
            ],
            if (token != null && token.isNotEmpty)
              Field(
                label: 'Secret token (shown once — copy now)',
                child: SelectableText(
                  token,
                  style: AppTypography.monoStyle(12),
                ),
              ),
          ],
        ),
        actions: [
          if (token != null && token.isNotEmpty)
            OutlinedButton(
              onPressed: () =>
                  unawaited(Clipboard.setData(ClipboardData(text: token))),
              child: const Text('Copy token'),
            ),
          FilledButton(
            onPressed: () => Navigator.of(dialogCtx).pop(),
            child: const Text('Done'),
          ),
        ],
      ),
    );
  }

  Future<void> _editTrigger(BuildContext context, HubTrigger trigger) async {
    final specCtrl = TextEditingController(text: trigger.spec);
    final tzCtrl = TextEditingController(text: trigger.timezone);
    final promptCtrl = TextEditingController(text: trigger.prompt);
    final saved = await showDialog<bool>(
      context: context,
      builder: (dialogCtx) => FormDialog(
        title: trigger.kind == 'webhook' ? 'Edit webhook' : 'Edit schedule',
        icon: trigger.kind == 'webhook'
            ? Icons.webhook_outlined
            : Icons.schedule_outlined,
        maxWidth: 460,
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Field(
              label: trigger.kind == 'webhook' ? 'Event key' : 'Cron',
              child: TextField(
                controller: specCtrl,
                style: AppTypography.monoStyle(12.5),
                decoration: InputDecoration(
                  hintText:
                      trigger.kind == 'webhook' ? 'event-name' : '0 9 * * *',
                ),
              ),
            ),
            if (trigger.kind == 'schedule') ...[
              const SizedBox(height: AppSpacing.md),
              Field(
                label: 'Timezone',
                child: TextField(
                  controller: tzCtrl,
                  decoration: const InputDecoration(hintText: 'UTC'),
                ),
              ),
            ],
            const SizedBox(height: AppSpacing.md),
            Field(
              label: 'Prompt',
              child: TextField(
                controller: promptCtrl,
                minLines: 2,
                maxLines: 5,
                decoration: const InputDecoration(
                  hintText: 'What should happen?',
                ),
              ),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogCtx).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogCtx).pop(true),
            child: const Text('Save'),
          ),
        ],
      ),
    );
    final nextSpec = specCtrl.text.trim();
    final nextTz = tzCtrl.text.trim();
    final nextPrompt = promptCtrl.text.trim();
    specCtrl.dispose();
    tzCtrl.dispose();
    promptCtrl.dispose();
    if (saved != true || nextSpec.isEmpty || nextPrompt.isEmpty) return;
    await widget.controller.updateTrigger(
      trigger.id,
      spec: nextSpec,
      timezone: trigger.kind == 'schedule' && nextTz.isNotEmpty ? nextTz : null,
      prompt: nextPrompt,
    );
  }

  Future<void> _submit(String activeType) async {
    if (_busy) return;
    final spec = _effectiveSpec;
    final prompt = _promptCtrl.text.trim();
    if (spec.isEmpty || prompt.isEmpty) return;
    setState(() => _busy = true);
    try {
      final res = await widget.controller.createTriggerWithResult(
        targetWorkerType: activeType,
        kind: _kind,
        spec: spec,
        prompt: prompt,
        timezone: _kind == 'schedule'
            ? (_timezoneCtrl.text.trim().isEmpty
                  ? 'UTC'
                  : _timezoneCtrl.text.trim())
            : null,
        authMode: _kind == 'webhook' ? _authMode : null,
      );
      if (res != null && mounted) {
        _customSpecCtrl.clear();
        _promptCtrl.clear();
        if (_kind == 'webhook' &&
            ((res.webhookToken?.isNotEmpty == true) ||
                (res.webhookUrl?.isNotEmpty == true))) {
          await _showWebhookTokenDialog(
            context,
            'Webhook created',
            res.webhookUrl,
            res.webhookToken,
          );
        }
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  String _resolveRoleLabel(HubTrigger trigger) {
    final type = trigger.targetWorkerType?.trim();
    if (type == 'orchestrator') return 'Assistant';
    if (type != null && type.isNotEmpty) {
      for (final wt in widget.controller.workerTypes) {
        if (wt.id == type) return wt.title;
      }
      return type;
    }
    if (trigger.agentId.isNotEmpty) {
      for (final agent in widget.controller.agents) {
        if (agent.id == trigger.agentId) return agent.name;
      }
    }
    return 'Helper';
  }

  @override
  Widget build(BuildContext context) {
    final triggers = widget.controller.triggers;
    final types = widget.controller.workerTypes;
    final activeType =
        _workerType ?? (types.isNotEmpty ? types.first.id : 'orchestrator');

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SettingsGroup(
          title: 'Add Automation',
          children: [
            Padding(
              padding: AppInsets.card,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Wrap(
                    spacing: AppSpacing.sm,
                    runSpacing: AppSpacing.sm,
                    children: [
                      SizedBox(
                        width: 130,
                        child: Select<String>(
                          value: _kind,
                          options: const [
                            SelectOption(value: 'schedule', label: 'Schedule'),
                            SelectOption(value: 'webhook', label: 'Webhook'),
                          ],
                          onChanged: (next) {
                            if (next != null) setState(() => _kind = next);
                          },
                        ),
                      ),
                      SizedBox(
                        width: 170,
                        child: Select<String>(
                          key: const Key('hub-automation-role-dropdown'),
                          value: activeType == 'orchestrator' ||
                                  types.any((t) => t.id == activeType)
                              ? activeType
                              : 'orchestrator',
                          hint: 'Who runs this',
                          options: [
                            const SelectOption(
                              value: 'orchestrator',
                              label: 'Assistant',
                            ),
                            for (final t in types)
                              SelectOption(value: t.id, label: t.title),
                          ],
                          onChanged: (next) =>
                              setState(() => _workerType = next),
                        ),
                      ),
                      if (_kind == 'schedule') ...[
                        SizedBox(
                          width: 190,
                          child: Select<String>(
                            key: const Key('hub-automation-preset-dropdown'),
                            value: _preset,
                            options: [
                              for (final p in hubSchedulePresets)
                                SelectOption(value: p.$2, label: p.$1),
                              const SelectOption(
                                value: 'custom',
                                label: 'Custom schedule',
                              ),
                            ],
                            onChanged: (next) {
                              if (next != null) setState(() => _preset = next);
                            },
                          ),
                        ),
                        if (_preset == 'custom')
                          SizedBox(
                            width: 140,
                            child: TextField(
                              key: const Key('hub-automation-custom-spec'),
                              controller: _customSpecCtrl,
                              style: AppTypography.monoStyle(12.5),
                              decoration: const InputDecoration(
                                hintText: '0 * * * *',
                              ),
                            ),
                          ),
                        SizedBox(
                          width: 120,
                          child: TextField(
                            controller: _timezoneCtrl,
                            decoration: const InputDecoration(hintText: 'UTC'),
                          ),
                        ),
                      ] else ...[
                        SizedBox(
                          width: 170,
                          child: TextField(
                            controller: _customSpecCtrl,
                            style: AppTypography.monoStyle(12.5),
                            decoration: const InputDecoration(
                              hintText: 'event-name',
                            ),
                          ),
                        ),
                        SizedBox(
                          width: 130,
                          child: Select<String>(
                            value: _authMode,
                            options: const [
                              SelectOption(
                                value: 'bearer',
                                label: 'Bearer token',
                              ),
                              SelectOption(
                                value: 'hmac_sha256',
                                label: 'HMAC SHA-256',
                              ),
                            ],
                            onChanged: (next) {
                              if (next != null) {
                                setState(() => _authMode = next);
                              }
                            },
                          ),
                        ),
                      ],
                    ],
                  ),
                  const SizedBox(height: AppSpacing.sm),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      Expanded(
                        child: TextField(
                          key: const Key('hub-automation-prompt'),
                          controller: _promptCtrl,
                          decoration: const InputDecoration(
                            hintText: 'What should happen?',
                          ),
                          onSubmitted: (_) => _submit(activeType),
                        ),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                      FilledButton(
                        key: const Key('hub-automation-add-button'),
                        style: AppButtonStyles.fieldFilled(context),
                        onPressed: _busy ? null : () => _submit(activeType),
                        child: Text(_busy ? 'Adding…' : 'Add'),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Configured Automations (${triggers.length})',
          children: triggers.isEmpty
              ? [
                  Padding(
                    padding: AppInsets.card,
                    child: Text(
                      'No automations configured yet.',
                      style: Theme.of(context).textTheme.bodySmall,
                    ),
                  ),
                ]
              : [
                  for (final trigger in triggers)
                    Builder(
                      builder: (context) {
                        final isWebhook = trigger.kind == 'webhook';
                        final friendly = isWebhook
                            ? 'Webhook: ${trigger.spec}'
                            : formatHumanSchedule(trigger.spec);
                        final roleLabel = _resolveRoleLabel(trigger);
                        final tz = trigger.timezone;
                        final metaParts = <String>[
                          if (!isWebhook && friendly != trigger.spec.trim())
                            trigger.spec,
                          if (!isWebhook && tz != null && tz.isNotEmpty) tz,
                          if (!isWebhook && trigger.nextFireMs != null)
                            'next ${DateTime.fromMillisecondsSinceEpoch(trigger.nextFireMs!).toLocal().toString().substring(0, 16)}',
                          if (isWebhook && trigger.webhookUrl != null)
                            trigger.webhookUrl!,
                          if (isWebhook && trigger.authMode.isNotEmpty)
                            trigger.authMode,
                        ];
                        return Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 12,
                            vertical: 4,
                          ),
                          child: ListRow(
                            title: friendly,
                            subtitle: trigger.prompt,
                            meta: metaParts.isEmpty
                                ? null
                                : metaParts.join(' · '),
                            badge: ListRowBadge(
                              label: roleLabel,
                              tone: isWebhook ? AppTone.info : AppTone.neutral,
                              width: 112,
                            ),
                            trailingWidth:
                                triggers.any((t) => t.kind == 'webhook')
                                ? 174.0
                                : 118.0,
                            trailing: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                if (isWebhook) ...[
                                  IconButton(
                                    tooltip: 'Rotate webhook token',
                                    constraints: const BoxConstraints.tightFor(
                                      width: 28,
                                      height: 28,
                                    ),
                                    padding: EdgeInsets.zero,
                                    onPressed: () async {
                                      final ok = await showConfirmDialog(
                                        context,
                                        title: 'Rotate webhook token?',
                                        message:
                                            'Invalidate the old token and generate a new secret for "${trigger.spec}"?',
                                        confirmLabel: 'Rotate',
                                      );
                                      if (!ok || !mounted) return;
                                      final res = await widget.controller
                                          .rotateTriggerToken(trigger.id);
                                      if (res != null &&
                                          mounted &&
                                          context.mounted) {
                                        await _showWebhookTokenDialog(
                                          context,
                                          'New webhook token',
                                          res.webhookUrl ?? trigger.webhookUrl,
                                          res.webhookToken,
                                        );
                                      }
                                    },
                                    icon: const Icon(
                                      Icons.key_outlined,
                                      size: 15,
                                    ),
                                  ),
                                  IconButton(
                                    tooltip: 'Revoke webhook token',
                                    constraints: const BoxConstraints.tightFor(
                                      width: 28,
                                      height: 28,
                                    ),
                                    padding: EdgeInsets.zero,
                                    onPressed: () async {
                                      final ok = await showConfirmDialog(
                                        context,
                                        title: 'Revoke webhook token?',
                                        message:
                                            'Disable incoming requests for "${trigger.spec}" until a new token is generated?',
                                        confirmLabel: 'Revoke',
                                      );
                                      if (!ok || !mounted) return;
                                      await widget.controller
                                          .revokeTriggerToken(trigger.id);
                                    },
                                    icon: const Icon(
                                      Icons.link_off_outlined,
                                      size: 15,
                                    ),
                                  ),
                                ],
                                IconButton(
                                  tooltip: 'Edit automation',
                                  constraints: const BoxConstraints.tightFor(
                                    width: 28,
                                    height: 28,
                                  ),
                                  padding: EdgeInsets.zero,
                                  onPressed: () =>
                                      _editTrigger(context, trigger),
                                  icon: const Icon(
                                    Icons.edit_outlined,
                                    size: 15,
                                  ),
                                ),
                                AppSwitch(
                                  value: trigger.enabled,
                                  onChanged: (enabled) => widget.controller
                                      .toggleTrigger(trigger, enabled),
                                ),
                                const SizedBox(width: 6),
                                IconButton(
                                  tooltip: 'Delete automation',
                                  constraints: const BoxConstraints.tightFor(
                                    width: 28,
                                    height: 28,
                                  ),
                                  padding: EdgeInsets.zero,
                                  onPressed: () async {
                                    final ok = await showConfirmDialog(
                                      context,
                                      title: 'Delete automation?',
                                      message:
                                          'Delete automation "$friendly"?',
                                      confirmLabel: 'Delete',
                                    );
                                    if (ok && mounted) {
                                      await widget.controller.deleteTrigger(
                                        trigger.id,
                                      );
                                    }
                                  },
                                  icon: const Icon(
                                    Icons.delete_outline,
                                    size: 15,
                                  ),
                                ),
                              ],
                            ),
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
