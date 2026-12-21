import 'dart:async';
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/brain_panel.dart';
import '../../ui/widgets/app_card.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/copy_button.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/file_language_icon.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/key_value_row.dart';
import '../../ui/widgets/markdown_view.dart';
import '../../ui/widgets/open_ide_button.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/segmented_control.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/stat_strip.dart';
import '../../ui/widgets/status_badge.dart';
import '../../ui/widgets/tap_surface.dart';
import '../../ui/widgets/app_terminal_view.dart';
import '../../ui/widgets/timeline_grouper.dart';
import 'agent_controller.dart';
import 'agent_modals.dart';
import 'workspace_files_panel.dart';

enum AgentDrawerTab {
  launcher('New Tab', Icons.search),
  files('Files', Icons.folder_outlined),
  diff('Changes', Icons.difference_outlined),
  artifact('Artifacts', Icons.article_outlined),
  terminal('Terminal', Icons.terminal),
  context('Context', Icons.donut_large_outlined),
  memory('Memory', Icons.psychology_outlined),
  mcp('MCP', Icons.extension_outlined),
  runs('Activity', Icons.play_circle_outline);

  const AgentDrawerTab(this.label, this.icon);
  final String label;
  final IconData icon;
}

class AgentRightTabInstance {
  const AgentRightTabInstance({
    required this.id,
    required this.kind,
    required this.title,
    this.artifactPath,
    this.artifactContent,
  });

  final String id;
  final AgentDrawerTab kind;
  final String title;
  final String? artifactPath;
  final String? artifactContent;
}

enum _DiffViewMode { unified, split }

enum _MoreToolChoice {
  files,
  diff,
  artifact,
  newTerminal,
  context,
  memory,
  mcp,
  runs,
}

final BorderRadius _tabPillRadius = AppRadii.radiusMd;

({int additions, int deletions, bool hasTotals}) _computeDiffTotals(
  AgentController controller,
) {
  var additions = 0;
  var deletions = 0;
  var loaded = false;
  for (final change in controller.fileChanges) {
    final cached = controller.cachedDiff(change.path);
    if (cached != null) {
      additions += cached.additions;
      deletions += cached.deletions;
      loaded = true;
    }
  }
  return (additions: additions, deletions: deletions, hasTotals: loaded);
}

String? _resolveSafeWorkspacePath(String workspaceRoot, String rawPath) {
  final rootRaw = workspaceRoot.trim();
  final targetRaw = rawPath.trim();
  if (rootRaw.isEmpty || targetRaw.isEmpty || targetRaw.contains('\x00')) {
    return null;
  }
  try {
    final canonicalRoot = Directory(rootRaw).existsSync()
        ? Directory(rootRaw).resolveSymbolicLinksSync()
        : p.normalize(p.absolute(rootRaw));
    final candidate = p.isAbsolute(targetRaw)
        ? p.normalize(targetRaw)
        : p.normalize(p.join(canonicalRoot, targetRaw));
    if (candidate != canonicalRoot && !p.isWithin(canonicalRoot, candidate)) {
      return null;
    }
    final file = File(candidate);
    if (file.existsSync()) {
      final resolved = file.resolveSymbolicLinksSync();
      if (resolved != canonicalRoot && !p.isWithin(canonicalRoot, resolved)) {
        return null;
      }
      return resolved;
    }
    return candidate;
  } catch (_) {
    return null;
  }
}

bool _isValidSessionDirName(String? raw) {
  final trimmed = raw?.trim() ?? '';
  return trimmed.isNotEmpty &&
      trimmed != '.' &&
      trimmed != '..' &&
      !trimmed.contains('/') &&
      !trimmed.contains('\\');
}

bool _belongsToOtherSessionArtifact(String relPath, String? sessionId) {
  final normalized = relPath.trim().replaceAll('\\', '/');
  final clean = normalized.startsWith('./')
      ? normalized.substring(2)
      : normalized;
  const marker = '.meerai/artifacts/';
  if (!clean.startsWith(marker)) return false;
  final rest = clean.substring(marker.length);
  final slash = rest.indexOf('/');
  if (slash <= 0) return false;
  final ownerDir = rest.substring(0, slash);
  if (!_isValidSessionDirName(sessionId)) return true;
  return ownerDir != sessionId!.trim();
}

Future<List<String>> _discoverWorkspaceArtifactsAsync(
  String rootRaw,
  List<AgentFileChange> fileChanges, {
  String? sessionId,
}) async {
  final root = rootRaw.trim();
  final sid = _isValidSessionDirName(sessionId) ? sessionId!.trim() : null;
  final result = <String>[];
  final seen = <String>{};

  void addRel(String raw) {
    final normalized = raw.trim().replaceAll('\\', '/');
    if (normalized.isEmpty) return;
    final clean =
        normalized.startsWith('./') ? normalized.substring(2) : normalized;
    if (seen.add(clean)) {
      result.add(clean);
    }
  }

  if (root.isNotEmpty && sid != null) {
    try {
      final rootDir = Directory(root);
      final canonicalRoot = await rootDir.exists()
          ? await rootDir.resolveSymbolicLinks()
          : p.normalize(p.absolute(root));
      final artifactsDir = Directory(
        p.join(canonicalRoot, '.meerai', 'artifacts', sid),
      );
      if (await artifactsDir.exists()) {
        final resolvedDir = await artifactsDir.resolveSymbolicLinks();
        if (p.isWithin(canonicalRoot, resolvedDir)) {
          final found = <({String rel, DateTime modified})>[];
          await for (final entity in artifactsDir.list(
            recursive: true,
            followLinks: false,
          )) {
            if (entity is! File) continue;
            if (!entity.path.toLowerCase().endsWith('.md')) continue;
            final safe = _resolveSafeWorkspacePath(canonicalRoot, entity.path);
            if (safe == null) continue;
            final rel = p
                .relative(safe, from: canonicalRoot)
                .replaceAll('\\', '/');
            var modified = DateTime.fromMillisecondsSinceEpoch(0);
            try {
              modified = await File(safe).lastModified();
            } catch (_) {}
            found.add((rel: rel, modified: modified));
            if (found.length >= 200) break;
          }
          found.sort((a, b) {
            final byTime = b.modified.compareTo(a.modified);
            return byTime != 0 ? byTime : a.rel.compareTo(b.rel);
          });
          for (final item in found) {
            addRel(item.rel);
          }
        }
      }
    } catch (_) {}
  }

  for (final change in fileChanges) {
    if (!change.path.toLowerCase().endsWith('.md')) continue;
    if (_belongsToOtherSessionArtifact(change.path, sid)) continue;
    addRel(change.path);
  }

  return result;
}

class AgentDrawerPanel extends StatefulWidget {
  const AgentDrawerPanel({
    super.key,
    required this.controller,
    required this.tabs,
    required this.activeTabId,
    required this.onSelectTab,
    required this.onCloseTab,
    required this.onNewLauncherTab,
    required this.onOpenKind,
    this.onNewTerminal,
    required this.onOpenFile,
    required this.onClose,
    this.onOpenArtifact,
    this.highlightedLine,
    this.bridge,
    this.terminalKeys,
    this.ideLauncher,
  });

  final AgentController controller;
  final List<AgentRightTabInstance> tabs;
  final String? activeTabId;
  final ValueChanged<String> onSelectTab;
  final ValueChanged<String> onCloseTab;
  final VoidCallback onNewLauncherTab;
  final ValueChanged<AgentDrawerTab> onOpenKind;
  final VoidCallback? onNewTerminal;
  final ValueChanged<String> onOpenFile;
  final ValueChanged<String>? onOpenArtifact;
  final VoidCallback onClose;
  final int? highlightedLine;
  final MeeraiRustBridge? bridge;
  final Map<String, GlobalKey>? terminalKeys;
  final IdeLauncher? ideLauncher;

  @override
  State<AgentDrawerPanel> createState() => _AgentDrawerPanelState();
}

class _AgentDrawerPanelState extends State<AgentDrawerPanel> {
  final Set<String> _mountedTerminalIds = {};
  final Map<String, GlobalKey> _internalTerminalKeys = {};
  List<String> _overviewArtifacts = const [];
  String _lastArtifactsRoot = '';
  String? _lastArtifactsSessionId;
  int _lastFileChangesLen = -1;
  int _artifactScanSeq = 0;

  @override
  void initState() {
    super.initState();
    _syncOverviewArtifacts(force: true);
  }

  @override
  void didUpdateWidget(covariant AgentDrawerPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncOverviewArtifacts();
  }

  void _syncOverviewArtifacts({bool force = false}) {
    final root = widget.controller.workspaceRoot;
    final sessionId = widget.controller.activeSessionId;
    final changes = widget.controller.fileChanges;
    final changesLen = changes.length;
    if (!force &&
        root == _lastArtifactsRoot &&
        sessionId == _lastArtifactsSessionId &&
        changesLen == _lastFileChangesLen) {
      return;
    }
    _lastArtifactsRoot = root;
    _lastArtifactsSessionId = sessionId;
    _lastFileChangesLen = changesLen;
    final seq = ++_artifactScanSeq;
    final changesCopy = List<AgentFileChange>.of(changes);
    unawaited(
      _discoverWorkspaceArtifactsAsync(
        root,
        changesCopy,
        sessionId: sessionId,
      ).then((found) {
        if (!mounted || seq != _artifactScanSeq) return;
        setState(() => _overviewArtifacts = found);
      }),
    );
  }

  GlobalKey _terminalKeyFor(String tabId) {
    final map = widget.terminalKeys ?? _internalTerminalKeys;
    return map.putIfAbsent(tabId, () => GlobalKey());
  }

  void _syncMountedTerminals(AgentRightTabInstance? active) {
    final liveIds = widget.tabs
        .where((t) => t.kind == AgentDrawerTab.terminal)
        .map((t) => t.id)
        .toSet();
    _mountedTerminalIds.removeWhere((id) => !liveIds.contains(id));
    if (widget.terminalKeys == null) {
      _internalTerminalKeys.removeWhere((id, _) => !liveIds.contains(id));
    }
    if (active != null && active.kind == AgentDrawerTab.terminal) {
      _mountedTerminalIds.add(active.id);
    }
  }

  Future<void> _showCreatePrDialog(BuildContext context) async {
    final currentBranch = widget.controller.hostInfo?.gitBranch?.trim() ?? '';
    final defaultBase = currentBranch == 'master' ? 'master' : 'main';
    final result = await showDialog<({String title, String body, String base})>(
      context: context,
      builder: (_) => _CreatePrDialog(
        initialTitle: widget.controller.activeSession?.summary.title ?? '',
        initialBase: defaultBase,
      ),
    );
    if (result == null) return;
    final title = result.title.trim().replaceAll("'", "'\\''");
    final body = result.body.trim().replaceAll("'", "'\\''");
    final base = result.base.trim().replaceAll("'", "'\\''");
    widget.onOpenKind(AgentDrawerTab.terminal);
    final baseArg = base.isNotEmpty ? " --base '$base'" : '';
    final cmd = title.isNotEmpty
        ? "gh pr create --title '$title' --body '$body'$baseArg"
        : "gh pr create --fill$baseArg";
    unawaited(widget.controller.runShell(cmd));
  }

  AgentRightTabInstance? get _activeTab {
    final activeId = widget.activeTabId;
    if (activeId == null || widget.tabs.isEmpty) return null;
    for (final t in widget.tabs) {
      if (t.id == activeId) return t;
    }
    return null;
  }

  Widget _buildTabContent(
    BuildContext context,
    AgentRightTabInstance tab,
    AgentRightTabInstance? active,
  ) {
    final isActive = active != null && tab.id == active.id;
    if (tab.kind == AgentDrawerTab.terminal) {
      if (!_mountedTerminalIds.contains(tab.id)) {
        return const SizedBox.shrink();
      }
      final colors = AppColors.of(context);
      return Padding(
        padding: const EdgeInsets.fromLTRB(8, 4, 8, 8),
        child: Container(
          decoration: BoxDecoration(
            borderRadius: AppRadii.radiusLg,
            border: Border.all(color: colors.hairline),
          ),
          clipBehavior: Clip.antiAlias,
          child: AppTerminalView(
            key: _terminalKeyFor(tab.id),
            workingDirectory: widget.controller.workspaceRoot,
            bridge: widget.bridge,
            autofocus: isActive,
          ),
        ),
      );
    }
    if (!isActive || !TickerMode.valuesOf(context).enabled) {
      return const SizedBox.shrink();
    }
    return switch (tab.kind) {
      AgentDrawerTab.launcher => _LauncherTab(
        controller: widget.controller,
        artifacts: _overviewArtifacts,
        onOpenKind: widget.onOpenKind,
        onOpenFile: widget.onOpenFile,
      ),
      AgentDrawerTab.files => WorkspaceFilesPanel(
        workspaceRoot: widget.controller.workspaceRoot,
        gitChanges: widget.controller.fileChanges,
        onOpenInDiff: widget.onOpenFile,
        onRefreshGit: () => unawaited(widget.controller.refresh()),
        bridge: widget.bridge,
        ideLauncher: widget.ideLauncher,
      ),
      AgentDrawerTab.diff => _DiffTab(
        controller: widget.controller,
        highlightedLine: widget.highlightedLine,
        bridge: widget.bridge,
        onCreatePr: () => unawaited(_showCreatePrDialog(context)),
        onOpenArtifact: widget.onOpenArtifact,
        ideLauncher: widget.ideLauncher,
      ),
      AgentDrawerTab.artifact => _ArtifactTab(
        controller: widget.controller,
        initialPath: tab.artifactPath,
        fallbackContent: tab.artifactContent,
        bridge: widget.bridge,
      ),
      AgentDrawerTab.terminal => const SizedBox.shrink(),
      AgentDrawerTab.context => _ContextTab(controller: widget.controller),
      AgentDrawerTab.memory => _MemoryTab(controller: widget.controller),
      AgentDrawerTab.mcp => _McpTab(controller: widget.controller),
      AgentDrawerTab.runs => _RunsTab(controller: widget.controller),
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final active = _activeTab;
    _syncMountedTerminals(active);
    _syncOverviewArtifacts();
    final activeIndex = active == null
        ? widget.tabs.length
        : widget.tabs
              .indexWhere((t) => t.id == active.id)
              .clamp(0, widget.tabs.length);
    final mcpCount = widget.controller.hostInfo?.mcpServers.length ?? 0;
    final memoriesCount = widget.controller.memories.length;

    return Container(
      key: const Key('agent-drawer-panel'),
      color: Colors.transparent,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            key: const Key('agent-drawer-tab-bar'),
            height: 40,
            padding: const EdgeInsets.fromLTRB(8, 4, 8, 0),
            color: Colors.transparent,
            child: Row(
              children: [
                Expanded(
                  child: Row(
                    children: [
                      Flexible(
                        child: SingleChildScrollView(
                          scrollDirection: Axis.horizontal,
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              for (final tab in widget.tabs)
                                _RightPaneTabChip(
                                  tab: tab,
                                  selected: tab.id == active?.id,
                                  onSelect: () => widget.onSelectTab(tab.id),
                                  onClose: () => widget.onCloseTab(tab.id),
                                ),
                            ],
                          ),
                        ),
                      ),
                      const SizedBox(width: 2),
                      _TabBarIconButton(
                        buttonKey: const Key('agent-drawer-new-tab'),
                        tooltip: 'New tab',
                        icon: Icons.add,
                        iconSize: 15,
                        active: false,
                        onPressed: widget.onNewLauncherTab,
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 4),
                _TabBarIconButton(
                  buttonKey: const Key('agent-drawer-tab-files'),
                  tooltip: 'Files',
                  icon: Icons.folder_outlined,
                  iconSize: 14.5,
                  active: active?.kind == AgentDrawerTab.files,
                  onPressed: () => widget.onOpenKind(AgentDrawerTab.files),
                ),
                const SizedBox(width: 2),
                _TabBarIconButton(
                  buttonKey: const Key('agent-drawer-tab-artifact'),
                  tooltip: 'Artifacts',
                  icon: Icons.article_outlined,
                  iconSize: 14.5,
                  active: active?.kind == AgentDrawerTab.artifact,
                  onPressed: () => widget.onOpenKind(AgentDrawerTab.artifact),
                ),
                const SizedBox(width: 2),
                _TabBarIconButton(
                  buttonKey: const Key('agent-drawer-tab-terminal'),
                  tooltip: 'Terminal',
                  icon: Icons.terminal,
                  iconSize: 14.5,
                  active: active?.kind == AgentDrawerTab.terminal,
                  onPressed: () => widget.onOpenKind(AgentDrawerTab.terminal),
                ),
                const SizedBox(width: 2),
                PopupMenu<_MoreToolChoice>(
                  key: const Key('agent-drawer-more-tools'),
                  tooltip: 'Open tool',
                  onSelected: (choice) {
                    switch (choice) {
                      case _MoreToolChoice.files:
                        widget.onOpenKind(AgentDrawerTab.files);
                      case _MoreToolChoice.diff:
                        widget.onOpenKind(AgentDrawerTab.diff);
                      case _MoreToolChoice.artifact:
                        widget.onOpenKind(AgentDrawerTab.artifact);
                      case _MoreToolChoice.newTerminal:
                        if (widget.onNewTerminal != null) {
                          widget.onNewTerminal!();
                        } else {
                          widget.onOpenKind(AgentDrawerTab.terminal);
                        }
                      case _MoreToolChoice.context:
                        widget.onOpenKind(AgentDrawerTab.context);
                      case _MoreToolChoice.memory:
                        widget.onOpenKind(AgentDrawerTab.memory);
                      case _MoreToolChoice.mcp:
                        widget.onOpenKind(AgentDrawerTab.mcp);
                      case _MoreToolChoice.runs:
                        widget.onOpenKind(AgentDrawerTab.runs);
                    }
                  },
                  items: [
                    MenuItem(
                      value: _MoreToolChoice.files,
                      label: 'Files',
                      selected: active?.kind == AgentDrawerTab.files,
                    ),
                    MenuItem(
                      value: _MoreToolChoice.diff,
                      label: 'Changes',
                      selected: active?.kind == AgentDrawerTab.diff,
                    ),
                    MenuItem(
                      value: _MoreToolChoice.artifact,
                      label: 'Artifacts',
                      selected: active?.kind == AgentDrawerTab.artifact,
                    ),
                    const MenuItem(
                      value: _MoreToolChoice.newTerminal,
                      label: 'New Terminal',
                    ),
                    MenuItem(
                      value: _MoreToolChoice.context,
                      label: 'Context',
                      selected: active?.kind == AgentDrawerTab.context,
                      dividerBefore: true,
                    ),
                    MenuItem(
                      value: _MoreToolChoice.memory,
                      label: memoriesCount > 0
                          ? 'Memory ($memoriesCount)'
                          : 'Memory',
                      selected: active?.kind == AgentDrawerTab.memory,
                    ),
                    MenuItem(
                      value: _MoreToolChoice.mcp,
                      label: mcpCount > 0
                          ? 'MCP Servers ($mcpCount)'
                          : 'MCP Servers',
                      selected: active?.kind == AgentDrawerTab.mcp,
                    ),
                    MenuItem(
                      value: _MoreToolChoice.runs,
                      label: 'Activity & Session',
                      selected: active?.kind == AgentDrawerTab.runs,
                    ),
                  ],
                  child: SizedBox(
                    width: 26,
                    height: 26,
                    child: Icon(
                      Icons.more_horiz,
                      size: 16,
                      color: colors.mutedForeground,
                    ),
                  ),
                ),
                const SizedBox(width: 2),
                _TabBarIconButton(
                  tooltip: 'Hide pane',
                  icon: Icons.close,
                  iconSize: 14.5,
                  active: false,
                  onPressed: widget.onClose,
                ),
              ],
            ),
          ),
          Expanded(
            child: IndexedStack(
              index: activeIndex,
              children: [
                for (final tab in widget.tabs)
                  KeyedSubtree(
                    key: ValueKey('drawer-slot-${tab.id}'),
                    child: _buildTabContent(context, tab, active),
                  ),
                KeyedSubtree(
                  key: const ValueKey('drawer-slot-launcher'),
                  child: (active == null && TickerMode.valuesOf(context).enabled)
                      ? _LauncherTab(
                          controller: widget.controller,
                          artifacts: _overviewArtifacts,
                          onOpenKind: widget.onOpenKind,
                          onOpenFile: widget.onOpenFile,
                        )
                      : const SizedBox.shrink(),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _CreatePrDialog extends StatefulWidget {
  const _CreatePrDialog({
    required this.initialTitle,
    required this.initialBase,
  });

  final String initialTitle;
  final String initialBase;

  @override
  State<_CreatePrDialog> createState() => _CreatePrDialogState();
}

class _CreatePrDialogState extends State<_CreatePrDialog> {
  late final TextEditingController _titleCtrl = TextEditingController(
    text: widget.initialTitle,
  );
  final TextEditingController _bodyCtrl = TextEditingController();
  late final TextEditingController _baseCtrl = TextEditingController(
    text: widget.initialBase,
  );

  @override
  void dispose() {
    _titleCtrl.dispose();
    _bodyCtrl.dispose();
    _baseCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return FormDialog(
      title: 'Create Pull Request',
      icon: Icons.merge_type_outlined,
      maxWidth: 440,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            'Title (leave blank to use --fill)',
            style: AppTypography.fieldLabel(colors.mutedForeground),
          ),
          const SizedBox(height: 6),
          TextField(
            controller: _titleCtrl,
            decoration: const InputDecoration(
              hintText: 'Summarize your changes…',
            ),
          ),
          const SizedBox(height: AppSpacing.md),
          Text(
            'Body (optional)',
            style: AppTypography.fieldLabel(colors.mutedForeground),
          ),
          const SizedBox(height: 6),
          TextField(
            controller: _bodyCtrl,
            maxLines: 3,
            minLines: 1,
            decoration: const InputDecoration(
              hintText: 'Describe the changes…',
            ),
          ),
          const SizedBox(height: AppSpacing.md),
          Text(
            'Base branch',
            style: AppTypography.fieldLabel(colors.mutedForeground),
          ),
          const SizedBox(height: 6),
          TextField(
            controller: _baseCtrl,
            style: AppTypography.monoStyle(12.5),
            decoration: const InputDecoration(hintText: 'main'),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop((
            title: _titleCtrl.text,
            body: _bodyCtrl.text,
            base: _baseCtrl.text,
          )),
          child: const Text('Create PR'),
        ),
      ],
    );
  }
}

class _TabBarIconButton extends StatefulWidget {
  const _TabBarIconButton({
    this.buttonKey,
    required this.tooltip,
    required this.icon,
    required this.iconSize,
    required this.active,
    required this.onPressed,
  });

  final Key? buttonKey;
  final String tooltip;
  final IconData icon;
  final double iconSize;
  final bool active;
  final VoidCallback onPressed;

  @override
  State<_TabBarIconButton> createState() => _TabBarIconButtonState();
}

class _TabBarIconButtonState extends State<_TabBarIconButton> {
  bool _hovered = false;
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final bg = widget.active
        ? colors.sidebarAccent
        : _hovered
        ? colors.hoverSurface
        : Colors.transparent;
    final fg = (widget.active || _hovered)
        ? colors.foreground
        : colors.mutedForeground;
    return Tooltip(
      message: widget.tooltip,
      waitDuration: const Duration(milliseconds: 400),
      child: MouseRegion(
        onEnter: (_) => setState(() => _hovered = true),
        onExit: (_) => setState(() => _hovered = false),
        child: Material(
          color: Colors.transparent,
          borderRadius: _tabPillRadius,
          child: InkWell(
            key: widget.buttonKey,
            borderRadius: _tabPillRadius,
            hoverColor: Colors.transparent,
            onFocusChange: (focused) => setState(() => _focused = focused),
            onTap: widget.onPressed,
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              curve: Curves.easeOut,
              width: 26,
              height: 26,
              decoration: BoxDecoration(
                color: bg,
                borderRadius: _tabPillRadius,
                border: _focused
                    ? Border.all(color: colors.focusRing, width: 1.25)
                    : null,
              ),
              child: Icon(widget.icon, size: widget.iconSize, color: fg),
            ),
          ),
        ),
      ),
    );
  }
}

class _RightPaneTabChip extends StatefulWidget {
  const _RightPaneTabChip({
    required this.tab,
    required this.selected,
    required this.onSelect,
    required this.onClose,
  });

  final AgentRightTabInstance tab;
  final bool selected;
  final VoidCallback onSelect;
  final VoidCallback onClose;

  @override
  State<_RightPaneTabChip> createState() => _RightPaneTabChipState();
}

class _RightPaneTabChipState extends State<_RightPaneTabChip> {
  bool _hovered = false;
  bool _focused = false;
  bool _closeHovered = false;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final selected = widget.selected;
    final tab = widget.tab;
    final tooltipText = tab.artifactPath?.isNotEmpty == true
        ? tab.artifactPath!
        : tab.title;
    final bg = selected
        ? colors.sidebarAccent
        : _hovered
        ? colors.hoverSurface
        : Colors.transparent;
    final borderColor = _focused
        ? colors.focusRing
        : selected
        ? colors.border
        : Colors.transparent;
    final fg = selected || _hovered ? colors.foreground : colors.mutedForeground;
    final iconColor = fg;

    final showClose = _hovered || _closeHovered || _focused;

    return Padding(
      padding: const EdgeInsets.only(right: 4),
      child: Tooltip(
        message: tooltipText,
        waitDuration: const Duration(milliseconds: 500),
        child: Listener(
          onPointerDown: (event) {
            if (event.kind == PointerDeviceKind.mouse &&
                event.buttons == kMiddleMouseButton) {
              widget.onClose();
            }
          },
          child: MouseRegion(
            onEnter: (_) => setState(() => _hovered = true),
            onExit: (_) => setState(() => _hovered = false),
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 120),
              decoration: BoxDecoration(
                color: bg,
                borderRadius: _tabPillRadius,
                border: Border.all(
                  color: borderColor,
                  width: _focused ? 1.25 : 1,
                ),
              ),
              child: Material(
                color: Colors.transparent,
                borderRadius: _tabPillRadius,
                child: InkWell(
                  key: Key('agent-drawer-tab-${tab.kind.name}-${tab.id}'),
                  borderRadius: _tabPillRadius,
                  hoverColor: Colors.transparent,
                  onFocusChange: (focused) =>
                      setState(() => _focused = focused),
                  onTap: widget.onSelect,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 180),
                    child: SizedBox(
                      height: 28,
                      child: Padding(
                        padding: const EdgeInsets.only(left: 8, right: 4),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(tab.kind.icon, size: 13, color: iconColor),
                            const SizedBox(width: 5.5),
                            Flexible(
                              child: Text(
                                tab.title,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 12,
                                  fontWeight: selected
                                      ? FontWeight.w500
                                      : FontWeight.w400,
                                  color: fg,
                                ),
                              ),
                            ),
                            const SizedBox(width: 4),
                            AnimatedOpacity(
                              duration: const Duration(milliseconds: 120),
                              opacity: showClose ? 1.0 : 0.0,
                              child: Tooltip(
                                message: 'Close ${tab.title}',
                                waitDuration: const Duration(milliseconds: 500),
                                child: MouseRegion(
                                  onEnter: (_) =>
                                      setState(() => _closeHovered = true),
                                  onExit: (_) =>
                                      setState(() => _closeHovered = false),
                                  child: InkWell(
                                    key: Key('close-drawer-tab-${tab.id}'),
                                    borderRadius: AppRadii.radiusSm,
                                    hoverColor: colors.hoverSurface,
                                    onTap: widget.onClose,
                                    child: AnimatedContainer(
                                      duration: const Duration(milliseconds: 120),
                                      curve: Curves.easeOut,
                                      width: 18,
                                      height: 18,
                                      decoration: BoxDecoration(
                                        color: _closeHovered
                                            ? colors.accent
                                            : Colors.transparent,
                                        borderRadius: AppRadii.radiusSm,
                                      ),
                                      child: Icon(
                                        Icons.close,
                                        size: 11.5,
                                        color: _closeHovered || selected
                                            ? colors.foreground.withValues(
                                                alpha: 0.85,
                                              )
                                            : colors.mutedForeground.withValues(
                                                alpha: 0.8,
                                              ),
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _LauncherTab extends StatefulWidget {
  const _LauncherTab({
    required this.controller,
    this.artifacts = const [],
    required this.onOpenKind,
    required this.onOpenFile,
  });

  final AgentController controller;
  final List<String> artifacts;
  final ValueChanged<AgentDrawerTab> onOpenKind;
  final ValueChanged<String> onOpenFile;

  @override
  State<_LauncherTab> createState() => _LauncherTabState();
}

class _LauncherTabState extends State<_LauncherTab> {
  final TextEditingController _searchCtrl = TextEditingController();

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final query = _searchCtrl.text.trim().toLowerCase();
    final changes = widget.controller.fileChanges;
    final commands = widget.controller.terminalLines
        .where((l) => l.startsWith(r'$ '))
        .take(5)
        .toList(growable: false);

    final artifacts = widget.artifacts;
    final actions =
        <({AgentDrawerTab kind, String label, String subtitle, int? count})>[
          (
            kind: AgentDrawerTab.files,
            label: 'Files',
            subtitle: 'Browse workspace folders and inspect files',
            count: null,
          ),
          (
            kind: AgentDrawerTab.diff,
            label: 'Changes',
            subtitle: 'Review modified files and diffs',
            count: changes.isNotEmpty ? changes.length : null,
          ),
          (
            kind: AgentDrawerTab.artifact,
            label: 'Artifacts',
            subtitle: 'View plans, specs, and markdown notes',
            count: artifacts.isNotEmpty ? artifacts.length : null,
          ),
          (
            kind: AgentDrawerTab.terminal,
            label: 'Terminal',
            subtitle: 'Interactive shell in this workspace',
            count: null,
          ),
          (
            kind: AgentDrawerTab.context,
            label: 'Context',
            subtitle: 'Token window usage and breakdown',
            count: null,
          ),
          (
            kind: AgentDrawerTab.memory,
            label: 'Memory',
            subtitle: 'Saved workspace notes and decisions',
            count: null,
          ),
          (
            kind: AgentDrawerTab.mcp,
            label: 'MCP Servers',
            subtitle: 'Connected external tool servers',
            count: null,
          ),
          (
            kind: AgentDrawerTab.runs,
            label: 'Activity & Session',
            subtitle: 'Status, subagents, and capabilities',
            count: null,
          ),
        ]
            .where(
              (a) =>
                  query.isEmpty ||
                  a.label.toLowerCase().contains(query) ||
                  a.subtitle.toLowerCase().contains(query),
            )
            .toList();

    final filteredFiles = changes
        .where((c) => query.isEmpty || c.path.toLowerCase().contains(query))
        .take(8)
        .toList(growable: false);

    return ListView(
      padding: const EdgeInsets.all(24),
      children: [
        Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 460),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const SizedBox(height: 8),
                SearchField(
                  fieldKey: const Key('agent-drawer-launcher-search'),
                  controller: _searchCtrl,
                  hintText: 'Jump to tool or changed file…',
                  onChanged: (_) => setState(() {}),
                ),
                const SizedBox(height: 14),
                for (final action in actions)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 2),
                    child: KeyedSubtree(
                      key: Key('launcher-open-${action.kind.name}'),
                      child: TapSurface(
                        borderRadius: AppRadii.radiusMd,
                        onTap: () => widget.onOpenKind(action.kind),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 10,
                            vertical: 8,
                          ),
                          child: Row(
                            children: [
                              Icon(
                                action.kind.icon,
                                size: 15.5,
                                color: colors.mutedForeground,
                              ),
                              const SizedBox(width: 10),
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Text(
                                      action.label,
                                      style: TextStyle(
                                        fontSize: 13,
                                        fontWeight: FontWeight.w500,
                                        color: colors.foreground,
                                      ),
                                    ),
                                    Text(
                                      action.subtitle,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: TextStyle(
                                        fontSize: 11.5,
                                        color: colors.mutedForeground,
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                              if (action.count != null)
                                Container(
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 6,
                                    vertical: 1.5,
                                  ),
                                  decoration: BoxDecoration(
                                    color: colors.secondary,
                                    borderRadius: AppRadii.radiusFull,
                                  ),
                                  child: Text(
                                    '${action.count}',
                                    style: AppTypography.monoStyle(
                                      11,
                                      color: colors.mutedForeground,
                                      height: 1.1,
                                    ),
                                  ),
                                ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                if (filteredFiles.isNotEmpty) ...[
                  const SizedBox(height: 18),
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    child: Text(
                      'CHANGED FILES (${changes.length})',
                      style: AppTypography.sectionLabelStyle(
                        colors.mutedForeground,
                      ),
                    ),
                  ),
                  const SizedBox(height: 6),
                  for (final change in filteredFiles)
                    TapSurface(
                      borderRadius: AppRadii.radiusMd,
                      tooltip: change.path,
                      onTap: () => widget.onOpenFile(change.path),
                      child: SizedBox(
                        height: 30,
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 10),
                          child: Row(
                            children: [
                              Icon(
                                Icons.description_outlined,
                                size: 13.5,
                                color: colors.mutedForeground,
                              ),
                              const SizedBox(width: 8),
                              Expanded(
                                child: Text(
                                  p.basename(change.path),
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 12.5,
                                    color: colors.foreground,
                                  ),
                                ),
                              ),
                              Text(
                                change.status,
                                style: AppTypography.monoStyle(
                                  11,
                                  color: change.status == 'A' ||
                                          change.status == '??'
                                      ? colors.successText
                                      : change.status == 'D'
                                      ? colors.destructiveText
                                      : colors.warningText,
                                  height: 1.1,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                ],
                if (commands.isNotEmpty && query.isEmpty) ...[
                  const SizedBox(height: 18),
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 10),
                    child: Text(
                      'RECENT COMMANDS (${commands.length})',
                      style: AppTypography.sectionLabelStyle(
                        colors.mutedForeground,
                      ),
                    ),
                  ),
                  const SizedBox(height: 6),
                  for (final cmd in commands)
                    Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 3,
                      ),
                      child: Text(
                        cmd,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: AppTypography.monoStyle(
                          12,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                ],
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _DiffTab extends StatefulWidget {
  const _DiffTab({
    required this.controller,
    this.highlightedLine,
    this.bridge,
    this.onCreatePr,
    this.onOpenArtifact,
    this.ideLauncher,
  });

  final AgentController controller;
  final int? highlightedLine;
  final MeeraiRustBridge? bridge;
  final VoidCallback? onCreatePr;
  final ValueChanged<String>? onOpenArtifact;
  final IdeLauncher? ideLauncher;

  @override
  State<_DiffTab> createState() => _DiffTabState();
}

class _DiffTabState extends State<_DiffTab> {
  _DiffViewMode _mode = _DiffViewMode.unified;
  bool _filesVisible = true;
  final TextEditingController _fileFilterCtrl = TextEditingController();
  final GlobalKey _highlightedLineKey = GlobalKey();
  String? _lastScrolledTarget;

  @override
  void dispose() {
    _fileFilterCtrl.dispose();
    super.dispose();
  }

  void _scheduleScrollToHighlightedLine(AgentFileDiff diff) {
    final targetLine = widget.highlightedLine;
    if (targetLine == null) {
      _lastScrolledTarget = null;
      return;
    }
    final signature = '${diff.path}:$targetLine';
    if (_lastScrolledTarget == signature) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final ctx = _highlightedLineKey.currentContext;
      if (ctx == null || !ctx.mounted) return;
      _lastScrolledTarget = signature;
      unawaited(
        Scrollable.ensureVisible(
          ctx,
          alignment: 0.25,
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOutCubic,
        ),
      );
    });
  }

  Future<void> _confirmRevert(
    BuildContext context,
    AgentFileChange change,
  ) async {
    final path = change.path;
    final statusUpper = change.status.toUpperCase();
    final isUntracked = change.status == '??';
    final isAdded = statusUpper.startsWith('A');
    final title = isUntracked
        ? 'Delete untracked file?'
        : isAdded
        ? 'Unstage new file?'
        : change.staged
        ? 'Unstage and revert file?'
        : 'Revert file?';
    final message = isUntracked
        ? 'Delete untracked file "$path"? This cannot be undone.'
        : isAdded
        ? 'Unstage "$path"? The file will remain on disk as untracked.'
        : change.staged
        ? 'Unstage and discard all changes to "$path"?'
        : 'Discard unstaged changes to "$path"?';
    final confirmLabel = isUntracked
        ? 'Delete'
        : isAdded
        ? 'Unstage'
        : 'Revert';
    final ok = await showConfirmDialog(
      context,
      title: title,
      message: message,
      confirmLabel: confirmLabel,
      confirmKey: Key('confirm-revert-$path'),
    );
    if (ok) {
      await widget.controller.revertFile(
        path,
        status: change.status,
        staged: change.staged,
        unstaged: change.unstaged,
      );
    }
  }

  List<TextSpan> _highlightLineSpans(
    String line,
    String lang,
    Color baseColor,
    bool isDark,
  ) {
    final activeBridge = widget.bridge ?? MeeraiRustBridge.instance;
    if (!activeBridge.isNativeLoaded || line.isEmpty || lang.isEmpty) {
      return [TextSpan(text: line, style: TextStyle(color: baseColor))];
    }
    try {
      final raw = activeBridge.highlightCode(lang, line);
      final tokens = raw is List && raw.isNotEmpty
          ? (raw.first is List ? raw.first as List : raw)
          : const [];
      if (tokens.isEmpty) {
        return [TextSpan(text: line, style: TextStyle(color: baseColor))];
      }
      final spans = <TextSpan>[];
      for (final token in tokens) {
        if (token is! Map) continue;
        final kind = token['kind']?.toString() ?? 'plain';
        final text = token['text']?.toString() ?? '';
        spans.add(
          TextSpan(
            text: text,
            style: TextStyle(
              color: kind == 'plain'
                  ? baseColor
                  : AppSyntaxColors.forKind(kind, dark: isDark),
            ),
          ),
        );
      }
      return spans.isEmpty
          ? [TextSpan(text: line, style: TextStyle(color: baseColor))]
          : spans;
    } catch (_) {
      return [TextSpan(text: line, style: TextStyle(color: baseColor))];
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final isDark = colors.brightness == Brightness.dark;
    final changes = widget.controller.fileChanges;
    final diff = widget.controller.selectedDiff;
    final diffTotals = _computeDiffTotals(widget.controller);

    if (changes.isEmpty) {
      return const SidebarEmptyState(
        icon: Icons.check_circle_outline,
        title: 'No changes yet',
        description: 'Modified and untracked files in this workspace will appear here.',
      );
    }

    final filterQuery = _fileFilterCtrl.text.trim().toLowerCase();
    final filteredChanges = filterQuery.isEmpty
        ? changes
        : changes
              .where((c) => c.path.toLowerCase().contains(filterQuery))
              .toList(growable: false);

    final grouped = <String, List<AgentFileChange>>{};
    for (final change in filteredChanges) {
      final dir = p.dirname(change.path);
      final key = dir == '.' ? '' : dir;
      grouped.putIfAbsent(key, () => <AgentFileChange>[]).add(change);
    }
    final sortedDirs = grouped.keys.toList()..sort();
    final lang = diff != null
        ? p.extension(diff.path).replaceFirst('.', '')
        : '';
    final isMarkdownDiff =
        diff != null && diff.path.toLowerCase().endsWith('.md');

    Widget buildFileList({required bool sideBySide}) {
      return ColoredBox(
        color: Colors.transparent,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (changes.length > 6)
              Padding(
                padding: const EdgeInsets.fromLTRB(8, 8, 8, 4),
                child: SearchField(
                  compact: true,
                  controller: _fileFilterCtrl,
                  hintText: 'Filter files…',
                  onChanged: (_) => setState(() {}),
                ),
              ),
            Expanded(
              child: filteredChanges.isEmpty
                  ? Center(
                      child: Text(
                        'No matching files',
                        style: Theme.of(context).textTheme.bodySmall,
                      ),
                    )
                  : ListView(
                      padding: const EdgeInsets.fromLTRB(6, 6, 6, 10),
                      children: [
                        for (final dir in sortedDirs) ...[
                          if (dir.isNotEmpty)
                            Padding(
                              padding: const EdgeInsets.fromLTRB(8, 6, 6, 2),
                              child: Text(
                                '$dir/',
                                overflow: TextOverflow.ellipsis,
                                style: AppTypography.monoStyle(
                                  11,
                                  color: colors.mutedForeground.withValues(
                                    alpha: 0.78,
                                  ),
                                ),
                              ),
                            ),
                          for (final change in grouped[dir]!)
                            _buildFileTreeRow(
                              context,
                              change,
                              indented: dir.isNotEmpty,
                            ),
                        ],
                      ],
                    ),
            ),
          ],
        ),
      );
    }

    Widget buildDiffViewer() {
      if (diff == null) {
        return Center(
          child: Padding(
            padding: const EdgeInsets.all(AppSpacing.lg),
            child: Text(
              'Select a file to review its diff.',
              style: Theme.of(context).textTheme.bodySmall,
            ),
          ),
        );
      }
      final parentDir = p.dirname(diff.path);
      final fileName = p.basename(diff.path);
      _scheduleScrollToHighlightedLine(diff);
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 36,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: BoxDecoration(
              color: Colors.transparent,
              border: Border(bottom: BorderSide(color: colors.hairline)),
            ),
            child: Row(
              children: [
                Expanded(
                  child: Tooltip(
                    message: diff.path,
                    waitDuration: const Duration(milliseconds: 400),
                    child: Row(
                      children: [
                        FileLanguageIcon(path: diff.path, size: 13.5),
                        const SizedBox(width: 6),
                        if (parentDir != '.' && parentDir.isNotEmpty)
                          Flexible(
                            child: Text(
                              '$parentDir/',
                              overflow: TextOverflow.ellipsis,
                              style: AppTypography.monoStyle(
                                11.5,
                                color: colors.mutedForeground,
                              ),
                            ),
                          ),
                        Flexible(
                          child: Text(
                            fileName,
                            overflow: TextOverflow.ellipsis,
                            style: AppTypography.monoStyle(
                              12,
                              color: colors.foreground,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ),
                        const SizedBox(width: 8),
                        if (diff.additions == 0 && diff.deletions == 0)
                          const StatusBadge(label: 'File', tone: AppTone.neutral)
                        else ...[
                          Text(
                            '+${diff.additions}',
                            style: AppTypography.monoStyle(
                              11,
                              color: colors.successText,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          const SizedBox(width: 4),
                          Text(
                            '-${diff.deletions}',
                            style: AppTypography.monoStyle(
                              11,
                              color: colors.destructiveText,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
                if (isMarkdownDiff && widget.onOpenArtifact != null) ...[
                  const SizedBox(width: 6),
                  TextButton.icon(
                    key: const Key('diff-open-as-artifact-button'),
                    style: AppButtonStyles.compactText(context),
                    onPressed: () => widget.onOpenArtifact!(diff.path),
                    icon: const Icon(Icons.article_outlined, size: 13),
                    label: const Text('Preview'),
                  ),
                ],
                const SizedBox(width: 6),
                SegmentedControl<_DiffViewMode>(
                  key: const Key('diff-mode-toggle'),
                  value: _mode,
                  onChanged: (next) => setState(() => _mode = next),
                  options: const [
                    SegmentOption(
                      value: _DiffViewMode.unified,
                      label: 'Unified',
                    ),
                    SegmentOption(
                      value: _DiffViewMode.split,
                      label: 'Split',
                    ),
                  ],
                ),
              ],
            ),
          ),
          Expanded(
            child: _mode == _DiffViewMode.unified
                ? _buildUnifiedDiff(context, diff, lang, isDark)
                : _buildSplitDiff(context, diff, lang, isDark),
          ),
        ],
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          height: 38,
          padding: const EdgeInsets.symmetric(horizontal: 10),
          decoration: BoxDecoration(
            color: Colors.transparent,
            border: Border(bottom: BorderSide(color: colors.hairline)),
          ),
          child: Row(
            children: [
              TapSurface(
                borderRadius: AppRadii.radiusSm,
                tooltip: _filesVisible ? 'Hide changed files' : 'Show changed files',
                onTap: () => setState(() => _filesVisible = !_filesVisible),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 4,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      ChevronIcon.disclosure(
                        expanded: _filesVisible,
                        size: 14,
                        color: colors.mutedForeground,
                      ),
                      const SizedBox(width: 4),
                      Text(
                        '${changes.length} ${changes.length == 1 ? "file" : "files"} changed',
                        style: TextStyle(
                          fontSize: 12.5,
                          fontWeight: FontWeight.w500,
                          color: colors.foreground,
                        ),
                      ),
                      if (diffTotals.hasTotals) ...[
                        const SizedBox(width: 8),
                        Text(
                          '+${diffTotals.additions}',
                          style: AppTypography.monoStyle(
                            11,
                            color: colors.successText,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        const SizedBox(width: 4),
                        Text(
                          '-${diffTotals.deletions}',
                          style: AppTypography.monoStyle(
                            11,
                            color: colors.destructiveText,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              const Spacer(),
              OpenIdeButton(
                buttonKey: const Key('diff-open-ide-button'),
                targetPath: diff != null
                    ? (_resolveSafeWorkspacePath(
                            widget.controller.workspaceRoot,
                            diff.path,
                          ) ??
                          widget.controller.workspaceRoot)
                    : widget.controller.workspaceRoot,
                line: diff != null ? widget.highlightedLine : null,
                compact: true,
                launcher: widget.ideLauncher,
              ),
              const SizedBox(width: 6),
              PopupMenu<String>(
                key: const Key('agent-apply-pr-button'),
                tooltip: 'Apply Changes / Create PR',
                hoverColor: colors.primaryForeground.withValues(alpha: 0.14),
                onSelected: (choice) {
                  if (choice == 'apply') {
                    unawaited(widget.controller.applyAllChanges());
                  } else if (choice == 'pr') {
                    widget.onCreatePr?.call();
                  }
                },
                items: [
                  MenuItem(
                    value: 'apply',
                    label: 'Stage all changes',
                    enabled: widget.controller.fileChanges.isNotEmpty,
                  ),
                  const MenuItem(value: 'pr', label: 'Create PR…'),
                ],
                child: Container(
                  height: 26,
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  decoration: BoxDecoration(
                    color: colors.primary,
                    borderRadius: AppRadii.radiusMd,
                  ),
                  alignment: Alignment.center,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        'Apply',
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.w600,
                          color: colors.primaryForeground,
                        ),
                      ),
                      const SizedBox(width: 2),
                      ChevronIcon(
                        direction: ChevronDirection.down,
                        size: 14,
                        color: colors.primaryForeground,
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
        Expanded(
          child: LayoutBuilder(
            builder: (context, constraints) {
              final sideBySide = constraints.maxWidth >= 640;
              if (sideBySide) {
                return Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (_filesVisible) ...[
                      SizedBox(
                        width: 230,
                        child: buildFileList(sideBySide: true),
                      ),
                      const AppVerticalDivider(),
                    ],
                    Expanded(child: buildDiffViewer()),
                  ],
                );
              }
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_filesVisible) ...[
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxHeight: 170),
                      child: buildFileList(sideBySide: false),
                    ),
                    const AppDivider(),
                  ],
                  Expanded(child: buildDiffViewer()),
                ],
              );
            },
          ),
        ),
      ],
    );
  }

  Widget _buildFileTreeRow(
    BuildContext context,
    AgentFileChange change, {
    required bool indented,
  }) {
    final colors = AppColors.of(context);
    final selected = change.path == widget.controller.selectedDiffPath;
    final cached = widget.controller.cachedDiff(change.path);
    final statusColor = switch (change.status.toUpperCase()) {
      'A' || '??' => colors.successText,
      'D' => colors.destructiveText,
      _ => colors.warningText,
    };
    final shortStatus = change.status == '??' ? 'U' : change.status[0];

    return Padding(
      padding: EdgeInsets.only(left: indented ? 10 : 0, bottom: 1),
      child: KeyedSubtree(
        key: Key('diff-file-${change.path}'),
        child: TapSurface(
          borderRadius: AppRadii.radiusSm,
          selected: selected,
          selectedColor: colors.surfaceElevated,
          tooltip: change.path,
          onTap: () => widget.controller.loadDiff(
            change.path,
            status: change.status,
          ),
          child: SizedBox(
            height: 30,
            child: Padding(
              padding: const EdgeInsets.only(left: 6, right: 2),
              child: Row(
                children: [
                  SizedBox(
                    width: 14,
                    child: Text(
                      shortStatus,
                      style: AppTypography.monoStyle(
                        11,
                        color: statusColor,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
                  const SizedBox(width: 4),
                  FileLanguageIcon(path: change.path, size: 13),
                  const SizedBox(width: 5),
                  Expanded(
                    child: Text(
                      p.basename(change.path),
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12.5,
                        fontWeight: selected
                            ? FontWeight.w600
                            : FontWeight.w400,
                        color: selected
                            ? colors.foreground
                            : colors.foreground.withValues(alpha: 0.9),
                      ),
                    ),
                  ),
                  if (cached != null &&
                      (cached.additions > 0 || cached.deletions > 0)) ...[
                    Text(
                      '+${cached.additions}',
                      style: AppTypography.monoStyle(
                        10.5,
                        color: colors.successText,
                      ),
                    ),
                    const SizedBox(width: 3),
                    Text(
                      '-${cached.deletions}',
                      style: AppTypography.monoStyle(
                        10.5,
                        color: colors.destructiveText,
                      ),
                    ),
                    const SizedBox(width: 2),
                  ],
                  IconButton(
                    key: Key('stage-file-${change.path}'),
                    tooltip: change.staged
                        ? 'Unstage change'
                        : 'Accept (stage) change',
                    onPressed: () => widget.controller.stageFile(
                      change.path,
                      stage: !change.staged,
                    ),
                    icon: Icon(
                      change.staged
                          ? Icons.check_circle
                          : Icons.check_circle_outline,
                      size: 14,
                      color: change.staged
                          ? colors.successText
                          : colors.mutedForeground,
                    ),
                    constraints: const BoxConstraints.tightFor(
                      width: 22,
                      height: 22,
                    ),
                    padding: EdgeInsets.zero,
                  ),
                  IconButton(
                    key: Key('revert-file-${change.path}'),
                    tooltip: 'Revert file',
                    onPressed: () => _confirmRevert(context, change),
                    icon: Icon(
                      Icons.undo,
                      size: 13.5,
                      color: colors.mutedForeground,
                    ),
                    constraints: const BoxConstraints.tightFor(
                      width: 22,
                      height: 22,
                    ),
                    padding: EdgeInsets.zero,
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildUnifiedLine({
    required BuildContext context,
    required String kind,
    required int? lineNo,
    required int fallbackLineNo,
    required String text,
    required String lang,
    required bool isDark,
  }) {
    final colors = AppColors.of(context);
    final isHighlighted =
        widget.highlightedLine != null && lineNo == widget.highlightedLine;
    final isHunk = kind == 'hunkHeader';
    final bg = isHighlighted
        ? colors.tintFill(colors.activeAccent)
        : switch (kind) {
            'added' => colors.tintFill(colors.success),
            'removed' => colors.tintFill(colors.destructive),
            'hunkHeader' => colors.bandFooter,
            _ => Colors.transparent,
          };
    final gutter = switch (kind) {
      'added' => '+',
      'removed' => '-',
      'hunkHeader' => '@@',
      _ => ' ',
    };
    final fg = switch (kind) {
      'added' => colors.successText,
      'removed' => colors.destructiveText,
      'hunkHeader' => colors.mutedForeground,
      _ => colors.foreground,
    };

    if (isHunk) {
      return Container(
        key: lineNo != null ? Key('diff-line-$kind-$lineNo') : null,
        margin: const EdgeInsets.symmetric(vertical: 2),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
        decoration: BoxDecoration(
          color: bg,
          border: Border.symmetric(
            horizontal: BorderSide(color: colors.hairline),
          ),
        ),
        child: SelectableText(
          text,
          style: AppTypography.monoStyle(
            11.5,
            color: fg,
            fontWeight: FontWeight.w500,
          ),
        ),
      );
    }

    return Container(
      key: isHighlighted
          ? _highlightedLineKey
          : (lineNo != null ? Key('diff-line-$kind-$lineNo') : null),
      decoration: BoxDecoration(
        color: bg,
        border: isHighlighted
            ? Border(
                left: BorderSide(color: colors.activeAccent, width: 3),
              )
            : null,
      ),
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 1.5),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          SizedBox(
            width: 36,
            child: Text(
              '${lineNo ?? fallbackLineNo}',
              textAlign: TextAlign.right,
              style: AppTypography.monoStyle(
                11.5,
                color: colors.mutedForeground.withValues(alpha: 0.72),
              ),
            ),
          ),
          const SizedBox(width: 8),
          SizedBox(
            width: 14,
            child: Text(
              gutter,
              style: AppTypography.monoStyle(12, color: fg),
            ),
          ),
          SelectableText.rich(
            TextSpan(
              style: AppTypography.monoStyle(12.5, color: fg),
              children: _highlightLineSpans(text, lang, fg, isDark),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildUnifiedDiff(
    BuildContext context,
    AgentFileDiff diff,
    String lang,
    bool isDark,
  ) {
    return SingleChildScrollView(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            for (var i = 0; i < diff.rows.length; i++)
              if (diff.rows[i].kind == 'modified') ...[
                _buildUnifiedLine(
                  context: context,
                  kind: 'removed',
                  lineNo: diff.rows[i].leftLineNo,
                  fallbackLineNo: i + 1,
                  text: diff.rows[i].leftText ?? '',
                  lang: lang,
                  isDark: isDark,
                ),
                _buildUnifiedLine(
                  context: context,
                  kind: 'added',
                  lineNo: diff.rows[i].rightLineNo,
                  fallbackLineNo: i + 1,
                  text: diff.rows[i].rightText ?? '',
                  lang: lang,
                  isDark: isDark,
                ),
              ] else
                _buildUnifiedLine(
                  context: context,
                  kind: diff.rows[i].kind,
                  lineNo: diff.rows[i].rightLineNo ?? diff.rows[i].leftLineNo,
                  fallbackLineNo: i + 1,
                  text: diff.rows[i].hunkText ??
                      (diff.rows[i].rightText ?? diff.rows[i].leftText ?? ''),
                  lang: lang,
                  isDark: isDark,
                ),
          ],
        ),
      ),
    );
  }

  Widget _buildSplitDiff(
    BuildContext context,
    AgentFileDiff diff,
    String lang,
    bool isDark,
  ) {
    final colors = AppColors.of(context);
    return ListView.builder(
      padding: const EdgeInsets.symmetric(vertical: 6),
      itemCount: diff.rows.length,
      itemBuilder: (context, index) {
        final row = diff.rows[index];
        if (row.kind == 'hunkHeader') {
          return Container(
            margin: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
            decoration: BoxDecoration(
              color: colors.tintFill(colors.info),
              borderRadius: AppRadii.radiusSm,
              border: Border.all(color: colors.tintBorder(colors.info)),
            ),
            child: SelectableText(
              row.hunkText ?? '',
              style: AppTypography.monoStyle(
                11.5,
                color: colors.infoText,
                fontWeight: FontWeight.w500,
              ),
            ),
          );
        }
        final leftBg = row.kind == 'removed' || row.kind == 'modified'
            ? colors.tintFill(colors.destructive)
            : Colors.transparent;
        final rightBg = row.kind == 'added' || row.kind == 'modified'
            ? colors.tintFill(colors.success)
            : Colors.transparent;
        final leftFg = row.kind == 'removed' || row.kind == 'modified'
            ? colors.destructiveText
            : colors.foreground;
        final rightFg = row.kind == 'added' || row.kind == 'modified'
            ? colors.successText
            : colors.foreground;
        final isHighlighted =
            widget.highlightedLine != null &&
            (row.rightLineNo == widget.highlightedLine ||
                row.leftLineNo == widget.highlightedLine);
        return IntrinsicHeight(
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Expanded(
                child: Container(
                  decoration: BoxDecoration(
                    color: isHighlighted
                        ? colors.tintFill(colors.activeAccent)
                        : leftBg,
                    border: isHighlighted
                        ? Border(
                            left: BorderSide(
                              color: colors.activeAccent,
                              width: 3,
                            ),
                          )
                        : null,
                  ),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 1.5,
                  ),
                  child: Row(
                    children: [
                      SizedBox(
                        width: 26,
                        child: Text(
                          row.leftLineNo != null ? '${row.leftLineNo}' : '',
                          textAlign: TextAlign.right,
                          style: AppTypography.monoStyle(
                            11,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: SelectableText.rich(
                          TextSpan(
                            style: AppTypography.monoStyle(
                              12,
                              color: leftFg,
                            ),
                            children: _highlightLineSpans(
                              row.leftText ?? '',
                              lang,
                              leftFg,
                              isDark,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              Container(width: 1, color: colors.hairline),
              Expanded(
                child: Container(
                  color: isHighlighted
                      ? colors.tintFill(colors.activeAccent)
                      : rightBg,
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 1.5,
                  ),
                  child: Row(
                    children: [
                      SizedBox(
                        width: 26,
                        child: Text(
                          row.rightLineNo != null ? '${row.rightLineNo}' : '',
                          textAlign: TextAlign.right,
                          style: AppTypography.monoStyle(
                            11,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: SelectableText.rich(
                          TextSpan(
                            style: AppTypography.monoStyle(
                              12,
                              color: rightFg,
                            ),
                            children: _highlightLineSpans(
                              row.rightText ?? '',
                              lang,
                              rightFg,
                              isDark,
                            ),
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

class _ArtifactTab extends StatefulWidget {
  const _ArtifactTab({
    required this.controller,
    this.initialPath,
    this.fallbackContent,
    this.bridge,
  });

  final AgentController controller;
  final String? initialPath;
  final String? fallbackContent;
  final MeeraiRustBridge? bridge;

  @override
  State<_ArtifactTab> createState() => _ArtifactTabState();
}

class _ArtifactTabState extends State<_ArtifactTab> {
  final TextEditingController _commentCtrl = TextEditingController();
  final FocusNode _commentFocusNode = FocusNode();
  final TextEditingController _editCtrl = TextEditingController();

  List<String> _artifacts = const [];
  String? _selectedPath;
  String _content = '';
  String? _loadError;
  List<String> _headings = const [];
  String _selectedSection = '';
  String _selectedText = '';
  String _pendingQuote = '';
  String? _editingCommentId;
  bool _commentsExpanded = false;
  bool _busy = false;
  bool _lastRunning = false;
  String _lastWorkspaceRoot = '';
  String? _lastSessionId;
  int _lastFileChangesLen = -1;
  int _refreshSeq = 0;

  @override
  void initState() {
    super.initState();
    _lastWorkspaceRoot = widget.controller.workspaceRoot;
    _lastSessionId = widget.controller.activeSessionId;
    _lastRunning = widget.controller.isRunning;
    _lastFileChangesLen = widget.controller.fileChanges.length;
    widget.controller.addListener(_onControllerUpdated);
    _refreshArtifacts(preferredPath: widget.initialPath);
  }

  @override
  void didUpdateWidget(covariant _ArtifactTab oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller.removeListener(_onControllerUpdated);
      widget.controller.addListener(_onControllerUpdated);
    }
    final rootChanged = widget.controller.workspaceRoot != _lastWorkspaceRoot;
    final sessionChanged = widget.controller.activeSessionId != _lastSessionId;
    if (widget.initialPath != oldWidget.initialPath ||
        rootChanged ||
        sessionChanged) {
      _lastWorkspaceRoot = widget.controller.workspaceRoot;
      _lastSessionId = widget.controller.activeSessionId;
      _selectedText = '';
      _pendingQuote = '';
      _refreshArtifacts(
        preferredPath: sessionChanged
            ? widget.initialPath
            : (widget.initialPath ?? _selectedPath),
      );
    } else if (widget.fallbackContent != oldWidget.fallbackContent &&
        _selectedPath == widget.initialPath) {
      _loadSelectedContent();
    }
  }

  void _onControllerUpdated() {
    if (!mounted) return;
    final running = widget.controller.isRunning;
    final sessionId = widget.controller.activeSessionId;
    final changesLen = widget.controller.fileChanges.length;
    final root = widget.controller.workspaceRoot;
    final turnFinished = _lastRunning && !running;
    final sessionChanged = sessionId != _lastSessionId;
    final rootChanged = root != _lastWorkspaceRoot;
    final changesChanged = changesLen != _lastFileChangesLen;
    _lastRunning = running;
    _lastSessionId = sessionId;
    _lastWorkspaceRoot = root;
    _lastFileChangesLen = changesLen;
    if (sessionChanged || rootChanged) {
      setState(() {
        _selectedText = '';
        _pendingQuote = '';
        _editingCommentId = null;
      });
      _refreshArtifacts(preferredPath: null);
    } else if (turnFinished || changesChanged) {
      _refreshArtifacts(preferredPath: _selectedPath);
    }
  }

  @override
  void dispose() {
    widget.controller.removeListener(_onControllerUpdated);
    _commentCtrl.dispose();
    _commentFocusNode.dispose();
    _editCtrl.dispose();
    super.dispose();
  }

  void _refreshArtifacts({String? preferredPath}) {
    final seq = ++_refreshSeq;
    final root = widget.controller.workspaceRoot;
    final sessionId = widget.controller.activeSessionId;
    final changes = List<AgentFileChange>.of(widget.controller.fileChanges);
    final preferred = preferredPath?.trim().replaceAll('\\', '/');
    if (preferred != null && preferred.isNotEmpty) {
      _selectedPath = preferred;
      _editingCommentId = null;
      _loadSelectedContent();
    }
    unawaited(
      _discoverWorkspaceArtifactsAsync(
        root,
        changes,
        sessionId: sessionId,
      ).then((discovered) {
        if (!mounted || seq != _refreshSeq) return;
        if (preferred != null &&
            preferred.isNotEmpty &&
            !_belongsToOtherSessionArtifact(preferred, sessionId) &&
            !discovered.contains(preferred)) {
          discovered.insert(0, preferred);
        }
        String? nextSelected;
        if (preferred != null && discovered.contains(preferred)) {
          nextSelected = preferred;
        } else if (_selectedPath != null && discovered.contains(_selectedPath)) {
          nextSelected = _selectedPath;
        } else if (discovered.isNotEmpty) {
          nextSelected = discovered.first;
        }
        setState(() {
          _artifacts = discovered;
          _selectedPath = nextSelected;
          _editingCommentId = null;
          _loadSelectedContent();
        });
      }),
    );
  }

  void _loadSelectedContent() {
    final path = _selectedPath;
    if (path == null || path.isEmpty) {
      _content = '';
      _loadError = null;
      _headings = const [];
      _selectedSection = '';
      return;
    }
    final root = widget.controller.workspaceRoot;
    final safePath = _resolveSafeWorkspacePath(root, path);
    String loaded = '';
    String? err;
    if (safePath == null) {
      if (widget.fallbackContent != null && path == widget.initialPath) {
        loaded = widget.fallbackContent!;
      } else {
        err = 'Artifact path is outside the workspace root or invalid.';
      }
    } else {
      try {
        final file = File(safePath);
        if (file.existsSync()) {
          loaded = file.readAsStringSync();
        } else if (widget.fallbackContent != null &&
            path == widget.initialPath) {
          loaded = widget.fallbackContent!;
        } else {
          err = 'Artifact file not found on disk: $path';
        }
      } catch (e) {
        if (widget.fallbackContent != null && path == widget.initialPath) {
          loaded = widget.fallbackContent!;
        } else {
          err = 'Could not read artifact: $e';
        }
      }
    }
    _content = loaded;
    _loadError = err;
    _headings = _extractHeadings(loaded);
    if (_selectedSection.isNotEmpty && !_headings.contains(_selectedSection)) {
      _selectedSection = '';
    }
  }

  List<String> _extractHeadings(String markdown) {
    final headings = <String>[];
    var inFence = false;
    final fenceRe = RegExp(r'^\s*(`{3,}|~{3,})');
    final headingRe = RegExp(r'^(#{1,3})\s+(.+?)\s*#*\s*$');
    for (final line in markdown.split('\n')) {
      if (fenceRe.hasMatch(line)) {
        inFence = !inFence;
        continue;
      }
      if (inFence) continue;
      final match = headingRe.firstMatch(line);
      if (match != null) {
        final text = match.group(2)!.trim();
        if (text.isNotEmpty && !headings.contains(text)) {
          headings.add(text);
        }
      }
    }
    return headings;
  }

  String _contentSummary(String markdown) {
    if (_headings.isNotEmpty) return _headings.first;
    for (final line in markdown.split('\n')) {
      final trimmed = line.trim();
      if (trimmed.isNotEmpty) {
        return trimmed.length > 120
            ? '${trimmed.substring(0, 120)}…'
            : trimmed;
      }
    }
    return '';
  }

  String _formatTimestamp(int ms) {
    final dt = DateTime.fromMillisecondsSinceEpoch(ms);
    final hh = dt.hour.toString().padLeft(2, '0');
    final mm = dt.minute.toString().padLeft(2, '0');
    return '$hh:$mm';
  }

  String _detectSectionForExcerpt(String markdown, String excerpt) {
    final needle = excerpt
        .split('\n')
        .map((line) => line.trim())
        .firstWhere((line) => line.isNotEmpty, orElse: () => '');
    if (needle.isEmpty) return '';
    final probe = needle.length > 48 ? needle.substring(0, 48) : needle;
    final headingRe = RegExp(r'^(#{1,3})\s+(.+?)\s*#*\s*$');
    final fenceRe = RegExp(r'^\s*(`{3,}|~{3,})');
    var inFence = false;
    var currentHeading = '';
    for (final line in markdown.split('\n')) {
      if (fenceRe.hasMatch(line)) {
        inFence = !inFence;
        continue;
      }
      if (!inFence) {
        final match = headingRe.firstMatch(line);
        if (match != null) {
          currentHeading = match.group(2)!.trim();
        }
      }
      if (line.contains(probe)) {
        return currentHeading;
      }
    }
    return '';
  }

  void _startSelectionComment(String quote) {
    final trimmed = quote.trim();
    if (trimmed.isEmpty) return;
    final detected = _detectSectionForExcerpt(_content, trimmed);
    setState(() {
      _pendingQuote = trimmed;
      _selectedSection = detected;
      _commentsExpanded = true;
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _commentFocusNode.requestFocus();
      }
    });
  }

  void _addComment() {
    final path = _selectedPath;
    final text = _commentCtrl.text.trim();
    if (path == null || path.isEmpty || text.isEmpty) return;
    widget.controller.addArtifactComment(
      path,
      text: text,
      section: _selectedSection,
      quote: _pendingQuote,
    );
    setState(() {
      _commentCtrl.clear();
      _pendingQuote = '';
      _selectedText = '';
    });
  }

  void _beginEditComment(ArtifactComment comment) {
    setState(() {
      _editingCommentId = comment.id;
      _editCtrl.text = comment.text;
    });
  }

  void _saveEditedComment(String path, String commentId) {
    final text = _editCtrl.text.trim();
    if (text.isEmpty) return;
    widget.controller.updateArtifactComment(path, commentId, text);
    setState(() {
      _editingCommentId = null;
    });
  }

  Future<void> _confirmDeleteComment(
    BuildContext context,
    String path,
    ArtifactComment comment,
  ) async {
    final ok = await showConfirmDialog(
      context,
      title: 'Delete comment?',
      message: 'Remove this comment from "${p.basename(path)}"?',
      confirmLabel: 'Delete',
      confirmKey: Key('confirm-delete-artifact-comment-${comment.id}'),
    );
    if (ok && mounted) {
      widget.controller.deleteArtifactComment(path, comment.id);
      if (_editingCommentId == comment.id) {
        setState(() => _editingCommentId = null);
      }
    }
  }

  Future<void> _sendComments(String path) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      final summary = _contentSummary(_content);
      await widget.controller.sendArtifactComments(
        path,
        contentSummary: summary.isEmpty ? null : summary,
      );
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _requestChanges(String path, List<ArtifactComment> comments) async {
    final unresolvedCount = comments.where((c) => !c.resolved).length;
    if (unresolvedCount > 0) {
      await _sendComments(path);
      return;
    }
    widget.controller.setArtifactStatus(
      path,
      ArtifactReviewStatus.changesRequested,
    );
    setState(() => _commentsExpanded = true);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _commentFocusNode.requestFocus();
      }
    });
  }

  Future<void> _approve(String path) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await widget.controller.approveArtifact(path);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Widget _buildStatusBadge(ArtifactReviewStatus status) {
    return switch (status) {
      ArtifactReviewStatus.draft => const StatusBadge(
        label: 'Draft',
        tone: AppTone.neutral,
      ),
      ArtifactReviewStatus.changesRequested => const StatusBadge(
        label: 'Changes requested',
        tone: AppTone.warning,
      ),
      ArtifactReviewStatus.approved => const StatusBadge(
        label: 'Approved',
        tone: AppTone.success,
      ),
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return ListenableBuilder(
      listenable: widget.controller,
      builder: (context, _) {
        final selected = _selectedPath;
        final comments = selected != null
            ? widget.controller.artifactComments(selected)
            : const <ArtifactComment>[];
        final unresolvedCount = comments.where((c) => !c.resolved).length;
        final status = selected != null
            ? widget.controller.artifactStatus(selected)
            : ArtifactReviewStatus.draft;

        return ColoredBox(
          color: Colors.transparent,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: Colors.transparent,
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.article_outlined,
                      size: 15,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: _artifacts.length > 1
                          ? Select<String>(
                              dropdownKey: const Key(
                                'artifact-selector-dropdown',
                              ),
                              dense: true,
                              value: selected,
                              options: [
                                for (final item in _artifacts)
                                  SelectOption<String>(
                                    value: item,
                                    label: p.basename(item),
                                    tooltip: item,
                                  ),
                              ],
                              onChanged: (next) {
                                if (next == null) return;
                                setState(() {
                                  _selectedPath = next;
                                  _editingCommentId = null;
                                  _loadSelectedContent();
                                });
                              },
                            )
                          : Tooltip(
                              message: selected ?? 'Artifacts',
                              waitDuration: const Duration(milliseconds: 400),
                              child: Text(
                                selected != null
                                    ? p.basename(selected)
                                    : 'Artifacts',
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 13,
                                  fontWeight: FontWeight.w600,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                    ),
                    if (selected != null) ...[
                      const SizedBox(width: 8),
                      _buildStatusBadge(status),
                      const SizedBox(width: 6),
                      OutlinedButton.icon(
                        key: const Key('artifact-toggle-comments-button'),
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () => setState(
                          () => _commentsExpanded = !_commentsExpanded,
                        ),
                        icon: const Icon(Icons.comment_outlined, size: 13),
                        label: Text(
                          unresolvedCount > 0
                              ? 'Comments ($unresolvedCount)'
                              : 'Comments',
                        ),
                      ),
                      const SizedBox(width: 6),
                      CopyButton(
                        buttonKey: const Key('artifact-copy-path-button'),
                        text: selected,
                        tooltip: 'Copy path',
                        iconSize: 14,
                      ),
                    ],
                    const SizedBox(width: 2),
                    IconButton(
                      key: const Key('artifact-refresh-button'),
                      tooltip: 'Refresh artifacts',
                      onPressed: () => setState(
                        () => _refreshArtifacts(preferredPath: selected),
                      ),
                      icon: Icon(
                        Icons.refresh,
                        size: 15,
                        color: colors.mutedForeground,
                      ),
                      constraints: const BoxConstraints.tightFor(
                        width: 26,
                        height: 26,
                      ),
                      padding: EdgeInsets.zero,
                    ),
                    if (selected != null)
                      SizedBox(
                        width: 26,
                        height: 26,
                        child: PopupMenu<String>(
                          tooltip: 'More actions',
                          onSelected: (choice) {
                            if (choice == 'comments') {
                              setState(
                                () => _commentsExpanded = !_commentsExpanded,
                              );
                            } else if (choice == 'refresh') {
                              setState(
                                () =>
                                    _refreshArtifacts(preferredPath: selected),
                              );
                            }
                          },
                          items: [
                            MenuItem<String>(
                              value: 'comments',
                              label: _commentsExpanded
                                  ? 'Hide comments'
                                  : 'Show comments (${comments.length})',
                            ),
                            const MenuItem<String>(
                              value: 'refresh',
                              label: 'Reload from disk',
                            ),
                          ],
                          child: SizedBox(
                            width: 26,
                            height: 26,
                            child: Icon(
                              Icons.more_horiz,
                              size: 15,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
              ),
              Expanded(
                child: selected == null
                    ? const SidebarEmptyState(
                        icon: Icons.article_outlined,
                        title: 'No artifacts found',
                        description:
                            'Session artifacts live in .meerai/artifacts/<session-id>/. Open a changed .md file from Changes to review it here.',
                      )
                    : ListView(
                        padding: const EdgeInsets.fromLTRB(24, 20, 24, 20),
                        children: [
                          Container(
                            key: const Key('artifact-markdown-card'),
                            color: Colors.transparent,
                            child: _loadError != null
                                ? Row(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: [
                                      Icon(
                                        Icons.error_outline,
                                        size: 16,
                                        color: colors.destructive,
                                      ),
                                      const SizedBox(width: 8),
                                      Expanded(
                                        child: Text(
                                          _loadError!,
                                          style: TextStyle(
                                            fontSize: 13,
                                            color: colors.destructiveText,
                                          ),
                                        ),
                                      ),
                                    ],
                                  )
                                : _content.trim().isEmpty
                                ? Text(
                                    'This artifact is empty.',
                                    style:
                                        Theme.of(context).textTheme.bodySmall,
                                  )
                                : MarkdownView(
                                    source: _content,
                                    bridge: widget.bridge,
                                    textStyle: AppTypography.proseStyle(
                                      colors.foreground,
                                    ),
                                    onSelectionChanged: (text) {
                                      if (text == _selectedText) return;
                                      setState(() => _selectedText = text);
                                    },
                                    onCommentSelection: _startSelectionComment,
                                  ),
                          ),
                        ],
                      ),
              ),
              if (selected != null &&
                  _selectedText.isNotEmpty &&
                  _pendingQuote.isEmpty)
                Container(
                  margin: const EdgeInsets.fromLTRB(16, 4, 16, 4),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 7,
                  ),
                  decoration: BoxDecoration(
                    color: colors.card,
                    borderRadius: AppRadii.radiusMd,
                    border: Border.all(color: colors.border),
                  ),
                  child: Row(
                    children: [
                      Icon(
                        Icons.format_quote,
                        size: 14,
                        color: colors.infoText,
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(
                          _selectedText.replaceAll(RegExp(r'\s+'), ' '),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 12,
                            color: colors.secondaryForeground,
                            fontStyle: FontStyle.italic,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      FilledButton.icon(
                        key: const Key('artifact-comment-selection-button'),
                        style: AppButtonStyles.compactFilled(context),
                        onPressed: () => _startSelectionComment(_selectedText),
                        icon: const Icon(Icons.add_comment_outlined, size: 13),
                        label: const Text('Comment on selection'),
                      ),
                      const SizedBox(width: 4),
                      IconButton(
                        tooltip: 'Dismiss selection',
                        onPressed: () => setState(() => _selectedText = ''),
                        icon: Icon(
                          Icons.close,
                          size: 14,
                          color: colors.mutedForeground,
                        ),
                        constraints: const BoxConstraints.tightFor(
                          width: 24,
                          height: 24,
                        ),
                        padding: EdgeInsets.zero,
                      ),
                    ],
                  ),
                ),
              if (selected != null &&
                  (_commentsExpanded || _pendingQuote.isNotEmpty))
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 4, 16, 4),
                  child: _buildCommentsPanel(context, selected, comments),
                ),
              if (selected != null)
                Container(
                  key: const Key('artifact-approval-bar'),
                  margin: const EdgeInsets.fromLTRB(16, 4, 16, 14),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 12,
                    vertical: 9,
                  ),
                  decoration: BoxDecoration(
                    color: colors.surfaceElevated,
                    borderRadius: AppRadii.radiusLg,
                    border: Border.all(color: colors.border),
                    boxShadow: [
                      BoxShadow(
                        color: colors.ambientShadow,
                        blurRadius: 12,
                        offset: const Offset(0, 4),
                      ),
                    ],
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: OutlinedButton.icon(
                          key: const Key('artifact-request-changes-button'),
                          style: AppButtonStyles.fieldOutlined(context),
                          onPressed: _busy
                              ? null
                              : () => unawaited(
                                  _requestChanges(selected, comments),
                                ),
                          icon: const Icon(
                            Icons.rate_review_outlined,
                            size: 14.5,
                          ),
                          label: Text(
                            unresolvedCount > 0
                                ? 'Request changes ($unresolvedCount)'
                                : 'Request changes',
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: FilledButton.icon(
                          key: const Key('artifact-approve-button'),
                          style: AppButtonStyles.fieldFilled(context),
                          onPressed: _busy
                              ? null
                              : () => unawaited(_approve(selected)),
                          icon: Icon(
                            status == ArtifactReviewStatus.approved
                                ? Icons.check_circle_outline
                                : Icons.play_arrow_rounded,
                            size: 16,
                          ),
                          label: const Text(
                            'Approve & implement',
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildCommentsPanel(
    BuildContext context,
    String path,
    List<ArtifactComment> comments,
  ) {
    final colors = AppColors.of(context);
    final sectionValue = _headings.contains(_selectedSection)
        ? _selectedSection
        : '';
    final unresolvedCount = comments.where((c) => !c.resolved).length;

    return Container(
      key: const Key('artifact-comments-panel'),
      constraints: const BoxConstraints(maxHeight: 280),
      decoration: BoxDecoration(
        color: colors.card,
        borderRadius: AppRadii.radiusLg,
        border: Border.all(color: colors.hairline),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: AppSpacing.md,
              vertical: 8,
            ),
            child: Row(
              children: [
                Icon(
                  Icons.comment_outlined,
                  size: 14,
                  color: colors.mutedForeground,
                ),
                const SizedBox(width: 6),
                Text(
                  'Review comments',
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w600,
                    color: colors.foreground,
                  ),
                ),
                const SizedBox(width: 6),
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 6,
                    vertical: 1,
                  ),
                  decoration: BoxDecoration(
                    color: colors.secondary,
                    borderRadius: AppRadii.radiusFull,
                  ),
                  child: Text(
                    '$unresolvedCount/${comments.length}',
                    style: AppTypography.monoStyle(
                      10.5,
                      color: colors.mutedForeground,
                      height: 1.2,
                    ),
                  ),
                ),
                const Spacer(),
                if (unresolvedCount > 0)
                  OutlinedButton.icon(
                    key: const Key('artifact-send-comments-button'),
                    style: AppButtonStyles.compactOutlined(context),
                    onPressed: _busy ? null : () => unawaited(_sendComments(path)),
                    icon: const Icon(Icons.send_outlined, size: 12.5),
                    label: Text('Send ($unresolvedCount)'),
                  ),
                const SizedBox(width: 4),
                IconButton(
                  tooltip: 'Hide comments',
                  onPressed: () => setState(() {
                    _commentsExpanded = false;
                    _pendingQuote = '';
                  }),
                  icon: Icon(
                    Icons.close,
                    size: 14,
                    color: colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                ),
              ],
            ),
          ),
          Flexible(
            child: SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(
                AppSpacing.md,
                0,
                AppSpacing.md,
                AppSpacing.md,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_pendingQuote.isNotEmpty) ...[
                    Container(
                      padding: const EdgeInsets.fromLTRB(10, 6, 6, 6),
                      decoration: BoxDecoration(
                        color: colors.tintFill(colors.info),
                        borderRadius: AppRadii.radiusMd,
                        border: Border(
                          left: BorderSide(color: colors.info, width: 3),
                        ),
                      ),
                      child: Row(
                        children: [
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  _selectedSection.isNotEmpty
                                      ? 'Commenting on selection · $_selectedSection'
                                      : 'Commenting on selection',
                                  style: TextStyle(
                                    fontSize: 11,
                                    fontWeight: FontWeight.w600,
                                    color: colors.infoText,
                                  ),
                                ),
                                const SizedBox(height: 2),
                                Text(
                                  _pendingQuote.replaceAll(
                                    RegExp(r'\s+'),
                                    ' ',
                                  ),
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 12,
                                    fontStyle: FontStyle.italic,
                                    color: colors.foreground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                          IconButton(
                            tooltip: 'Switch to whole document comment',
                            onPressed: () =>
                                setState(() => _pendingQuote = ''),
                            icon: Icon(
                              Icons.close,
                              size: 13.5,
                              color: colors.mutedForeground,
                            ),
                            constraints: const BoxConstraints.tightFor(
                              width: 24,
                              height: 24,
                            ),
                            padding: EdgeInsets.zero,
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: AppSpacing.sm),
                  ] else if (_headings.isNotEmpty) ...[
                    Select<String>(
                      dropdownKey: const Key(
                        'artifact-comment-section-dropdown',
                      ),
                      dense: true,
                      value: sectionValue,
                      options: [
                        const SelectOption<String>(
                          value: '',
                          label: 'Whole document',
                        ),
                        for (final heading in _headings)
                          SelectOption<String>(
                            value: heading,
                            label: heading,
                          ),
                      ],
                      onChanged: (next) {
                        if (next != null) {
                          setState(() => _selectedSection = next);
                        }
                      },
                    ),
                    const SizedBox(height: AppSpacing.sm),
                  ],
                  CallbackShortcuts(
                    bindings: <ShortcutActivator, VoidCallback>{
                      const SingleActivator(
                        LogicalKeyboardKey.enter,
                        meta: true,
                      ): _addComment,
                      const SingleActivator(
                        LogicalKeyboardKey.enter,
                        control: true,
                      ): _addComment,
                    },
                    child: TextField(
                      key: const Key('artifact-comment-input'),
                      controller: _commentCtrl,
                      focusNode: _commentFocusNode,
                      minLines: 2,
                      maxLines: 4,
                      style: TextStyle(fontSize: 13, color: colors.foreground),
                      decoration: InputDecoration(
                        hintText: _pendingQuote.isNotEmpty
                            ? 'Comment on selected text… (⌘/Ctrl+Enter)'
                            : 'Add a comment on this artifact… (⌘/Ctrl+Enter)',
                        filled: true,
                        fillColor: colors.surfaceInput,
                        contentPadding: const EdgeInsets.symmetric(
                          horizontal: 12,
                          vertical: 10,
                        ),
                        border: OutlineInputBorder(
                          borderRadius: AppRadii.radiusMd,
                          borderSide: BorderSide(color: colors.border),
                        ),
                        enabledBorder: OutlineInputBorder(
                          borderRadius: AppRadii.radiusMd,
                          borderSide: BorderSide(color: colors.border),
                        ),
                        focusedBorder: OutlineInputBorder(
                          borderRadius: AppRadii.radiusMd,
                          borderSide: BorderSide(
                            color: colors.focusRing,
                            width: 1.25,
                          ),
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(height: 8),
                  Align(
                    alignment: Alignment.centerRight,
                    child: FilledButton.icon(
                      key: const Key('artifact-add-comment-button'),
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: _addComment,
                      icon: const Icon(Icons.add_comment_outlined, size: 13.5),
                      label: const Text('Add comment'),
                    ),
                  ),
                  if (comments.isNotEmpty) ...[
                    const SizedBox(height: AppSpacing.md),
                    for (var i = 0; i < comments.length; i++) ...[
                      if (i > 0) const SizedBox(height: 8),
                      _buildCommentCard(context, path, comments[i]),
                    ],
                  ],
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildCommentCard(
    BuildContext context,
    String path,
    ArtifactComment comment,
  ) {
    final colors = AppColors.of(context);
    final isEditing = _editingCommentId == comment.id;
    final scopeLabel = comment.section.isNotEmpty
        ? comment.section
        : 'Whole document';

    return Opacity(
      opacity: comment.resolved ? 0.62 : 1.0,
      child: Container(
        key: Key('artifact-comment-${comment.id}'),
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(
          color: colors.surfaceElevated,
          borderRadius: AppRadii.radiusMd,
          border: Border.all(color: colors.border),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Flexible(
                  child: Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 7,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: comment.section.isNotEmpty
                          ? colors.tintFill(colors.info)
                          : colors.secondary,
                      borderRadius: AppRadii.radiusSm,
                    ),
                    child: Text(
                      scopeLabel,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                        color: comment.section.isNotEmpty
                            ? colors.infoText
                            : colors.mutedForeground,
                      ),
                    ),
                  ),
                ),
                const SizedBox(width: 6),
                Text(
                  _formatTimestamp(comment.createdAtMs),
                  style: AppTypography.monoStyle(
                    10.5,
                    color: colors.mutedForeground,
                  ),
                ),
                const Spacer(),
                IconButton(
                  key: Key('resolve-artifact-comment-${comment.id}'),
                  tooltip: comment.resolved ? 'Reopen comment' : 'Resolve comment',
                  onPressed: () => widget.controller
                      .toggleArtifactCommentResolved(path, comment.id),
                  icon: Icon(
                    comment.resolved
                        ? Icons.replay_outlined
                        : Icons.check_circle_outline,
                    size: 14,
                    color: comment.resolved
                        ? colors.successText
                        : colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                ),
                IconButton(
                  tooltip: 'Edit comment',
                  onPressed: () => _beginEditComment(comment),
                  icon: Icon(
                    Icons.edit_outlined,
                    size: 13.5,
                    color: colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                ),
                IconButton(
                  tooltip: 'Delete comment',
                  onPressed: () =>
                      unawaited(_confirmDeleteComment(context, path, comment)),
                  icon: Icon(
                    Icons.delete_outline,
                    size: 13.5,
                    color: colors.mutedForeground,
                  ),
                  constraints: const BoxConstraints.tightFor(
                    width: 24,
                    height: 24,
                  ),
                  padding: EdgeInsets.zero,
                ),
              ],
            ),
            if (comment.quote.isNotEmpty) ...[
              const SizedBox(height: 6),
              Container(
                padding: const EdgeInsets.fromLTRB(8, 4, 8, 4),
                decoration: BoxDecoration(
                  color: colors.surfaceInput,
                  borderRadius: AppRadii.radiusSm,
                  border: Border(
                    left: BorderSide(color: colors.info, width: 2.5),
                  ),
                ),
                child: Text(
                  comment.quote.replaceAll(RegExp(r'\s+'), ' '),
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11.5,
                    fontStyle: FontStyle.italic,
                    color: colors.secondaryForeground,
                  ),
                ),
              ),
            ],
            const SizedBox(height: 6),
            if (isEditing) ...[
              TextField(
                controller: _editCtrl,
                minLines: 2,
                maxLines: 5,
                autofocus: true,
                style: TextStyle(fontSize: 13, color: colors.foreground),
                decoration: InputDecoration(
                  filled: true,
                  fillColor: colors.surfaceInput,
                  contentPadding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 8,
                  ),
                  border: OutlineInputBorder(
                    borderRadius: AppRadii.radiusMd,
                    borderSide: BorderSide(color: colors.border),
                  ),
                ),
              ),
              const SizedBox(height: 6),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  TextButton(
                    style: AppButtonStyles.compactText(context),
                    onPressed: () => setState(() => _editingCommentId = null),
                    child: const Text('Cancel'),
                  ),
                  const SizedBox(width: 6),
                  FilledButton(
                    style: AppButtonStyles.compactFilled(context),
                    onPressed: () => _saveEditedComment(path, comment.id),
                    child: const Text('Save'),
                  ),
                ],
              ),
            ] else
              SelectableText(
                comment.text,
                style: TextStyle(
                  fontSize: 13,
                  height: 1.45,
                  decoration:
                      comment.resolved ? TextDecoration.lineThrough : null,
                  color: colors.foreground,
                ),
              ),
          ],
        ),
      ),
    );
  }
}

class _ContextTab extends StatefulWidget {
  const _ContextTab({required this.controller});

  final AgentController controller;

  @override
  State<_ContextTab> createState() => _ContextTabState();
}

class _ContextTabState extends State<_ContextTab> {
  bool _showRaw = false;

  static const Map<String, String> _knownLabels = {
    'inputTokens': 'Input',
    'input_tokens': 'Input',
    'outputTokens': 'Output',
    'output_tokens': 'Output',
    'totalTokens': 'Total',
    'total_tokens': 'Total',
    'cacheReadTokens': 'Cache read',
    'cache_read_input_tokens': 'Cache read',
    'cache_read_tokens': 'Cache read',
    'cacheWriteTokens': 'Cache write',
    'cache_write_input_tokens': 'Cache write',
    'cache_write_tokens': 'Cache write',
    'systemTokens': 'System prompt',
    'system_prompt_tokens': 'System prompt',
    'system_tokens': 'System prompt',
    'historyTokens': 'Conversation',
    'conversation_tokens': 'Conversation',
    'history_tokens': 'Conversation',
    'toolTokens': 'Tool results',
    'tool_output_tokens': 'Tool results',
    'tool_tokens': 'Tool results',
    'contextWindowTokens': 'Window limit',
    'context_window_tokens': 'Window limit',
    'estimatedTotalTokens': 'Estimated total',
    'estimated_total_tokens': 'Estimated total',
    'estCostUsd': 'Estimated cost',
    'est_cost_usd': 'Estimated cost',
  };

  String _formatTokens(num? raw) {
    if (raw == null) return '0';
    final n = raw.toDouble();
    if (n >= 1000000) return '${(n / 1000000).toStringAsFixed(1)}M';
    if (n >= 1000) return '${(n / 1000).toStringAsFixed(1)}k';
    return raw.round().toString();
  }

  String _formatValue(String key, Object? value) {
    if (key.toLowerCase().contains('cost') && value is num) {
      return '\$${value.toStringAsFixed(4)}';
    }
    if (value is num) return _formatTokens(value);
    return '$value';
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final usage = widget.controller.activeSession?.usage ?? const {};
    final metrics =
        widget.controller.activeSession?.metrics ?? const AgentTurnMetrics();
    final ctx = widget.controller.contextBreakdown ?? const {};
    final ctxWindow =
        (ctx['contextWindowTokens'] as num?)?.toInt() ??
        (ctx['context_window_tokens'] as num?)?.toInt();
    final ctxEst =
        (ctx['estimatedTotalTokens'] as num?)?.toInt() ??
        (ctx['estimated_total_tokens'] as num?)?.toInt();
    final pct = (ctxWindow != null && ctxWindow > 0 && ctxEst != null)
        ? (ctxEst / ctxWindow).clamp(0.0, 1.0)
        : null;
    final barColor = pct == null
        ? colors.activeAccent
        : pct >= 0.9
        ? colors.destructive
        : pct >= 0.7
        ? colors.warning
        : colors.activeAccent;

    final friendlyRows = <({String label, String value})>[];
    final seenLabels = <String>{};
    final rawRows = <({String key, String value})>[];

    void ingest(Map<String, dynamic> map) {
      for (final entry in map.entries) {
        final label = _knownLabels[entry.key];
        final formatted = _formatValue(entry.key, entry.value);
        if (label != null && seenLabels.add(label)) {
          friendlyRows.add((label: label, value: formatted));
        } else if (label == null) {
          rawRows.add((key: entry.key, value: '${entry.value}'));
        }
      }
    }

    ingest(usage);
    ingest(ctx);

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        AppCard(
          title: pct != null
              ? 'Context window · ${(pct * 100).round()}% used'
              : 'Context window',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (pct != null) ...[
                ClipRRect(
                  borderRadius: AppRadii.radiusFull,
                  child: SizedBox(
                    height: 6,
                    child: LinearProgressIndicator(
                      value: pct,
                      backgroundColor: colors.muted,
                      valueColor: AlwaysStoppedAnimation<Color>(barColor),
                    ),
                  ),
                ),
                const SizedBox(height: 8),
                Text(
                  '${_formatTokens(ctxEst)} of ${_formatTokens(ctxWindow)} tokens',
                  style: TextStyle(
                    fontSize: 12.5,
                    color: colors.mutedForeground,
                    fontFeatures: AppTypography.tabularFeatures,
                  ),
                ),
              ] else
                Text(
                  'Send a message to inspect token usage for this session.',
                  style: TextStyle(
                    fontSize: 12.5,
                    color: colors.mutedForeground,
                  ),
                ),
            ],
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        StatStrip(
          items: [
            StatItem(
              label: 'Total tokens',
              value: _formatTokens(metrics.sessionTotalTokens),
            ),
            StatItem(label: 'Turns', value: '${metrics.turnCount}'),
            StatItem(label: 'Tool calls', value: '${metrics.toolCalls}'),
          ],
        ),
        if (friendlyRows.isNotEmpty) ...[
          const SizedBox(height: AppSpacing.md),
          AppCard(
            title: 'Breakdown',
            padding: const EdgeInsets.symmetric(
              horizontal: AppSpacing.md,
              vertical: 6,
            ),
            child: Column(
              children: [
                for (var i = 0; i < friendlyRows.length; i++)
                  KeyValueRow(
                    label: friendlyRows[i].label,
                    value: friendlyRows[i].value,
                    monospace: true,
                    labelWidth: 132,
                    showDivider: i < friendlyRows.length - 1,
                  ),
              ],
            ),
          ),
        ],
        if (rawRows.isNotEmpty) ...[
          const SizedBox(height: AppSpacing.md),
          TapSurface(
            borderRadius: AppRadii.radiusSm,
            onTap: () => setState(() => _showRaw = !_showRaw),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 6),
              child: Row(
                children: [
                  ChevronIcon.disclosure(
                    expanded: _showRaw,
                    size: 15,
                    color: colors.mutedForeground,
                  ),
                  const SizedBox(width: 4),
                  Text(
                    'Raw diagnostics (${rawRows.length})',
                    style: TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w500,
                      color: colors.mutedForeground,
                    ),
                  ),
                ],
              ),
            ),
          ),
          if (_showRaw) ...[
            const SizedBox(height: AppSpacing.xs),
            AppCard(
              padding: const EdgeInsets.symmetric(
                horizontal: AppSpacing.md,
                vertical: 6,
              ),
              child: Column(
                children: [
                  for (var i = 0; i < rawRows.length; i++)
                    KeyValueRow(
                      label: rawRows[i].key,
                      value: rawRows[i].value,
                      monospace: true,
                      labelWidth: 140,
                      showDivider: i < rawRows.length - 1,
                    ),
                ],
              ),
            ),
          ],
        ],
      ],
    );
  }
}

class _MemoryTab extends StatefulWidget {
  const _MemoryTab({required this.controller});

  final AgentController controller;

  @override
  State<_MemoryTab> createState() => _MemoryTabState();
}

class _MemoryTabState extends State<_MemoryTab> {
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

class _McpTab extends StatelessWidget {
  const _McpTab({required this.controller});

  final AgentController controller;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final servers = controller.hostInfo?.mcpServers ?? const [];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(
            AppSpacing.md,
            AppSpacing.sm,
            AppSpacing.md,
            AppSpacing.xs,
          ),
          child: Row(
            children: [
              Text(
                'MCP Servers (${servers.length})',
                style: Theme.of(context).textTheme.titleSmall,
              ),
              const Spacer(),
              OutlinedButton.icon(
                key: const Key('agent-drawer-manage-mcp-button'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: () {
                  showDialog<void>(
                    context: context,
                    builder: (_) => McpServersDialog(controller: controller),
                  );
                },
                icon: const Icon(Icons.open_in_new, size: 13),
                label: const Text('Manage'),
              ),
            ],
          ),
        ),
        if (servers.isNotEmpty) const AppDivider(),
        Expanded(
          child: servers.isEmpty
              ? const SidebarEmptyState(
                  icon: Icons.extension_outlined,
                  title: 'No MCP servers configured',
                  description: 'Connect external tools from Manage.',
                )
              : ListView.separated(
                  padding: const EdgeInsets.all(AppSpacing.md),
                  itemCount: servers.length,
                  separatorBuilder: (_, _) => const AppDivider(),
                  itemBuilder: (context, index) {
                    final server = servers[index];
                    final statusLower = server.status.toLowerCase();
                    final isConnected = statusLower == 'connected';
                    final isWarn =
                        statusLower.contains('auth') ||
                        statusLower.contains('expired') ||
                        statusLower.contains('trust');
                    final dotColor = isConnected
                        ? colors.success
                        : isWarn
                        ? colors.warning
                        : server.enabled
                        ? colors.success
                        : colors.mutedForeground;
                    final tone = isConnected
                        ? AppTone.success
                        : isWarn
                        ? AppTone.warning
                        : server.enabled
                        ? AppTone.success
                        : AppTone.neutral;
                    return Padding(
                      padding: const EdgeInsets.symmetric(vertical: 8),
                      child: Row(
                        children: [
                          Container(
                            width: 7,
                            height: 7,
                            decoration: BoxDecoration(
                              color: dotColor,
                              shape: BoxShape.circle,
                            ),
                          ),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  server.name,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontSize: 13,
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                                Text(
                                  '${server.kind} · ${server.tools.length} ${server.tools.length == 1 ? "tool" : "tools"}',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: Theme.of(context).textTheme.bodySmall,
                                ),
                              ],
                            ),
                          ),
                          const SizedBox(width: 8),
                          StatusBadge(
                            label: server.status.isNotEmpty
                                ? server.status
                                : (server.enabled ? 'enabled' : 'disabled'),
                            tone: tone,
                          ),
                        ],
                      ),
                    );
                  },
                ),
        ),
      ],
    );
  }
}

class _RunsTab extends StatefulWidget {
  const _RunsTab({required this.controller});

  final AgentController controller;

  @override
  State<_RunsTab> createState() => _RunsTabState();
}

class _RunsTabState extends State<_RunsTab> {
  final Set<String> _expandedSubagents = <String>{};

  String _humanApprovalMode(String? mode) {
    return switch (mode) {
      'auto' => 'Auto-approve',
      'plan' => 'Plan first',
      _ => 'Ask before tools',
    };
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final summary = widget.controller.activeSession?.summary;
    final host = widget.controller.hostInfo;
    final entries =
        widget.controller.activeSession?.entries ??
        const <AgentTranscriptEntry>[];
    final subagents = entries
        .where((e) => e.type == 'subagent')
        .toList(growable: false);
    final statusLower = (summary?.status ?? 'idle').toLowerCase();
    final statusTone = statusLower == 'running'
        ? AppTone.info
        : statusLower == 'error' || statusLower == 'failed'
        ? AppTone.destructive
        : AppTone.neutral;
    final statusLabel = statusLower == 'running'
        ? 'Running'
        : statusLower == 'error' || statusLower == 'failed'
        ? 'Error'
        : 'Idle';

    return ListView(
      padding: const EdgeInsets.all(AppSpacing.md),
      children: [
        AppCard(
          title: 'Current session',
          trailing: StatusBadge(
            label: statusLabel,
            tone: statusTone,
            pulse: statusLower == 'running',
          ),
          padding: const EdgeInsets.symmetric(
            horizontal: AppSpacing.md,
            vertical: 6,
          ),
          child: Column(
            children: [
              KeyValueRow(
                label: 'Model',
                value: summary?.model ?? 'Workspace default',
                labelWidth: 112,
                showDivider: true,
              ),
              KeyValueRow(
                label: 'Approval mode',
                value: _humanApprovalMode(summary?.approvalMode),
                labelWidth: 112,
                showDivider: summary?.activeTool?.isNotEmpty == true,
              ),
              if (summary?.activeTool?.isNotEmpty == true)
                KeyValueRow(
                  label: 'Active tool',
                  value: humanizeToolName(summary!.activeTool!),
                  labelWidth: 112,
                ),
            ],
          ),
        ),
        const SizedBox(height: AppSpacing.md),
        AppCard(
          title: 'Subagents (${subagents.length})',
          child: subagents.isEmpty
              ? Text(
                  'No subagents used in this session.',
                  style: Theme.of(context).textTheme.bodySmall,
                )
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (var i = 0; i < subagents.length; i++) ...[
                      if (i > 0) const AppDivider(),
                      Builder(
                        builder: (context) {
                          final sub = subagents[i];
                          final id = sub.id.isNotEmpty ? sub.id : 'sub-$i';
                          final expanded = _expandedSubagents.contains(id);
                          final detail = (sub.report?.trim().isNotEmpty == true)
                              ? sub.report!.trim()
                              : (sub.output?.trim() ?? '');
                          final subStatus = (sub.status ?? '').toLowerCase();
                          final dotColor =
                              subStatus == 'running' ||
                                  subStatus == 'in_progress'
                              ? colors.info
                              : subStatus == 'failed' || subStatus == 'error'
                              ? colors.destructive
                              : colors.success;
                          final label = sub.agent?.trim().isNotEmpty == true
                              ? sub.agent!.trim()
                              : (sub.name?.trim().isNotEmpty == true
                                    ? sub.name!.trim()
                                    : 'Subagent');
                          return Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              TapSurface(
                                borderRadius: AppRadii.radiusSm,
                                onTap: detail.isNotEmpty
                                    ? () => setState(() {
                                        if (expanded) {
                                          _expandedSubagents.remove(id);
                                        } else {
                                          _expandedSubagents.add(id);
                                        }
                                      })
                                    : null,
                                child: Padding(
                                  padding: const EdgeInsets.symmetric(
                                    vertical: 6,
                                    horizontal: 2,
                                  ),
                                  child: Row(
                                    children: [
                                      Container(
                                        width: 6,
                                        height: 6,
                                        decoration: BoxDecoration(
                                          color: dotColor,
                                          shape: BoxShape.circle,
                                        ),
                                      ),
                                      const SizedBox(width: 8),
                                      Expanded(
                                        child: Text(
                                          label,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 12.5,
                                            fontWeight: FontWeight.w500,
                                            color: colors.foreground,
                                          ),
                                        ),
                                      ),
                                      if (sub.stepsUsed != null)
                                        Text(
                                          '${sub.stepsUsed} steps',
                                          style: TextStyle(
                                            fontSize: 11.5,
                                            color: colors.mutedForeground,
                                          ),
                                        ),
                                      if (detail.isNotEmpty) ...[
                                        const SizedBox(width: 4),
                                        ChevronIcon.disclosure(
                                          expanded: expanded,
                                          size: 14,
                                          color: colors.mutedForeground,
                                        ),
                                      ],
                                    ],
                                  ),
                                ),
                              ),
                              if (expanded && detail.isNotEmpty)
                                Padding(
                                  padding: const EdgeInsets.fromLTRB(
                                    14,
                                    0,
                                    4,
                                    8,
                                  ),
                                  child: Text(
                                    detail,
                                    maxLines: 8,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 12,
                                      height: 1.45,
                                      color: colors.mutedForeground,
                                    ),
                                  ),
                                ),
                            ],
                          );
                        },
                      ),
                    ],
                  ],
                ),
        ),
        if (host != null &&
            (host.agents.isNotEmpty ||
                host.skills.isNotEmpty ||
                host.mcpServers.isNotEmpty)) ...[
          const SizedBox(height: AppSpacing.md),
          AppCard(
            title: 'Capabilities',
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (host.agents.isNotEmpty) ...[
                  Text(
                    'Agents',
                    style: AppTypography.sectionLabelStyle(
                      colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      for (final a in host.agents)
                        StatusBadge(label: a.id, tone: AppTone.neutral),
                    ],
                  ),
                ],
                if (host.skills.isNotEmpty) ...[
                  if (host.agents.isNotEmpty)
                    const SizedBox(height: AppSpacing.sm),
                  Text(
                    'Skills',
                    style: AppTypography.sectionLabelStyle(
                      colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      for (final s in host.skills)
                        StatusBadge(label: s.id, tone: AppTone.primary),
                    ],
                  ),
                ],
                if (host.mcpServers.isNotEmpty) ...[
                  if (host.agents.isNotEmpty || host.skills.isNotEmpty)
                    const SizedBox(height: AppSpacing.sm),
                  Text(
                    'MCP Servers',
                    style: AppTypography.sectionLabelStyle(
                      colors.mutedForeground,
                    ),
                  ),
                  const SizedBox(height: 6),
                  Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      for (final m in host.mcpServers)
                        StatusBadge(label: m.name, tone: AppTone.neutral),
                    ],
                  ),
                ],
              ],
            ),
          ),
        ],
        if (summary?.id.isNotEmpty == true) ...[
          const SizedBox(height: AppSpacing.md),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 4),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    'Session ${summary!.id}',
                    overflow: TextOverflow.ellipsis,
                    style: AppTypography.monoStyle(
                      11,
                      color: colors.mutedForeground.withValues(alpha: 0.72),
                    ),
                  ),
                ),
                CopyButton(
                  text: summary.id,
                  tooltip: 'Copy session ID',
                  iconSize: 12.5,
                ),
              ],
            ),
          ),
        ],
      ],
    );
  }
}
