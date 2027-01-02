import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../api/client_factories.dart';
import '../../api/protocol_models.dart';
import '../../api/studio_api_client.dart';
import '../../bridge/rust_bridge.dart';
import '../../daemon/daemon_controller.dart';
import '../../shell/ide_launcher.dart';
import '../../shell/shell_chrome_state.dart';
import '../../theme/app_theme.dart';
import '../../ui/pick_directory.dart';
import '../../ui/widgets/app_toast.dart';
import '../../ui/widgets/composer_draft_store.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/drawer_tab_controller.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/quick_pick_dialog.dart';
import '../../ui/widgets/tap_surface.dart';
import '../../ui/widgets/workbench_header.dart';
import '../../ui/widgets/workbench_scaffold.dart';
import '../../utils/coalesced_refresh.dart';
import 'studio_controller.dart';
import 'studio_drawer_panel.dart';
import 'studio_history_search_dialog.dart';
import 'studio_left_rail.dart';
import 'studio_project_settings_dialog.dart';
import 'studio_stage.dart';
import 'studio_thread_scope.dart';
import 'studio_template_gallery_dialog.dart';
import 'viewports/studio_chat_view.dart';

export '../../api/client_factories.dart' show StudioClientFactory;

IconData studioCategoryIcon(String id) {
  return switch (id) {
    'chat' => Icons.chat_bubble_outline,
    'board' => Icons.view_kanban_outlined,
    'changes' => Icons.difference_outlined,
    'overview' => Icons.dashboard_outlined,
    'files' => Icons.folder_outlined,
    'constitution' => Icons.description_outlined,
    'review' => Icons.pin_drop_outlined,
    'checkpoints' => Icons.history_outlined,
    'links' => Icons.link_outlined,
    'exports' => Icons.outbox_outlined,
    'ai_prompt_arena' => Icons.compare_outlined,
    'ai_eval_matrix' => Icons.grid_on_outlined,
    'ai_agent_flows' => Icons.account_tree_outlined,
    'ai_traces' => Icons.timeline_outlined,
    'ai_mcp_lab' => Icons.extension_outlined,
    'design_canvas' => Icons.design_services_outlined,
    'design_tokens' => Icons.palette_outlined,
    'audio_daw' => Icons.graphic_eq_outlined,
    'audio_sfx' => Icons.volume_up_outlined,
    'video_timeline' => Icons.movie_edit,
    'video_captions' => Icons.subtitles_outlined,
    'motion_graphics' => Icons.animation_outlined,
    'game_3d' || 'spatial_staging' => Icons.view_in_ar_outlined,
    'game_2d' => Icons.grid_view_outlined,
    'game_spine' => Icons.accessibility_new_outlined,
    'game_vfx' => Icons.auto_awesome_outlined,
    'game_maps' => Icons.map_outlined,
    'game_screens' => Icons.screenshot_monitor_outlined,
    'game_narrative' => Icons.forum_outlined,
    'game_physics' => Icons.science_outlined,
    'comic_pages' => Icons.menu_book_outlined,
    'course_builder' => Icons.school_outlined,
    'aec_bim' => Icons.architecture_outlined,
    'aec_civil' => Icons.engineering_outlined,
    'eda_workbench' => Icons.memory_outlined,
    'hdl_workbench' => Icons.developer_board_outlined,
    _ => Icons.widgets_outlined,
  };
}

class StudioModeView extends StatefulWidget {
  const StudioModeView({
    super.key,
    required this.daemonController,
    required this.chrome,
    this.bridge,
    this.ideLauncher,
    this.sidebarHeader,
    this.clientFactory,
    this.pickDirectory,
    this.pickFile,
    this.onOpenHub,
    this.onOpenProviders,
    this.onOpenStudioDefaults,
    this.onOpenStudioMcpVault,
    this.onOpenHfModels,
    this.onOpenGlobalSettings,
    this.onNavStateChanged,
    this.draftStore,
  });

  final DaemonController daemonController;
  final ShellChromeState chrome;
  final MeeraiRustBridge? bridge;
  final IdeLauncher? ideLauncher;
  final Widget? sidebarHeader;
  final StudioClientFactory? clientFactory;
  final PickDirectoryCallback? pickDirectory;
  final Future<String?> Function()? pickFile;
  final VoidCallback? onOpenHub;
  final VoidCallback? onOpenProviders;
  final VoidCallback? onOpenStudioDefaults;
  final VoidCallback? onOpenStudioMcpVault;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onOpenGlobalSettings;
  final VoidCallback? onNavStateChanged;
  final ComposerDraftStore? draftStore;

  @override
  State<StudioModeView> createState() => _StudioModeViewState();
}

class _StudioModeViewState extends State<StudioModeView> {
  final StudioController _controller = StudioController();
  final TextEditingController _assetSearchCtrl = TextEditingController();
  final DrawerTabController<StudioDrawerTab> _drawerCtrl =
      DrawerTabController<StudioDrawerTab>(idPrefix: 'studio-tab');
  StudioApiClient? _ownedClient;
  String? _lastTargetKey;
  bool _backendInitialized = false;
  int _explorerTab = 0;
  String? _contextOverrideLabel;
  String? _pendingContextPrompt;
  String? _pendingContextRoleId;
  List<StudioThreadInfo> _projectThreads = const [];
  final Map<String, String?> _activeThreadByScope = {};
  String? _threadsLoadedProjectId;
  int _threadsLoadedRevision = -1;
  final CoalescedRefresh _threadsRefresh = CoalescedRefresh();
  String? _needsReviewLoadedProjectId;
  int _needsReviewLoadedRevision = -1;
  String? _pausedLoadedProjectId;
  int _pausedLoadedBoardRevision = -1;
  List<StudioChangeRequestInfo> _pausedTickets = const [];
  final Map<String, Set<String>> _dismissedPausedIdsByProject = {};
  String? _continuingPausedId;
  StudioMigrationReportInfo? _migrationReport;
  String? _migrationLoadedProjectId;
  int _migrationLoadedRevision = -1;
  final Map<String, String> _dismissedMigrationKeyByProject = {};
  bool _migratingProject = false;
  List<AgentFileChange> _gitChanges = const [];
  String? _gitChangesLoadedProjectId;
  int _gitChangesLoadedRevision = -1;
  int _gitChangesLoadedWorkspaceRevision = -1;

  Future<void> _loadGitChanges(StudioProjectInfo project) async {
    final client = _controller.client;
    if (client == null) return;
    _gitChangesLoadedProjectId = project.id;
    _gitChangesLoadedRevision = _controller.boardRevision;
    _gitChangesLoadedWorkspaceRevision = _controller.workspaceRevision;
    try {
      final info = await client.listGitChanges(project.id);
      if (!mounted || _controller.activeProject?.id != project.id) return;
      setState(() {
        _gitChanges = info.entries
            .map(
              (entry) => AgentFileChange(
                status: entry.status,
                path: entry.path,
                staged: entry.staged,
                unstaged: entry.unstaged,
              ),
            )
            .toList(growable: false);
      });
    } catch (_) {}
  }

  Future<void> _toggleWorkspaceLock() async {
    if (_controller.isWorkspaceLocked) {
      _controller.setWorkspaceEditMode(StudioWorkspaceEditMode.editing);
      return;
    }
    if (_controller.hasDirtyFiles && mounted) {
      final count = _controller.dirtyFileCount;
      final discard = await showConfirmDialog(
        context,
        title: 'Lock workspace?',
        message:
            'Discard unsaved edits in $count ${count == 1 ? 'file' : 'files'} and switch workspace to Read-only?',
        confirmLabel: 'Discard & Lock',
        destructive: true,
      );
      if (!discard || !mounted) return;
    }
    _controller.setWorkspaceEditMode(StudioWorkspaceEditMode.readOnly);
  }

  Future<void> _createStudioFileFromTemplate(
    StudioNewFileTemplate template,
  ) async {
    final project = _controller.activeProject;
    if (project == null || !mounted) return;
    final path = await showTextPromptDialog(
      context,
      title: template.label,
      label: 'Project-relative path',
      initialValue: template.defaultPath,
      confirmLabel: 'Create',
      icon: Icons.note_add_outlined,
      inputKey: const Key('studio-create-file-path-input'),
      confirmKey: const Key('studio-create-file-confirm-btn'),
      validator: (value) {
        final normalized = normalizeStudioRelPath(value);
        if (normalized.isEmpty) return 'Enter a file path.';
        if (normalized.contains('..')) return 'Path cannot contain "..".';
        return null;
      },
    );
    if (path == null || !mounted) return;
    try {
      await _controller.createAndOpenFile(
        relPath: path,
        content: template.content,
      );
      if (!mounted) return;
      AppToast.success(
        context,
        'Created ${normalizeStudioRelPath(path)}.',
      );
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to create file: $err');
    }
  }

  List<StudioThreadInfo> _threadsForScope(String scope) => _projectThreads
      .where((t) => studioThreadMatchesScope(t, scope))
      .toList(growable: false);

  String _titleForDrawerTab(StudioDrawerTab kind, int existingCount) {
    return (kind == StudioDrawerTab.terminal && existingCount > 0)
        ? '${kind.label} ${existingCount + 1}'
        : kind.label;
  }

  void _toggleWorkersDrawer() {
    if (widget.chrome.studioRightRailOpen &&
        _drawerCtrl.activeTab?.kind == StudioDrawerTab.workers) {
      widget.chrome.toggleStudioRightRail(open: false);
      return;
    }
    _openDrawerTab(StudioDrawerTab.workers);
  }

  void _syncStudioIsRunning() {
    final isRunning =
        _controller.activeProject != null &&
        (_controller.runningJobs.isNotEmpty ||
            _projectThreads.any((t) => t.status == 'running'));
    widget.chrome.updateStudioRuntimeState(isRunning: isRunning);
  }

  Future<void> _loadProjectThreads(StudioProjectInfo project) async {
    final client = _controller.client;
    if (client == null) return;
    _threadsLoadedProjectId = project.id;
    _threadsLoadedRevision = _controller.threadsRevision;
    return _threadsRefresh.trigger(
      () async {
        final currentClient = _controller.client;
        if (currentClient == null ||
            !mounted ||
            _controller.activeProject?.id != project.id) {
          return;
        }
        try {
          final list = await currentClient.listThreads(project.id);
          if (!mounted || _controller.activeProject?.id != project.id) return;
          setState(() {
            _projectThreads = list;
            for (final scope in const ['chat', 'board', 'changes']) {
              final scoped = _threadsForScope(scope);
              final current = _activeThreadByScope[scope];
              if ((current == null || !scoped.any((t) => t.id == current)) &&
                  scoped.isNotEmpty) {
                _activeThreadByScope[scope] = scoped.first.id;
              }
            }
          });
          _syncStudioIsRunning();
        } catch (_) {}
      },
      shouldContinue: () => mounted,
    );
  }

  Future<void> _loadNeedsReviewCount(StudioProjectInfo project) async {
    final client = _controller.client;
    if (client == null) return;
    _needsReviewLoadedProjectId = project.id;
    _needsReviewLoadedRevision = _controller.needsReviewRevision;
    try {
      final nr = await client.fetchNeedsReview(project.id);
      if (!mounted || _controller.activeProject?.id != project.id) return;
      widget.chrome.updateStudioRuntimeState(
        needsReviewCount: nr.totalCount,
        needsReview: nr,
      );
    } catch (_) {}
  }

  Future<void> _loadPausedTickets(StudioProjectInfo project) async {
    final client = _controller.client;
    if (client == null) return;
    _pausedLoadedProjectId = project.id;
    _pausedLoadedBoardRevision = _controller.boardRevision;
    try {
      final crs = await client.listChangeRequests(project.id);
      if (!mounted || _controller.activeProject?.id != project.id) return;
      final paused =
          crs
              .where(
                (cr) =>
                    cr.status == 'paused' ||
                    (cr.status == 'in_review' &&
                        cr.attentionReason == 'interrupted'),
              )
              .toList()
            ..sort((a, b) => b.updatedAtMs.compareTo(a.updatedAtMs));
      final pausedIds = paused.map((cr) => cr.id).toSet();
      _dismissedPausedIdsByProject[project.id]?.retainAll(pausedIds);
      setState(() => _pausedTickets = paused);
    } catch (_) {}
  }

  Future<void> _continuePausedTicket(
    StudioProjectInfo project,
    StudioChangeRequestInfo cr,
  ) async {
    final client = _controller.client;
    if (client == null || _continuingPausedId != null) return;
    setState(() => _continuingPausedId = cr.id);
    try {
      await client.continueChangeRequest(project.id, cr.id);
      if (!mounted) return;
      setState(() {
        _pausedTickets = _pausedTickets
            .where((item) => item.id != cr.id)
            .toList(growable: false);
      });
      _controller.bumpBoardRevision();
      AppToast.info(context, 'Continuing "${cr.title}"');
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to continue ticket: $err');
    } finally {
      if (mounted) setState(() => _continuingPausedId = null);
    }
  }

  Future<void> _loadProjectMigration(StudioProjectInfo project) async {
    final client = _controller.client;
    if (client == null) return;
    _migrationLoadedProjectId = project.id;
    _migrationLoadedRevision = _controller.projectRevision;
    try {
      final report = await client.fetchProjectMigration(project.id);
      if (!mounted || _controller.activeProject?.id != project.id) return;
      setState(() => _migrationReport = report);
    } catch (_) {}
  }

  Future<void> _runProjectMigration(
    StudioProjectInfo project,
    StudioMigrationReportInfo report,
  ) async {
    final client = _controller.client;
    if (client == null || _migratingProject) return;
    setState(() => _migratingProject = true);
    try {
      final result = await client.migrateProject(
        project.id,
        apply: true,
        invokeDirector: report.hasLlmMergeItems,
      );
      if (!mounted || _controller.activeProject?.id != project.id) return;
      setState(() => _migrationReport = result.report);
      if (result.directorThreadId != null) {
        await _loadProjectThreads(project);
        if (!mounted || _controller.activeProject?.id != project.id) return;
        setState(() {
          _activeThreadByScope['chat'] = result.directorThreadId;
        });
        _controller.selectTab('chat');
        AppToast.success(
          context,
          'Applied safe updates and started Director migration.',
        );
      } else {
        AppToast.success(context, 'Project migrated to the latest template.');
      }
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Migration failed: $err');
    } finally {
      if (mounted) setState(() => _migratingProject = false);
    }
  }

  Widget? _buildMigrationBanner(
    BuildContext context,
    StudioProjectInfo? project,
  ) {
    if (project == null) return null;
    final report = _migrationReport;
    if (report == null ||
        report.projectId != project.id ||
        report.upToDate ||
        report.pendingItems.isEmpty) {
      return null;
    }
    if (_dismissedMigrationKeyByProject[project.id] == report.versionKey) {
      return null;
    }
    final hasSchemaUpgrade = report.fromVersion < report.toVersion;
    final hasTemplateUpgrade =
        report.targetRuntime != null &&
        report.fromTemplateVersion != null &&
        report.toTemplateVersion != null &&
        report.fromTemplateVersion! < report.toTemplateVersion!;
    if (!hasSchemaUpgrade && !hasTemplateUpgrade && !report.hasLlmMergeItems) {
      return null;
    }
    final pendingCount = report.pendingItems.length;
    final label = report.hasLlmMergeItems
        ? 'Migrate with Director'
        : 'Apply Updates';
    final versionDetail = hasTemplateUpgrade
        ? 'Template ${report.targetRuntime} v${report.fromTemplateVersion} -> v${report.toTemplateVersion}'
        : hasSchemaUpgrade
        ? 'Schema v${report.fromVersion} -> v${report.toVersion}'
        : 'Studio project update';
    final message = report.hasLlmMergeItems
        ? '$versionDetail available ($pendingCount pending item${pendingCount == 1 ? '' : 's'}). Safe updates apply with a checkpoint; Director will merge customized files.'
        : '$versionDetail available ($pendingCount safe update${pendingCount == 1 ? '' : 's'}).';

    return NoticeBanner(
      key: const Key('studio-migration-banner'),
      tone: AppTone.info,
      icon: Icons.system_update_alt,
      message: message,
      actions: [
        FilledButton.icon(
          key: const Key('studio-migration-apply-btn'),
          style: AppButtonStyles.compactFilled(context),
          onPressed: _migratingProject
              ? null
              : () => unawaited(_runProjectMigration(project, report)),
          icon: Icon(
            report.hasLlmMergeItems
                ? Icons.auto_fix_high
                : Icons.upgrade_outlined,
            size: 14,
          ),
          label: Text(label),
        ),
      ],
      onDismiss: () {
        setState(() {
          _dismissedMigrationKeyByProject[project.id] = report.versionKey;
        });
      },
    );
  }

  Widget? _buildTopBanners(BuildContext context, StudioProjectInfo? project) {
    final banners = <Widget>[
      ?_buildMigrationBanner(context, project),
      ?_buildPausedTicketsBanner(context, project),
    ];
    if (banners.isEmpty) return null;
    if (banners.length == 1) return banners.first;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: banners,
    );
  }

  Widget? _buildPausedTicketsBanner(
    BuildContext context,
    StudioProjectInfo? project,
  ) {
    if (project == null) return null;
    final dismissed =
        _dismissedPausedIdsByProject[project.id] ?? const <String>{};
    final visible = _pausedTickets
        .where((cr) => !dismissed.contains(cr.id))
        .toList(growable: false);
    if (visible.isEmpty) return null;

    final first = visible.first;
    final firstKey = first.issueKey.trim();
    final message = visible.length == 1
        ? 'Ongoing ticket paused: ${firstKey.isNotEmpty ? '$firstKey — ${first.title}' : first.title}. Click Continue to resume, or dismiss and continue it from the Board.'
        : '${visible.length} ongoing tickets paused (${visible.take(3).map((c) => c.issueKey.trim().isNotEmpty ? c.issueKey.trim() : c.title).join(', ')}${visible.length > 3 ? '…' : ''}). Click Continue or open the Board to resume a specific ticket.';

    return NoticeBanner(
      key: const Key('studio-paused-tickets-banner'),
      tone: AppTone.warning,
      icon: Icons.pause_circle_outline,
      message: message,
      actions: [
        FilledButton.icon(
          key: Key('studio-paused-continue-${first.id}'),
          style: AppButtonStyles.compactFilled(context),
          onPressed: _continuingPausedId != null
              ? null
              : () => unawaited(_continuePausedTicket(project, first)),
          icon: const Icon(Icons.play_arrow, size: 14),
          label: Text(
            visible.length == 1
                ? 'Continue'
                : 'Continue ${firstKey.isNotEmpty ? firstKey : 'latest'}',
          ),
        ),
        if (_controller.activeTab != 'board')
          OutlinedButton(
            key: const Key('studio-paused-open-board'),
            style: AppButtonStyles.compactOutlined(context),
            onPressed: () => _controller.selectTab('board'),
            child: const Text('Open Board'),
          ),
      ],
      onDismiss: () {
        setState(() {
          _dismissedPausedIdsByProject
              .putIfAbsent(project.id, () => <String>{})
              .addAll(visible.map((cr) => cr.id));
        });
      },
    );
  }

  Future<void> _startDirectorChatWithPrompt(String prompt) async {
    final project = _controller.activeProject;
    final client = _controller.client;
    if (project == null || client == null) return;
    final trimmed = prompt.trim();
    final title = trimmed.isEmpty
        ? 'Director chat'
        : (trimmed.length > 48 ? '${trimmed.substring(0, 48)}…' : trimmed);
    try {
      final created = await client.createThread(
        project.id,
        kind: 'director',
        roleId: 'director',
        title: title,
      );
      if (!mounted || _controller.activeProject?.id != project.id) return;
      setState(() {
        _projectThreads = [created, ..._projectThreads];
        _activeThreadByScope['chat'] = created.id;
      });
      _controller.selectTab('chat');
      if (trimmed.isNotEmpty) {
        unawaited(
          _sendInitialDirectorPrompt(client, project.id, created.id, trimmed),
        );
      }
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to start Director chat: $err');
    }
  }

  Future<void> _sendInitialDirectorPrompt(
    StudioApiClient client,
    String projectId,
    String threadId,
    String prompt,
  ) async {
    try {
      await client.sendThreadPrompt(
        projectId,
        threadId,
        prompt: prompt,
        roleId: 'director',
      );
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to send Director prompt: $err');
    }
  }

  Future<void> _createSidebarSession(String scope) async {
    final project = _controller.activeProject;
    final client = _controller.client;
    if (project == null || client == null) return;
    final prefix = studioScopePrefix(scope);
    final defaultRole = scope == 'board' ? 'product-manager' : 'director';
    try {
      final created = await client.createThread(
        project.id,
        kind: defaultRole == 'director' ? 'director' : 'direct_worker',
        roleId: defaultRole,
        title: '${prefix}New session',
      );
      if (!mounted || _controller.activeProject?.id != project.id) return;
      setState(() {
        _projectThreads = [created, ..._projectThreads];
        _activeThreadByScope[scope] = created.id;
      });
      _controller.selectTab(scope);
      if (scope != 'chat') {
        _openDrawerTab(StudioDrawerTab.chat);
      }
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to create session: $err');
    }
  }

  void _selectSidebarSession(String scope, String threadId) {
    setState(() {
      _activeThreadByScope[scope] = threadId;
    });
    _controller.selectTab(scope);
    if (scope != 'chat') {
      _openDrawerTab(StudioDrawerTab.chat);
    }
  }

  Future<void> _compactSidebarSession(
    String scope,
    StudioThreadInfo thread,
  ) async {
    final project = _controller.activeProject;
    final client = _controller.client;
    if (project == null || client == null) return;
    final label = studioDisplayTitleForThread(thread, scope);
    final focus = await showTextPromptDialog(
      context,
      title: 'Compact & new session',
      message: 'Summarize "$label" into saved memory and open a fresh session.',
      label: 'Focus (optional)',
      hintText: 'Preserve decisions, asset notes, or open tasks…',
      confirmLabel: 'Compact & New',
      confirmKey: const Key('studio-confirm-compact-menu-btn'),
      icon: Icons.compress_outlined,
    );
    if (focus == null || !mounted) return;
    try {
      final result = await client.compactAndReplaceThread(
        project.id,
        thread.id,
        focus: focus.isEmpty ? null : focus,
      );
      if (!mounted) return;
      setState(() {
        _projectThreads = [
          result.thread,
          ..._projectThreads.where((t) => t.id != thread.id),
        ];
        _activeThreadByScope[scope] = result.thread.id;
      });
      _controller.selectTab(scope);
      if (scope != 'chat') {
        _openDrawerTab(StudioDrawerTab.chat);
      }
      AppToast.success(
        context,
        result.memorySummary != null
            ? 'Compacted memory into a new session.'
            : 'Created a new session.',
      );
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to compact session: $err');
    }
  }

  Future<void> _deleteSidebarSession(
    String scope,
    StudioThreadInfo thread,
  ) async {
    final project = _controller.activeProject;
    final client = _controller.client;
    if (project == null || client == null) return;
    final label = studioDisplayTitleForThread(thread, scope);
    final action = await showDeleteSessionDialog(
      context,
      title: 'Delete session "$label"?',
      message: 'Delete this session and its saved history, or compact its memory into a new session.',
      deleteLabel: 'Delete',
      compactLabel: 'Compact & New Session',
      deleteKey: const Key('studio-confirm-delete-session-btn'),
      compactKey: const Key('studio-confirm-compact-replace-session-btn'),
    );
    if (action == DeleteSessionAction.cancel || !mounted) return;
    try {
      if (action == DeleteSessionAction.compactAndNew) {
        final result = await client.compactAndReplaceThread(
          project.id,
          thread.id,
        );
        if (!mounted) return;
        setState(() {
          _projectThreads = [
            result.thread,
            ..._projectThreads.where((t) => t.id != thread.id),
          ];
          _activeThreadByScope[scope] = result.thread.id;
        });
        _controller.selectTab(scope);
        if (scope != 'chat') {
          _openDrawerTab(StudioDrawerTab.chat);
        }
        AppToast.success(
          context,
          result.memorySummary != null
              ? 'Compacted memory into a new session.'
              : 'Created a new session.',
        );
        return;
      }
      await client.deleteThread(project.id, thread.id);
      if (!mounted) return;
      setState(() {
        _projectThreads = _projectThreads
            .where((t) => t.id != thread.id)
            .toList(growable: false);
        if (_activeThreadByScope[scope] == thread.id) {
          final remaining = _threadsForScope(scope);
          _activeThreadByScope[scope] = remaining.isNotEmpty
              ? remaining.first.id
              : null;
        }
      });
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to delete session: $err');
    }
  }

  void _handleTranscriptFileTap(String path, int? line) {
    _drawerCtrl.openFileAtLine(
      path,
      line,
      filesKind: StudioDrawerTab.files,
      filesTitle: StudioDrawerTab.files.label,
    );
    widget.chrome.toggleStudioRightRail(open: true);
    if (mounted) setState(() {});
  }

  void _openDrawerTab(StudioDrawerTab kind, {bool allowDuplicate = false}) {
    _drawerCtrl.openKind(
      kind,
      titleBuilder: _titleForDrawerTab,
      allowDuplicate: allowDuplicate,
    );
    widget.chrome.toggleStudioRightRail(open: true);
    if (mounted) setState(() {});
  }

  void _closeDrawerTab(String id) {
    final empty = _drawerCtrl.closeTab(id);
    if (empty) {
      widget.chrome.toggleStudioRightRail(open: false);
    }
    if (mounted) setState(() {});
  }

  bool get _isChatDrawerOpen =>
      widget.chrome.studioRightRailOpen &&
      _drawerCtrl.activeTab?.kind == StudioDrawerTab.chat;

  void _openChatInRightDrawer() {
    if (_controller.activeTab == 'chat') return;
    _openDrawerTab(StudioDrawerTab.chat);
  }

  void _toggleChatInRightDrawer() {
    if (_isChatDrawerOpen) {
      widget.chrome.toggleStudioRightRail(open: false);
      if (mounted) setState(() {});
      return;
    }
    _openChatInRightDrawer();
  }

  void _closeChatTabIfOnChatStage() {
    if (_controller.activeTab != 'chat') return;
    final chatTabIds = _drawerCtrl.tabs
        .where((t) => t.kind == StudioDrawerTab.chat)
        .map((t) => t.id)
        .toList(growable: false);
    if (chatTabIds.isEmpty) return;
    var empty = false;
    for (final id in chatTabIds) {
      empty = _drawerCtrl.closeTab(id);
    }
    if (empty) {
      widget.chrome.toggleStudioRightRail(open: false);
    }
  }

  String? _activeChatContextLabel() {
    final tabId = _controller.activeTab;
    if (tabId == 'chat') return null;
    if (_contextOverrideLabel != null && _contextOverrideLabel!.isNotEmpty) {
      return _contextOverrideLabel;
    }
    if ((tabId == 'files' || tabId == 'asset_preview') &&
        _controller.activeFilePath != null) {
      return 'File · ${_controller.activeFilePath}';
    }
    return _controller.activeTabLabel;
  }

  Widget _buildStudioChatPane(StudioProjectInfo project) {
    final chatScope = _controller.activeTab;
    return StudioChatView(
      key: ValueKey('studio-chat-${project.id}-$chatScope'),
      client: _controller.client,
      project: project,
      surfaceScope: chatScope,
      showThreadBar: false,
      activeThreadId: _activeThreadByScope[chatScope],
      workersOpen:
          widget.chrome.studioRightRailOpen &&
          _drawerCtrl.activeTab?.kind == StudioDrawerTab.workers,
      onThreadCreated: (thread) {
        if (!mounted) return;
        setState(() {
          if (!_projectThreads.any((t) => t.id == thread.id)) {
            _projectThreads = [thread, ..._projectThreads];
          }
          _activeThreadByScope[chatScope] = thread.id;
        });
      },
      onThreadsChanged: () {
        final current = _controller.activeProject;
        if (current != null) {
          unawaited(_loadProjectThreads(current));
        }
      },
      needsReviewRevision: _controller.needsReviewRevision,
      threadsRevision: _controller.threadsRevision,
      workersRevision: _controller.workersRevision,
      providersRevision: _controller.providersRevision.value,
      onReviewStateChanged: _controller.bumpNeedsReviewRevision,
      manifest: _controller.activeManifest,
      bridge: widget.bridge,
      onOpenWorkers: _toggleWorkersDrawer,
      onOpenStudioDefaults: widget.onOpenStudioDefaults,
      onOpenProviders: widget.onOpenProviders,
      onOpenHfModels: widget.onOpenHfModels,
      pickDirectory: _pickDirectory,
      pickFile: widget.pickFile,
      chrome: widget.chrome,
      onOpenFile: _handleTranscriptFileTap,
      activeContextLabel: _activeChatContextLabel(),
      pendingContextPrompt: _pendingContextPrompt,
      pendingContextRoleId: _pendingContextRoleId,
      onClearPendingContextPrompt: () {
        if (!mounted) return;
        setState(() {
          _pendingContextPrompt = null;
          _pendingContextRoleId = null;
        });
      },
      onDismissContext: () {
        if (!mounted) return;
        setState(() => _contextOverrideLabel = null);
      },
      draftStore: widget.draftStore,
    );
  }

  @override
  void initState() {
    super.initState();
    _controller.addListener(_onStudioChanged);
    widget.daemonController.addListener(_syncDaemonClient);
    widget.chrome.onStudioNewProject = () => unawaited(_openTemplateGallery());
    widget.chrome.onStudioRefresh = () => unawaited(_controller.refresh());
    widget.chrome.onStudioOpenSearch = () => unawaited(_openStudioSearch());
    widget.chrome.onStudioOpenProjectSettings = () =>
        unawaited(_openProjectSettings());
    widget.chrome.onStudioToggleTerminal = () =>
        _openDrawerTab(StudioDrawerTab.terminal);
    widget.chrome.onStudioOpenChat = _openChatInRightDrawer;
    widget.chrome.onStudioOpenReview = () =>
        _openDrawerTab(StudioDrawerTab.review);
    widget.chrome.onStudioOpenFiles = () =>
        _openDrawerTab(StudioDrawerTab.files);
    widget.chrome.onStudioOpenWorkers = () =>
        _openDrawerTab(StudioDrawerTab.workers);
    widget.chrome.onStudioOpenRuns = () => _openDrawerTab(StudioDrawerTab.runs);
    widget.chrome.onStudioOpenProjectTab = () =>
        _openDrawerTab(StudioDrawerTab.project);
    widget.chrome.onStudioNavigateTo = (projectId, {tab}) async {
      await _controller.selectProject(projectId, tab: tab);
    };
    _syncDaemonClient();
  }

  Future<void> _renameProjectDialog(StudioProjectInfo item) async {
    final nextName = await showTextPromptDialog(
      context,
      title: 'Rename project',
      label: 'Project name',
      initialValue: item.name,
      confirmLabel: 'Rename',
      icon: Icons.drive_file_rename_outline,
      inputKey: const Key('studio-rename-project-input'),
      confirmKey: const Key('studio-rename-project-confirm'),
      validator: (value) =>
          value.trim().isEmpty ? 'Enter a project name.' : null,
    );
    if (nextName == null || !mounted) return;
    final trimmed = nextName.trim();
    if (trimmed == item.name) return;
    try {
      await _controller.renameProject(item.id, trimmed);
      if (!mounted) return;
      AppToast.success(context, 'Renamed project to "$trimmed".');
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to rename project: $err');
    }
  }

  Future<void> _openProjectSettings([
    StudioSettingsSection initialSection = StudioSettingsSection.constitution,
  ]) async {
    final project = _controller.activeProject;
    if (project == null || !mounted) return;
    await StudioProjectSettingsModal.show(
      context,
      client: _controller.client,
      project: project,
      manifest: _controller.activeManifest,
      initialSection: initialSection,
      onToggleModule: (moduleId) =>
          unawaited(_controller.toggleModule(moduleId)),
      onSaveDefaults: ({provider, model, effort}) =>
          _controller.updateProjectDefaults(
            provider: provider,
            model: model,
            effort: effort,
          ),
      onRenameProject: (name) => _controller.renameProject(project.id, name),
      onOpenStudioDefaults: widget.onOpenStudioDefaults,
      onOpenProviders: widget.onOpenProviders,
      onOpenMcpVault: widget.onOpenStudioMcpVault,
      pickDirectory: _pickDirectory,
      providersRevision: _controller.providersRevision,
    );
  }

  @override
  void didUpdateWidget(covariant StudioModeView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.daemonController != widget.daemonController) {
      oldWidget.daemonController.removeListener(_syncDaemonClient);
      widget.daemonController.addListener(_syncDaemonClient);
      _syncDaemonClient();
    }
  }

  @override
  void dispose() {
    widget.chrome.onStudioNewProject = null;
    widget.chrome.onStudioRefresh = null;
    widget.chrome.onStudioOpenSearch = null;
    widget.chrome.onStudioOpenProjectSettings = null;
    widget.chrome.onStudioToggleTerminal = null;
    widget.chrome.onStudioOpenChat = null;
    widget.chrome.onStudioOpenReview = null;
    widget.chrome.onStudioOpenFiles = null;
    widget.chrome.onStudioOpenWorkers = null;
    widget.chrome.onStudioOpenRuns = null;
    widget.chrome.onStudioOpenProjectTab = null;
    widget.chrome.onStudioNavigateTo = null;
    widget.daemonController.removeListener(_syncDaemonClient);
    _controller.removeListener(_onStudioChanged);
    _assetSearchCtrl.dispose();
    _drawerCtrl.dispose();
    _controller.dispose();
    _ownedClient?.dispose();
    super.dispose();
  }

  Future<void> _openStudioSearch() async {
    final project = _controller.activeProject;
    if (project == null) return;
    final client = _controller.client;
    var openHistory = false;
    final picked = await showDialog<StudioAssetInfo>(
      context: context,
      builder: (dialogContext) => QuickPickDialog<StudioAssetInfo>(
        dialogKey: const Key('studio-search-dialog'),
        searchKey: const Key('studio-search-input'),
        title: 'Search project assets',
        searchHint: 'Search project assets…',
        emptyText: 'No matching assets.',
        items: _controller.assets,
        filter: (a, q) =>
            a.relPath.toLowerCase().contains(q) ||
            a.kind.toLowerCase().contains(q) ||
            a.id.toLowerCase().contains(q),
        titleOf: (a) => a.relPath,
        subtitleOf: (a) => a.kind,
        iconOf: (_) => Icons.perm_media_outlined,
        itemKeyOf: (a) => Key('studio-search-result-${a.id}'),
        footer: client == null
            ? null
            : TapSurface(
                key: const Key('studio-search-open-history'),
                borderRadius: AppRadii.radiusMd,
                onTap: () {
                  openHistory = true;
                  Navigator.of(dialogContext).pop();
                },
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 8,
                  ),
                  child: Row(
                    children: [
                      const Icon(Icons.history, size: 15),
                      const SizedBox(width: 8),
                      Expanded(
                        child: Text(
                          'Search ticket history…',
                          style: TextStyle(
                            fontSize: 13.0,
                            fontWeight: FontWeight.w500,
                            color: AppColors.of(dialogContext).foreground,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
      ),
    );
    if (!mounted) return;
    if (openHistory && client != null) {
      await showDialog<void>(
        context: context,
        builder: (_) =>
            StudioHistorySearchDialog(client: client, projectId: project.id),
      );
      return;
    }
    if (picked != null) {
      _controller.openAsset(picked);
    }
  }

  void _syncDaemonClient() {
    final running = widget.daemonController.isRunning;
    final target = widget.daemonController.validServerTarget;
    if (!running || target == null) {
      if (_backendInitialized ||
          _lastTargetKey != null ||
          _ownedClient != null) {
        _lastTargetKey = null;
        _backendInitialized = false;
        _controller.setClient(null);
        _ownedClient?.dispose();
        _ownedClient = null;
      }
      if (mounted) setState(() {});
      return;
    }
    final key = '${target.baseUri}|${target.authorizationHeader}';
    if (!_backendInitialized || key != _lastTargetKey) {
      _lastTargetKey = key;
      _backendInitialized = true;
      final client =
          widget.clientFactory?.call(target) ?? StudioApiClient(target: target);
      _ownedClient?.dispose();
      _ownedClient = client;
      _controller.setClient(client);
    }
    if (mounted) setState(() {});
  }

  void _onStudioChanged() {
    final project = _controller.activeProject;
    widget.chrome.updateStudio(
      activeProjectId: project?.id,
      activeProjectName: project?.name,
      activeProjectPath: project?.rootPath,
      activeKind: project?.studioKind,
      activeModules: project?.modules ?? const [],
      activeTab: _controller.activeTab,
      activeTabLabel: _controller.activeTabLabel,
    );
    widget.onNavStateChanged?.call();
    _closeChatTabIfOnChatStage();
    if (project == null) {
      _threadsLoadedProjectId = null;
      _threadsLoadedRevision = -1;
      _needsReviewLoadedProjectId = null;
      _needsReviewLoadedRevision = -1;
      _pausedLoadedProjectId = null;
      _pausedLoadedBoardRevision = -1;
      _pausedTickets = const [];
      _migrationReport = null;
      _migrationLoadedProjectId = null;
      _migrationLoadedRevision = -1;
      _gitChanges = const [];
      _gitChangesLoadedProjectId = null;
      _gitChangesLoadedRevision = -1;
      _gitChangesLoadedWorkspaceRevision = -1;
      _projectThreads = const [];
      _activeThreadByScope.clear();
      widget.chrome.updateStudioRuntimeState(
        isRunning: false,
        needsReviewCount: 0,
        clearNeedsReview: true,
      );
    } else {
      if (project.id != _threadsLoadedProjectId) {
        _projectThreads = const [];
        _activeThreadByScope.clear();
        unawaited(_loadProjectThreads(project));
      } else if (_controller.threadsRevision != _threadsLoadedRevision) {
        unawaited(_loadProjectThreads(project));
      }
      if (project.id != _needsReviewLoadedProjectId ||
          _controller.needsReviewRevision != _needsReviewLoadedRevision) {
        unawaited(_loadNeedsReviewCount(project));
      }
      if (project.id != _pausedLoadedProjectId ||
          _controller.boardRevision != _pausedLoadedBoardRevision) {
        unawaited(_loadPausedTickets(project));
      }
      if (project.id != _migrationLoadedProjectId ||
          _controller.projectRevision != _migrationLoadedRevision) {
        unawaited(_loadProjectMigration(project));
      }
      if (project.id != _gitChangesLoadedProjectId ||
          _controller.boardRevision != _gitChangesLoadedRevision ||
          _controller.workspaceRevision != _gitChangesLoadedWorkspaceRevision) {
        unawaited(_loadGitChanges(project));
      }
      _syncStudioIsRunning();
    }
    if (mounted) setState(() {});
  }

  Future<String?> _pickDirectory({String? initialDirectory}) {
    return resolvePickDirectory(widget.pickDirectory)(
      initialDirectory: initialDirectory,
    );
  }

  Future<void> _revealInFileManager(String dirPath) async {
    try {
      if (Platform.isMacOS) {
        await Process.run('open', [dirPath]);
      } else if (Platform.isWindows) {
        await Process.run('explorer', [dirPath]);
      } else {
        await Process.run('xdg-open', [dirPath]);
      }
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Could not open folder: $err');
    }
  }

  Future<void> _openExistingProject() async {
    final picked = await _pickDirectory(
      initialDirectory: _controller.activeProject?.rootPath,
    );
    if (picked == null || picked.isEmpty || !mounted) return;
    try {
      final res = await _controller.openProject(picked);
      if (!mounted) return;
      if (res.project != null) {
        if (res.migration != null) {
          setState(() {
            _migrationReport = res.migration;
            _migrationLoadedProjectId = res.project!.id;
            _migrationLoadedRevision = _controller.projectRevision;
          });
        }
        AppToast.success(context, 'Opened "${res.project!.name}".');
        return;
      }
      if (res.needsSetup) {
        await _openTemplateGallery(
          initialRootPath: res.rootPath,
          initialName: res.suggestedName,
          bannerMessage: 'No studio.jsonc found in this folder. Choose a studio template and modules to set up this project.',
        );
      }
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to open Studio project: $err');
    }
  }

  Future<void> _openTemplateGallery({
    String? initialRootPath,
    String? initialName,
    String? bannerMessage,
  }) async {
    final gitDefaults = await _controller.fetchGitDefaults();
    if (!mounted) return;
    final result = await showDialog<TemplateGalleryResult>(
      context: context,
      builder: (_) => TemplateGalleryDialog(
        templates: _controller.templates,
        pickDirectory: _pickDirectory,
        initialRootPath: initialRootPath,
        initialName: initialName,
        initialGitUserName: gitDefaults.userName,
        initialGitUserEmail: gitDefaults.userEmail,
        bannerMessage: bannerMessage,
        onRefreshToolchains: _controller.fetchHostToolchains,
      ),
    );
    if (result == null || !mounted) return;
    try {
      await _controller.createProject(
        name: result.name,
        rootPath: result.rootPath,
        templateId: result.templateId,
        studioKind: result.studioKind,
        modules: result.modules,
        targetRuntime: result.targetRuntime,
        gitUserName: result.gitUserName,
        gitUserEmail: result.gitUserEmail,
      );
    } catch (err) {
      if (!mounted) return;
      AppToast.error(context, 'Failed to create Studio project: $err');
    }
  }

  Future<void> _confirmUnregister(StudioProjectInfo project) async {
    final confirmed = await showConfirmDialog(
      context,
      title: 'Remove Studio project?',
      message:
          'Remove "${project.name}" from the Studio registry. Workspace files on disk will not be deleted.',
      confirmLabel: 'Remove',
      destructive: true,
    );
    if (!confirmed || !mounted) return;
    await _controller.deleteProject(project.id);
  }

  @override
  Widget build(BuildContext context) {
    final project = _controller.activeProject;
    final drawerTabs = [
      for (final tab in _drawerCtrl.tabs)
        StudioRightTabInstance(id: tab.id, kind: tab.kind, title: tab.title),
    ];

    return ListenableBuilder(
      listenable: widget.chrome,
      builder: (context, _) {
        return WorkbenchScaffold(
          leftOpen: widget.chrome.studioLeftRailOpen,
          leftWidth: widget.chrome.studioLeftWidth,
          leftHandleKey: const Key('studio-left-resize-handle'),
          onLeftWidthChanged: widget.chrome.setStudioLeftWidth,
          leftPane: StudioLeftRail(
            controller: _controller,
            project: project,
            sidebarHeader: widget.sidebarHeader,
            ideLauncher: widget.ideLauncher,
            assetSearchController: _assetSearchCtrl,
            explorerTab: _explorerTab.clamp(0, 1),
            onExplorerTabChanged: (next) =>
                setState(() => _explorerTab = next.clamp(0, 1)),
            gitChanges: _gitChanges,
            onCreateStudioFile: (tpl) =>
                unawaited(_createStudioFileFromTemplate(tpl)),
            threadsForScope: _threadsForScope,
            activeThreadByScope: _activeThreadByScope,
            chatSidebarOpen: _isChatDrawerOpen,
            onNewProject: () => unawaited(_openTemplateGallery()),
            onOpenExistingProject: () => unawaited(_openExistingProject()),
            onRevealFolder: (path) => unawaited(_revealInFileManager(path)),
            onRenameProject: (item) => unawaited(_renameProjectDialog(item)),
            onConfirmRemoveProject: (item) =>
                unawaited(_confirmUnregister(item)),
            onCreateSession: (scope) => unawaited(_createSidebarSession(scope)),
            onSelectSession: _selectSidebarSession,
            onSelectNav: (scope) {
              _controller.selectTab(scope);
              if (scope == 'board') {
                widget.chrome.toggleStudioRightRail(open: false);
              }
            },
            onDeleteSession: (scope, thread) =>
                unawaited(_deleteSidebarSession(scope, thread)),
            onCompactSession: (scope, thread) =>
                unawaited(_compactSidebarSession(scope, thread)),
            onOpenProjectSettings: () => unawaited(_openProjectSettings()),
            onOpenGlobalSettings: widget.onOpenGlobalSettings,
            categoryIconFor: studioCategoryIcon,
          ),
          center: StudioStage(
            controller: _controller,
            project: project,
            topBanner: _buildTopBanners(context, project),
            daemon: StudioDaemonStatus(
              status: widget.daemonController.status,
              running: widget.daemonController.isRunning,
              error: widget.daemonController.lastError,
              studioEnabled: widget.daemonController.statusInfo?.studioEnabled,
            ),
            bridge: widget.bridge,
            chrome: widget.chrome,
            ideLauncher: widget.ideLauncher,
            gitChanges: _gitChanges,
            pickDirectory: _pickDirectory,
            pickFile: widget.pickFile,
            draftStore: widget.draftStore,
            chatPane: project != null && _controller.activeTab == 'chat'
                ? _buildStudioChatPane(project)
                : null,
            chatSidebarOpen: _isChatDrawerOpen,
            chatContext: StudioChatContextBridge(
              pendingPrompt: _pendingContextPrompt,
              pendingRoleId: _pendingContextRoleId,
              overrideLabel: _contextOverrideLabel,
              onAskDirectorWithContext: (contextLabel, {prompt, roleId}) {
                setState(() {
                  _contextOverrideLabel = contextLabel;
                  _pendingContextPrompt = prompt;
                  _pendingContextRoleId = roleId;
                });
                _openChatInRightDrawer();
              },
              onClearPendingPrompt: () {
                if (!mounted) return;
                setState(() {
                  _pendingContextPrompt = null;
                  _pendingContextRoleId = null;
                });
              },
              onDismissContext: () {
                if (!mounted) return;
                setState(() => _contextOverrideLabel = null);
              },
            ),
            navigation: StudioNavigationCallbacks(
              onOpenProviders: widget.onOpenProviders,
              onOpenStudioDefaults: widget.onOpenStudioDefaults,
              onOpenStudioMcpVault: widget.onOpenStudioMcpVault,
              onOpenHfModels: widget.onOpenHfModels,
              onOpenHub: widget.onOpenHub,
            ),
            actions: StudioStageActions(
              onStartDaemon: () =>
                  unawaited(widget.daemonController.startServer()),
              onOpenProject: () => unawaited(_openExistingProject()),
              onNewProject: () => unawaited(_openTemplateGallery()),
              onOpenFolder: (path) => unawaited(_revealInFileManager(path)),
              onToggleChatSidebar: _toggleChatInRightDrawer,
              onOpenFile: _handleTranscriptFileTap,
              onCreateStudioFile: () => unawaited(
                _createStudioFileFromTemplate(studioNewFileTemplates.first),
              ),
              onToggleWorkspaceLock: () => unawaited(_toggleWorkspaceLock()),
              onStartDirectorChat: (prompt) =>
                  unawaited(_startDirectorChatWithPrompt(prompt)),
            ),
          ),
          rightOpen: widget.chrome.studioRightRailOpen && project != null,
          rightWidth: widget.chrome.studioRightWidth,
          rightHandleKey: const Key('studio-right-resize-handle'),
          onRightWidthChanged: widget.chrome.setStudioRightWidth,
          onDismissRightOverlay: () =>
              widget.chrome.toggleStudioRightRail(open: false),
          rightPane: project != null
              ? StudioDrawerPanel(
                  client: _controller.client,
                  bridge: widget.bridge,
                  project: project,
                  manifest: _controller.activeManifest,
                  tabs: drawerTabs,
                  activeTabId: _drawerCtrl.activeTabId,
                  showChatTab: _controller.activeTab != 'chat',
                  chatTabContent: _controller.activeTab != 'chat'
                      ? _buildStudioChatPane(project)
                      : null,
                  onNewChat: _controller.client != null
                      ? () => unawaited(
                          _createSidebarSession(_controller.activeTab),
                        )
                      : null,
                  onSelectTab: (id) {
                    _drawerCtrl.selectTab(id);
                    if (mounted) setState(() {});
                  },
                  onCloseTab: _closeDrawerTab,
                  onNewLauncherTab: () {
                    _drawerCtrl.openLauncher();
                    widget.chrome.toggleStudioRightRail(open: true);
                    if (mounted) setState(() {});
                  },
                  onOpenKind: _openDrawerTab,
                  onNewTerminal: () => _openDrawerTab(
                    StudioDrawerTab.terminal,
                    allowDuplicate: true,
                  ),
                  onOpenFileInDrawer: (path) =>
                      _handleTranscriptFileTap(path, null),
                  fileOpenRequest: _drawerCtrl.fileOpenRequest,
                  onOpenChanges: () => _controller.selectTab('changes'),
                  onOpenBoard: () => _controller.selectTab('board'),
                  ideLauncher: widget.ideLauncher,
                  refreshRevision: _controller.needsReviewRevision,
                  runsRevision: _controller.runsRevision,
                  workspaceRevision: _controller.workspaceRevision,
                  workersRevision: _controller.workersRevision,
                  mcpRevision: _controller.mcpRevision,
                  providersRevision: _controller.providersRevision.value,
                  onNeedsReviewChanged: (nr) =>
                      widget.chrome.updateStudioRuntimeState(
                        needsReviewCount: nr.totalCount,
                        needsReview: nr,
                      ),
                  onToggleModule: (moduleId) =>
                      unawaited(_controller.toggleModule(moduleId)),
                  onSaveDefaults: ({provider, model, effort}) =>
                      _controller.updateProjectDefaults(
                        provider: provider,
                        model: model,
                        effort: effort,
                      ),
                  onOpenStudioDefaults: widget.onOpenStudioDefaults,
                  onOpenProviders: widget.onOpenProviders,
                  onOpenMcpVault: widget.onOpenStudioMcpVault,
                  onOpenProjectSettings: () =>
                      unawaited(_openProjectSettings()),
                  onClose: () =>
                      widget.chrome.toggleStudioRightRail(open: false),
                  terminalKeys: _drawerCtrl.terminalKeys,
                )
              : null,
        );
      },
    );
  }
}
