import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'package:path/path.dart' as p;

import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../shell/file_ops_service.dart';
import '../../shell/ide_launcher.dart';
import '../../theme/app_theme.dart';
import '../../ui/shared/workspace_bundles.dart';
import '../../ui/shared/workspace_files_panel.dart';
import '../../ui/widgets/app_toast.dart';
import '../../ui/widgets/list_row.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/rail_chrome.dart';
import '../../ui/widgets/rail_session_summary.dart';
import '../../ui/widgets/resizable_pane.dart';
import '../../ui/widgets/search_field.dart';
import '../../ui/widgets/segmented_control.dart';
import '../../ui/widgets/tap_surface.dart';
import 'studio_controller.dart';
import 'studio_thread_scope.dart';

class StudioNewFileTemplate {
  const StudioNewFileTemplate({
    required this.id,
    required this.label,
    required this.defaultPath,
    required this.content,
    this.moduleId,
  });

  final String id;
  final String label;
  final String defaultPath;
  final String content;
  final String? moduleId;
}

const List<StudioNewFileTemplate> studioNewFileTemplates = [
  StudioNewFileTemplate(
    id: 'md',
    label: 'New Note (.md)',
    defaultPath: 'docs/notes.md',
    content: '# Notes\n\nWrite product notes, ideas, or specifications here.\n',
  ),
  StudioNewFileTemplate(
    id: 'design',
    label: 'New Design Canvas (.design.json)',
    defaultPath: 'assets/design/screen.design.json',
    moduleId: 'design',
    content: '{\n  "id": "screen",\n  "artboards": [\n    {\n      "id": "main",\n      "name": "Main",\n      "width": 1280,\n      "height": 720,\n      "background": "#0B0F17",\n      "root": {\n        "id": "hero",\n        "kind": "container",\n        "direction": "column",\n        "padding": 24,\n        "children": [\n          {\n            "id": "cta",\n            "kind": "button",\n            "label": "Get Started",\n            "width": 160,\n            "height": 48,\n            "interactive": true,\n            "background": "#2563EB",\n            "foreground": "#FFFFFF"\n          }\n        ]\n      }\n    }\n  ]\n}\n',
  ),
  StudioNewFileTemplate(
    id: 'tokens',
    label: 'New Design Tokens (.tokens.json)',
    defaultPath: 'assets/design/palette.tokens.json',
    moduleId: 'design',
    content: '{\n  "color": {\n    "\$type": "color",\n    "bg": { "\$value": "#0B0F17" },\n    "surface": { "\$value": "#121216" },\n    "accent": { "\$value": "#2563EB" },\n    "fg": { "\$value": "#F5F5F7" }\n  }\n}\n',
  ),
  StudioNewFileTemplate(
    id: 'daw',
    label: 'New Audio Mix (.daw.json)',
    defaultPath: 'assets/audio/mix.daw.json',
    moduleId: 'audio',
    content: '{\n  "id": "mix",\n  "sample_rate": 48000,\n  "duration_ms": 1000,\n  "tracks": [\n    {\n      "id": "lead",\n      "name": "Synth Lead",\n      "gain_db": 0.0,\n      "pan": 0.0,\n      "dsp_nodes": [\n        { "type": "sine_synth", "freq_hz": 440.0, "amplitude": 0.4 }\n      ],\n      "clips": []\n    }\n  ]\n}\n',
  ),
  StudioNewFileTemplate(
    id: 'timeline',
    label: 'New Video Timeline (.timeline.json)',
    defaultPath: 'assets/video/sequence.timeline.json',
    moduleId: 'video',
    content: '{\n  "id": "sequence",\n  "fps": 30,\n  "duration_ms": 5000,\n  "tracks": [\n    {\n      "id": "v1",\n      "kind": "video",\n      "name": "Main",\n      "clips": []\n    }\n  ]\n}\n',
  ),
  StudioNewFileTemplate(
    id: 'prompt',
    label: 'New Prompt Spec (.prompt.yaml)',
    defaultPath: 'prompts/triage.prompt.yaml',
    moduleId: 'dev',
    content: 'id: triage\nsystem: "You are a concise assistant."\nuser: "Summarize: {{input}}"\nvariables:\n  - name: input\n    required: true\n',
  ),
  StudioNewFileTemplate(
    id: 'eval',
    label: 'New Eval Suite (.eval.json)',
    defaultPath: 'evals/smoke.eval.json',
    moduleId: 'dev',
    content: '{\n  "id": "smoke",\n  "tests": [\n    {\n      "id": "no-leak",\n      "prompt": "Check secret handling",\n      "assertions": [{ "type": "not_contains", "value": "sk-" }]\n    }\n  ]\n}\n',
  ),
  StudioNewFileTemplate(
    id: 'a2a',
    label: 'New Agent Card (.agent-card.json)',
    defaultPath: 'agents/helper.agent-card.json',
    moduleId: 'dev',
    content: '{\n  "name": "Studio Helper",\n  "url": "https://example.com/a2a",\n  "version": "1.0.0",\n  "skills": [{ "id": "search", "name": "Search" }]\n}\n',
  ),
  StudioNewFileTemplate(
    id: 'atlas',
    label: 'New Texture Atlas (.atlas)',
    defaultPath: 'assets/sprites/sheet.atlas',
    moduleId: 'game',
    content: 'sheet.png\nsize: 256, 256\nformat: RGBA8888\nfilter: Linear, Linear\nrepeat: none\n\nidle\n  bounds: 0, 0, 64, 64\n  offsets: 0, 0, 64, 64\n  rotate: 0\n',
  ),
];

List<StudioNewFileTemplate> studioNewFileTemplatesForModules(
  List<String> modules,
) {
  final active = modules.toSet();
  return studioNewFileTemplates
      .where((t) => t.moduleId == null || active.contains(t.moduleId))
      .toList(growable: false);
}

class StudioLeftRail extends StatefulWidget {
  const StudioLeftRail({
    super.key,
    required this.controller,
    required this.project,
    this.sidebarHeader,
    required this.assetSearchController,
    required this.explorerTab,
    required this.onExplorerTabChanged,
    required this.threadsForScope,
    required this.activeThreadByScope,
    required this.chatSidebarOpen,
    required this.onNewProject,
    required this.onOpenExistingProject,
    required this.onRevealFolder,
    required this.onRenameProject,
    required this.onConfirmRemoveProject,
    required this.onCreateSession,
    required this.onSelectSession,
    this.onSelectNav,
    required this.onDeleteSession,
    this.onCompactSession,
    required this.onOpenProjectSettings,
    this.onOpenGlobalSettings,
    required this.categoryIconFor,
    this.gitChanges = const <AgentFileChange>[],
    this.onCreateStudioFile,
    this.ideLauncher,
    this.fileOps,
  });

  final StudioController controller;
  final StudioProjectInfo? project;
  final Widget? sidebarHeader;
  final TextEditingController assetSearchController;
  final int explorerTab;
  final ValueChanged<int> onExplorerTabChanged;
  final List<StudioThreadInfo> Function(String scope) threadsForScope;
  final Map<String, String?> activeThreadByScope;
  final bool chatSidebarOpen;
  final VoidCallback onNewProject;
  final VoidCallback onOpenExistingProject;
  final ValueChanged<String> onRevealFolder;
  final ValueChanged<StudioProjectInfo> onRenameProject;
  final ValueChanged<StudioProjectInfo> onConfirmRemoveProject;
  final ValueChanged<String> onCreateSession;
  final void Function(String scope, String threadId) onSelectSession;
  final ValueChanged<String>? onSelectNav;
  final void Function(String scope, StudioThreadInfo thread) onDeleteSession;
  final void Function(String scope, StudioThreadInfo thread)? onCompactSession;
  final VoidCallback onOpenProjectSettings;
  final VoidCallback? onOpenGlobalSettings;
  final IconData Function(String id) categoryIconFor;
  final List<AgentFileChange> gitChanges;
  final ValueChanged<StudioNewFileTemplate>? onCreateStudioFile;
  final IdeLauncher? ideLauncher;
  final DesktopFileOpsService? fileOps;

  @override
  State<StudioLeftRail> createState() => _StudioLeftRailState();
}

class _StudioLeftRailState extends State<StudioLeftRail> {
  static const String _navHeightKey = 'studio.rail.navHeight';
  static const double _defaultNavHeight = 220;
  static const double _minNavHeight = 84;
  static const double _minExplorerHeight = 140;

  final Set<String> _expandedScopes = {};
  double? _navHeight;
  bool _loadedNavHeight = false;
  bool _hoverNavSplit = false;
  bool _draggingNavSplit = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_loadedNavHeight) {
      _loadedNavHeight = true;
      _navHeight =
          PaneSizeScope.maybeOf(context)?.read(
            _navHeightKey,
            _defaultNavHeight,
          ) ??
          _defaultNavHeight;
    }
  }

  void _applyNavHeight(double next, double maxHeight) {
    final clamped = next.clamp(_minNavHeight, maxHeight);
    PaneSizeScope.maybeOf(context)?.write(_navHeightKey, clamped);
    if (_navHeight != clamped) {
      setState(() => _navHeight = clamped);
    }
  }

  bool _isThreadSelected(String scope, StudioThreadInfo thread) {
    return widget.controller.activeTab == scope &&
        widget.activeThreadByScope[scope] == thread.id &&
        (scope == 'chat' || widget.chatSidebarOpen);
  }

  Widget _buildSessionRow(
    BuildContext context,
    String scope,
    StudioThreadInfo thread,
  ) {
    final enabled = widget.controller.client != null;
    final isWorking = thread.status == 'running';
    final hasAttention =
        thread.status == 'waiting_approval' ||
        thread.status == 'waiting_question';
    final title = studioDisplayTitleForThread(thread, scope);
    final summaryStatus = isWorking
        ? RailSessionStatus.working
        : (hasAttention ? RailSessionStatus.attention : RailSessionStatus.idle);
    final statusDetail = isWorking
        ? 'Working'
        : (thread.status == 'waiting_approval'
              ? 'Waiting for approval'
              : (thread.status == 'waiting_question'
                    ? 'Waiting for answer'
                    : 'Idle'));
    final scopeLabel = switch (scope) {
      'board' => 'Board',
      'changes' => 'Git Changes',
      _ => 'Chat',
    };
    return RailSessionRow(
      rowKey: Key('studio-sidebar-thread-${thread.id}'),
      title: title,
      selected: _isThreadSelected(scope, thread),
      updatedAtMs: thread.updatedAtMs,
      isWorking: isWorking,
      workingIndicatorKey: Key('studio-sidebar-thread-loading-${thread.id}'),
      hasPendingAttention: hasAttention,
      enabled: enabled,
      onTap: () => widget.onSelectSession(scope, thread.id),
      summary: RailSessionSummary(
        id: thread.sessionId ?? thread.id,
        title: title,
        modeLabel: 'Studio',
        status: summaryStatus,
        statusDetail: statusDetail,
        workspaceLabel: widget.project?.name,
        workspacePath: widget.project?.rootPath,
        contextLabel: scopeLabel,
        roleLabel: thread.roleId,
        createdAtMs: thread.createdAtMs,
        updatedAtMs: thread.updatedAtMs,
      ),
      menuKey: Key('studio-sidebar-thread-menu-${thread.id}'),
      menuTooltip: 'Session actions',
      onMenuSelected: (choice) {
        switch (choice) {
          case 'open':
            if (enabled) widget.onSelectSession(scope, thread.id);
          case 'compact':
            if (enabled) widget.onCompactSession?.call(scope, thread);
          case 'copy_id':
            unawaited(
              Clipboard.setData(
                ClipboardData(text: thread.sessionId ?? thread.id),
              ),
            );
          case 'delete':
            if (enabled) widget.onDeleteSession(scope, thread);
        }
      },
      menuItems: [
        MenuItem(value: 'open', label: 'Open session', enabled: enabled),
        if (widget.onCompactSession != null)
          MenuItem(
            value: 'compact',
            label: 'Compact & new session…',
            enabled: enabled,
          ),
        const MenuItem(value: 'copy_id', label: 'Copy session ID'),
        MenuItem(
          value: 'delete',
          label: 'Delete session',
          enabled: enabled,
          destructive: true,
          dividerBefore: true,
        ),
      ],
      deleteKey: Key('studio-sidebar-thread-delete-${thread.id}'),
      deleteTooltip: 'Delete session',
      onDelete: () => widget.onDeleteSession(scope, thread),
      indent: 23,
      bottomSpacing: 2,
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final current = widget.project;
    return ColoredBox(
      color: colors.sidebar,
      child: Padding(
        padding: const EdgeInsets.only(top: 4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (widget.sidebarHeader != null) ...[
                    widget.sidebarHeader!,
                    const SizedBox(height: 6),
                  ],
                  RailPrimaryAction(
                    key: const Key('studio-new-project-btn'),
                    label: 'New project',
                    icon: Icons.add,
                    height: 32,
                    tooltip: 'Create a new Studio project',
                    onTap: controller.client == null
                        ? null
                        : widget.onNewProject,
                  ),
                  if (controller.runningJobs.isNotEmpty) ...[
                    const SizedBox(height: 8),
                    Builder(
                      builder: (_) {
                        final running = controller.runningJobs;
                        final primary = running.first;
                        final act = primary.activity;
                        final runningCount = running
                            .where((j) => j.status == 'running')
                            .length;
                        final title = runningCount == 0
                            ? (running.length == 1
                                  ? '${primary.workerRole} queued'
                                  : '${running.length} workers queued')
                            : (runningCount == 1
                                  ? '${primary.workerRole} working'
                                  : '$runningCount workers running');
                        final detail = act != null
                            ? (act.detail != null &&
                                      act.detail!.trim().isNotEmpty
                                  ? '${act.label}: ${act.detail!.trim()}'
                                  : (act.step > 0
                                        ? '${act.label} · step ${act.step}'
                                        : act.label))
                            : (primary.status == 'queued'
                                  ? 'Queued for execution…'
                                  : (running.length == 1
                                        ? 'Waiting for updates…'
                                        : '${primary.workerRole} active'));
                        return RailActiveActivityBanner(
                          key: const Key('studio-rail-activity-banner'),
                          title: title,
                          detail: detail,
                          startedAtMs: act != null && act.phaseStartedAtMs > 0
                              ? act.phaseStartedAtMs
                              : primary.createdAtMs,
                          isRetrying: act?.phase == 'llm_retrying',
                          tooltip:
                              '$title\n$detail\nClick to open Board and inspect running workers',
                          onTap: widget.onSelectNav == null
                              ? null
                              : () => widget.onSelectNav!('board'),
                        );
                      },
                    ),
                  ],
                  const SizedBox(height: 14),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(10, 0, 10, 2),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(
                            'Projects',
                            style: TextStyle(
                              fontSize: 12.5,
                              fontWeight: FontWeight.w500,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                        PopupMenu<String>(
                          key: const Key('studio-add-project-menu'),
                          enabled: controller.client != null,
                          tooltip: 'Add or open project',
                          onSelected: (choice) {
                            if (choice == 'new') {
                              widget.onNewProject();
                            } else {
                              widget.onOpenExistingProject();
                            }
                          },
                          items: const [
                            MenuItem(value: 'new', label: 'New project…'),
                            MenuItem(
                              value: 'open',
                              label: 'Open existing folder…',
                            ),
                          ],
                          child: SizedBox(
                            width: 22,
                            height: 22,
                            child: Icon(
                              Icons.add,
                              size: 14,
                              color: colors.mutedForeground,
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
            if (controller.projects.isNotEmpty) ...[
              const SizedBox(height: 4),
              ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 120),
                child: ListView(
                  shrinkWrap: true,
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  children: [
                    for (final item in controller.projects)
                      _ProjectRow(
                        project: item,
                        selected: item.id == current?.id,
                        onTap: () =>
                            unawaited(controller.selectProject(item.id)),
                        onOpenFolder: () =>
                            widget.onRevealFolder(item.rootPath),
                        onRename: () => widget.onRenameProject(item),
                        onCopyPath: () {
                          Clipboard.setData(ClipboardData(text: item.rootPath));
                          AppToast.info(context, 'Copied project path.');
                        },
                        onRemove: () => widget.onConfirmRemoveProject(item),
                      ),
                  ],
                ),
              ),
            ],
            if (current != null) ...[
              const SizedBox(height: 12),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 0, 14, 4),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        current.name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 12.5,
                          fontWeight: FontWeight.w500,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                    PopupMenu<String>(
                      key: const Key('studio-workbenches-menu'),
                      tooltip: 'New studio file & labs',
                      onSelected: (choice) {
                        if (choice.startsWith('create:')) {
                          final id = choice.substring('create:'.length);
                          for (final tpl in studioNewFileTemplates) {
                            if (tpl.id == id) {
                              widget.onCreateStudioFile?.call(tpl);
                              break;
                            }
                          }
                        } else if (choice.startsWith('tool:')) {
                          controller.selectTab(
                            choice.substring('tool:'.length),
                          );
                        }
                      },
                      items: [
                        if (widget.onCreateStudioFile != null)
                          for (final tpl in studioNewFileTemplatesForModules(
                            current.modules,
                          ))
                            MenuItem(
                              itemKey: Key('studio-new-file-${tpl.id}'),
                              value: 'create:${tpl.id}',
                              label: tpl.label,
                              icon: Icons.note_add_outlined,
                            ),
                        const MenuItem(
                          value: 'tool:review',
                          label: 'Review Pins',
                          icon: Icons.pin_drop_outlined,
                          dividerBefore: true,
                        ),
                        const MenuItem(
                          value: 'tool:checkpoints',
                          label: 'Checkpoints',
                          icon: Icons.history_outlined,
                        ),
                        const MenuItem(
                          value: 'tool:exports',
                          label: 'Exports',
                          icon: Icons.outbox_outlined,
                        ),
                        const MenuItem(
                          value: 'tool:links',
                          label: 'Project Links',
                          icon: Icons.link_outlined,
                        ),
                        const MenuItem(
                          value: 'tool:constitution',
                          label: 'Manifest & Constitution',
                          icon: Icons.description_outlined,
                        ),
                        for (final cat in controller.activeCategories.where(
                          (c) => c.moduleId != null,
                        ))
                          MenuItem(
                            itemKey: Key('studio-lab-item-${cat.id}'),
                            value: 'tool:${cat.id}',
                            label: cat.label,
                            icon: widget.categoryIconFor(cat.id),
                            dividerBefore:
                                cat ==
                                controller.activeCategories
                                    .where((c) => c.moduleId != null)
                                    .first,
                          ),
                      ],
                      child: SizedBox(
                        width: 22,
                        height: 22,
                        child: Icon(
                          Icons.add_box_outlined,
                          size: 13.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                    TapSurface(
                      key: const Key('studio-open-folder-btn'),
                      borderRadius: AppRadii.radiusSm,
                      tooltip: 'Open project folder',
                      onTap: () => widget.onRevealFolder(current.rootPath),
                      child: SizedBox(
                        width: 22,
                        height: 22,
                        child: Icon(
                          Icons.folder_open_outlined,
                          size: 13.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                    TapSurface(
                      key: const Key('studio-copy-path-btn'),
                      borderRadius: AppRadii.radiusSm,
                      tooltip: 'Copy project path',
                      onTap: () {
                        Clipboard.setData(
                          ClipboardData(text: current.rootPath),
                        );
                        AppToast.info(context, 'Copied project path.');
                      },
                      child: SizedBox(
                        width: 22,
                        height: 22,
                        child: Icon(
                          Icons.copy_outlined,
                          size: 13,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ),
                    TapSurface(
                      key: const Key('studio-reindex-btn'),
                      borderRadius: AppRadii.radiusSm,
                      tooltip: 'Reindex project assets',
                      onTap: controller.reindexing
                          ? null
                          : () => unawaited(controller.reindexActiveProject()),
                      child: SizedBox(
                        width: 22,
                        height: 22,
                        child: Icon(
                          Icons.refresh,
                          size: 13.5,
                          color: controller.reindexing
                              ? colors.mutedForeground.withValues(alpha: 0.4)
                              : colors.mutedForeground,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              Expanded(
                child: LayoutBuilder(
                  builder: (context, constraints) {
                    final maxNavHeight =
                        (constraints.maxHeight - _minExplorerHeight).clamp(
                          _minNavHeight,
                          constraints.maxHeight,
                        );
                    final currentNavHeight = (_navHeight ?? _defaultNavHeight)
                        .clamp(_minNavHeight, maxNavHeight);
                    final splitActive = _hoverNavSplit || _draggingNavSplit;
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        SizedBox(
                          height: currentNavHeight,
                          child: SingleChildScrollView(
                            padding: const EdgeInsets.symmetric(horizontal: 10),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                for (final nav in const [
                                  (
                                    scope: 'chat',
                                    title: 'Chat',
                                    tooltip: 'Talk to Director, Product Manager, Critic QA, or specialist workers',
                                    icon: Icons.chat_bubble_outline,
                                    key: Key('studio-nav-threads'),
                                  ),
                                  (
                                    scope: 'board',
                                    title: 'Board',
                                    tooltip: 'Open the project board without opening a chat',
                                    icon: Icons.view_kanban_outlined,
                                    key: Key('studio-nav-board'),
                                  ),
                                  (
                                    scope: 'changes',
                                    title: 'Git Changes',
                                    tooltip: 'Review uncommitted Git diffs and stage files',
                                    icon: Icons.difference_outlined,
                                    key: Key('studio-nav-changes'),
                                  ),
                                ])
                                  ...() {
                                    final scopedThreads = widget
                                        .threadsForScope(nav.scope);
                                    final visibleThreads = scopedThreads
                                        .take(kRailVisibleLimit)
                                        .toList(growable: false);
                                    final overflowThreads = scopedThreads
                                        .skip(kRailVisibleLimit)
                                        .toList(growable: false);
                                    final scopeKey =
                                        '${current.id}:${nav.scope}';
                                    final expanded = _expandedScopes.contains(
                                      scopeKey,
                                    );
                                    final hasVisibleSelectedChild =
                                        (expanded
                                                ? scopedThreads
                                                : visibleThreads)
                                            .any(
                                              (thread) => _isThreadSelected(
                                                nav.scope,
                                                thread,
                                              ),
                                            );
                                    final hasActiveHidden = overflowThreads.any(
                                      (thread) =>
                                          _isThreadSelected(
                                            nav.scope,
                                            thread,
                                          ) ||
                                          thread.status == 'running' ||
                                          thread.status == 'waiting_approval' ||
                                          thread.status == 'waiting_question',
                                    );
                                    return [
                                      Tooltip(
                                        message: nav.tooltip,
                                        child: RailRow(
                                          key: nav.key,
                                          title: nav.title,
                                          icon: nav.icon,
                                          selected:
                                              controller.activeTab ==
                                                  nav.scope &&
                                              !hasVisibleSelectedChild,
                                          revealTrailingOnHover: true,
                                          onTap: () {
                                            if (widget.onSelectNav != null) {
                                              widget.onSelectNav!(nav.scope);
                                            } else {
                                              controller.selectTab(nav.scope);
                                            }
                                          },
                                          trailing: TapSurface(
                                            key: Key(
                                              'studio-new-session-${nav.scope}',
                                            ),
                                            borderRadius: AppRadii.radiusSm,
                                            tooltip: 'New ${nav.title} session',
                                            onTap: controller.client == null
                                                ? null
                                                : () => widget.onCreateSession(
                                                    nav.scope,
                                                  ),
                                            child: SizedBox(
                                              width: 22,
                                              height: 22,
                                              child: Icon(
                                                Icons.add,
                                                size: 14,
                                                color: colors.mutedForeground,
                                              ),
                                            ),
                                          ),
                                        ),
                                      ),
                                      for (final thread in visibleThreads)
                                        _buildSessionRow(
                                          context,
                                          nav.scope,
                                          thread,
                                        ),
                                      if (overflowThreads.isNotEmpty)
                                        CollapsibleOverflow(
                                          toggleKey: Key(
                                            'studio-show-more-${nav.scope}',
                                          ),
                                          expanded: expanded,
                                          hiddenCount: overflowThreads.length,
                                          hasActiveHidden: hasActiveHidden,
                                          onToggle: () => setState(() {
                                            if (expanded) {
                                              _expandedScopes.remove(scopeKey);
                                            } else {
                                              _expandedScopes.add(scopeKey);
                                            }
                                          }),
                                          children: [
                                            for (final thread
                                                in overflowThreads)
                                              _buildSessionRow(
                                                context,
                                                nav.scope,
                                                thread,
                                              ),
                                          ],
                                        ),
                                    ];
                                  }(),
                                Tooltip(
                                  message: 'Constitution, team roles, models, MCPs, budgets, and modules',
                                  child: RailRow(
                                    key: const Key(
                                      'studio-project-settings-btn',
                                    ),
                                    title: 'Project Settings',
                                    icon: Icons.tune_outlined,
                                    selected: false,
                                    onTap: widget.onOpenProjectSettings,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ),
                        MouseRegion(
                          cursor: SystemMouseCursors.resizeRow,
                          onEnter: (_) => setState(() => _hoverNavSplit = true),
                          onExit: (_) => setState(() => _hoverNavSplit = false),
                          child: GestureDetector(
                            key: const Key('studio-rail-nav-resize-handle'),
                            behavior: HitTestBehavior.opaque,
                            onDoubleTap: () => _applyNavHeight(
                              _defaultNavHeight,
                              maxNavHeight,
                            ),
                            onVerticalDragStart: (_) =>
                                setState(() => _draggingNavSplit = true),
                            onVerticalDragUpdate: (details) => _applyNavHeight(
                              currentNavHeight + details.delta.dy,
                              maxNavHeight,
                            ),
                            onVerticalDragEnd: (_) =>
                                setState(() => _draggingNavSplit = false),
                            onVerticalDragCancel: () =>
                                setState(() => _draggingNavSplit = false),
                            child: SizedBox(
                              height: 10,
                              child: Center(
                                child: Container(
                                  height: splitActive ? 2 : 1,
                                  margin: const EdgeInsets.symmetric(
                                    horizontal: 10,
                                  ),
                                  decoration: BoxDecoration(
                                    color: splitActive
                                        ? colors.focusRing
                                        : colors.hairline,
                                    borderRadius: AppRadii.radiusFull,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                        Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 10),
                          child: SegmentedControl<int>(
                            expand: true,
                            value: widget.explorerTab.clamp(0, 1),
                            onChanged: widget.onExplorerTabChanged,
                            options: const [
                              SegmentOption(
                                value: 0,
                                label: 'Files',
                                optionKey: Key('studio-explorer-tab-files'),
                              ),
                              SegmentOption(
                                value: 1,
                                label: 'Assets',
                                optionKey: Key('studio-explorer-tab-assets'),
                              ),
                            ],
                          ),
                        ),
                        const SizedBox(height: 6),
                        Expanded(
                          child: widget.explorerTab == 1
                              ? _AssetTreeSection(
                                  controller: controller,
                                  searchController:
                                      widget.assetSearchController,
                                )
                              : () {
                                  final boundRepos = controller.projectRepos
                                      .where(
                                        (r) =>
                                            r.bound &&
                                            r.existsOnDisk &&
                                            r.rootPath != null &&
                                            r.accessMode != 'none',
                                      )
                                      .toList(growable: false);
                                  final selectedRepo =
                                      controller.activeFilesRepo;
                                  final effectiveRoot =
                                      selectedRepo?.rootPath ??
                                      current.rootPath;
                                  final tree =
                                      (effectiveRoot.trim().isNotEmpty &&
                                          Directory(effectiveRoot).existsSync())
                                      ? WorkspaceFilesPanel(
                                          key: ValueKey(
                                            'studio-rail-files-${current.id}-${selectedRepo?.alias ?? 'primary'}',
                                          ),
                                          workspaceRoot: effectiveRoot,
                                          displayMode: WorkspaceFilesDisplayMode
                                              .treeOnly,
                                          enableAssetBundles:
                                              selectedRepo == null,
                                          gitChanges: selectedRepo == null
                                              ? widget.gitChanges
                                              : const [],
                                          selectedFilePath:
                                              selectedRepo == null &&
                                                  controller.activeTab ==
                                                      'files'
                                              ? controller.activeFilePath
                                              : null,
                                          onFileSelected: (relPath) {
                                            if (selectedRepo == null) {
                                              unawaited(
                                                controller.openFilePreview(
                                                  relPath,
                                                ),
                                              );
                                            } else {
                                              unawaited(
                                                _showRepoFilePreview(
                                                  context,
                                                  controller,
                                                  selectedRepo,
                                                  relPath,
                                                ),
                                              );
                                            }
                                          },
                                          onOpenInDiff: selectedRepo == null
                                              ? (_) => controller.selectTab(
                                                  'changes',
                                                )
                                              : null,
                                          ideLauncher: widget.ideLauncher,
                                          fileOps: widget.fileOps,
                                        )
                                      : StudioFileTreeSection(
                                          controller: controller,
                                        );
                                  if (boundRepos.isEmpty) return tree;
                                  return Column(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.stretch,
                                    children: [
                                      SingleChildScrollView(
                                        scrollDirection: Axis.horizontal,
                                        padding: const EdgeInsets.fromLTRB(
                                          10,
                                          0,
                                          10,
                                          6,
                                        ),
                                        child: Row(
                                          children: [
                                            ChoiceChip(
                                              label: const Text('primary'),
                                              selected: selectedRepo == null,
                                              onSelected: (_) => controller
                                                  .selectFilesRepo(null),
                                              visualDensity:
                                                  VisualDensity.compact,
                                            ),
                                            for (final repo in boundRepos) ...[
                                              const SizedBox(width: 6),
                                              ChoiceChip(
                                                avatar: repo.isReadOnly
                                                    ? const Icon(
                                                        Icons.lock_outline,
                                                        size: 13,
                                                      )
                                                    : null,
                                                label: Text(repo.alias),
                                                selected:
                                                    selectedRepo?.alias ==
                                                    repo.alias,
                                                onSelected: (_) =>
                                                    controller.selectFilesRepo(
                                                      repo.alias,
                                                    ),
                                                visualDensity:
                                                    VisualDensity.compact,
                                              ),
                                            ],
                                          ],
                                        ),
                                      ),
                                      Expanded(child: tree),
                                    ],
                                  );
                                }(),
                        ),
                      ],
                    );
                  },
                ),
              ),
            ] else
              const Spacer(),
            RailSettingsFooter(onTap: widget.onOpenGlobalSettings),
          ],
        ),
      ),
    );
  }
}

class _ProjectRow extends StatelessWidget {
  const _ProjectRow({
    required this.project,
    required this.selected,
    required this.onTap,
    required this.onOpenFolder,
    required this.onRename,
    required this.onCopyPath,
    required this.onRemove,
  });

  final StudioProjectInfo project;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback onOpenFolder;
  final VoidCallback onRename;
  final VoidCallback onCopyPath;
  final VoidCallback onRemove;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(bottom: 1),
      child: RailRow(
        key: Key('studio-project-${project.id}'),
        title: project.name,
        icon: Icons.folder_outlined,
        selected: selected,
        revealTrailingOnHover: !selected,
        onTap: onTap,
        metaText: studioModuleLabel(project.studioKind),
        trailing: PopupMenu<String>(
          tooltip: 'Project actions',
          onSelected: (choice) {
            switch (choice) {
              case 'rename':
                onRename();
              case 'open_folder':
                onOpenFolder();
              case 'copy_path':
                onCopyPath();
              case 'remove':
                onRemove();
            }
          },
          items: [
            MenuItem(
              itemKey: Key('studio-project-rename-${project.id}'),
              value: 'rename',
              label: 'Rename project…',
              icon: Icons.drive_file_rename_outline,
            ),
            const MenuItem(
              value: 'open_folder',
              label: 'Open folder',
              icon: Icons.folder_open_outlined,
            ),
            const MenuItem(
              value: 'copy_path',
              label: 'Copy project path',
              icon: Icons.copy_outlined,
            ),
            const MenuItem(
              value: 'remove',
              label: 'Remove from registry',
              icon: Icons.delete_outline,
              destructive: true,
              dividerBefore: true,
            ),
          ],
          child: SizedBox(
            width: 22,
            height: 22,
            child: Icon(
              Icons.more_horiz,
              size: 14,
              color: colors.mutedForeground,
            ),
          ),
        ),
      ),
    );
  }
}

String _assetGroupForKind(String kind) => switch (kind) {
  'texture' || 'concept' || 'sprite' || 'atlas' => 'Visuals & 2D',
  'model_3d' ||
  'gaussian_splat' ||
  'map_3d' ||
  'vfx' ||
  'shader' ||
  'physics' => '3D & Spatial',
  'design_doc' || 'design_tokens' || 'screen' => 'Design & UI',
  'audio' || 'sfx' || 'daw_project' || 'midi' => 'Audio',
  'video_clip' ||
  'timeline' ||
  'subtitle' ||
  'motion_comp' ||
  'dotlottie' ||
  'rive' ||
  'spine' ||
  'anim_sm' ||
  'anim_events' => 'Video & Motion',
  'prompt_spec' ||
  'eval_suite' ||
  'agent_flow' ||
  'a2a_card' ||
  'otel_trace' ||
  'mcp_spec' => 'AI & Dev',
  'ifc_model' ||
  'cad_drawing' ||
  'geo_json' ||
  'calc_sheet' ||
  'bim_schedule' ||
  'schematic' ||
  'pcb_layout' ||
  'gerber' ||
  'spice_netlist' ||
  'bom_schedule' ||
  'rtl_source' ||
  'timing_constraint' ||
  'waveform_vcd' ||
  'ic_layout' => 'Engineering',
  _ => 'Project Docs',
};

String _assetShortLabel(StudioAssetInfo asset) {
  final lower = asset.relPath.toLowerCase();
  if (lower.endsWith('.design.json')) return 'Design';
  if (lower.endsWith('.tokens.json')) return 'Tokens';
  if (lower.endsWith('.daw.json')) return 'DAW';
  if (lower.endsWith('.timeline.json')) return 'Timeline';
  if (lower.endsWith('.prompt.yaml') || lower.endsWith('.prompt.yml')) {
    return 'Prompt';
  }
  if (lower.endsWith('.eval.json')) return 'Eval';
  if (lower.endsWith('.agent-card.json')) return 'A2A';
  if (lower.endsWith('.otel.json')) return 'Trace';
  return switch (asset.kind) {
    'model_3d' => '3D',
    'gaussian_splat' => 'Splat',
    'design_doc' => 'Design',
    'design_tokens' => 'Tokens',
    'daw_project' => 'DAW',
    'prompt_spec' => 'Prompt',
    'eval_suite' => 'Eval',
    'agent_flow' => 'Flow',
    'a2a_card' => 'A2A',
    'otel_trace' => 'Trace',
    'video_clip' => 'Video',
    'motion_comp' => 'Motion',
    'constitution' => 'Doc',
    'texture' => 'Image',
    'concept' => 'Concept',
    'sprite' => 'Sprite',
    'shader' => 'Shader',
    'audio' => 'Audio',
    'sfx' => 'SFX',
    _ => asset.kind,
  };
}

class _AssetTreeSection extends StatefulWidget {
  const _AssetTreeSection({
    required this.controller,
    required this.searchController,
  });

  final StudioController controller;
  final TextEditingController searchController;

  @override
  State<_AssetTreeSection> createState() => _AssetTreeSectionState();
}

class _AssetTreeSectionState extends State<_AssetTreeSection> {
  final Set<String> _collapsedGroups = {};
  final Set<String> _expandedBundles = {};
  bool _bundlesEnabled = true;
  String _bundleCacheKey = '';
  Map<String, WorkspaceAssetBundle> _cachedBundleByPrimary = const {};
  Set<String> _cachedBundledPaths = const {};

  String? _readAssetMetaSync(String relPath) {
    final root = widget.controller.activeProject?.rootPath.trim() ?? '';
    if (root.isEmpty) return null;
    final full = p.normalize(p.join(root, relPath));
    final normRoot = p.normalize(root);
    if (full != normRoot && !p.isWithin(normRoot, full)) return null;
    try {
      final type = FileSystemEntity.typeSync(full, followLinks: false);
      if (type != FileSystemEntityType.file) return null;
      final file = File(full);
      final stat = file.statSync();
      if (stat.size <= 0 || stat.size > maxBundleMetaReadBytes) return null;
      return file.readAsStringSync();
    } catch (_) {
      return null;
    }
  }

  Widget _buildAssetRow(
    AppColors colors,
    StudioController controller,
    StudioAssetInfo asset, {
    double indent = 10,
  }) {
    final active =
        (controller.activeTab == 'files' &&
            controller.activeFilePath ==
                normalizeStudioRelPath(asset.relPath)) ||
        (controller.activeTab == 'asset_preview' &&
            controller.activeAssetId == asset.id);
    final hasWarning = asset.parseState != 'ok';
    return Padding(
      padding: const EdgeInsets.only(bottom: 1),
      child: TapSurface(
        key: Key('studio-asset-row-${asset.id}'),
        borderRadius: AppRadii.radiusSm,
        selected: active,
        selectedColor: colors.sidebarAccent,
        onTap: () => controller.openAsset(asset, pin: false),
        onDoubleTap: () => controller.openAsset(asset, pin: true),
        child: SizedBox(
          height: 30,
          child: Padding(
            padding: EdgeInsets.only(left: indent, right: 10),
            child: Row(
              children: [
                Icon(
                  Icons.perm_media_outlined,
                  size: 13,
                  color: colors.mutedForeground,
                ),
                const SizedBox(width: 6),
                Expanded(
                  child: Text(
                    asset.fileName,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 13.0,
                      color: active
                          ? colors.foregroundStrong
                          : colors.foreground,
                    ),
                  ),
                ),
                if (hasWarning) ...[
                  Container(
                    width: 6,
                    height: 6,
                    margin: const EdgeInsets.only(right: 5),
                    decoration: BoxDecoration(
                      color: asset.parseState == 'error'
                          ? colors.destructive
                          : colors.warning,
                      shape: BoxShape.circle,
                    ),
                  ),
                ],
                Text(
                  _assetShortLabel(asset),
                  style: TextStyle(
                    fontSize: 11.5,
                    color: colors.mutedForeground,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  List<Widget> _buildGroupChildren(
    AppColors colors,
    StudioController controller,
    List<StudioAssetInfo> groupAssets,
    Map<String, WorkspaceAssetBundle> bundleByPrimary,
    Set<String> bundledPaths,
    Map<String, StudioAssetInfo> assetByNormPath,
  ) {
    if (!_bundlesEnabled) {
      return [
        for (final asset in groupAssets)
          _buildAssetRow(colors, controller, asset),
      ];
    }
    final widgets = <Widget>[];
    for (final asset in groupAssets) {
      final norm = normalizeStudioRelPath(asset.relPath);
      if (bundledPaths.contains(norm)) {
        final bundle = bundleByPrimary[norm];
        if (bundle == null) continue;
        final expanded = _expandedBundles.contains(bundle.id);
        final active =
            controller.activeTab == 'files' &&
            controller.activeFilePath == bundle.primaryRelPath;
        widgets.add(
          Padding(
            padding: const EdgeInsets.only(bottom: 1),
            child: TapSurface(
              key: Key('studio-asset-bundle-${bundle.id}'),
              borderRadius: AppRadii.radiusSm,
              selected: active,
              selectedColor: colors.sidebarAccent,
              onTap: () => controller.openAsset(asset, pin: false),
              onDoubleTap: () => controller.openAsset(asset, pin: true),
              child: SizedBox(
                height: 30,
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 6),
                  child: Row(
                    children: [
                      TapSurface(
                        key: Key('studio-asset-bundle-chevron-${bundle.id}'),
                        borderRadius: AppRadii.radiusXs,
                        tooltip: expanded ? 'Collapse bundle' : 'Expand bundle',
                        onTap: () => setState(() {
                          if (expanded) {
                            _expandedBundles.remove(bundle.id);
                          } else {
                            _expandedBundles.add(bundle.id);
                          }
                        }),
                        child: Icon(
                          expanded ? Icons.expand_more : Icons.chevron_right,
                          size: 13.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                      const SizedBox(width: 4),
                      Icon(
                        Icons.inventory_2_outlined,
                        size: 13,
                        color: active ? colors.foreground : colors.primary,
                      ),
                      const SizedBox(width: 6),
                      Expanded(
                        child: Text(
                          bundle.displayName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 13.0,
                            fontWeight: FontWeight.w500,
                            color: active
                                ? colors.foregroundStrong
                                : colors.foreground,
                          ),
                        ),
                      ),
                      Text(
                        '${workspaceBundleKindLabel(bundle.kind)} · ${bundle.fileCount}',
                        style: TextStyle(
                          fontSize: 11.5,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
        if (expanded) {
          for (final memberPath in bundle.memberRelPaths) {
            final memberAsset = assetByNormPath[memberPath];
            if (memberAsset != null) {
              widgets.add(
                _buildAssetRow(colors, controller, memberAsset, indent: 24),
              );
            } else {
              final memberActive =
                  controller.activeTab == 'files' &&
                  controller.activeFilePath == memberPath;
              widgets.add(
                Padding(
                  padding: const EdgeInsets.only(bottom: 1),
                  child: TapSurface(
                    borderRadius: AppRadii.radiusSm,
                    selected: memberActive,
                    selectedColor: colors.sidebarAccent,
                    onTap: () => unawaited(
                      controller.openFilePreview(memberPath, pin: false),
                    ),
                    child: SizedBox(
                      height: 28,
                      child: Padding(
                        padding: const EdgeInsets.only(left: 24, right: 10),
                        child: Row(
                          children: [
                            Icon(
                              Icons.insert_drive_file_outlined,
                              size: 12.5,
                              color: colors.mutedForeground,
                            ),
                            const SizedBox(width: 6),
                            Expanded(
                              child: Text(
                                p.posix.basename(memberPath),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: memberActive
                                      ? colors.foregroundStrong
                                      : colors.foreground,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              );
            }
          }
        }
        continue;
      }
      widgets.add(_buildAssetRow(colors, controller, asset));
    }
    return widgets;
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final controller = widget.controller;
    final items = controller.filteredAssets;
    final grouped = <String, List<StudioAssetInfo>>{};
    final assetByNormPath = <String, StudioAssetInfo>{};
    final pathsByParentDir = <String, List<String>>{};
    for (final asset in items) {
      grouped.putIfAbsent(_assetGroupForKind(asset.kind), () => []).add(asset);
      final norm = normalizeStudioRelPath(asset.relPath);
      assetByNormPath[norm] = asset;
      final parent = p.posix.dirname(norm);
      pathsByParentDir.putIfAbsent(parent, () => []).add(norm);
    }

    final bundleByPrimary = <String, WorkspaceAssetBundle>{};
    final bundledPaths = <String>{};
    if (_bundlesEnabled) {
      final root = widget.controller.activeProject?.rootPath.trim() ?? '';
      final sig = StringBuffer(root)..write('|');
      for (final entry in pathsByParentDir.entries) {
        sig.write(entry.key);
        sig.write(':');
        for (final path in entry.value) {
          sig.write(path);
          sig.write(',');
        }
        sig.write(';');
      }
      final nextKey = sig.toString();
      if (nextKey != _bundleCacheKey) {
        final nextByPrimary = <String, WorkspaceAssetBundle>{};
        final nextBundled = <String>{};
        for (final dirPaths in pathsByParentDir.values) {
          final detected = detectSiblingBundles(
            dirPaths,
            readSmallTextSync: _readAssetMetaSync,
          );
          for (final bundle in detected.bundles) {
            nextByPrimary[bundle.primaryRelPath] = bundle;
          }
          nextBundled.addAll(detected.bundledPaths);
        }
        _bundleCacheKey = nextKey;
        _cachedBundleByPrimary = nextByPrimary;
        _cachedBundledPaths = nextBundled;
      }
      bundleByPrimary.addAll(_cachedBundleByPrimary);
      bundledPaths.addAll(_cachedBundledPaths);
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 2, 8, 4),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  'Assets (${items.length})',
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w500,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              IconButton(
                key: const Key('studio-assets-bundle-toggle'),
                tooltip: _bundlesEnabled
                    ? 'Show flat assets'
                    : 'Group asset bundles',
                iconSize: 14,
                visualDensity: VisualDensity.compact,
                onPressed: () =>
                    setState(() => _bundlesEnabled = !_bundlesEnabled),
                icon: Icon(
                  Icons.inventory_2_outlined,
                  color: _bundlesEnabled
                      ? colors.primary
                      : colors.mutedForeground,
                ),
              ),
              IconButton(
                key: const Key('studio-reindex-assets-btn'),
                tooltip: 'Reindex project assets',
                iconSize: 14,
                visualDensity: VisualDensity.compact,
                onPressed: controller.reindexing
                    ? null
                    : () => unawaited(controller.reindexActiveProject()),
                icon: const Icon(Icons.refresh),
              ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(10, 0, 10, 6),
          child: SearchField(
            fieldKey: const Key('studio-asset-search'),
            controller: widget.searchController,
            hintText: 'Filter assets…',
            compact: true,
            pill: false,
            onChanged: controller.setAssetFilter,
            onClear: () {
              widget.searchController.clear();
              controller.setAssetFilter('');
            },
          ),
        ),
        Expanded(
          child: items.isEmpty
              ? Padding(
                  padding: const EdgeInsets.all(12),
                  child: Text(
                    'No indexed assets yet.',
                    style: TextStyle(
                      fontSize: 12.5,
                      color: colors.mutedForeground,
                    ),
                  ),
                )
              : ListView(
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  children: [
                    for (final entry in grouped.entries) ...[
                      TapSurface(
                        key: Key('studio-asset-group-${entry.key}'),
                        borderRadius: AppRadii.radiusSm,
                        onTap: () => setState(() {
                          if (_collapsedGroups.contains(entry.key)) {
                            _collapsedGroups.remove(entry.key);
                          } else {
                            _collapsedGroups.add(entry.key);
                          }
                        }),
                        child: Padding(
                          padding: const EdgeInsets.fromLTRB(4, 6, 4, 4),
                          child: Row(
                            children: [
                              Icon(
                                _collapsedGroups.contains(entry.key)
                                    ? Icons.chevron_right
                                    : Icons.expand_more,
                                size: 13.5,
                                color: colors.mutedForeground,
                              ),
                              const SizedBox(width: 4),
                              Expanded(
                                child: Text(
                                  entry.key,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 12.0,
                                    fontWeight: FontWeight.w600,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                              ),
                              Text(
                                '${entry.value.length}',
                                style: TextStyle(
                                  fontSize: 11.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                      if (!_collapsedGroups.contains(entry.key))
                        ..._buildGroupChildren(
                          colors,
                          controller,
                          entry.value,
                          bundleByPrimary,
                          bundledPaths,
                          assetByNormPath,
                        ),
                    ],
                  ],
                ),
        ),
      ],
    );
  }
}

class StudioFileTreeSection extends StatelessWidget {
  const StudioFileTreeSection({super.key, required this.controller});

  final StudioController controller;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 2, 6, 2),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  controller.currentDir.isEmpty
                      ? '/'
                      : '/${controller.currentDir}',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12.0,
                    color: colors.mutedForeground,
                  ),
                ),
              ),
              IconButton(
                tooltip: controller.showHiddenFiles
                    ? 'Hide dotfiles'
                    : 'Show dotfiles',
                iconSize: 13.5,
                visualDensity: VisualDensity.compact,
                onPressed: () => unawaited(controller.toggleShowHiddenFiles()),
                icon: Icon(
                  controller.showHiddenFiles
                      ? Icons.visibility_outlined
                      : Icons.visibility_off_outlined,
                ),
              ),
              IconButton(
                tooltip: 'Refresh directory',
                iconSize: 13.5,
                visualDensity: VisualDensity.compact,
                onPressed: controller.dirLoading
                    ? null
                    : () => unawaited(
                        controller.navigateDir(controller.currentDir),
                      ),
                icon: const Icon(Icons.refresh),
              ),
            ],
          ),
        ),
        Expanded(
          child: controller.dirLoading && controller.dirEntries.isEmpty
              ? const Center(
                  child: SizedBox(
                    width: 16,
                    height: 16,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  ),
                )
              : controller.dirError != null
              ? Padding(
                  padding: const EdgeInsets.all(10),
                  child: Text(
                    controller.dirError!,
                    style: TextStyle(fontSize: 12.5, color: colors.destructive),
                  ),
                )
              : ListView(
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  children: [
                    if (controller.parentDir != null)
                      TapSurface(
                        key: const Key('studio-file-parent'),
                        borderRadius: AppRadii.radiusSm,
                        onTap: () => unawaited(controller.navigateUp()),
                        child: Container(
                          height: 26,
                          padding: const EdgeInsets.symmetric(horizontal: 6),
                          child: Row(
                            children: [
                              Icon(
                                Icons.arrow_upward,
                                size: 12.5,
                                color: colors.mutedForeground,
                              ),
                              const SizedBox(width: 6),
                              Text(
                                '..',
                                style: TextStyle(
                                  fontSize: 13.0,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    for (final entry in controller.dirEntries)
                      TapSurface(
                        key: Key('studio-file-entry-${entry.relPath}'),
                        borderRadius: AppRadii.radiusSm,
                        selected:
                            controller.selectedFilePath == entry.relPath &&
                            controller.activeTab == 'files',
                        selectedColor: colors.sidebarAccent,
                        onTap: () => entry.isDir
                            ? unawaited(controller.navigateDir(entry.relPath))
                            : unawaited(
                                controller.openFilePreview(entry.relPath),
                              ),
                        child: Container(
                          height: 26,
                          padding: const EdgeInsets.symmetric(horizontal: 6),
                          child: Row(
                            children: [
                              Icon(
                                entry.isDir
                                    ? Icons.folder_outlined
                                    : Icons.insert_drive_file_outlined,
                                size: 13.5,
                                color: entry.isDir
                                    ? colors.primary
                                    : colors.mutedForeground,
                              ),
                              const SizedBox(width: 6),
                              Expanded(
                                child: Text(
                                  entry.name,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    color: colors.foreground,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                  ],
                ),
        ),
      ],
    );
  }
}

Future<void> _showRepoFilePreview(
  BuildContext context,
  StudioController controller,
  StudioProjectRepoInfo repo,
  String relPath,
) async {
  final client = controller.client;
  final project = controller.activeProject;
  if (client == null || project == null) return;
  try {
    final file = await client.readProjectFile(
      project.id,
      relPath,
      repo: repo.alias,
    );
    if (!context.mounted) return;
    await showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text('${repo.alias}/$relPath'),
        content: SizedBox(
          width: 720,
          height: 460,
          child: SingleChildScrollView(
            child: SelectableText(
              file.content,
              style: AppTypography.monoStyle(12),
            ),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
    );
  } catch (err) {
    if (!context.mounted) return;
    await showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text('${repo.alias}/$relPath'),
        content: Text('$err'),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
    );
  }
}
