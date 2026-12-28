import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/governance_forms.dart';
import '../../ui/shared/network_policy_editor.dart';
import '../../ui/shared/provider_model_controls.dart';
import '../../ui/widgets/app_banner.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/copy_button.dart';
import '../../ui/widgets/field.dart';
import '../../ui/widgets/tap_surface.dart';
import '../../ui/widgets/page_body.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/settings_group.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/switch_row.dart';
import 'studio_controller.dart';
import 'viewports/constitution_view.dart';
import 'viewports/game_workbench_views.dart';
import 'viewports/phase9_views.dart';
import 'viewports/worker_jobs_view.dart';

enum StudioSettingsSection {
  constitution(
    'Constitution',
    Icons.description_outlined,
    'constitution manifest rules',
  ),
  team('Team & Roles', Icons.groups_outlined, 'workers roles specialist team'),
  models(
    'Models & Routing',
    Icons.tune_outlined,
    'models routing tier provider llm effort defaults',
  ),
  mcpTools('MCPs & Tools', Icons.extension_outlined, 'mcp tools server cli'),
  environment(
    'Network & Binaries',
    Icons.public_outlined,
    'network allowlist internet bun uv ffmpeg binaries permissions',
  ),
  instructions(
    'Instructions & Skills',
    Icons.auto_stories_outlined,
    'instructions prompts skills',
  ),
  governance(
    'Budgets & Modules',
    Icons.shield_outlined,
    'budget spend cap modules governance',
  ),
  linksExports('Links & Exports', Icons.link_outlined, 'links export code');

  const StudioSettingsSection(this.label, this.icon, this.keywords);
  final String label;
  final IconData icon;
  final String keywords;
}

class StudioProjectSettingsModal extends StatefulWidget {
  const StudioProjectSettingsModal({
    super.key,
    required this.client,
    required this.project,
    this.manifest,
    this.initialSection = StudioSettingsSection.constitution,
    this.onToggleModule,
    this.onSaveDefaults,
    this.onRenameProject,
    this.onOpenStudioDefaults,
    this.onOpenProviders,
    this.onOpenMcpVault,
  });

  final StudioApiClient? client;
  final StudioProjectInfo project;
  final StudioManifestDoc? manifest;
  final StudioSettingsSection initialSection;
  final ValueChanged<String>? onToggleModule;
  final Future<void> Function({
    String? provider,
    String? model,
    String? effort,
  })?
  onSaveDefaults;
  final Future<StudioProjectInfo?> Function(String name)? onRenameProject;
  final VoidCallback? onOpenStudioDefaults;
  final VoidCallback? onOpenProviders;
  final VoidCallback? onOpenMcpVault;

  static Future<void> show(
    BuildContext context, {
    required StudioApiClient? client,
    required StudioProjectInfo project,
    StudioManifestDoc? manifest,
    StudioSettingsSection initialSection = StudioSettingsSection.constitution,
    ValueChanged<String>? onToggleModule,
    Future<void> Function({String? provider, String? model, String? effort})?
    onSaveDefaults,
    Future<StudioProjectInfo?> Function(String name)? onRenameProject,
    VoidCallback? onOpenStudioDefaults,
    VoidCallback? onOpenProviders,
    VoidCallback? onOpenMcpVault,
  }) {
    return showDialog<void>(
      context: context,
      builder: (_) => StudioProjectSettingsModal(
        client: client,
        project: project,
        manifest: manifest,
        initialSection: initialSection,
        onToggleModule: onToggleModule,
        onSaveDefaults: onSaveDefaults,
        onRenameProject: onRenameProject,
        onOpenStudioDefaults: onOpenStudioDefaults,
        onOpenProviders: onOpenProviders,
        onOpenMcpVault: onOpenMcpVault,
      ),
    );
  }

  @override
  State<StudioProjectSettingsModal> createState() =>
      _StudioProjectSettingsModalState();
}

class _StudioProjectSettingsModalState
    extends State<StudioProjectSettingsModal> {
  static const List<(String, List<StudioSettingsSection>)> _navGroups = [
    (
      'PROJECT',
      [
        StudioSettingsSection.constitution,
        StudioSettingsSection.team,
        StudioSettingsSection.models,
      ],
    ),
    (
      'CAPABILITIES',
      [
        StudioSettingsSection.mcpTools,
        StudioSettingsSection.environment,
        StudioSettingsSection.instructions,
      ],
    ),
    (
      'GOVERNANCE',
      [StudioSettingsSection.governance, StudioSettingsSection.linksExports],
    ),
  ];

  static List<ModalNavGroup<StudioSettingsSection>> _buildNavGroups() => [
    for (final group in _navGroups)
      ModalNavGroup(
        label: group.$1,
        items: [
          for (final section in group.$2)
            ModalNavEntry(
              itemKey: Key('studio-settings-tab-${section.name}'),
              icon: section.icon,
              label: section.label,
              keywords: section.keywords.split(' '),
              value: section,
            ),
        ],
      ),
  ];

  late StudioSettingsSection _section = widget.initialSection;
  ProvidersCatalog? _catalog;
  final Map<String, TextEditingController> _tierCtrls = {
    'director': TextEditingController(),
    'builder': TextEditingController(),
    'critic': TextEditingController(),
    'fast': TextEditingController(),
  };
  final TextEditingController _projectNameCtrl = TextEditingController();
  final TextEditingController _budgetCapCtrl = TextEditingController();
  final TextEditingController _instructionsCtrl = TextEditingController();
  final TextEditingController _networkAllowlistCtrl = TextEditingController(
    text: defaultTrustedNetworkAllowlist.join('\n'),
  );
  final TextEditingController _maxReviewRoundsCtrl = TextEditingController(
    text: '3',
  );
  final TextEditingController _verifyCommandsCtrl = TextEditingController();
  String _automationMode = 'autonomous';
  bool _autoCommit = true;
  String _reviewerRole = 'critic-qa';
  String _networkMode = 'allowlist';
  bool _savingNetwork = false;
  String? _installingBinaryId;
  bool _savingName = false;
  String _defaultProvider = '';
  String _defaultModel = '';
  String _defaultEffort = '';
  bool _showSkills = false;
  bool _savingAll = false;
  late Set<String> _modules;
  String _instructionsRole = 'director';
  List<StudioCustomToolInfo> _tools = const [];
  List<StudioSkillInfo> _skills = const [];
  List<StudioWorkerInfo> _workers = const [];
  List<StudioBinaryStatusInfo> _binaries = const [];
  List<StudioPermissionRequestInfo> _pendingPermissions = const [];
  String? _status;
  String? _error;

  @override
  void initState() {
    super.initState();
    _projectNameCtrl.text = widget.project.name;
    _defaultProvider = widget.manifest?.defaultProvider ?? '';
    _defaultModel = widget.manifest?.defaultModel ?? '';
    _defaultEffort = widget.manifest?.defaultEffort ?? '';
    _modules = widget.project.modules.toSet();
    unawaited(_loadMetadata());
  }

  @override
  void dispose() {
    for (final c in _tierCtrls.values) {
      c.dispose();
    }
    _projectNameCtrl.dispose();
    _budgetCapCtrl.dispose();
    _instructionsCtrl.dispose();
    _networkAllowlistCtrl.dispose();
    _maxReviewRoundsCtrl.dispose();
    _verifyCommandsCtrl.dispose();
    super.dispose();
  }

  Future<void> _saveProjectName() async {
    final rename = widget.onRenameProject;
    if (rename == null || _savingName) return;
    final trimmed = _projectNameCtrl.text.trim();
    if (trimmed.isEmpty) {
      setState(() {
        _error = 'Project name cannot be empty.';
        _status = null;
      });
      return;
    }
    if (RegExp(r'[A-Za-z]').allMatches(trimmed).length < 3) {
      setState(() {
        _error =
            'Project name must contain at least 3 letters for ticket keys.';
        _status = null;
      });
      return;
    }
    setState(() {
      _savingName = true;
      _error = null;
      _status = null;
    });
    try {
      final updated = await rename(trimmed);
      if (!mounted) return;
      setState(() {
        _savingName = false;
        if (updated != null) {
          _projectNameCtrl.text = updated.name;
          _status = 'Renamed project to "${updated.name}".';
        }
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _savingName = false;
        _error = err.toString();
      });
    }
  }

  Future<void> _loadMetadata() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final cat = await client.fetchProvidersCatalog();
      if (mounted) setState(() => _catalog = cat);
    } catch (_) {}
    try {
      final tools = await client.listCustomTools(widget.project.id);
      if (mounted) setState(() => _tools = tools);
    } catch (_) {}
    try {
      final skills = await client.listProjectSkills(widget.project.id);
      if (mounted) setState(() => _skills = skills);
    } catch (_) {}
    try {
      final workers = await client.listWorkers(widget.project.id);
      if (mounted) setState(() => _workers = workers);
    } catch (_) {}
    await _loadEnvironment();
    await _loadRoleInstructions(_instructionsRole);
  }

  Future<void> _loadEnvironment() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final policy = await client.getProjectNetworkPolicy(widget.project.id);
      if (mounted) {
        setState(() {
          _networkMode = policy.mode;
          _networkAllowlistCtrl.text = policy.allowlist.join('\n');
        });
      }
    } catch (_) {}
    try {
      final auto = await client.getProjectAutomationPolicy(widget.project.id);
      if (mounted) {
        setState(() {
          _automationMode = auto.mode;
          _autoCommit = auto.autoCommit;
          _maxReviewRoundsCtrl.text = '${auto.maxReviewRounds}';
          _reviewerRole = auto.reviewerRole;
          _verifyCommandsCtrl.text = auto.verifyCommands.join('\n');
        });
      }
    } catch (_) {}
    try {
      final bins = await client.listProjectBinaries(widget.project.id);
      if (mounted) setState(() => _binaries = bins);
    } catch (_) {}
    try {
      final reqs = await client.listPermissionRequests(
        widget.project.id,
        pendingOnly: true,
      );
      if (mounted) setState(() => _pendingPermissions = reqs);
    } catch (_) {}
  }

  Future<void> _saveNetworkPolicy() async {
    final client = widget.client;
    if (client == null || _savingNetwork) return;
    if (_networkMode == 'allow_all') {
      final confirmed = await showConfirmDialog(
        context,
        title: 'Allow all outbound hosts?',
        message: 'Allowing all hosts disables outbound host restrictions for this Studio project.',
        confirmLabel: 'Allow all',
        destructive: true,
      );
      if (!confirmed || !mounted) return;
    }
    setState(() {
      _savingNetwork = true;
      _error = null;
      _status = null;
    });
    final allowlist = parseNetworkAllowlistText(_networkAllowlistCtrl.text);
    try {
      final saved = await client.updateProjectNetworkPolicy(
        widget.project.id,
        mode: _networkMode,
        allowlist: allowlist,
      );
      if (!mounted) return;
      setState(() {
        _savingNetwork = false;
        _networkMode = saved.mode;
        _networkAllowlistCtrl.text = saved.allowlist.join('\n');
        _status = 'Saved project network policy.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _savingNetwork = false;
        _error = err.toString();
      });
    }
  }

  Future<void> _installBinary(String binaryId) async {
    final client = widget.client;
    if (client == null || _installingBinaryId != null) return;
    setState(() {
      _installingBinaryId = binaryId;
      _error = null;
      _status = null;
    });
    try {
      final updated = await client.installProjectBinary(
        widget.project.id,
        binaryId,
      );
      await _loadEnvironment();
      if (!mounted) return;
      setState(() {
        _installingBinaryId = null;
        _status =
            'Installed ${updated.label} into ${updated.preferredRelPath}.';
      });
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _installingBinaryId = null;
        _error = err.toString();
      });
    }
  }

  Future<void> _removeBinary(String binaryId, String label) async {
    final client = widget.client;
    if (client == null) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove $label?',
      message: 'Remove "$label" from this project\'s .meerai/bin/ folder?',
      confirmLabel: 'Remove',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    try {
      await client.removeProjectBinary(widget.project.id, binaryId);
      await _loadEnvironment();
      if (mounted) {
        setState(() => _status = 'Removed $binaryId from .meerai/bin/.');
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _decidePermission(
    StudioPermissionRequestInfo req,
    bool approve, {
    String? target,
    List<String> extraPatterns = const [],
  }) async {
    final client = widget.client;
    if (client == null) return;
    setState(() {
      _error = null;
      _status = null;
    });
    try {
      await client.decidePermissionRequest(
        widget.project.id,
        req.id,
        approve: approve,
        target: target,
      );
      if (approve && extraPatterns.isNotEmpty) {
        final policy = await client.getProjectNetworkPolicy(widget.project.id);
        final nextMode = policy.mode == 'deny' ? 'allowlist' : policy.mode;
        final merged = mergeNetworkAllowlistPatterns(
          policy.allowlist,
          extraPatterns,
        );
        await client.updateProjectNetworkPolicy(
          widget.project.id,
          mode: nextMode,
          allowlist: merged,
        );
      }
      await _loadEnvironment();
      if (mounted) {
        final label = target ?? req.target;
        setState(() {
          _status = approve
              ? 'Approved ${req.kind}: $label.'
              : 'Denied ${req.kind}: ${req.target}.';
        });
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _loadRoleInstructions(String roleId) async {
    final client = widget.client;
    if (client == null) return;
    try {
      final doc = await client.getRoleInstructions(widget.project.id, roleId);
      if (!mounted) return;
      _instructionsCtrl.text = doc.content;
    } catch (_) {}
  }

  double? _parseBudgetCap() {
    final capRaw = _budgetCapCtrl.text.trim();
    if (capRaw.isEmpty) return null;
    final parsed = double.tryParse(capRaw);
    if (parsed == null || !parsed.isFinite || parsed < 0) {
      throw const FormatException(
        'Project max spend must be a non-negative number.',
      );
    }
    return parsed;
  }

  Future<void> _saveGovernance() async {
    final client = widget.client;
    if (client == null) return;
    final tiers = <String, String>{};
    for (final entry in _tierCtrls.entries) {
      final val = entry.value.text.trim();
      if (val.isNotEmpty) tiers[entry.key] = val;
    }
    final cap = _parseBudgetCap();
    await client.updateProjectGovernance(
      widget.project.id,
      projectMaxCostUsd: cap,
      roleTierModels: tiers,
    );
  }

  Future<void> _saveInstructions() async {
    final client = widget.client;
    if (client == null) return;
    try {
      await client.saveRoleInstructions(
        widget.project.id,
        _instructionsRole,
        content: _instructionsCtrl.text,
      );
      if (mounted) {
        setState(() {
          _status = 'Saved instructions for $_instructionsRole.';
          _error = null;
        });
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _addCustomRoleDialog() async {
    final client = widget.client;
    if (client == null) return;
    final result = await showCustomRoleFormDialog(
      context,
      title: 'Add Custom Role',
      confirmLabel: 'Create Role',
      labelFieldTitle: 'Display Label',
    );
    if (result == null || !mounted) return;
    try {
      await client.saveCustomRole(
        widget.project.id,
        roleId: result.id,
        label: result.label,
        instructions: result.instructions,
      );
      if (mounted) {
        setState(() => _status = 'Created custom role.');
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _addToolDialog() async {
    final client = widget.client;
    if (client == null) return;
    final result = await showCustomToolFormDialog(
      context,
      title: 'Add Custom Workspace Tool',
      confirmLabel: 'Save Tool',
    );
    if (result == null || !mounted) return;
    try {
      await client.saveCustomTool(
        widget.project.id,
        StudioCustomToolInfo(
          id: result.id,
          description: result.description,
          command: result.command,
        ),
      );
      final tools = await client.listCustomTools(widget.project.id);
      if (mounted) setState(() => _tools = tools);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _deleteTool(String toolId) async {
    final client = widget.client;
    if (client == null) return;
    final confirmed = await showConfirmDialog(
      context,
      title: 'Delete custom tool?',
      message: 'Delete "$toolId" from this project?',
      confirmLabel: 'Delete',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    try {
      await client.deleteCustomTool(widget.project.id, toolId);
      final tools = await client.listCustomTools(widget.project.id);
      if (mounted) setState(() => _tools = tools);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Widget _buildStatusBanner(BuildContext context) {
    if (_status == null && _error == null) return const SizedBox.shrink();
    final isError = _error != null;
    final msg = _error ?? _status!;
    return Padding(
      padding: const EdgeInsets.only(bottom: AppSpacing.md),
      child: AppBanner(
        tone: isError ? AppTone.destructive : AppTone.success,
        message: msg,
        selectable: isError,
      ),
    );
  }

  Widget _buildEnvironmentSection(BuildContext context, Widget banner) {
    final colors = AppColors.of(context);
    return PageBody(
      maxWidth: AppLayout.settingsContentMaxWidth,
      children: [
        const SettingsPageHeader(
          title: 'Network & Binaries',
          subtitle: 'Control outbound network access, standalone .meerai/bin/ tools, and worker permission requests for this project.',
        ),
        const SizedBox(height: AppSpacing.xl),
        banner,
        SettingsGroup(
          title: 'Outbound Network Policy',
          children: [
            Padding(
              padding: AppInsets.card,
              child: NetworkPolicyEditor(
                mode: _networkMode,
                allowlistController: _networkAllowlistCtrl,
                allowlistFieldKey: const Key('studio-network-allowlist-input'),
                saveButtonKey: const Key('studio-network-save-btn'),
                saving: _savingNetwork,
                onModeChanged: (next) => setState(() => _networkMode = next),
                onAllowlistChanged: () => setState(() {}),
                onSave: () => unawaited(_saveNetworkPolicy()),
              ),
            ),
          ],
        ),
        const SizedBox(height: AppSpacing.xl),
        SettingsGroup(
          title: 'Standalone Binaries (.meerai/bin/)',
          children: [
            if (_binaries.isEmpty)
              Padding(
                padding: AppInsets.card,
                child: Text(
                  'Connect a project daemon to inspect standalone binaries.',
                  style: TextStyle(
                    fontSize: 13.0,
                    color: colors.mutedForeground,
                  ),
                ),
              )
            else
              for (final bin in _binaries)
                SettingsRow(
                  title:
                      '${bin.label} (${bin.executable}) · replaces ${bin.replaces}',
                  subtitle: switch (bin.source) {
                    'project' => 'Project: ${bin.preferredRelPath}',
                    'studio_cache' => 'Studio cache: ${bin.resolvedPath ?? ''}',
                    'system' => 'System PATH: ${bin.resolvedPath ?? ''}',
                    _ => 'Not installed · target ${bin.preferredRelPath}',
                  },
                  trailing: bin.isInstalledInProject
                      ? OutlinedButton(
                          key: Key('studio-binary-remove-${bin.id}'),
                          style: AppButtonStyles.compactOutlined(context),
                          onPressed: () =>
                              unawaited(_removeBinary(bin.id, bin.label)),
                          child: const Text('Remove'),
                        )
                      : (bin.installable
                            ? FilledButton(
                                key: Key('studio-binary-install-${bin.id}'),
                                style: AppButtonStyles.compactFilled(context),
                                onPressed: _installingBinaryId != null
                                    ? null
                                    : () => unawaited(_installBinary(bin.id)),
                                child: Text(
                                  _installingBinaryId == bin.id
                                      ? 'Installing…'
                                      : 'Install',
                                ),
                              )
                            : const SizedBox.shrink()),
                ),
          ],
        ),
        if (_pendingPermissions.isNotEmpty) ...[
          const SizedBox(height: AppSpacing.xl),
          SettingsGroup(
            title: 'Pending Worker Requests (${_pendingPermissions.length})',
            children: [
              for (final req in _pendingPermissions)
                SettingsRow(
                  key: Key('studio-settings-perm-${req.id}'),
                  title:
                      '${req.roleId} · ${req.kind.toUpperCase()} · ${req.target}',
                  subtitle: req.reason.isNotEmpty ? req.reason : null,
                  trailing: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      FilledButton(
                        key: Key('studio-settings-perm-approve-${req.id}'),
                        style: AppButtonStyles.compactFilled(context),
                        onPressed: () {
                          if (req.kind == 'network') {
                            unawaited(() async {
                              final result = await showAddNetworkUrlDialog(
                                context,
                                initialPatterns: suggestNetworkUrlPattern(
                                  req.target,
                                ),
                              );
                              if (result == null ||
                                  result.patterns.isEmpty ||
                                  !mounted) {
                                return;
                              }
                              await _decidePermission(
                                req,
                                true,
                                target: result.patterns.first,
                                extraPatterns: result.patterns.skip(1).toList(),
                              );
                            }());
                          } else {
                            unawaited(_decidePermission(req, true));
                          }
                        },
                        child: Text(switch (req.kind) {
                          'network' => 'Add URL pattern',
                          'mcp' => 'Trust & Enable',
                          'hooks' => 'Trust Hooks',
                          'binary' => 'Install',
                          _ => 'Approve',
                        }),
                      ),
                      const SizedBox(width: 6),
                      OutlinedButton(
                        key: Key('studio-settings-perm-deny-${req.id}'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () =>
                            unawaited(_decidePermission(req, false)),
                        child: const Text('Deny'),
                      ),
                    ],
                  ),
                ),
            ],
          ),
        ],
      ],
    );
  }

  Widget _buildBody(BuildContext context) {
    final colors = AppColors.of(context);
    final banner = _buildStatusBanner(context);

    return switch (_section) {
      StudioSettingsSection.constitution => PageFrame(
        maxWidth: AppLayout.settingsContentMaxWidth,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            const SettingsPageHeader(
              title: 'Constitution & Manifest',
              subtitle:
                  'Define project rules, constraints, and studio manifest.',
            ),
            const SizedBox(height: AppSpacing.xl),
            banner,
            if (widget.onRenameProject != null) ...[
              SettingsGroup(
                title: 'Project',
                children: [
                  Padding(
                    padding: AppInsets.card,
                    child: Field(
                      label: 'Project name',
                      trailing: FilledButton(
                        key: const Key('studio-settings-project-name-save'),
                        style: AppButtonStyles.fieldFilled(context),
                        onPressed: _savingName
                            ? null
                            : () => unawaited(_saveProjectName()),
                        child: const Text('Save'),
                      ),
                      child: TextField(
                        key: const Key('studio-settings-project-name-input'),
                        controller: _projectNameCtrl,
                        onSubmitted: (_) => unawaited(_saveProjectName()),
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: AppSpacing.lg),
            ],
            Expanded(
              child: Container(
                padding: AppInsets.card,
                decoration: BoxDecoration(
                  color: colors.card,
                  borderRadius: AppRadii.radiusLg,
                  border: Border.all(color: colors.border),
                ),
                child: ConstitutionView(
                  client: widget.client,
                  projectId: widget.project.id,
                  manifest: widget.manifest,
                ),
              ),
            ),
          ],
        ),
      ),
      StudioSettingsSection.environment => _buildEnvironmentSection(
        context,
        banner,
      ),
      StudioSettingsSection.team => PageFrame(
        maxWidth: AppLayout.settingsContentMaxWidth,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SettingsPageHeader(
              title: 'Team & Roles',
              subtitle: 'Shared roles (Product Manager, Director, Critic QA) are always active. Modules add specialists; custom roles live in studio/roles/.',
              trailing: FilledButton.icon(
                key: const Key('studio-settings-add-role-btn'),
                onPressed: widget.client == null
                    ? null
                    : () => unawaited(_addCustomRoleDialog()),
                icon: const Icon(Icons.person_add_outlined, size: 15),
                label: const Text('Add Custom Role'),
              ),
            ),
            const SizedBox(height: AppSpacing.xl),
            banner,
            Expanded(
              child: WorkerJobsView(
                client: widget.client,
                project: widget.project,
                manifest: widget.manifest,
                showLaunchpad: false,
                showJobs: false,
                onOpenStudioDefaults: widget.onOpenStudioDefaults,
                onOpenProviders: widget.onOpenProviders,
                onOpenMcpVault: widget.onOpenMcpVault,
              ),
            ),
          ],
        ),
      ),
      StudioSettingsSection.models => PageBody(
        maxWidth: AppLayout.settingsContentMaxWidth,
        children: [
          SettingsPageHeader(
            title: 'Models & Routing',
            subtitle: 'Choose project defaults and assign provider/model pairs per role tier.',
            trailing: widget.onOpenProviders != null
                ? OutlinedButton.icon(
                    onPressed: widget.onOpenProviders,
                    icon: const Icon(Icons.key_outlined, size: 14),
                    label: const Text('Provider Vault'),
                  )
                : null,
          ),
          const SizedBox(height: AppSpacing.xl),
          banner,
          if (widget.onSaveDefaults != null) ...[
            SettingsGroup(
              title: 'Project Default Model',
              subtitle: 'Overrides Studio defaults for roles in this project.',
              children: [
                Padding(
                  padding: AppInsets.card,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      LayoutBuilder(
                        builder: (context, constraints) {
                          final provField = Field(
                            label: 'Provider',
                            child: Select<String>(
                              dropdownKey: const Key(
                                'studio-settings-default-provider',
                              ),
                              value: _defaultProvider,
                              options: [
                                const SelectOption(
                                  value: '',
                                  label: 'Studio default (inherit)',
                                ),
                                for (final p
                                    in _catalog?.providers ??
                                        const <ProviderSummary>[])
                                  SelectOption(
                                    value: p.id,
                                    label: p.displayName,
                                  ),
                                if (_defaultProvider.isNotEmpty &&
                                    !(_catalog?.providers ??
                                            const <ProviderSummary>[])
                                        .any((p) => p.id == _defaultProvider))
                                  SelectOption(
                                    value: _defaultProvider,
                                    label: _defaultProvider,
                                  ),
                              ],
                              onChanged: (next) => setState(() {
                                _defaultProvider = next ?? '';
                                _defaultModel = '';
                              }),
                            ),
                          );
                          final modelField = Field(
                            label: 'Model',
                            child: Select<String>(
                              dropdownKey: const Key(
                                'studio-settings-default-model',
                              ),
                              value: _defaultModel,
                              options: [
                                const SelectOption(
                                  value: '',
                                  label: 'Studio default (inherit)',
                                ),
                                for (final m
                                    in (_catalog?.models ?? const <ModelItem>[])
                                        .where(
                                          (m) =>
                                              _defaultProvider.isEmpty ||
                                              m.provider == _defaultProvider,
                                        ))
                                  SelectOption(
                                    value: m.id,
                                    label: m.displayName,
                                  ),
                                if (_defaultModel.isNotEmpty &&
                                    !(_catalog?.models ?? const <ModelItem>[])
                                        .where(
                                          (m) =>
                                              _defaultProvider.isEmpty ||
                                              m.provider == _defaultProvider,
                                        )
                                        .any((m) => m.id == _defaultModel))
                                  SelectOption(
                                    value: _defaultModel,
                                    label: _defaultModel,
                                  ),
                              ],
                              onChanged: (next) =>
                                  setState(() => _defaultModel = next ?? ''),
                            ),
                          );
                          if (constraints.maxWidth < 520) {
                            return Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                provField,
                                const SizedBox(height: AppSpacing.md),
                                modelField,
                              ],
                            );
                          }
                          return Row(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Expanded(child: provField),
                              const SizedBox(width: AppSpacing.md),
                              Expanded(child: modelField),
                            ],
                          );
                        },
                      ),
                      const SizedBox(height: AppSpacing.lg),
                      Field(
                        label: 'Reasoning effort',
                        child: Select<String>(
                          dropdownKey: const Key(
                            'studio-settings-default-effort',
                          ),
                          value: _defaultEffort,
                          options: const [
                            SelectOption(value: '', label: 'Default (inherit)'),
                            SelectOption(value: 'low', label: 'Low'),
                            SelectOption(value: 'medium', label: 'Medium'),
                            SelectOption(value: 'high', label: 'High'),
                            SelectOption(
                              value: 'extrahigh',
                              label: 'Extra High',
                            ),
                            SelectOption(value: 'max', label: 'Max'),
                          ],
                          onChanged: (next) =>
                              setState(() => _defaultEffort = next ?? ''),
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
            const SizedBox(height: AppSpacing.xl),
          ],
          SettingsGroup(
            title: 'Role-Tier Routing',
            subtitle: 'Format: provider/model. Leave empty to inherit the project default.',
            children: [
              for (final tier in const [
                'director',
                'builder',
                'critic',
                'fast',
              ])
                SettingsRow(
                  title: '${tier[0].toUpperCase()}${tier.substring(1)} tier',
                  subtitle: switch (tier) {
                    'director' => 'Used by Director and Product Manager.',
                    'builder' => 'Used by 3D, 2D, shader, audio, video, and code specialists.',
                    'critic' => 'Used by Critic QA and accessibility auditors.',
                    _ => 'Used for lightweight summaries and helper tasks.',
                  },
                  trailing: SizedBox(
                    width: 260,
                    child: TextField(
                      key: Key('studio-settings-tier-$tier'),
                      controller: _tierCtrls[tier],
                      style: AppTypography.monoStyle(13.0),
                      decoration: InputDecoration(
                        isDense: true,
                        hintText: _catalog?.models.isNotEmpty == true
                            ? '${_catalog!.models.first.provider}/${_catalog!.models.first.id}'
                            : 'provider/model',
                        suffixIcon: IconButton(
                          tooltip: 'Pick model for $tier tier',
                          onPressed: _catalog == null
                              ? null
                              : () async {
                                  final picked =
                                      await showProviderModelPairPickerDialog(
                                        context,
                                        catalog: _catalog!,
                                        currentValue: _tierCtrls[tier]!.text
                                            .trim(),
                                        title:
                                            'Model for ${tier[0].toUpperCase()}${tier.substring(1)} tier',
                                      );
                                  if (picked != null && mounted) {
                                    setState(() {
                                      _tierCtrls[tier]!.text = picked;
                                    });
                                  }
                                },
                          icon: const Icon(Icons.tune_outlined, size: 16),
                        ),
                      ),
                    ),
                  ),
                ),
            ],
          ),
          const SizedBox(height: AppSpacing.xl),
          SettingsGroup(
            title: 'Studio Defaults & Vault',
            children: [
              SettingsRow(
                title: 'Studio Default Model',
                subtitle: 'Open global default model settings for Studio.',
                trailing: OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: widget.onOpenStudioDefaults,
                  child: const Text('Configure'),
                ),
              ),
              SettingsRow(
                title: 'Provider Vault',
                subtitle: 'Manage API keys, local servers, and OAuth logins.',
                trailing: OutlinedButton(
                  style: AppButtonStyles.compactOutlined(context),
                  onPressed: widget.onOpenProviders,
                  child: const Text('Open Vault'),
                ),
              ),
            ],
          ),
        ],
      ),
      StudioSettingsSection.mcpTools => PageBody(
        maxWidth: AppLayout.settingsContentMaxWidth,
        children: [
          SettingsPageHeader(
            title: 'MCPs & Tools',
            subtitle: 'Manage workspace MCP servers and custom CLI tools.',
            trailing: Wrap(
              spacing: AppSpacing.sm,
              runSpacing: AppSpacing.xs,
              children: [
                if (widget.onOpenMcpVault != null)
                  OutlinedButton.icon(
                    onPressed: widget.onOpenMcpVault,
                    icon: const Icon(Icons.extension_outlined, size: 15),
                    label: const Text('Open MCP Vault'),
                  ),
                FilledButton.icon(
                  key: const Key('studio-settings-add-tool-btn'),
                  onPressed: widget.client == null
                      ? null
                      : () => unawaited(_addToolDialog()),
                  icon: const Icon(Icons.add, size: 15),
                  label: const Text('Add Custom Tool'),
                ),
              ],
            ),
          ),
          const SizedBox(height: AppSpacing.xl),
          banner,
          SettingsGroup(
            title: 'Workspace Tools (.meerai/tools/*.yml)',
            children: _tools.isEmpty
                ? [
                    Padding(
                      padding: AppInsets.card,
                      child: Text(
                        'No custom workspace tools configured yet.',
                        style: AppTypography.bodySecondary(
                          colors.mutedForeground,
                        ),
                      ),
                    ),
                  ]
                : [
                    for (final tool in _tools)
                      SettingsRow(
                        title: tool.id,
                        subtitle: '${tool.command} · ${tool.effect}',
                        trailing: IconButton(
                          tooltip: 'Delete tool',
                          icon: const Icon(Icons.delete_outline, size: 16),
                          onPressed: () => unawaited(_deleteTool(tool.id)),
                        ),
                      ),
                  ],
          ),
        ],
      ),
      StudioSettingsSection.instructions => PageFrame(
        maxWidth: AppLayout.settingsContentMaxWidth,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            const SettingsPageHeader(
              title: 'Instructions & Skills',
              subtitle: 'Edit per-role prompt overrides and inspect workspace skills.',
            ),
            const SizedBox(height: AppSpacing.lg),
            banner,
            Row(
              children: [
                Expanded(
                  child: Text(
                    'Role Prompt Override',
                    style: AppTypography.settingsHeadingStyle(
                      colors.foreground,
                    ),
                  ),
                ),
                SizedBox(
                  width: 220,
                  child: Select<String>(
                    value: _instructionsRole,
                    options: [
                      if (_workers.isNotEmpty)
                        for (final w in _workers)
                          SelectOption(value: w.roleId, label: w.label)
                      else ...const [
                        SelectOption(value: 'director', label: 'Director'),
                        SelectOption(
                          value: 'product-manager',
                          label: 'Product Manager',
                        ),
                        SelectOption(value: 'critic-qa', label: 'Critic QA'),
                        SelectOption(value: 'dev', label: 'Developer'),
                      ],
                    ],
                    onChanged: (next) {
                      if (next == null) return;
                      setState(() => _instructionsRole = next);
                      unawaited(_loadRoleInstructions(next));
                    },
                  ),
                ),
              ],
            ),
            const SizedBox(height: 10),
            Expanded(
              child: Container(
                padding: AppInsets.card,
                decoration: BoxDecoration(
                  color: colors.card,
                  borderRadius: AppRadii.radiusLg,
                  border: Border.all(color: colors.border),
                ),
                child: TextField(
                  controller: _instructionsCtrl,
                  maxLines: null,
                  expands: true,
                  textAlignVertical: TextAlignVertical.top,
                  style: AppTypography.monoStyle(
                    13.5,
                    color: colors.foreground,
                  ),
                  decoration: const InputDecoration(
                    hintText:
                        'Role-specific instructions (studio/prompts/<role>.md)',
                    border: InputBorder.none,
                    enabledBorder: InputBorder.none,
                    focusedBorder: InputBorder.none,
                  ),
                ),
              ),
            ),
            const SizedBox(height: AppSpacing.md),
            Container(
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: AppRadii.radiusLg,
                border: Border.all(color: colors.border),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                mainAxisSize: MainAxisSize.min,
                children: [
                  TapSurface(
                    borderRadius: AppRadii.radiusLg,
                    onTap: () => setState(() => _showSkills = !_showSkills),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 14,
                        vertical: 10,
                      ),
                      child: Row(
                        children: [
                          Icon(
                            Icons.auto_stories_outlined,
                            size: 15,
                            color: colors.mutedForeground,
                          ),
                          const SizedBox(width: 8),
                          Expanded(
                            child: Text(
                              'Discovered Skills (${_skills.length})',
                              style: AppTypography.rowTitle(colors.foreground),
                            ),
                          ),
                          Icon(
                            _showSkills ? Icons.expand_less : Icons.expand_more,
                            size: 18,
                            color: colors.mutedForeground,
                          ),
                        ],
                      ),
                    ),
                  ),
                  if (_showSkills)
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxHeight: 96),
                      child: SingleChildScrollView(
                        padding: const EdgeInsets.fromLTRB(14, 0, 14, 12),
                        child: _skills.isEmpty
                            ? Text(
                                'No workspace skills found in .meerai/skills/.',
                                style: AppTypography.bodySecondary(
                                  colors.mutedForeground,
                                ),
                              )
                            : Wrap(
                                spacing: 6,
                                runSpacing: 6,
                                children: [
                                  for (final s in _skills)
                                    StatusBadge(label: s.id),
                                ],
                              ),
                      ),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
      StudioSettingsSection.governance => PageBody(
        maxWidth: AppLayout.settingsContentMaxWidth,
        children: [
          const SettingsPageHeader(
            title: 'Budgets & Modules',
            subtitle:
                'Set project spend limits and toggle active Studio modules.',
          ),
          const SizedBox(height: AppSpacing.xl),
          banner,
          SettingsGroup(
            title: 'Spend Limit',
            children: [
              SettingsRow(
                title: 'Project Max Spend (USD)',
                subtitle: 'Leave empty for unlimited spend on this project.',
                trailing: SizedBox(
                  width: 220,
                  child: TextField(
                    controller: _budgetCapCtrl,
                    keyboardType: const TextInputType.numberWithOptions(
                      decimal: true,
                    ),
                    style: AppTypography.monoStyle(13.5),
                    decoration: const InputDecoration(hintText: 'e.g. 25.00'),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: AppSpacing.xl),
          SettingsGroup(
            title: 'Review & Automation',
            children: [
              SettingsRow(
                title: 'Automation Mode',
                subtitle: 'Autonomous runs AI review, loops fixes, applies, and optionally commits.',
                trailing: SizedBox(
                  width: 260,
                  child: Select<String>(
                    dropdownKey: const Key('studio-automation-mode-dropdown'),
                    value: _automationMode,
                    options: const [
                      SelectOption(value: 'autonomous', label: 'Autonomous'),
                      SelectOption(value: 'review_only', label: 'Review Only'),
                      SelectOption(value: 'manual', label: 'Manual'),
                    ],
                    onChanged: (val) {
                      if (val != null) setState(() => _automationMode = val);
                    },
                  ),
                ),
              ),
              SwitchRow(
                padding: AppInsets.settingsRow,
                switchKey: const Key('studio-automation-autocommit-switch'),
                title: 'Auto-Commit Touched Files',
                subtitle: 'Commit only files modified by the ticket (plus studio/plan.json) when approved.',
                value: _autoCommit,
                onChanged: _automationMode == 'autonomous'
                    ? (val) => setState(() => _autoCommit = val)
                    : null,
              ),
              SettingsRow(
                title: 'Max Review Rounds',
                subtitle: 'Maximum auto-fix rounds before escalating to human Needs Review (1–10).',
                trailing: SizedBox(
                  width: 100,
                  child: TextField(
                    key: const Key('studio-automation-rounds-field'),
                    controller: _maxReviewRoundsCtrl,
                    keyboardType: TextInputType.number,
                    style: AppTypography.monoStyle(13.5),
                  ),
                ),
              ),
              SettingsRow(
                title: 'Reviewer Role',
                subtitle:
                    'Read-only worker role that reviews completed tickets.',
                trailing: SizedBox(
                  width: 260,
                  child: Select<String>(
                    dropdownKey: const Key(
                      'studio-automation-reviewer-dropdown',
                    ),
                    value: _workers.any((w) => w.roleId == _reviewerRole)
                        ? _reviewerRole
                        : 'critic-qa',
                    options: [
                      if (!_workers.any((w) => w.roleId == 'critic-qa'))
                        const SelectOption(
                          value: 'critic-qa',
                          label: 'critic-qa',
                        ),
                      for (final w in _workers)
                        SelectOption(value: w.roleId, label: w.roleId),
                    ],
                    onChanged: (val) {
                      if (val != null) setState(() => _reviewerRole = val);
                    },
                  ),
                ),
              ),
              Padding(
                padding: AppInsets.settingsRow,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      'Pre-QA Verify Commands',
                      style: AppTypography.rowTitle(colors.foreground),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      'One shell command per line (e.g. bun test). Runs before AI review and via studio_verify_change_request.',
                      style: AppTypography.bodySecondary(
                        colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 8),
                    TextField(
                      key: const Key('studio-automation-verify-commands-field'),
                      controller: _verifyCommandsCtrl,
                      minLines: 2,
                      maxLines: 5,
                      style: AppTypography.monoStyle(12.5),
                      decoration: const InputDecoration(
                        hintText: 'bun test\nbunx tsc --noEmit',
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: AppSpacing.xl),
          SettingsGroup(
            title:
                'Active Modules (${_modules.length}/${allStudioModules.length})',
            children: [
              Padding(
                padding: AppInsets.card,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      'Modules enable domain viewports, tools, and specialists. Shared roles (Director, Product Manager, Critic QA) stay active in every project.',
                      style: AppTypography.bodySecondary(
                        colors.mutedForeground,
                      ),
                    ),
                    const SizedBox(height: 10),
                    Wrap(
                      spacing: 8,
                      runSpacing: 8,
                      children: [
                        for (final moduleId in allStudioModules)
                          Builder(
                            builder: (context) {
                              final enabled = _modules.contains(moduleId);
                              return Tooltip(
                                message: studioModuleDescription(moduleId),
                                child: TapSurface(
                                  borderRadius: AppRadii.radiusMd,
                                  selected: enabled,
                                  selectedColor: colors.tintFill(
                                    colors.activeAccent,
                                  ),
                                  color: enabled
                                      ? null
                                      : colors.secondary.withValues(alpha: 0.5),
                                  onTap: widget.onToggleModule == null
                                      ? null
                                      : () {
                                          setState(() {
                                            if (enabled) {
                                              _modules.remove(moduleId);
                                            } else {
                                              _modules.add(moduleId);
                                            }
                                          });
                                          widget.onToggleModule!(moduleId);
                                        },
                                  child: Padding(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 10,
                                      vertical: 7,
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        Icon(
                                          enabled
                                              ? Icons.check_circle
                                              : Icons.circle_outlined,
                                          size: 14,
                                          color: enabled
                                              ? colors.activeAccent
                                              : colors.mutedForeground,
                                        ),
                                        const SizedBox(width: 6),
                                        Text(
                                          studioModuleLabel(moduleId),
                                          style: TextStyle(
                                            fontSize: 13,
                                            color: colors.foreground,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                              );
                            },
                          ),
                      ],
                    ),
                  ],
                ),
              ),
            ],
          ),
        ],
      ),
      StudioSettingsSection.linksExports => PageBody(
        maxWidth: AppLayout.settingsContentMaxWidth,
        children: [
          const SettingsPageHeader(
            title: 'Links & Exports',
            subtitle:
                'Manage read-only project links and runtime code exports.',
          ),
          const SizedBox(height: AppSpacing.xl),
          banner,
          SettingsGroup(
            title: 'Read-Only Links',
            children: [
              Padding(
                padding: AppInsets.card,
                child: ProjectLinksView(
                  client: widget.client,
                  projectId: widget.project.id,
                ),
              ),
            ],
          ),
          const SizedBox(height: AppSpacing.xl),
          SettingsGroup(
            title: 'Runtime Exports',
            children: [
              SizedBox(
                height: 360,
                child: Padding(
                  padding: AppInsets.card,
                  child: CodeWiringView(
                    client: widget.client,
                    projectId: widget.project.id,
                    studioKind: widget.project.studioKind,
                  ),
                ),
              ),
            ],
          ),
        ],
      ),
    };
  }

  Future<void> _saveAllModelsAndRouting() async {
    if (_savingAll) return;
    setState(() {
      _savingAll = true;
      _error = null;
      _status = null;
    });
    try {
      if (widget.onSaveDefaults != null) {
        await widget.onSaveDefaults!(
          provider: _defaultProvider.isEmpty ? null : _defaultProvider,
          model: _defaultModel.isEmpty ? null : _defaultModel,
          effort: _defaultEffort.isEmpty ? null : _defaultEffort,
        );
      }
      final client = widget.client;
      if (client != null) {
        final tiers = <String, String>{};
        for (final entry in _tierCtrls.entries) {
          final val = entry.value.text.trim();
          if (val.isNotEmpty) tiers[entry.key] = val;
        }
        final cap = _parseBudgetCap();
        await client.updateProjectGovernance(
          widget.project.id,
          projectMaxCostUsd: cap,
          roleTierModels: tiers,
        );
      }
      if (!mounted) return;
      setState(() {
        _savingAll = false;
        _status = 'Saved model defaults and role routing.';
      });
    } catch (err) {
      if (mounted) {
        setState(() {
          _savingAll = false;
          _error = err.toString();
        });
      }
    }
  }

  Future<void> _saveGovernancePage() async {
    final client = widget.client;
    if (client == null || _savingAll) return;
    setState(() {
      _savingAll = true;
      _error = null;
      _status = null;
    });
    try {
      await _saveGovernance();
      final rounds = (int.tryParse(_maxReviewRoundsCtrl.text.trim()) ?? 3)
          .clamp(1, 10);
      final verifyCommands = _verifyCommandsCtrl.text
          .split('\n')
          .map((line) => line.trim())
          .where((line) => line.isNotEmpty)
          .toList(growable: false);
      final saved = await client.updateProjectAutomationPolicy(
        widget.project.id,
        mode: _automationMode,
        autoCommit: _autoCommit,
        maxReviewRounds: rounds,
        reviewerRole: _reviewerRole,
        verifyCommands: verifyCommands,
      );
      if (!mounted) return;
      setState(() {
        _savingAll = false;
        _automationMode = saved.mode;
        _autoCommit = saved.autoCommit;
        _maxReviewRoundsCtrl.text = '${saved.maxReviewRounds}';
        _reviewerRole = saved.reviewerRole;
        _verifyCommandsCtrl.text = saved.verifyCommands.join('\n');
        _status = 'Saved budget and automation policy.';
      });
    } catch (err) {
      if (mounted) {
        setState(() {
          _savingAll = false;
          _error = err.toString();
        });
      }
    }
  }

  Widget? _buildFooter(BuildContext context) {
    final (
      Key? key,
      String label,
      VoidCallback? onPressed,
    ) = switch (_section) {
      StudioSettingsSection.models => (
        const Key('studio-settings-save-routing-btn'),
        _savingAll ? 'Saving…' : 'Save Model Settings',
        _savingAll || (widget.client == null && widget.onSaveDefaults == null)
            ? null
            : () => unawaited(_saveAllModelsAndRouting()),
      ),
      StudioSettingsSection.instructions => (
        const Key('studio-settings-save-instructions-btn'),
        'Save Instructions',
        widget.client == null ? null : () => unawaited(_saveInstructions()),
      ),
      StudioSettingsSection.governance => (
        const Key('studio-settings-save-budget-btn'),
        _savingAll ? 'Saving…' : 'Save Budget & Automation',
        widget.client == null || _savingAll
            ? null
            : () => unawaited(_saveGovernancePage()),
      ),
      _ => (null, '', null),
    };
    if (label.isEmpty) return null;
    return SettingsFooterBar(
      decorated: false,
      statusText: _error ?? _status,
      statusTone: _error != null
          ? AppTone.destructive
          : (_status != null ? AppTone.success : null),
      actions: [
        FilledButton(key: key, onPressed: onPressed, child: Text(label)),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return SearchableSettingsModalShell<StudioSettingsSection>(
      sidebarTitle: widget.project.name,
      groups: _buildNavGroups(),
      selected: _section,
      searchKey: const Key('studio-settings-search'),
      searchHint: 'Search project settings',
      closeButtonKey: const Key('studio-settings-close'),
      onClose: () => Navigator.of(context).pop(),
      onSelect: (section) => setState(() {
        _section = section;
        _status = null;
        _error = null;
      }),
      sidebarFooter: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
        child: Row(
          children: [
            PulsingDot(
              color: widget.client != null
                  ? colors.success
                  : colors.mutedForeground,
              size: 6,
              pulse: false,
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    'Studio Project',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13.5,
                      fontWeight: FontWeight.w500,
                      color: colors.foreground,
                    ),
                  ),
                  Text(
                    studioModuleLabel(widget.project.studioKind),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.monoStyle(
                      12.5,
                      color: colors.mutedForeground,
                      height: 1.2,
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
      footer: _buildFooter(context),
      body: _buildBody(context),
    );
  }
}
