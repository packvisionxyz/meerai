import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/brain_panel.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/select.dart';
import '../hub_controller.dart';
import '../hub_dialogs.dart';
import '../hub_inline_cards.dart';

class HubInspectorMemoryTab extends StatefulWidget {
  const HubInspectorMemoryTab({
    super.key,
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
  State<HubInspectorMemoryTab> createState() => _MemoryTabState();
}

class _MemoryTabState extends State<HubInspectorMemoryTab> {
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
