import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../api/client_factories.dart';
import '../../api/hub_api_client.dart';
import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../daemon/daemon_controller.dart';
import '../../shell/file_ops_service.dart';
import '../../shell/ide_launcher.dart';
import '../../shell/shell_chrome_state.dart';
import '../../shell/shell_overlays.dart';
import '../../ui/pick_directory.dart';
import '../../ui/shared/composer_attachments.dart';
import '../../ui/shared/model_picker_dialog.dart';
import '../../ui/widgets/app_toast.dart';
import '../../ui/widgets/chat_commands.dart';
import '../../ui/widgets/chat_composer_binding.dart';
import '../../ui/widgets/chat_section.dart';
import '../../ui/widgets/composer.dart';
import '../../ui/widgets/composer_draft_store.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/drawer_tab_controller.dart';
import '../../ui/widgets/file_drop_zone.dart';
import '../../ui/widgets/shared_slash_commands.dart';
import '../../ui/widgets/starter_prompts.dart';
import '../../ui/widgets/workbench_scaffold.dart';
import 'hub_chat_canvas.dart';
import 'hub_controller.dart';
import 'hub_dialogs.dart';
import 'hub_drawer_panel.dart';
import 'hub_search_dialog.dart';
import 'hub_worker_card.dart';
import 'hub_workspace_rail.dart';
import 'hub_workspace_settings_dialog.dart';

const List<ChatSlashCommand> _hubSlashCommands = [
  ChatSlashCommand(
    name: '/new',
    args: '[first message]',
    description: 'Start a new conversation',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/compact',
    args: '[focus]',
    description: 'Summarize this conversation',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/cancel',
    description: 'Stop the current task',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/rewind',
    args: '[both|code|conversation]',
    description: 'Rewind the latest turn',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/delete',
    description: 'Delete this conversation',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/mode',
    args: '<ask|auto|plan>',
    description: 'Switch approval mode',
    takesArg: true,
    group: 'Model',
  ),
  ChatSlashCommand(
    name: '/effort',
    args: '<low|medium|high|extrahigh|max>',
    description: 'Set reasoning effort',
    takesArg: true,
    group: 'Model',
  ),
  ChatSlashCommand(
    name: '/model',
    description: 'Choose AI model',
    group: 'Model',
  ),
  ChatSlashCommand(
    name: '/skill',
    args: '<id> [prompt]',
    description: 'Apply a workspace skill to this session',
    takesArg: true,
    group: 'Skills',
  ),
  ChatSlashCommand(
    name: '/skills',
    description: 'Browse and apply workspace skills',
    group: 'Skills',
  ),
  ChatSlashCommand(
    name: '/help',
    description: 'Show available commands and skills',
    group: 'Help',
  ),
];

const Map<String, List<AutocompleteItem>> _hubSlashArgCompletions =
    sharedSlashArgCompletions;

const List<StarterPrompt> _hubStarterPrompts = [
  StarterPrompt(
    icon: Icons.map_outlined,
    title: 'Plan a project',
    prompt: 'Help me break this goal into clear steps and delegate helpers where needed.',
  ),
  StarterPrompt(
    icon: Icons.edit_note_outlined,
    title: 'Organize & draft',
    prompt:
        'Review the files here and draft a clear summary or plan I can share.',
  ),
  StarterPrompt(
    icon: Icons.checklist_outlined,
    title: 'Check progress',
    prompt: 'Summarize recent activity, open tasks, and anything waiting for my approval.',
  ),
  StarterPrompt(
    icon: Icons.schedule_outlined,
    title: 'Set up a routine',
    prompt: 'Suggest a helpful recurring check or daily summary automation for this workspace.',
  ),
];

class HubModeView extends StatefulWidget {
  const HubModeView({
    super.key,
    required this.daemonController,
    this.bridge,
    this.chrome,
    this.clientFactory,
    this.pickDirectory,
    this.ideLauncher,
    this.openAttentionSignal,
    this.onOpenVault,
    this.onOpenProviders,
    this.onOpenHfModels,
    this.onOpenGlobalSettings,
    this.sidebarHeader,
    this.sessionOrder = const <String, List<String>>{},
    this.onReorderSessions,
    this.draftStore,
  });

  final DaemonController daemonController;
  final MeeraiRustBridge? bridge;
  final ShellChromeState? chrome;
  final HubClientFactory? clientFactory;
  final PickDirectoryCallback? pickDirectory;
  final IdeLauncher? ideLauncher;
  final ValueNotifier<int>? openAttentionSignal;
  final VoidCallback? onOpenVault;
  final FutureOr<void> Function(String?)? onOpenProviders;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onOpenGlobalSettings;
  final Widget? sidebarHeader;
  final Map<String, List<String>> sessionOrder;
  final void Function(String groupKey, List<String> orderedIds)?
  onReorderSessions;
  final ComposerDraftStore? draftStore;

  @override
  State<HubModeView> createState() => _HubModeViewState();
}

class _HubModeViewState extends State<HubModeView> {
  late final HubApiClient _apiClient;
  late final HubController _hub;
  late final ChatComposerBinding _composer;
  final DrawerTabController<HubDrawerTab> _drawerCtrl =
      DrawerTabController<HubDrawerTab>(idPrefix: 'hub-tab');
  bool _localDrawerOpen = false;

  TextEditingController get _composerCtrl => _composer.textController;
  FocusNode get _composerFocusNode => _composer.focusNode;
  ScrollController get _scrollCtrl => _composer.scrollController;
  ChatAutocompleteController get _autocomplete => _composer.autocomplete;
  ComposerDraftBinding get _draftBinding => _composer.draft;

  bool get _isDrawerOpen => widget.chrome?.hubRightRailOpen ?? _localDrawerOpen;

  void _setDrawerOpen(bool open) {
    if (widget.chrome != null) {
      widget.chrome!.toggleHubRightRail(open: open);
    } else {
      _localDrawerOpen = open;
    }
  }

  bool _backendInitialized = false;
  bool _sending = false;
  int _lastAttentionSignal = 0;
  int _lastAttentionSyncVersion = 0;
  int _lastComposerFocusTick = 0;
  double _localLeftWidth = 240;
  double _localRightWidth = 520;

  String _computeDraftKey() {
    final ws = _hub.selectedWorkspace ?? 'none';
    final sid = _hub.activeSessionId;
    if (sid != null && sid.isNotEmpty) {
      return 'hub:session:$ws:$sid';
    }
    final agentKey = _hub.selectedAgentId ?? 'assistant';
    return 'hub:new:$ws:$agentKey';
  }

  @override
  void initState() {
    super.initState();
    final target =
        widget.daemonController.validServerTarget ??
        widget.daemonController.localServerTarget;
    _apiClient = widget.clientFactory != null
        ? widget.clientFactory!(target)
        : HubApiClient(target: target, bridge: widget.bridge);
    _hub = HubController(client: _apiClient);
    _hub.addListener(_syncToChrome);
    _composer = ChatComposerBinding(
      store: widget.draftStore ?? ComposerDraftStore.instance,
      bootstrapKey: 'hub:new:none:assistant',
      trackAttachments: true,
      shouldMigrateDraft: (prevKey, nextKey) {
        final ws = _hub.selectedWorkspace ?? 'none';
        final agentKey = _hub.selectedAgentId ?? 'assistant';
        final createdId = _hub.lastCreatedSessionId;
        return createdId != null &&
            prevKey == 'hub:new:$ws:$agentKey' &&
            nextKey == 'hub:session:$ws:$createdId';
      },
      onChanged: _updateAutocomplete,
    );
    _composer.attach(_computeDraftKey());
    widget.daemonController.addListener(_onDaemonChanged);
    _registerChromeCallbacks();
    _lastAttentionSignal = widget.openAttentionSignal?.value ?? 0;
    widget.openAttentionSignal?.addListener(_onAttentionSignal);
    if (widget.daemonController.isRunning) {
      _backendInitialized = true;
      unawaited(_hub.initialize());
    }
  }

  void _onDaemonChanged() {
    final nextTarget = widget.daemonController.validServerTarget;
    if (nextTarget == null) {
      _backendInitialized = false;
      if (mounted) setState(() {});
      return;
    }
    final targetChanged = nextTarget != _apiClient.target;
    if (targetChanged) {
      _apiClient.updateTarget(nextTarget);
    }
    if (widget.daemonController.isRunning) {
      if (!_backendInitialized || targetChanged) {
        _backendInitialized = true;
        unawaited(_hub.initialize());
      }
    } else {
      _backendInitialized = false;
    }
    if (mounted) setState(() {});
  }

  void _clearChromeCallbacks(ShellChromeState? chrome) {
    if (chrome == null) return;
    chrome.onHubRefresh = null;
    chrome.onHubOpenVault = null;
    chrome.onHubToggleAttention = null;
    chrome.onHubNewChat = null;
    chrome.onHubOpenSearch = null;
    chrome.onHubOpenModelPicker = null;
    chrome.onHubCycleMode = null;
    chrome.onHubAckNotification = null;
    chrome.onHubAckAllNotifications = null;
    chrome.onHubClearNotifications = null;
    chrome.onHubDismissNotification = null;
    chrome.onHubOpenNotification = null;
    chrome.onHubNavigateTo = null;
    chrome.onHubOpenWorkspaceSettings = null;
    chrome.onHubOpenWorkspaceSettingsSection = null;
  }

  void _cycleMode() {
    final activeAgent = _hub.activeChatAgent;
    if (activeAgent == null || activeAgent.isOrchestrator) {
      _hub.showNotice('Approval mode for the Assistant is fixed to auto.');
      return;
    }
    if (_hub.activeSessionId == null) {
      _hub.showNotice('Start a conversation before changing mode.');
      return;
    }
    final current = _hub.activeEvents?.approvalMode ?? activeAgent.approvalMode;
    final next = switch (current) {
      'ask' => 'auto',
      'auto' => 'plan',
      _ => 'ask',
    };
    unawaited(_hub.setSessionMode(next));
  }

  void _registerChromeCallbacks() {
    final chrome = widget.chrome;
    if (chrome == null) return;
    chrome.onHubRefresh = () => unawaited(_hub.refreshCurrentWorkspace());
    chrome.onHubOpenVault = () => widget.onOpenVault?.call();
    chrome.onHubToggleAttention = _toggleAttention;
    chrome.onHubNewChat = () => _hub.startNewChat(forOrchestrator: true);
    chrome.onHubOpenSearch = _openSearch;
    chrome.onHubOpenModelPicker = _openModelPicker;
    chrome.onHubCycleMode = _cycleMode;
    chrome.onHubAckNotification = (id) => unawaited(_hub.ackNotification(id));
    chrome.onHubAckAllNotifications = () =>
        unawaited(_hub.ackAllNotifications(allWorkspaces: true));
    chrome.onHubClearNotifications = () =>
        unawaited(_hub.clearNotifications(allWorkspaces: true));
    chrome.onHubDismissNotification = (id) =>
        unawaited(_hub.deleteNotification(id));
    chrome.onHubOpenNotification = (notif) =>
        unawaited(_hub.openNotification(notif));
    chrome.onHubNavigateTo = (workspace, {agentId, sessionId}) async {
      if (_hub.selectedWorkspace != workspace) {
        await _hub.selectWorkspace(workspace);
      }
      if (agentId != null && _hub.selectedAgentId != agentId) {
        await _hub.selectChatAgent(agentId);
      }
      if (sessionId != null && _hub.activeSessionId != sessionId) {
        await _hub.selectThread(sessionId);
      }
    };
    chrome.onHubOpenWorkspaceSettings = () => _openWorkspaceSettings();
    chrome.onHubOpenWorkspaceSettingsSection = (idx) {
      final safeIdx = idx.clamp(0, HubWorkspaceSection.values.length - 1);
      _openWorkspaceSettings(
        initialSection: HubWorkspaceSection.values[safeIdx],
      );
    };
    chrome.addListener(_onChromeChanged);
  }

  void _onChromeChanged() {
    final chrome = widget.chrome;
    if (chrome == null) return;
    if (mounted) setState(() {});
  }

  void _syncToChrome() {
    final pendingNotice = _hub.notice;
    if (pendingNotice != null && pendingNotice.trim().isNotEmpty) {
      _hub.dismissNotice();
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) AppToast.success(context, pendingNotice);
      });
    }
    if (_hub.composerFocusTick != _lastComposerFocusTick) {
      _lastComposerFocusTick = _hub.composerFocusTick;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _composerFocusNode.requestFocus();
      });
    }
    _draftBinding.syncKey(_computeDraftKey());
    if (_hub.attentionSyncVersion != _lastAttentionSyncVersion) {
      _lastAttentionSyncVersion = _hub.attentionSyncVersion;
      widget.daemonController.syncHubPendingCount(_hub.totalAttentionCount);
    }
    final chrome = widget.chrome;
    if (chrome == null) return;
    final activeAgent = _hub.activeChatAgent;
    final activeRun = activeAgent != null
        ? _hub.latestRunForAgent(activeAgent.id)
        : null;
    String? activeChatTitle;
    if (activeAgent != null && !activeAgent.isOrchestrator) {
      activeChatTitle = activeAgent.name;
    } else {
      final sid = _hub.activeSessionId;
      for (final thread in _hub.threads) {
        if (thread.sessionId == sid &&
            (thread.title?.trim().isNotEmpty ?? false)) {
          activeChatTitle = thread.title!.trim();
          break;
        }
      }
      activeChatTitle ??= 'Assistant';
    }
    chrome.updateHub(
      workspacePath: _hub.selectedWorkspace,
      workspaceName: _hub.currentWorkspace?.name,
      activeAgentId: activeAgent?.id,
      activeAgentName: activeAgent?.name,
      activeSessionId: _hub.activeSessionId,
      activeChatTitle: activeChatTitle,
      activeRunState: activeRun?.state,
      attentionCount: _hub.totalAttentionCount,
      notifications: _hub.notifications,
      unreadNotificationCount: _hub.allUnreadNotificationCount,
      inboxItems: _hub.allInboxItems,
      permissionRequests: _hub.allPermissionRequests,
      envRequests: _hub.allEnvRequests,
      metrics: _hub.activeEvents?.metrics ?? const AgentTurnMetrics(),
      context: _hub.activeEvents?.context,
      isRunning: _hub.isSecretaryRunning,
    );
  }

  void _openSearch() {
    if (!mounted) return;
    unawaited(
      showDialog<void>(
        context: context,
        builder: (_) => HubSearchDialog(
          controller: _hub,
          onNewChat: () => _hub.startNewChat(forOrchestrator: true),
          onOpenWorkspaceSettings: (section) => _openWorkspaceSettings(
            initialSection: section ?? HubWorkspaceSection.general,
          ),
          onOpenAttention: () {
            if (!mounted) return;
            _openHubTab(HubDrawerTab.review);
          },
        ),
      ),
    );
  }

  String _titleForHubTab(HubDrawerTab kind, int existingCount) {
    return (kind == HubDrawerTab.terminal && existingCount > 0)
        ? '${kind.label} ${existingCount + 1}'
        : kind.label;
  }

  void _handleTranscriptFileTap(String path, int? line) {
    _drawerCtrl.openFileAtLine(
      path,
      line,
      filesKind: HubDrawerTab.files,
      filesTitle: HubDrawerTab.files.label,
    );
    _setDrawerOpen(true);
    if (mounted) setState(() {});
  }

  void _openHubTab(HubDrawerTab kind, {bool allowDuplicate = false}) {
    _drawerCtrl.openKind(
      kind,
      titleBuilder: _titleForHubTab,
      allowDuplicate: allowDuplicate,
    );
    _setDrawerOpen(true);
    if (mounted) setState(() {});
  }

  void _closeHubTab(String id) {
    final becameEmpty = _drawerCtrl.closeTab(id);
    if (becameEmpty) {
      _setDrawerOpen(false);
    }
    if (mounted) setState(() {});
  }

  void _closeDrawer() {
    _setDrawerOpen(false);
    if (mounted) setState(() {});
  }

  void _toggleAttention() {
    if (_isDrawerOpen && _drawerCtrl.activeTab?.kind == HubDrawerTab.review) {
      _closeDrawer();
      return;
    }
    _openHubTab(HubDrawerTab.review);
  }

  void _toggleDrawer() {
    _setDrawerOpen(!_isDrawerOpen);
    if (mounted) setState(() {});
  }

  List<ChatSkillItem> _skillItems() => _hub.workspaceSkills
      .map(
        (s) => ChatSkillItem(
          id: s.id,
          description: s.description,
          source: s.source,
          modelInvocable: s.modelInvocable,
          relPath: s.relPath,
        ),
      )
      .toList(growable: false);

  void _updateAutocomplete() {
    _autocomplete.updateFromText(
      _composerCtrl.value,
      commands: _hubSlashCommands,
      skills: _skillItems(),
      files: _hub.workspaceFiles,
      argCompletions: _hubSlashArgCompletions,
    );
  }

  @override
  void didUpdateWidget(covariant HubModeView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.draftStore != widget.draftStore) {
      _draftBinding.updateStore(
        widget.draftStore ?? ComposerDraftStore.instance,
        _computeDraftKey(),
      );
    }
    if (oldWidget.openAttentionSignal != widget.openAttentionSignal) {
      oldWidget.openAttentionSignal?.removeListener(_onAttentionSignal);
      _lastAttentionSignal = widget.openAttentionSignal?.value ?? 0;
      widget.openAttentionSignal?.addListener(_onAttentionSignal);
    }
    if (oldWidget.daemonController != widget.daemonController) {
      oldWidget.daemonController.removeListener(_onDaemonChanged);
      widget.daemonController.addListener(_onDaemonChanged);
      _onDaemonChanged();
    }
    if (oldWidget.chrome != widget.chrome) {
      oldWidget.chrome?.removeListener(_onChromeChanged);
      _clearChromeCallbacks(oldWidget.chrome);
      _registerChromeCallbacks();
    }
  }

  @override
  void dispose() {
    widget.daemonController.removeListener(_onDaemonChanged);
    widget.openAttentionSignal?.removeListener(_onAttentionSignal);
    widget.chrome?.removeListener(_onChromeChanged);
    _clearChromeCallbacks(widget.chrome);
    _hub.removeListener(_syncToChrome);
    _draftBinding.detach();
    _composer.dispose();
    _drawerCtrl.dispose();
    _hub.dispose();
    _apiClient.close();
    super.dispose();
  }

  void _onAttentionSignal() {
    final current = widget.openAttentionSignal?.value ?? 0;
    if (current != _lastAttentionSignal) {
      _lastAttentionSignal = current;
      if (mounted) {
        _openHubTab(HubDrawerTab.review);
      }
    }
  }

  void _addAttachments(Iterable<String> paths) {
    if (_draftBinding.addAttachments(paths) && mounted) {
      setState(() {});
    }
  }

  void _removeAttachment(String path) {
    if (_draftBinding.removeAttachment(path) && mounted) {
      setState(() {});
    }
  }

  Future<void> _attachImages() async {
    _addAttachments(await pickComposerImagePaths());
  }

  Future<void> _attachFile() async {
    final picked = await pickComposerFilePath();
    if (picked != null) {
      _addAttachments([picked]);
    }
  }

  Future<void> _attachFolder() async {
    final picked = await pickComposerFolderPath(
      pickDirectory: widget.pickDirectory,
      initialDirectory: _hub.currentWorkspace?.workspace,
    );
    if (picked != null) {
      _addAttachments([picked]);
    }
  }

  Future<void> _send() async {
    if (_sending || !widget.daemonController.isRunning) return;
    final submittedText = _composerCtrl.text;
    final sentDraftKey = _draftBinding.activeKey;
    final text = submittedText.trim();
    if (text.isEmpty && _draftBinding.attachments.isEmpty) return;

    _autocomplete.clear();
    setState(() => _sending = true);

    try {
      if (text.startsWith('/')) {
        await _handleSlashCommand(text, submittedText);
        return;
      }

      final pendingAttachments = List<String>.of(_draftBinding.attachments);
      final parsed = parseSkillMentions(
        text,
        _hub.workspaceSkills.map((s) => s.id),
      );
      if (parsed.skillIds.isNotEmpty) {
        for (final skillId in parsed.skillIds) {
          final applied = await _hub.applySkillToActiveSession(skillId);
          if (!applied) return;
        }
        if (parsed.cleanedPrompt.isEmpty && pendingAttachments.isEmpty) {
          _clearIfUnchanged(submittedText);
          return;
        }
      }

      final encodedAttachments = pendingAttachments.isEmpty
          ? const <Map<String, dynamic>>[]
          : await encodeComposerAttachments(pendingAttachments);
      final promptToSend = parsed.skillIds.isNotEmpty
          ? parsed.cleanedPrompt
          : text;
      final display = parsed.skillIds.isNotEmpty
          ? parsed.displayText
          : (text.isEmpty ? null : text);

      final ok = await _hub.sendMessage(
        promptToSend,
        display: display,
        attachments: encodedAttachments,
      );
      if (ok && mounted) {
        _draftBinding.clearIfUnchanged(
          submittedText,
          draftKey: sentDraftKey,
          removeAttachments: pendingAttachments,
        );
        setState(() {});
      }
      if (ok) {
        scrollChatToBottom(_scrollCtrl);
      }
    } finally {
      if (mounted) {
        setState(() => _sending = false);
      }
    }
  }

  void _clearIfUnchanged(String submittedText) {
    if (mounted) {
      _draftBinding.clearIfUnchanged(submittedText);
    }
  }

  Future<void> _handleSlashCommand(String raw, String submittedText) async {
    final parts = raw.split(RegExp(r'\s+'));
    final cmd = parts.first.toLowerCase();
    final arg = parts.length > 1 ? parts.sublist(1).join(' ').trim() : '';

    switch (cmd) {
      case '/new':
        final created = await _hub.createNewChat(
          agentId: _hub.activeChatAgent?.isTerminated == true
              ? null
              : _hub.selectedAgentId,
        );
        if (arg.isEmpty) {
          if (created != null) _clearIfUnchanged(submittedText);
          return;
        }
        if (created == null) return;
        final ok = await _hub.sendMessage(arg);
        if (ok) {
          _clearIfUnchanged(submittedText);
        }
        return;
      case '/compact':
        if (_hub.activeSessionId == null) {
          _hub.showNotice('Start a conversation before compacting.');
          return;
        }
        _clearIfUnchanged(submittedText);
        await _hub.compactActiveSession(focus: arg.isEmpty ? null : arg);
        return;
      case '/cancel':
        if (_hub.activeSessionId == null) {
          _hub.showNotice('No active conversation to stop.');
          return;
        }
        _clearIfUnchanged(submittedText);
        await _hub.cancelActiveRun();
        return;
      case '/mode':
        final activeAgent = _hub.activeChatAgent;
        if (activeAgent == null || activeAgent.isOrchestrator) {
          _hub.showNotice('Approval mode for the Assistant is fixed to auto.');
          _clearIfUnchanged(submittedText);
          return;
        }
        if (_hub.activeSessionId == null) {
          _hub.showNotice('Start a conversation before changing mode.');
          return;
        }
        final mode = arg.toLowerCase();
        if (mode.isEmpty) {
          _hub.showNotice('Usage: /mode ask | auto | plan');
          return;
        }
        if (!const {'ask', 'auto', 'plan'}.contains(mode)) {
          _hub.showError('Unknown mode "$arg". Use ask, auto, or plan.');
          return;
        }
        _clearIfUnchanged(submittedText);
        await _hub.setSessionMode(mode);
        return;
      case '/effort':
        final normalized = normalizeEffortWire(arg);
        if (normalized == null ||
            !const {
              'low',
              'medium',
              'high',
              'extrahigh',
              'max',
            }.contains(normalized)) {
          _hub.showNotice(
            'Usage: /effort low | medium | high | extrahigh | max',
          );
          return;
        }
        _clearIfUnchanged(submittedText);
        await _hub.setSessionSampling(effort: normalized);
        return;
      case '/model':
        _clearIfUnchanged(submittedText);
        _openModelPicker();
        return;
      case '/delete':
        final sid = _hub.activeSessionId;
        if (sid == null) {
          _hub.showNotice('No active conversation to delete.');
          return;
        }
        _clearIfUnchanged(submittedText);
        await _confirmDeleteActiveThread(sid);
        return;
      case '/skill':
        if (arg.isEmpty) {
          _clearIfUnchanged(submittedText);
          if (!mounted) return;
          await showSkillsPickerDialog(
            context,
            skills: _skillItems(),
            onApplySkill: (skill) =>
                unawaited(_hub.applySkillToActiveSession(skill.id)),
          );
          return;
        }
        final spaceIdx = arg.indexOf(RegExp(r'\s'));
        final skillId = spaceIdx == -1 ? arg : arg.substring(0, spaceIdx);
        final trailing = spaceIdx == -1 ? '' : arg.substring(spaceIdx).trim();
        final applied = await _hub.applySkillToActiveSession(skillId);
        if (!applied) return;
        if (trailing.isEmpty) {
          _clearIfUnchanged(submittedText);
          return;
        }
        final ok = await _hub.sendMessage(trailing, display: raw);
        if (ok) _clearIfUnchanged(submittedText);
        return;
      case '/skills':
        _clearIfUnchanged(submittedText);
        if (!mounted) return;
        await showSkillsPickerDialog(
          context,
          skills: _skillItems(),
          onApplySkill: (skill) =>
              unawaited(_hub.applySkillToActiveSession(skill.id)),
        );
        return;
      case '/help':
        _clearIfUnchanged(submittedText);
        if (!mounted) return;
        await showChatHelpDialog(
          context,
          title: 'Commands & Skills',
          commands: _hubSlashCommands,
          skills: _skillItems(),
          onPickCommand: (picked) {
            if (picked.takesArg) {
              _draftBinding.replaceText(
                picked.insertText,
                focusNode: _composerFocusNode,
              );
            } else {
              unawaited(_handleSlashCommand(picked.name, picked.name));
            }
          },
          onApplySkill: (skill) =>
              unawaited(_hub.applySkillToActiveSession(skill.id)),
        );
        return;
      case '/rewind':
        final sid = _hub.activeSessionId;
        if (sid == null) {
          _hub.showNotice('Start a conversation before rewinding.');
          return;
        }
        final scope = arg.isEmpty ? 'both' : arg.toLowerCase();
        if (!const {'both', 'code', 'conversation'}.contains(scope)) {
          _hub.showError('Usage: /rewind [both|code|conversation]');
          return;
        }
        final turnId = _hub.latestRewindTurnId(sid);
        if (turnId == null || turnId.isEmpty) {
          _hub.showError('No rewindable turn found in this conversation.');
          return;
        }
        if (!mounted) return;
        final scopeLabel = switch (scope) {
          'code' => 'code changes only',
          'conversation' => 'conversation only',
          _ => 'code changes and conversation',
        };
        final confirmed = await showConfirmDialog(
          context,
          title: 'Rewind latest turn?',
          message: 'Undo the latest turn ($scopeLabel)?',
          confirmLabel: 'Rewind',
        );
        if (!confirmed || !mounted) return;
        final restored = await _hub.rewindActiveSession(turnId, scope: scope);
        if (!mounted) return;
        if (restored != null && restored.isNotEmpty) {
          _draftBinding.replaceText(restored);
        } else {
          _clearIfUnchanged(submittedText);
        }
        return;
      default:
        _hub.showError(
          'Unknown command "$cmd". Type /help to see available commands.',
        );
        return;
    }
  }

  Future<void> _confirmDeleteActiveThread(String sessionId) async {
    final activeAgent = _hub.activeChatAgent;
    final isWorker = activeAgent != null && !activeAgent.isOrchestrator;
    final wt = activeAgent?.workerType?.trim() ?? '';
    String title = 'this conversation';
    for (final t in _hub.threads) {
      if (t.sessionId == sessionId && (t.title?.trim().isNotEmpty == true)) {
        title = t.title!.trim();
        break;
      }
    }
    final choice = await showHubRemoveSessionDialog(
      context,
      title: title,
      isWorker: isWorker,
      workerRoleLabel: wt.isNotEmpty ? friendlyWorkerRole(wt) : 'Worker',
      workerScope: (isWorker && wt.isNotEmpty) ? 'worker_type:$wt' : null,
    );
    if (choice == null) return;
    if (choice.action == HubRemoveSessionAction.summarizeAndDelete) {
      await _hub.summarizeAndDeleteThread(
        sessionId,
        focus: choice.focus,
        scope: choice.scope,
      );
    } else {
      await _hub.deleteThread(sessionId);
    }
  }

  void _openModelPicker() {
    final events = _hub.activeEvents;
    final ws = _hub.currentWorkspace;
    unawaited(
      showModelPickerDialog(
        context,
        catalogApi: _apiClient,
        activeProvider: events?.provider ?? ws?.defaultProvider,
        activeModel: events?.model ?? ws?.defaultModel,
        activeEffort: events?.effort ?? ws?.defaultEffort,
        activeTemperature: events?.temperature,
        providersButtonLabel: 'Configure Hub Providers',
        onSelectModel: (provider, model) {
          final latestEvents = _hub.activeEvents;
          final latestWs = _hub.currentWorkspace;
          return _hub.setSessionModel(
            provider,
            model,
            effort: latestEvents?.effort ?? latestWs?.defaultEffort,
            temperature: latestEvents?.temperature,
          );
        },
        onChangeEffort: (effort) => _hub.setSessionSampling(effort: effort),
        onChangeTemperature: (temp) =>
            _hub.setSessionSampling(temperature: temp, updateTemperature: true),
        onOpenHfModels: widget.onOpenHfModels,
        pickDirectory: widget.pickDirectory,
        onOpenProviders: (providerId) {
          return widget.onOpenProviders?.call(providerId);
        },
      ),
    );
  }

  void _openWorkspaceSettings({
    HubWorkspaceSection initialSection = HubWorkspaceSection.general,
  }) {
    showDialog<void>(
      context: context,
      builder: (_) => HubWorkspaceSettingsDialog(
        controller: _hub,
        initialSection: initialSection,
      ),
    );
  }

  Future<void> _openCreateWorkspace() async {
    await showDialog<bool>(
      context: context,
      builder: (_) => CreateWorkspaceWizardDialog(
        controller: _hub,
        pickDirectory: resolvePickDirectory(widget.pickDirectory),
      ),
    );
  }

  Future<void> _openAddFolder() async {
    final picked = await resolvePickDirectory(widget.pickDirectory)();
    if (picked != null && picked.isNotEmpty) {
      await _hub.registerWorkspace(picked);
    }
  }

  @override
  Widget build(BuildContext context) {
    final leftRailOpen = widget.chrome?.hubLeftRailOpen ?? true;
    final leftWidth = widget.chrome?.hubLeftWidth ?? _localLeftWidth;
    final rightWidth = widget.chrome?.hubRightWidth ?? _localRightWidth;
    final drawerTabs = [
      for (final tab in _drawerCtrl.tabs)
        HubRightTabInstance(id: tab.id, kind: tab.kind, title: tab.title),
    ];

    return ListenableBuilder(
      listenable: _hub,
      builder: (context, _) {
        final activeAgent = _hub.activeChatAgent;
        final rightOpen = _isDrawerOpen;
        final ready = widget.daemonController.isRunning;

        final center = HubChatCanvas(
          hub: _hub,
          ready: ready,
          sending: _sending,
          bridge: widget.bridge,
          composer: _composer,
          starterPrompts: _hubStarterPrompts,
          drawerOpen: rightOpen,
          activeDrawerKind: _drawerCtrl.activeTab?.kind,
          actions: HubCanvasActions(
            onToggleDrawer: _toggleDrawer,
            onOpenWorkspaceSettings: (section) =>
                _openWorkspaceSettings(initialSection: section),
            onOpenCreateWorkspace: () => unawaited(_openCreateWorkspace()),
            onOpenAddFolder: () => unawaited(_openAddFolder()),
            onTranscriptFileTap: _handleTranscriptFileTap,
            onApplyStarter: _applyStarterPrompt,
            onSend: () => unawaited(_send()),
            onAttachImages: () => unawaited(_attachImages()),
            onAttachFile: () => unawaited(_attachFile()),
            onAttachFolder: () => unawaited(_attachFolder()),
            onRemoveAttachment: _removeAttachment,
            onOpenDiagnose: _openDiagnoseModal,
            onOpenModelPicker: _openModelPicker,
            onSteerQueued: (run) => unawaited(_hub.steerQueuedRun(run.id)),
            onEditQueued: (run) {
              _draftBinding.replaceText(
                run.prompt,
                focusNode: _composerFocusNode,
              );
              unawaited(_hub.deleteRun(run.id));
            },
            onRemoveQueued: (run) => unawaited(_hub.deleteRun(run.id)),
          ),
        );

        return WorkbenchScaffold(
          leftOpen: leftRailOpen,
          leftWidth: leftWidth,
          leftHandleKey: const Key('hub-left-resize-handle'),
          onLeftWidthChanged: (w) {
            if (widget.chrome != null) {
              widget.chrome!.setHubLeftWidth(w);
            } else {
              setState(() => _localLeftWidth = w);
            }
          },
          leftPane: HubWorkspaceRail(
            controller: _hub,
            header: widget.sidebarHeader,
            enabled: ready,
            onOpenSettings: (section) => _openWorkspaceSettings(
              initialSection: section ?? HubWorkspaceSection.general,
            ),
            onOpenFiles: () => _openHubTab(HubDrawerTab.files),
            onRevealFolder: (path) =>
                unawaited(DesktopFileOpsService().revealInFileManager(path)),
            onOpenGlobalSettings: widget.onOpenGlobalSettings,
            pickDirectory: resolvePickDirectory(widget.pickDirectory),
            sessionOrder: widget.sessionOrder,
            onReorderSessions: widget.onReorderSessions,
          ),
          center: FileDropTarget(
            backgroundKey: const Key('hub-thread-drop-bg'),
            overlayKey: const Key('hub-file-drop-overlay'),
            visual: FileDropVisual.background,
            enabled: ready && _hub.currentWorkspace != null,
            priority: 5,
            isFallback: true,
            onFilesDropped: _addAttachments,
            child: center,
          ),
          rightOpen: rightOpen,
          rightWidth: rightWidth,
          rightHandleKey: const Key('hub-right-resize-handle'),
          onRightWidthChanged: (w) {
            if (widget.chrome != null) {
              widget.chrome!.setHubRightWidth(w);
            } else {
              setState(() => _localRightWidth = w);
            }
          },
          onDismissRightOverlay: _closeDrawer,
          rightPane: (!rightOpen && _drawerCtrl.tabs.isEmpty)
              ? null
              : HubDrawerPanel(
                  controller: _hub,
                  activeAgent: activeAgent,
                  tabs: drawerTabs,
                  activeTabId: _drawerCtrl.activeTabId,
                  onSelectTab: (id) {
                    _drawerCtrl.selectTab(id);
                    if (mounted) setState(() {});
                  },
                  onCloseTab: _closeHubTab,
                  onNewLauncherTab: () {
                    _drawerCtrl.openLauncher();
                    _setDrawerOpen(true);
                    if (mounted) setState(() {});
                  },
                  onOpenKind: _openHubTab,
                  onNewTerminal: () =>
                      _openHubTab(HubDrawerTab.terminal, allowDuplicate: true),
                  onOpenFileInDrawer: (path) =>
                      _handleTranscriptFileTap(path, null),
                  fileOpenRequest: _drawerCtrl.fileOpenRequest,
                  onClose: _closeDrawer,
                  bridge: widget.bridge,
                  terminalKeys: _drawerCtrl.terminalKeys,
                  ideLauncher: widget.ideLauncher,
                ),
        );
      },
    );
  }

  void _applyStarterPrompt(StarterPrompt prompt) {
    _draftBinding.replaceText(prompt.prompt, focusNode: _composerFocusNode);
  }

  void _openDiagnoseModal() {
    final activeAgent = _hub.activeChatAgent;
    final activeRun = activeAgent != null
        ? _hub.latestRunForAgent(activeAgent.id)
        : null;
    final catalog = _hub.providersCatalog;
    final events = _hub.activeEvents;
    final resolvedProvider = activeAgent?.provider ?? events?.provider;
    final resolvedModel = activeAgent?.model ?? events?.model;
    ProviderSummary? providerSummary;
    if (resolvedProvider != null && catalog != null) {
      for (final p in catalog.providers) {
        if (p.id == resolvedProvider) {
          providerSummary = p;
          break;
        }
      }
    }
    unawaited(
      showDiagnoseDialog(
        context,
        title: 'Hub diagnostics',
        subtitle: activeAgent?.name,
        metrics: events?.metrics ?? const AgentTurnMetrics(),
        contextBreakdown: events?.context,
        isRunning: _hub.isSecretaryRunning,
        extraRows: [if (activeRun != null) ('Run state', activeRun.state)],
        providerInfo: ProviderInfo(
          provider: resolvedProvider,
          model: resolvedModel,
          baseUrl: providerSummary?.baseUrl,
          adapter: providerSummary?.adapter,
        ),
      ),
    );
  }
}
