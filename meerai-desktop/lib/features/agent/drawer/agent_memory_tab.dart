import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/shared/brain_panel.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/search_field.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../agent_controller.dart';

class AgentMemoryTab extends StatefulWidget {
  const AgentMemoryTab({super.key, required this.controller});

  final AgentController controller;

  @override
  State<AgentMemoryTab> createState() => _MemoryTabState();
}

class _MemoryTabState extends State<AgentMemoryTab> {
  static const List<String> _kindFilters = [
    'progress',
    'decision',
    'notice',
    'fact',
    'convention',
  ];

  final TextEditingController _filterCtrl = TextEditingController();
  String _selectedKind = 'all';

  @override
  void dispose() {
    _filterCtrl.dispose();
    super.dispose();
  }

  Future<void> _confirmDelete(AgentMemory memory) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Delete memory?',
      message: 'Remove "${memory.title}" from this workspace?',
      confirmLabel: 'Delete',
    );
    if (!confirmed || !mounted) return;
    await widget.controller.deleteMemory(memory.id);
  }

  Future<void> _confirmClearProgress(int count) async {
    final noun = count == 1 ? 'memory' : 'memories';
    final confirmed = await showConfirmDialog(
      context,
      title: 'Clear progress memories?',
      message: 'Remove $count progress $noun from this workspace?',
      confirmLabel: 'Clear progress',
    );
    if (!confirmed || !mounted) return;
    await widget.controller.clearMemoriesByKind('progress');
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ListenableBuilder(
      listenable: widget.controller,
      builder: (context, _) {
        final memories = widget.controller.memories;
        final byId = {for (final m in memories) m.id: m};
        final counts = <String, int>{};
        for (final m in memories) {
          counts[m.kind] = (counts[m.kind] ?? 0) + 1;
        }
        final progressCount = counts['progress'] ?? 0;
        final q = _filterCtrl.text.trim().toLowerCase();
        final filtered = memories
            .where((m) {
              if (_selectedKind != 'all' && m.kind != _selectedKind) {
                return false;
              }
              if (q.isEmpty) return true;
              return m.title.toLowerCase().contains(q) ||
                  m.body.toLowerCase().contains(q) ||
                  m.kind.toLowerCase().contains(q);
            })
            .toList(growable: false);

        final hasFilter = q.isNotEmpty || _selectedKind != 'all';

        return ListView(
          padding: const EdgeInsets.all(AppSpacing.md),
          children: [
            SearchField(
              controller: _filterCtrl,
              hintText: 'Search saved notes…',
              onChanged: (_) => setState(() {}),
            ),
            const SizedBox(height: AppSpacing.sm),
            Row(
              children: [
                Expanded(
                  child: SingleChildScrollView(
                    scrollDirection: Axis.horizontal,
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        _MemoryKindChip(
                          label: 'All (${memories.length})',
                          selected: _selectedKind == 'all',
                          onTap: () => setState(() => _selectedKind = 'all'),
                        ),
                        for (final kind in _kindFilters) ...[
                          const SizedBox(width: 6),
                          _MemoryKindChip(
                            label:
                                '${kind[0].toUpperCase()}${kind.substring(1)} (${counts[kind] ?? 0})',
                            selected: _selectedKind == kind,
                            onTap: () => setState(() => _selectedKind = kind),
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
                if (progressCount > 0) ...[
                  const SizedBox(width: 8),
                  TextButton.icon(
                    key: const Key('agent-memory-clear-progress'),
                    style: TextButton.styleFrom(
                      foregroundColor: colors.destructiveText,
                      padding: const EdgeInsets.symmetric(
                        horizontal: 8,
                        vertical: 4,
                      ),
                      minimumSize: const Size(0, 26),
                      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                      textStyle: const TextStyle(
                        fontSize: 11.5,
                        fontWeight: FontWeight.w500,
                      ),
                    ),
                    onPressed: () =>
                        unawaited(_confirmClearProgress(progressCount)),
                    icon: const Icon(Icons.delete_sweep_outlined, size: 14),
                    label: Text('Clear progress ($progressCount)'),
                  ),
                ],
              ],
            ),
            const SizedBox(height: AppSpacing.md),
            BrainPanel(
              showHeader: false,
              title: 'Memory',
              description: '',
              entries: [
                for (final m in filtered) BrainMemoryEntry.fromAgent(m),
              ],
              emptyMessage: hasFilter
                  ? 'No notes match this filter.'
                  : 'No saved notes yet.',
              onPin: (entry) {
                final memory = byId[entry.id];
                if (memory != null) {
                  unawaited(widget.controller.toggleMemoryPin(memory));
                }
              },
              onDelete: (entry) {
                final memory = byId[entry.id];
                if (memory != null) {
                  unawaited(_confirmDelete(memory));
                }
              },
            ),
          ],
        );
      },
    );
  }
}

class _MemoryKindChip extends StatelessWidget {
  const _MemoryKindChip({
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return TapSurface(
      borderRadius: AppRadii.radiusLg,
      selected: selected,
      selectedColor: colors.surfaceElevated,
      color: colors.muted,
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
        decoration: BoxDecoration(
          borderRadius: AppRadii.radiusLg,
          border: Border.all(
            color: selected ? colors.activeAccent : colors.border,
          ),
        ),
        child: Text(
          label,
          style: TextStyle(
            fontSize: 11.5,
            fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
            color: selected ? colors.foreground : colors.mutedForeground,
          ),
        ),
      ),
    );
  }
}

