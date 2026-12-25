import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/settings_window.dart';
import '../../ui/shared/brain_panel.dart';
import '../../ui/shared/git_author_fields.dart';
import '../../ui/widgets/app_banner.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/shells.dart';
import '../../ui/widgets/switch_row.dart';
import '../../ui/widgets/tap_surface.dart';
import 'hub_controller.dart';

enum HubRemoveSessionAction { deleteOnly, summarizeAndDelete }

class HubRemoveSessionChoice {
  const HubRemoveSessionChoice({
    required this.action,
    this.focus,
    this.scope,
  });

  final HubRemoveSessionAction action;
  final String? focus;
  final String? scope;
}

Future<HubRemoveSessionChoice?> showHubRemoveSessionDialog(
  BuildContext context, {
  required String title,
  bool isWorker = false,
  String? workerRoleLabel,
  String? workerScope,
}) {
  return showDialog<HubRemoveSessionChoice>(
    context: context,
    builder: (_) => _HubRemoveSessionDialog(
      title: title,
      isWorker: isWorker,
      workerRoleLabel: workerRoleLabel,
      workerScope: workerScope,
    ),
  );
}

class _HubRemoveSessionDialog extends StatefulWidget {
  const _HubRemoveSessionDialog({
    required this.title,
    required this.isWorker,
    this.workerRoleLabel,
    this.workerScope,
  });

  final String title;
  final bool isWorker;
  final String? workerRoleLabel;
  final String? workerScope;

  @override
  State<_HubRemoveSessionDialog> createState() =>
      _HubRemoveSessionDialogState();
}

class _HubRemoveSessionDialogState extends State<_HubRemoveSessionDialog> {
  final TextEditingController _focusCtrl = TextEditingController();
  late String _targetScope = 'workspace';

  @override
  void dispose() {
    _focusCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final hasWorkerScope =
        widget.isWorker &&
        widget.workerScope != null &&
        widget.workerScope!.isNotEmpty;
    final roleLabel = widget.workerRoleLabel ?? 'Worker';

    return FormDialog(
      title: 'Delete conversation?',
      icon: Icons.delete_outline,
      iconTone: AppTone.destructive,
      maxWidth: 540,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            hasWorkerScope
                ? 'Delete "${widget.title}" permanently, or summarize key outcomes into Hub Brain or $roleLabel memory before removing it.'
                : 'Delete "${widget.title}" permanently, or summarize key decisions into Hub Brain before removing it.',
            style: AppTypography.bodySecondary(
              colors.foreground.withValues(alpha: 0.85),
            ),
          ),
          if (hasWorkerScope) ...[
            const SizedBox(height: AppSpacing.md),
            Text(
              'Save summary to',
              style: AppTypography.fieldLabel(colors.mutedForeground),
            ),
            const SizedBox(height: 6),
            Select<String>(
              key: const Key('remove-session-scope-select'),
              value: _targetScope,
              options: [
                const SelectOption(
                  value: 'workspace',
                  label: 'Hub Brain (shared workspace memory)',
                ),
                SelectOption(
                  value: widget.workerScope!,
                  label: '$roleLabel memory (${widget.workerScope})',
                ),
              ],
              onChanged: (next) {
                if (next != null) setState(() => _targetScope = next);
              },
            ),
          ],
          const SizedBox(height: AppSpacing.md),
          TextField(
            key: const Key('remove-session-focus-input'),
            controller: _focusCtrl,
            decoration: const InputDecoration(
              labelText: 'Summary focus (optional)',
              hintText: 'Key decisions, outcomes, or follow-ups…',
            ),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        OutlinedButton(
          key: const Key('confirm-delete-thread-button'),
          style: AppButtonStyles.fieldDestructive(context),
          onPressed: () => Navigator.of(context).pop(
            const HubRemoveSessionChoice(
              action: HubRemoveSessionAction.deleteOnly,
            ),
          ),
          child: const Text('Delete'),
        ),
        FilledButton(
          key: const Key('confirm-summarize-delete-thread-button'),
          onPressed: () {
            final focus = _focusCtrl.text.trim();
            Navigator.of(context).pop(
              HubRemoveSessionChoice(
                action: HubRemoveSessionAction.summarizeAndDelete,
                focus: focus.isEmpty ? null : focus,
                scope: hasWorkerScope ? _targetScope : 'workspace',
              ),
            );
          },
          child: const Text('Summarize & delete'),
        ),
      ],
    );
  }
}

Future<bool> showWorkerTypeBehaviorDialog(
  BuildContext context, {
  required HubController controller,
  required String workerType,
  required String title,
  required String initialInstructions,
  bool isBuiltin = true,
}) async {
  final saved = await showDialog<bool>(
    context: context,
    builder: (_) => _WorkerTypeBehaviorDialog(
      controller: controller,
      workerType: workerType,
      title: title,
      initialInstructions: initialInstructions,
      isBuiltin: isBuiltin,
    ),
  );
  return saved == true;
}

class _WorkerTypeBehaviorDialog extends StatefulWidget {
  const _WorkerTypeBehaviorDialog({
    required this.controller,
    required this.workerType,
    required this.title,
    required this.initialInstructions,
    required this.isBuiltin,
  });

  final HubController controller;
  final String workerType;
  final String title;
  final String initialInstructions;
  final bool isBuiltin;

  @override
  State<_WorkerTypeBehaviorDialog> createState() =>
      _WorkerTypeBehaviorDialogState();
}

class _WorkerTypeBehaviorDialogState extends State<_WorkerTypeBehaviorDialog> {
  late final TextEditingController _ctrl = TextEditingController(
    text: widget.initialInstructions,
  );
  bool _saving = false;
  String? _error;

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  Future<void> _save(String? value) async {
    if (_saving) return;
    if (value == null) {
      final confirmed = await showConfirmDialog(
        context,
        title: 'Reset default instructions?',
        message: 'Discard custom instructions for ${widget.title} and restore the default?',
        confirmLabel: 'Reset default',
      );
      if (!confirmed || !mounted) return;
    }
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      final ok = await widget.controller.saveWorkerTypePrompt(
        widget.workerType,
        value,
      );
      if (ok && mounted) {
        Navigator.of(context).pop(true);
      } else if (mounted) {
        setState(() => _error = widget.controller.error ?? 'Failed to save instructions.');
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return FormDialog(
      title: '${widget.title} behavior',
      subtitle: widget.workerType == 'orchestrator'
          ? '.meerai/prompts/orchestrator.md'
          : (widget.isBuiltin
                ? '.meerai/prompts/workers/${widget.workerType}.md'
                : '.meerai/agents/${widget.workerType}.md'),
      icon: Icons.psychology_outlined,
      maxWidth: 560,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (_error != null) ...[
            AppBanner(tone: AppTone.destructive, message: _error!),
            const SizedBox(height: AppSpacing.sm),
          ],
          Text(
            'Default instructions applied whenever this role runs in this workspace.',
            style: AppTypography.bodySecondary(colors.mutedForeground),
          ),
          const SizedBox(height: AppSpacing.md),
          TextField(
            key: const Key('worker-type-instructions-input'),
            controller: _ctrl,
            minLines: 8,
            maxLines: 14,
            style: AppTypography.monoStyle(12.5),
            decoration: const InputDecoration(
              hintText: 'Define role behavior, constraints, and style…',
            ),
          ),
        ],
      ),
      footerLeading: widget.isBuiltin
          ? TextButton(
              onPressed: _saving ? null : () => _save(null),
              child: const Text('Reset default'),
            )
          : null,
      actions: [
        TextButton(
          onPressed: _saving ? null : () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('save-worker-type-behavior-button'),
          onPressed: _saving ? null : () => _save(_ctrl.text),
          child: Text(_saving ? 'Saving…' : 'Save'),
        ),
      ],
    );
  }
}

Future<bool> showEditHubMemoryDialog(
  BuildContext context, {
  required HubController controller,
  required HubMemory memory,
}) async {
  final saved = await showDialog<bool>(
    context: context,
    builder: (_) => _EditHubMemoryDialog(
      controller: controller,
      memory: memory,
    ),
  );
  return saved == true;
}

class _EditHubMemoryDialog extends StatefulWidget {
  const _EditHubMemoryDialog({
    required this.controller,
    required this.memory,
  });

  final HubController controller;
  final HubMemory memory;

  @override
  State<_EditHubMemoryDialog> createState() => _EditHubMemoryDialogState();
}

class _EditHubMemoryDialogState extends State<_EditHubMemoryDialog> {
  late String _kind = brainMemoryKinds.contains(widget.memory.kind)
      ? widget.memory.kind
      : 'fact';
  late final TextEditingController _titleCtrl = TextEditingController(
    text: widget.memory.title,
  );
  late final TextEditingController _bodyCtrl = TextEditingController(
    text: widget.memory.body,
  );
  late bool _pinned = widget.memory.pinned;
  bool _saving = false;
  String? _error;

  @override
  void dispose() {
    _titleCtrl.dispose();
    _bodyCtrl.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final title = _titleCtrl.text.trim();
    final body = _bodyCtrl.text.trim();
    if (_saving || title.isEmpty || body.isEmpty) return;
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      final ok = await widget.controller.updateMemory(
        widget.memory,
        kind: _kind,
        title: title,
        body: body,
        pinned: _pinned,
      );
      if (ok && mounted) {
        Navigator.of(context).pop(true);
      } else if (mounted) {
        setState(() => _error = widget.controller.error ?? 'Failed to update note.');
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return FormDialog(
      title: 'Edit memory note',
      icon: Icons.edit_outlined,
      maxWidth: 480,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (_error != null) ...[
            AppBanner(tone: AppTone.destructive, message: _error!),
            const SizedBox(height: AppSpacing.sm),
          ],
          Select<String>(
            value: _kind,
            options: [
              for (final k in brainMemoryKinds)
                SelectOption(value: k, label: k),
            ],
            onChanged: (next) {
              if (next != null) setState(() => _kind = next);
            },
          ),
          const SizedBox(height: AppSpacing.sm),
          TextField(
            controller: _titleCtrl,
            decoration: const InputDecoration(labelText: 'Title'),
          ),
          const SizedBox(height: AppSpacing.sm),
          TextField(
            controller: _bodyCtrl,
            minLines: 4,
            maxLines: 8,
            decoration: const InputDecoration(labelText: 'Note'),
          ),
          const SizedBox(height: AppSpacing.xs),
          SwitchRow(
            title: 'Pin note',
            value: _pinned,
            onChanged: (v) => setState(() => _pinned = v),
            padding: const EdgeInsets.symmetric(vertical: 4),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: _saving ? null : () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: _saving ? null : _save,
          child: Text(_saving ? 'Saving…' : 'Save'),
        ),
      ],
    );
  }
}

class _ExternalDirEntry {
  const _ExternalDirEntry({required this.path, required this.permission});

  final String path;
  final String permission;
}

class CreateWorkspaceWizardDialog extends StatefulWidget {
  const CreateWorkspaceWizardDialog({
    super.key,
    required this.controller,
    this.pickDirectory,
  });

  final HubController controller;
  final PickDirectoryCallback? pickDirectory;

  @override
  State<CreateWorkspaceWizardDialog> createState() =>
      _CreateWorkspaceWizardDialogState();
}

class _CreateWorkspaceWizardDialogState
    extends State<CreateWorkspaceWizardDialog> {
  final _nameCtrl = TextEditingController();
  final _pathCtrl = TextEditingController();
  final _gitNameCtrl = TextEditingController();
  final _gitEmailCtrl = TextEditingController();
  final _instructionsCtrl = TextEditingController();
  final _externalDirCtrl = TextEditingController();
  final List<_ExternalDirEntry> _externalDirs = [];

  bool _showAdvanced = false;
  String _newDirPermission = 'read';
  String? _provider;
  String? _model;
  bool _submitting = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_loadProviders());
    unawaited(_loadGitDefaults());
  }

  Future<void> _loadGitDefaults() async {
    final defaults = await widget.controller.fetchGitDefaults();
    if (!mounted) return;
    if (_gitNameCtrl.text.trim().isEmpty && defaults.userName != null) {
      _gitNameCtrl.text = defaults.userName!;
    }
    if (_gitEmailCtrl.text.trim().isEmpty && defaults.userEmail != null) {
      _gitEmailCtrl.text = defaults.userEmail!;
    }
  }

  Future<void> _loadProviders() async {
    await widget.controller.loadProviders();
    if (!mounted) return;
    final catalog = widget.controller.providersCatalog;
    if (catalog != null && _provider == null) {
      final preferred =
          catalog.providers
              .where((p) => p.configured)
              .map((p) => p.id)
              .firstOrNull ??
          catalog.defaultProvider ??
          catalog.providers.map((p) => p.id).firstOrNull;
      final defaultModel = preferred == null
          ? null
          : catalog.models
                .where((m) => m.provider == preferred)
                .map((m) => m.id)
                .firstOrNull;
      setState(() {
        _provider = preferred;
        _model = defaultModel;
      });
    }
  }

  @override
  void dispose() {
    _nameCtrl.dispose();
    _pathCtrl.dispose();
    _gitNameCtrl.dispose();
    _gitEmailCtrl.dispose();
    _instructionsCtrl.dispose();
    _externalDirCtrl.dispose();
    super.dispose();
  }

  Future<void> _browse() async {
    final current = _pathCtrl.text.trim();
    final picked = await resolvePickDirectory(widget.pickDirectory)(
      initialDirectory: current.isEmpty ? null : current,
    );
    if (picked == null || picked.isEmpty || !mounted) return;
    setState(() {
      _pathCtrl.text = picked;
      if (_nameCtrl.text.trim().isEmpty) {
        final parts = picked.split(RegExp(r'[/\\]')).where((p) => p.isNotEmpty).toList();
        if (parts.isNotEmpty) _nameCtrl.text = parts.last;
      }
    });
  }

  Future<void> _browseExtraDir() async {
    final current = _externalDirCtrl.text.trim();
    final picked = await resolvePickDirectory(widget.pickDirectory)(
      initialDirectory: current.isEmpty ? null : current,
    );
    if (picked == null || picked.isEmpty || !mounted) return;
    setState(() => _externalDirCtrl.text = picked);
  }

  Future<void> _submit() async {
    final name = _nameCtrl.text.trim();
    final path = _pathCtrl.text.trim();
    if (name.isEmpty || path.isEmpty) {
      setState(() => _error = 'Please enter a workspace name and folder.');
      return;
    }
    setState(() {
      _submitting = true;
      _error = null;
    });
    try {
      final gitName = _gitNameCtrl.text.trim();
      final gitEmail = _gitEmailCtrl.text.trim();
      await widget.controller.createWorkspace(
        name: name,
        path: path,
        provider: _provider,
        model: _model,
        dirs: [
          for (final d in _externalDirs)
            {'path': d.path, 'permission': d.permission},
        ],
        orchestratorInstructions: _instructionsCtrl.text.trim().isEmpty
            ? null
            : _instructionsCtrl.text.trim(),
        gitUserName: gitName.isEmpty ? null : gitName,
        gitUserEmail: gitEmail.isEmpty ? null : gitEmail,
      );
      if (mounted) Navigator.of(context).pop(true);
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    } finally {
      if (mounted) setState(() => _submitting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final providers =
        widget.controller.providersCatalog?.providers ??
        const <ProviderSummary>[];
    final models =
        (widget.controller.providersCatalog?.models ?? const <ModelItem>[])
            .where((m) => _provider == null || m.provider == _provider)
            .toList(growable: false);

    return DialogShell(
      title: 'Create Workspace',
      icon: Icons.create_new_folder_outlined,
      maxWidth: 540,
      maxHeight: 580,
      footer: Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
          TextButton(
            onPressed: _submitting
                ? null
                : () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          const SizedBox(width: 8),
          FilledButton(
            key: const Key('create-workspace-submit'),
            onPressed: _submitting ? null : _submit,
            child: Text(_submitting ? 'Creating…' : 'Create Workspace'),
          ),
        ],
      ),
      child: ListView(
        padding: const EdgeInsets.all(AppSpacing.xl),
        children: [
          if (_error != null) ...[
            AppBanner(tone: AppTone.destructive, message: _error!),
            const SizedBox(height: AppSpacing.md),
          ],
          const Text(
            'Workspace name',
            style: TextStyle(fontSize: 13.5, fontWeight: FontWeight.w500),
          ),
          const SizedBox(height: 6),
          TextField(
            key: const Key('create-workspace-name'),
            controller: _nameCtrl,
            autofocus: true,
            decoration: const InputDecoration(hintText: 'e.g. Marketing Team'),
          ),
          const SizedBox(height: AppSpacing.md),
          const Text(
            'Folder',
            style: TextStyle(fontSize: 13.5, fontWeight: FontWeight.w500),
          ),
          const SizedBox(height: 6),
          Row(
            children: [
              Expanded(
                child: TextField(
                  key: const Key('create-workspace-path'),
                  controller: _pathCtrl,
                  decoration: const InputDecoration(
                    hintText: '/path/to/folder',
                  ),
                ),
              ),
              const SizedBox(width: AppSpacing.sm),
              OutlinedButton.icon(
                key: const Key('create-workspace-browse'),
                style: AppButtonStyles.fieldOutlined(context),
                onPressed: _browse,
                icon: const Icon(Icons.folder_open_outlined, size: 15),
                label: const Text('Browse'),
              ),
            ],
          ),
          const SizedBox(height: AppSpacing.md),
          GitAuthorFields(
            nameController: _gitNameCtrl,
            emailController: _gitEmailCtrl,
            nameKey: const Key('create-workspace-git-name'),
            emailKey: const Key('create-workspace-git-email'),
          ),
          const SizedBox(height: AppSpacing.md),
          const Text(
            'What should your Assistant focus on? (optional)',
            style: TextStyle(fontSize: 13.5, fontWeight: FontWeight.w500),
          ),
          const SizedBox(height: 6),
          TextField(
            key: const Key('create-workspace-instructions'),
            controller: _instructionsCtrl,
            minLines: 3,
            maxLines: 6,
            decoration: const InputDecoration(
              hintText:
                  'Tell your Assistant what this workspace is for and how it should help…',
            ),
          ),
          const SizedBox(height: AppSpacing.md),
          KeyedSubtree(
            key: const Key('create-workspace-advanced-toggle'),
            child: TapSurface(
              borderRadius: AppRadii.radiusMd,
              onTap: () => setState(() => _showAdvanced = !_showAdvanced),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 2, vertical: 6),
                child: Row(
                  children: [
                    ChevronIcon.disclosure(
                      expanded: _showAdvanced,
                      size: 16,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 4),
                    Text(
                      'Advanced options',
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
          ),
          if (_showAdvanced) ...[
            const SizedBox(height: AppSpacing.sm),
            Container(
              padding: const EdgeInsets.all(AppSpacing.md + 2),
              decoration: BoxDecoration(
                color: colors.card,
                borderRadius: AppRadii.radiusLg,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  const Text(
                    'Default AI model',
                    style: TextStyle(
                      fontSize: 13,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Row(
                    children: [
                      Expanded(
                        child: Select<String>(
                          value: _provider,
                          hint: 'Provider',
                          options: [
                            for (final p in providers)
                              SelectOption(
                                value: p.id,
                                label: p.displayName,
                              ),
                          ],
                          onChanged: (next) {
                            final nextModel = widget
                                .controller
                                .providersCatalog
                                ?.models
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
                      const SizedBox(width: AppSpacing.sm),
                      Expanded(
                        child: Select<String>(
                          value: _model,
                          hint: 'Model',
                          options: [
                            for (final m in models)
                              SelectOption(
                                value: m.id,
                                label: m.displayName,
                              ),
                          ],
                          onChanged: (next) => setState(() => _model = next),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: AppSpacing.md),
                  const Text(
                    'Extra folders (optional)',
                    style: TextStyle(
                      fontSize: 13,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: [
                      Expanded(
                        child: TextField(
                          controller: _externalDirCtrl,
                          decoration: const InputDecoration(
                            hintText: '/path/to/shared/docs',
                          ),
                        ),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                      OutlinedButton.icon(
                        key: const Key('create-workspace-extra-dir-browse'),
                        style: AppButtonStyles.fieldOutlined(context),
                        onPressed: _browseExtraDir,
                        icon: const Icon(Icons.folder_open_outlined, size: 15),
                        label: const Text('Browse'),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                      SizedBox(
                        width: 96,
                        child: Select<String>(
                          value: _newDirPermission,
                          options: const [
                            SelectOption(value: 'read', label: 'Read'),
                            SelectOption(value: 'edit', label: 'Edit'),
                          ],
                          onChanged: (next) {
                            if (next != null) {
                              setState(() => _newDirPermission = next);
                            }
                          },
                        ),
                      ),
                      const SizedBox(width: AppSpacing.sm),
                      OutlinedButton(
                        style: AppButtonStyles.fieldOutlined(context),
                        onPressed: () {
                          final dir = _externalDirCtrl.text.trim();
                          if (dir.isNotEmpty &&
                              !_externalDirs.any((e) => e.path == dir)) {
                            setState(() {
                              _externalDirs.add(
                                _ExternalDirEntry(
                                  path: dir,
                                  permission: _newDirPermission,
                                ),
                              );
                              _externalDirCtrl.clear();
                            });
                          }
                        },
                        child: const Text('Add'),
                      ),
                    ],
                  ),
                  if (_externalDirs.isNotEmpty) ...[
                    const SizedBox(height: AppSpacing.sm),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final dir in _externalDirs)
                          InputChip(
                            label: Text('${dir.path} (${dir.permission})'),
                            onDeleted: () =>
                                setState(() => _externalDirs.remove(dir)),
                          ),
                      ],
                    ),
                  ],
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}
