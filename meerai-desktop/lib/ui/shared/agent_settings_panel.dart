import 'package:material_ui/material_ui.dart';

import '../../api/agent_api_client.dart';
import '../../api/protocol_models.dart';
import '../../config/desktop_config.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_banner.dart';
import '../widgets/app_icons.dart';
import '../widgets/field.dart';
import '../widgets/page_body.dart';
import '../widgets/settings_group.dart';
import '../widgets/status_badge.dart';
import '../widgets/switch_row.dart';
import '../widgets/tap_surface.dart';
import 'context_window_field.dart';
import 'context_window_parser.dart';

class AgentSettingsPanel extends StatefulWidget {
  const AgentSettingsPanel({
    super.key,
    required this.client,
    required this.themeMode,
    this.onThemeModeChanged,
    this.hostInfo,
    this.daemonRunning = true,
    this.onSettingsSaved,
  });

  final AgentApiClient client;
  final DesktopThemeMode themeMode;
  final ValueChanged<DesktopThemeMode>? onThemeModeChanged;
  final AgentHostInfo? hostInfo;
  final bool daemonRunning;
  final VoidCallback? onSettingsSaved;

  @override
  State<AgentSettingsPanel> createState() => _AgentSettingsPanelState();
}

enum _SettingsActivity { idle, loading, saving }

class _SettingsDraft {
  const _SettingsDraft({
    this.promptCaching = true,
    this.flexInference = false,
    this.reasoningPruning = true,
    this.requireShellSandbox = true,
    this.requireScriptSandbox = true,
  });

  factory _SettingsDraft.fromSnapshot(AgentSettingsSnapshot s) {
    return _SettingsDraft(
      promptCaching: s.context.promptCaching,
      flexInference: s.context.serviceTier == 'flex',
      reasoningPruning: s.context.reasoningPruning,
      requireShellSandbox: s.sandbox.requireForShell,
      requireScriptSandbox: s.sandbox.requireForScripts,
    );
  }

  final bool promptCaching;
  final bool flexInference;
  final bool reasoningPruning;
  final bool requireShellSandbox;
  final bool requireScriptSandbox;

  _SettingsDraft copyWith({
    bool? promptCaching,
    bool? flexInference,
    bool? reasoningPruning,
    bool? requireShellSandbox,
    bool? requireScriptSandbox,
  }) {
    return _SettingsDraft(
      promptCaching: promptCaching ?? this.promptCaching,
      flexInference: flexInference ?? this.flexInference,
      reasoningPruning: reasoningPruning ?? this.reasoningPruning,
      requireShellSandbox: requireShellSandbox ?? this.requireShellSandbox,
      requireScriptSandbox: requireScriptSandbox ?? this.requireScriptSandbox,
    );
  }
}

class _AgentSettingsPanelState extends State<AgentSettingsPanel> {
  final TextEditingController _ctxCtrl = TextEditingController();
  final TextEditingController _verbatimCtrl = TextEditingController();
  final TextEditingController _keepCtrl = TextEditingController();
  final TextEditingController _pruneCtrl = TextEditingController();

  AgentSettingsSnapshot? _settings;
  String? _lastAppliedSignature;
  _SettingsActivity _activity = _SettingsActivity.idle;
  _SettingsDraft _draft = const _SettingsDraft();
  bool _showAdvanced = false;
  String? _notice;
  String? _error;

  bool get _isLoading => _activity == _SettingsActivity.loading;
  bool get _isBusy => _activity == _SettingsActivity.saving;

  bool get _isDirty {
    final s = _settings;
    if (s == null) return false;
    return _draft.promptCaching != s.context.promptCaching ||
        _draft.flexInference != (s.context.serviceTier == 'flex') ||
        _draft.reasoningPruning != s.context.reasoningPruning ||
        _draft.requireShellSandbox != s.sandbox.requireForShell ||
        _draft.requireScriptSandbox != s.sandbox.requireForScripts ||
        _ctxCtrl.text.trim() !=
            (s.context.contextWindowTokens?.toString() ?? '') ||
        _verbatimCtrl.text.trim() !=
            (s.context.verbatimWindowTurns?.toString() ?? '') ||
        _keepCtrl.text.trim() != (s.session.keep?.toString() ?? '') ||
        _pruneCtrl.text.trim() != (s.session.autoPruneDays?.toString() ?? '');
  }

  @override
  void initState() {
    super.initState();
    final initial = widget.hostInfo?.settings;
    if (initial != null) {
      _applySnapshot(initial);
    } else if (widget.daemonRunning) {
      _load();
    }
  }

  @override
  void didUpdateWidget(covariant AgentSettingsPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    final incoming = widget.hostInfo?.settings;
    if (incoming != null &&
        _settingsSignature(incoming) != _lastAppliedSignature) {
      _applySnapshot(incoming);
    }
  }

  String _settingsSignature(AgentSettingsSnapshot s) {
    return [
      s.configWritable,
      s.context.contextWindowTokens,
      s.context.verbatimWindowTurns,
      s.context.promptCaching,
      s.context.serviceTier,
      s.context.reasoningPruning,
      s.session.keep,
      s.session.autoPruneDays,
      s.sandbox.requireForShell,
      s.sandbox.requireForScripts,
      s.permissionsSummary.join('|'),
    ].join('::');
  }

  @override
  void dispose() {
    _ctxCtrl.dispose();
    _verbatimCtrl.dispose();
    _keepCtrl.dispose();
    _pruneCtrl.dispose();
    super.dispose();
  }

  void _applySnapshot(AgentSettingsSnapshot s) {
    _settings = s;
    _lastAppliedSignature = _settingsSignature(s);
    _ctxCtrl.text = s.context.contextWindowTokens?.toString() ?? '';
    _verbatimCtrl.text = s.context.verbatimWindowTurns?.toString() ?? '';
    _keepCtrl.text = s.session.keep?.toString() ?? '';
    _pruneCtrl.text = s.session.autoPruneDays?.toString() ?? '';
    _draft = _SettingsDraft.fromSnapshot(s);
  }

  Future<void> _load() async {
    setState(() {
      _activity = _SettingsActivity.loading;
      _error = null;
    });
    try {
      final snap = await widget.client.fetchSnapshot();
      if (!mounted) return;
      final settings = snap.hostInfo?.settings;
      if (settings != null) _applySnapshot(settings);
      setState(() => _activity = _SettingsActivity.idle);
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _activity = _SettingsActivity.idle;
      });
    }
  }

  int? _parseOptInt(String raw, String label) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) return null;
    final parsed = int.tryParse(trimmed);
    if (parsed == null || parsed < 0) {
      throw FormatException('$label must be a non-negative whole number.');
    }
    return parsed;
  }

  Future<void> _save({bool resetTheme = false}) async {
    setState(() {
      _activity = _SettingsActivity.saving;
      _notice = null;
      _error = null;
    });
    try {
      final ctxParsed = parseContextWindowInput(_ctxCtrl.text);
      if (!ctxParsed.isOk) {
        throw FormatException(ctxParsed.error ?? 'Invalid context window.');
      }
      final verbatim = _parseOptInt(
        _verbatimCtrl.text,
        'Verbatim window turns',
      );
      final keep = _parseOptInt(_keepCtrl.text, 'Keep sessions count');
      final pruneDays = _parseOptInt(_pruneCtrl.text, 'Auto-prune days');
      final baseContext = Map<String, dynamic>.from(
        _settings?.context.raw ?? const {},
      );
      baseContext['contextWindowTokens'] = ctxParsed.value;
      baseContext['verbatimWindowTurns'] = verbatim;
      baseContext['reasoningPruning'] = _draft.reasoningPruning;
      baseContext['promptCaching'] = _draft.promptCaching;
      baseContext['serviceTier'] = _draft.flexInference ? 'flex' : 'standard';
      await widget.client.updateSettings({
        'resetTheme': resetTheme,
        'context': baseContext,
        'session': {'keep': keep, 'autoPruneDays': pruneDays},
        'sandbox': {
          'requireForShell': _draft.requireShellSandbox,
          'requireForScripts': _draft.requireScriptSandbox,
        },
      });
      try {
        final snap = await widget.client.fetchSnapshot();
        final refreshed = snap.hostInfo?.settings;
        if (mounted && refreshed != null) {
          _applySnapshot(refreshed);
        }
      } catch (_) {}
      widget.onSettingsSaved?.call();
      if (!mounted) return;
      setState(() {
        _notice = resetTheme ? 'Host theme reset.' : 'Settings saved.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _activity = _SettingsActivity.idle);
    }
  }

  Future<void> _reloadHost() async {
    setState(() {
      _activity = _SettingsActivity.saving;
      _notice = null;
      _error = null;
    });
    try {
      final warnings = await widget.client.reloadHost();
      final snap = await widget.client.fetchSnapshot();
      widget.onSettingsSaved?.call();
      if (!mounted) return;
      final refreshed = snap.hostInfo?.settings;
      if (refreshed != null) {
        _applySnapshot(refreshed);
      }
      setState(() {
        _notice = warnings.isEmpty
            ? 'Host configuration reloaded.'
            : 'Reloaded (${warnings.join("; ")})';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _activity = _SettingsActivity.idle);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final writable = _settings?.configWritable ?? true;
    final rules = _settings?.permissionsSummary ?? const [];

    return Column(
      children: [
        Expanded(
          child: _isLoading
              ? const Center(child: CircularProgressIndicator())
              : PageBody(
                  maxWidth: AppLayout.settingsContentMaxWidth,
                  children: [
                    SettingsPageHeader(
                      title: 'Agent Preferences',
                      subtitle: 'Control sandbox enforcement, context caching, and session retention.',
                      trailing: Wrap(
                        spacing: AppSpacing.sm,
                        children: [
                          if (!writable)
                            const StatusBadge(
                              label: 'Read-only',
                              tone: AppTone.warning,
                            ),
                          OutlinedButton.icon(
                            onPressed: (!widget.daemonRunning || _isBusy)
                                ? null
                                : _reloadHost,
                            icon: const Icon(Icons.refresh, size: 14),
                            label: const Text('Reload'),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: AppSpacing.xl),
                    SettingsGroup(
                      title: 'Sandbox',
                      children: [
                        SwitchRow(
                          padding: AppInsets.settingsRow,
                          title: 'Require sandbox for shell calls',
                          subtitle: 'Run shell commands inside the OS sandbox policy.',
                          value: _draft.requireShellSandbox,
                          onChanged: (v) => setState(
                            () => _draft = _draft.copyWith(
                              requireShellSandbox: v,
                            ),
                          ),
                        ),
                        SwitchRow(
                          padding: AppInsets.settingsRow,
                          title: 'Require sandbox for skill scripts',
                          subtitle: 'Restrict workspace and skill scripts to the OS sandbox.',
                          value: _draft.requireScriptSandbox,
                          onChanged: (v) => setState(
                            () => _draft = _draft.copyWith(
                              requireScriptSandbox: v,
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: AppSpacing.xl),
                    SettingsGroup(
                      title: 'Context & Runtime',
                      children: [
                        SwitchRow(
                          padding: AppInsets.settingsRow,
                          title: 'Prompt caching',
                          subtitle: 'Reuse provider prompt prefixes across turns to reduce latency and cost.',
                          value: _draft.promptCaching,
                          onChanged: (v) => setState(
                            () => _draft = _draft.copyWith(promptCaching: v),
                          ),
                        ),
                        SwitchRow(
                          padding: AppInsets.settingsRow,
                          title: 'Reasoning pruning outside verbatim window',
                          subtitle: 'Drop older chain-of-thought blocks outside the verbatim turn window.',
                          value: _draft.reasoningPruning,
                          onChanged: (v) => setState(
                            () => _draft = _draft.copyWith(reasoningPruning: v),
                          ),
                        ),
                        SwitchRow(
                          padding: AppInsets.settingsRow,
                          title: 'Flex inference (OpenAI, Gemini, OpenRouter)',
                          subtitle: 'Use lower-cost flex service tier when supported by the provider.',
                          value: _draft.flexInference,
                          onChanged: (v) => setState(
                            () => _draft = _draft.copyWith(flexInference: v),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: AppSpacing.xl),
                    TapSurface(
                      key: const Key('agent-prefs-advanced-toggle'),
                      borderRadius: AppRadii.radiusMd,
                      onTap: () =>
                          setState(() => _showAdvanced = !_showAdvanced),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 2,
                          vertical: 8,
                        ),
                        child: Row(
                          children: [
                            ChevronIcon.disclosure(
                              expanded: _showAdvanced,
                              size: 16,
                              color: colors.mutedForeground,
                            ),
                            const SizedBox(width: 6),
                            Text(
                              'Advanced limits',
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
                    if (_showAdvanced) ...[
                      const SizedBox(height: AppSpacing.sm),
                      SettingsGroup(
                        subtitle:
                            'Context window and session retention overrides.',
                        children: [
                          Padding(
                            padding: AppInsets.card,
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                LayoutBuilder(
                                  builder: (context, constraints) {
                                    final stacked = constraints.maxWidth < 460;
                                    final ctxField = ContextWindowField(
                                      controller: _ctxCtrl,
                                      label: 'Context window tokens',
                                      onChanged: (_) => setState(() {}),
                                      helperText: 'Leave blank to use the model default.',
                                    );
                                    final verbatimField = Field(
                                      label: 'Verbatim window turns',
                                      helperText: 'Recent turns kept verbatim in context.',
                                      child: TextField(
                                        controller: _verbatimCtrl,
                                        onChanged: (_) => setState(() {}),
                                        style: AppTypography.monoStyle(13.5),
                                        decoration: const InputDecoration(
                                          hintText: '4',
                                        ),
                                      ),
                                    );
                                    final keepField = Field(
                                      label: 'Keep sessions count',
                                      helperText:
                                          'Maximum stored sessions to keep.',
                                      child: TextField(
                                        controller: _keepCtrl,
                                        onChanged: (_) => setState(() {}),
                                        style: AppTypography.monoStyle(13.5),
                                        decoration: const InputDecoration(
                                          hintText: 'Unlimited',
                                        ),
                                      ),
                                    );
                                    final pruneField = Field(
                                      label: 'Auto-prune days',
                                      helperText: 'Prune older inactive sessions automatically.',
                                      child: TextField(
                                        controller: _pruneCtrl,
                                        onChanged: (_) => setState(() {}),
                                        style: AppTypography.monoStyle(13.5),
                                        decoration: const InputDecoration(
                                          hintText: '30',
                                        ),
                                      ),
                                    );
                                    if (stacked) {
                                      return Column(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.stretch,
                                        children: [
                                          ctxField,
                                          const SizedBox(height: AppSpacing.md),
                                          verbatimField,
                                          const SizedBox(height: AppSpacing.md),
                                          keepField,
                                          const SizedBox(height: AppSpacing.md),
                                          pruneField,
                                        ],
                                      );
                                    }
                                    return Column(
                                      children: [
                                        Row(
                                          crossAxisAlignment:
                                              CrossAxisAlignment.start,
                                          children: [
                                            Expanded(child: ctxField),
                                            const SizedBox(
                                              width: AppSpacing.md,
                                            ),
                                            Expanded(child: verbatimField),
                                          ],
                                        ),
                                        const SizedBox(height: AppSpacing.md),
                                        Row(
                                          crossAxisAlignment:
                                              CrossAxisAlignment.start,
                                          children: [
                                            Expanded(child: keepField),
                                            const SizedBox(
                                              width: AppSpacing.md,
                                            ),
                                            Expanded(child: pruneField),
                                          ],
                                        ),
                                      ],
                                    );
                                  },
                                ),
                              ],
                            ),
                          ),
                          if (rules.isNotEmpty)
                            Padding(
                              padding: AppInsets.settingsRow,
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Text(
                                    'Active permission rules',
                                    style: AppTypography.caption(
                                      colors.mutedForeground,
                                    ),
                                  ),
                                  const SizedBox(height: 6),
                                  for (final rule in rules)
                                    Padding(
                                      padding: const EdgeInsets.only(bottom: 3),
                                      child: Text(
                                        rule,
                                        style: AppTypography.monoStyle(
                                          12.5,
                                          color: colors.mutedForeground,
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            ),
                        ],
                      ),
                    ],
                    const SizedBox(height: AppSpacing.lg),
                    if (_notice != null && !_isDirty) ...[
                      const SizedBox(height: AppSpacing.md),
                      AppBanner(tone: AppTone.success, message: _notice!),
                    ],
                    if (_error != null) ...[
                      const SizedBox(height: AppSpacing.md),
                      AppBanner(
                        tone: AppTone.destructive,
                        message: _error!,
                        selectable: true,
                      ),
                    ],
                  ],
                ),
        ),
        SettingsFooterBar(
          statusText: _isDirty
              ? 'Unsaved changes'
              : (_notice ?? 'All changes saved'),
          statusTone: _isDirty
              ? AppTone.warning
              : (_notice != null ? AppTone.success : null),
          actions: [
            FilledButton(
              key: const Key('agent-settings-save-button'),
              onPressed: (!widget.daemonRunning || _isBusy || !writable)
                  ? null
                  : () => _save(resetTheme: false),
              child: Text(_isBusy ? 'Saving…' : 'Save Settings'),
            ),
          ],
        ),
      ],
    );
  }
}
