import 'package:material_ui/material_ui.dart';

import '../../api/protocol_models.dart';
import '../../theme/app_theme.dart';
import '../widgets/app_card.dart';
import '../widgets/section_header.dart';
import '../widgets/status_badge.dart';
import '../widgets/tap_surface.dart';

const List<String> brainMemoryKinds = [
  'notice',
  'decision',
  'progress',
  'fact',
  'convention',
];

AppTone brainKindTone(String kind) {
  return switch (kind) {
    'notice' => AppTone.warning,
    'decision' => AppTone.info,
    'progress' => AppTone.success,
    _ => AppTone.neutral,
  };
}

class BrainMemoryEntry {
  const BrainMemoryEntry({
    required this.id,
    required this.kind,
    required this.title,
    required this.body,
    this.pinned = false,
  });

  final String id;
  final String kind;
  final String title;
  final String body;
  final bool pinned;

  factory BrainMemoryEntry.fromHub(HubMemory memory) {
    return BrainMemoryEntry(
      id: memory.id,
      kind: memory.kind,
      title: memory.title,
      body: memory.body,
      pinned: memory.pinned,
    );
  }

  factory BrainMemoryEntry.fromAgent(AgentMemory memory) {
    return BrainMemoryEntry(
      id: memory.id,
      kind: memory.kind,
      title: memory.title,
      body: memory.body,
      pinned: memory.pinned,
    );
  }
}

List<BrainMemoryEntry> sortBrainEntries(List<BrainMemoryEntry> entries) {
  final sorted = [...entries];
  sorted.sort((a, b) {
    if (a.pinned != b.pinned) return a.pinned ? -1 : 1;
    return a.title.compareTo(b.title);
  });
  return sorted;
}

class BrainPanel extends StatelessWidget {
  const BrainPanel({
    super.key,
    required this.title,
    required this.description,
    required this.entries,
    this.emptyMessage = 'No stored context.',
    this.showHeader = true,
    this.onPin,
    this.onEdit,
    this.onDelete,
    this.footer,
  });

  final String title;
  final String description;
  final List<BrainMemoryEntry> entries;
  final String emptyMessage;
  final bool showHeader;
  final void Function(BrainMemoryEntry entry)? onPin;
  final void Function(BrainMemoryEntry entry)? onEdit;
  final void Function(BrainMemoryEntry entry)? onDelete;
  final Widget? footer;

  @override
  Widget build(BuildContext context) {
    final sorted = sortBrainEntries(entries);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (showHeader) ...[
          SectionHeader(
            title: title,
            description: description,
          ),
          const SizedBox(height: AppSpacing.lg),
        ],
        if (footer != null) ...[
          footer!,
          const SizedBox(height: AppSpacing.lg),
        ],
        if (sorted.isEmpty)
          AppCard(
            child: Text(
              emptyMessage,
              style: Theme.of(context).textTheme.bodySmall,
            ),
          )
        else
          for (final entry in sorted)
            Padding(
              padding: const EdgeInsets.only(bottom: AppSpacing.sm),
              child: _BrainMemoryCard(
                entry: entry,
                onPin: onPin,
                onEdit: onEdit,
                onDelete: onDelete,
              ),
            ),
      ],
    );
  }
}

class _BrainMemoryCard extends StatefulWidget {
  const _BrainMemoryCard({
    required this.entry,
    this.onPin,
    this.onEdit,
    this.onDelete,
  });

  final BrainMemoryEntry entry;
  final void Function(BrainMemoryEntry entry)? onPin;
  final void Function(BrainMemoryEntry entry)? onEdit;
  final void Function(BrainMemoryEntry entry)? onDelete;

  @override
  State<_BrainMemoryCard> createState() => _BrainMemoryCardState();
}

class _BrainMemoryCardState extends State<_BrainMemoryCard> {
  bool _expanded = false;

  bool _isLong(String body) {
    if (body.length > 180) return true;
    return '\n'.allMatches(body).length >= 3;
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final entry = widget.entry;
    final long = _isLong(entry.body);

    return Container(
      padding: const EdgeInsets.all(AppSpacing.md + 2),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusMd,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: Text(
                  entry.title,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.w500,
                  ),
                ),
              ),
              const SizedBox(width: 10),
              Row(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  StatusBadge(
                    label: entry.kind,
                    tone: brainKindTone(entry.kind),
                  ),
                  if (entry.pinned) ...[
                    const SizedBox(width: 6),
                    const StatusBadge(
                      label: 'pinned',
                      tone: AppTone.neutral,
                    ),
                  ],
                  if (widget.onPin != null ||
                      widget.onEdit != null ||
                      widget.onDelete != null) ...[
                    const SizedBox(width: 4),
                    if (widget.onEdit != null)
                      IconButton(
                        tooltip: 'Edit',
                        onPressed: () => widget.onEdit!(entry),
                        constraints: const BoxConstraints.tightFor(
                          width: 28,
                          height: 28,
                        ),
                        padding: EdgeInsets.zero,
                        icon: Icon(
                          Icons.edit_outlined,
                          size: 14.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    if (widget.onPin != null)
                      IconButton(
                        tooltip: entry.pinned ? 'Unpin' : 'Pin',
                        onPressed: () => widget.onPin!(entry),
                        constraints: const BoxConstraints.tightFor(
                          width: 28,
                          height: 28,
                        ),
                        padding: EdgeInsets.zero,
                        icon: Icon(
                          entry.pinned
                              ? Icons.push_pin
                              : Icons.push_pin_outlined,
                          size: 15,
                          color: entry.pinned
                              ? colors.foreground
                              : colors.mutedForeground,
                        ),
                      ),
                    if (widget.onDelete != null)
                      IconButton(
                        tooltip: 'Delete',
                        onPressed: () => widget.onDelete!(entry),
                        constraints: const BoxConstraints.tightFor(
                          width: 28,
                          height: 28,
                        ),
                        padding: EdgeInsets.zero,
                        icon: Icon(
                          Icons.delete_outline,
                          size: 15,
                          color: colors.mutedForeground,
                        ),
                      ),
                  ],
                ],
              ),
            ],
          ),
          const SizedBox(height: 6),
          Text(
            entry.body,
            maxLines: _expanded ? null : 3,
            overflow: _expanded ? TextOverflow.visible : TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 13.5,
              height: 1.45,
              color: colors.mutedForeground,
            ),
          ),
          if (long) ...[
            const SizedBox(height: 4),
            Align(
              alignment: Alignment.centerLeft,
              child: TapSurface(
                borderRadius: AppRadii.radiusSm,
                onTap: () => setState(() => _expanded = !_expanded),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 4,
                    vertical: 2,
                  ),
                  child: Text(
                    _expanded ? 'Show less' : 'Show more',
                    style: TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w500,
                      color: colors.foreground,
                    ),
                  ),
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}
