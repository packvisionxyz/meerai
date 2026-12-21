import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../../api/hub_api_client.dart';
import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../daemon/daemon_controller.dart';
import '../../shell/meerai_shell.dart';
import '../../shell/shell_chrome_state.dart';
import '../../shell/shell_overlays.dart';
import '../../theme/app_theme.dart';
import '../../ui/settings_window.dart';
import '../../ui/shared/model_picker_dialog.dart';
import '../../ui/widgets/activity_row.dart';
import '../../ui/widgets/brand_mark.dart';
import '../../ui/widgets/chat_scroll.dart';
import '../../ui/widgets/composer.dart';
import '../../ui/widgets/composer_model_indicator.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/app_divider.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/file_drop_zone.dart';
import '../../ui/widgets/form_dialog.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/popup_menu.dart';
import '../../ui/widgets/resizable_pane.dart';
import '../../ui/widgets/starter_prompts.dart';
import '../../ui/widgets/tap_surface.dart';
import '../../ui/widgets/timeline_grouper.dart';
import '../../ui/widgets/transcript.dart';
import '../../ui/widgets/workbench_header.dart';
import 'hub_agent_inspector.dart';
import 'hub_attention_drawer.dart';
import 'hub_controller.dart';
import 'hub_dialogs.dart';
import 'hub_inline_cards.dart';
import 'hub_search_dialog.dart';
import 'hub_workspace_rail.dart';
import 'hub_workspace_settings_dialog.dart';

const List<(String cmd, String description)> _hubSlashCommands = [
  ('/new', 'Start a new conversation ([first message])'),
  ('/compact', 'Summarize this conversation ([focus])'),
  ('/cancel', 'Stop the current task'),
  ('/mode', 'Switch approval mode (ask | auto | plan)'),
  ('/effort', 'Set reasoning effort (low | medium | high | extrahigh | max)'),
  ('/model', 'Choose AI model'),
  ('/rewind', 'Rewind the latest turn ([both|code|conversation])'),
  ('/delete', 'Delete this conversation'),
  ('/help', 'Show available commands'),
];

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
    this.openAttentionSignal,
    this.onOpenVault,
    this.onOpenProviders,
    this.onOpenHfModels,
    this.onOpenGlobalSettings,
    this.sidebarHeader,
    this.sessionOrder = const <String, List<String>>{},
    this.onReorderSessions,
  });

  final DaemonController daemonController;
  final MeeraiRustBridge? bridge;
  final ShellChromeState? chrome;
  final HubClientFactory? clientFactory;
  final PickDirectoryCallback? pickDirectory;
  final ValueNotifier<int>? openAttentionSignal;
  final VoidCallback? onOpenVault;
  final FutureOr<void> Function(String?)? onOpenProviders;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onOpenGlobalSettings;
  final Widget? sidebarHeader;
  final Map<String, List<String>> sessionOrder;
  final void Function(String groupKey, List<String> orderedIds)?
  onReorderSessions;

  @override
  State<HubModeView> createState() => _HubModeViewState();
}

class _HubModeViewState extends State<HubModeView> {
  late final HubApiClient _apiClient;
  late final HubController _hub;
  final TextEditingController _composerCtrl = TextEditingController();
  final FocusNode _composerFocusNode = FocusNode();
  final ScrollController _scrollCtrl = ScrollController();

  bool _attentionOpen = false;
  bool _inspectorOpen = false;
  HubInspectorTab _inspectorTab = HubInspectorTab.sessions;
  bool _backendInitialized = false;
  bool _sending = false;
  int _lastAttentionSignal = 0;
  int _lastComposerFocusTick = 0;
  List<AutocompleteItem> _autocompleteItems = const [];
  final List<String> _attachments = [];
  double _localLeftWidth = 240;
  double _localRightWidth = 360;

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
    _composerCtrl.addListener(_onComposerChanged);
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
        unawaited(_hub.ackAllNotifications());
    chrome.onHubClearNotifications = () => unawaited(_hub.clearNotifications());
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
    if (chrome.hubRightRailOpen != _attentionOpen && mounted) {
      setState(() {
        _attentionOpen = chrome.hubRightRailOpen;
        if (_attentionOpen) _inspectorOpen = false;
      });
    } else if (mounted) {
      setState(() {});
    }
  }

  void _syncToChrome() {
    if (_hub.composerFocusTick != _lastComposerFocusTick) {
      _lastComposerFocusTick = _hub.composerFocusTick;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _composerFocusNode.requestFocus();
      });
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
      notifications: _hub.workspaceNotifications,
      unreadNotificationCount: _hub.unreadNotificationCount,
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
            setState(() => _attentionOpen = true);
            widget.chrome?.toggleHubRightRail(open: true);
          },
        ),
      ),
    );
  }

  void _toggleAttention() {
    final next = !_attentionOpen;
    setState(() {
      _attentionOpen = next;
      if (next) _inspectorOpen = false;
    });
    widget.chrome?.toggleHubRightRail(open: next);
  }

  void _closeAttention() {
    setState(() => _attentionOpen = false);
    widget.chrome?.toggleHubRightRail(open: false);
  }

  void _openInspectorTab(HubInspectorTab tab) {
    setState(() {
      if (_inspectorOpen && _inspectorTab == tab) {
        _inspectorOpen = false;
      } else {
        _inspectorOpen = true;
        _inspectorTab = tab;
        _attentionOpen = false;
        widget.chrome?.toggleHubRightRail(open: false);
      }
    });
  }

  void _closeInspector() {
    setState(() => _inspectorOpen = false);
  }

  void _onComposerChanged() {
    final text = _composerCtrl.text;
    if (text.startsWith('/') && !text.contains(' ')) {
      final q = text.toLowerCase();
      setState(() {
        _autocompleteItems = _hubSlashCommands
            .where((entry) => entry.$1.startsWith(q))
            .map(
              (entry) => AutocompleteItem(
                title: entry.$1,
                subtitle: entry.$2,
                insertText: '${entry.$1} ',
                icon: Icons.terminal,
              ),
            )
            .toList(growable: false);
      });
    } else if (_autocompleteItems.isNotEmpty) {
      setState(() => _autocompleteItems = const []);
    }
  }

  @override
  void didUpdateWidget(covariant HubModeView oldWidget) {
    super.didUpdateWidget(oldWidget);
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
    _composerCtrl.removeListener(_onComposerChanged);
    _composerCtrl.dispose();
    _composerFocusNode.dispose();
    _scrollCtrl.dispose();
    _hub.dispose();
    _apiClient.close();
    super.dispose();
  }

  void _onAttentionSignal() {
    final current = widget.openAttentionSignal?.value ?? 0;
    if (current != _lastAttentionSignal) {
      _lastAttentionSignal = current;
      if (mounted) {
        setState(() => _attentionOpen = true);
        widget.chrome?.toggleHubRightRail(open: true);
      }
    }
  }

  void _addAttachments(Iterable<String> paths) {
    var changed = false;
    for (final raw in paths) {
      final path = raw.trim();
      if (path.isNotEmpty && !_attachments.contains(path)) {
        _attachments.add(path);
        changed = true;
      }
    }
    if (changed && mounted) {
      setState(() {});
    }
  }

  void _removeAttachment(String path) {
    if (_attachments.remove(path) && mounted) {
      setState(() {});
    }
  }

  Future<void> _attachImages() async {
    const group = XTypeGroup(
      label: 'Images',
      extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'svg'],
    );
    final files = await openFiles(acceptedTypeGroups: const [group]);
    _addAttachments(files.map((file) => file.path));
  }

  Future<void> _attachFile() async {
    final file = await openFile();
    if (file != null) {
      _addAttachments([file.path]);
    }
  }

  Future<void> _attachFolder() async {
    final initialDirectory = _hub.currentWorkspace?.workspace;
    final picked = widget.pickDirectory != null
        ? await widget.pickDirectory!(initialDirectory: initialDirectory)
        : await getDirectoryPath(initialDirectory: initialDirectory);
    if (picked != null) {
      _addAttachments([picked]);
    }
  }

  Future<List<Map<String, dynamic>>> _encodeAttachments(
    List<String> paths,
  ) async {
    final out = <Map<String, dynamic>>[];
    for (final path in paths) {
      final isDir = FileSystemEntity.isDirectorySync(path);
      if (isDir) {
        out.add({'path': path, 'kind': 'dir'});
        continue;
      }
      final lower = path.toLowerCase();
      final mime = lower.endsWith('.png')
          ? 'image/png'
          : (lower.endsWith('.jpg') || lower.endsWith('.jpeg'))
          ? 'image/jpeg'
          : lower.endsWith('.webp')
          ? 'image/webp'
          : lower.endsWith('.gif')
          ? 'image/gif'
          : null;
      if (mime != null) {
        try {
          final bytes = await File(path).readAsBytes();
          if (bytes.length <= 10 * 1024 * 1024) {
            out.add({
              'path': path,
              'kind': 'file',
              'imageBase64': base64Encode(bytes),
              'mimeType': mime,
            });
            continue;
          }
        } catch (_) {}
      }
      out.add({'path': path, 'kind': 'file'});
    }
    return out;
  }

  Future<void> _send() async {
    if (_sending || !widget.daemonController.isRunning) return;
    final submittedText = _composerCtrl.text;
    final text = submittedText.trim();
    if (text.isEmpty && _attachments.isEmpty) return;

    setState(() {
      _sending = true;
      _autocompleteItems = const [];
    });

    try {
      if (text.startsWith('/')) {
        await _handleSlashCommand(text, submittedText);
        return;
      }

      final pendingAttachments = List<String>.of(_attachments);
      final encodedAttachments = pendingAttachments.isEmpty
          ? const <Map<String, dynamic>>[]
          : await _encodeAttachments(pendingAttachments);
      final display = text.isEmpty ? null : text;

      final ok = await _hub.sendMessage(
        text,
        display: display,
        attachments: encodedAttachments,
      );
      if (ok && mounted) {
        if (_composerCtrl.text == submittedText) {
          _composerCtrl.clear();
        }
        setState(() {
          _attachments.removeWhere(pendingAttachments.contains);
        });
      }
      if (ok && _scrollCtrl.positions.length == 1) {
        unawaited(
          _scrollCtrl.animateTo(
            _scrollCtrl.position.maxScrollExtent,
            duration: const Duration(milliseconds: 180),
            curve: Curves.easeOut,
          ),
        );
      }
    } finally {
      if (mounted) {
        setState(() => _sending = false);
      }
    }
  }

  void _clearIfUnchanged(String submittedText) {
    if (mounted && _composerCtrl.text == submittedText) {
      _composerCtrl.clear();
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
            !const {'low', 'medium', 'high', 'extrahigh', 'max'}
                .contains(normalized)) {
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
      case '/help':
        _clearIfUnchanged(submittedText);
        if (!mounted) return;
        await showDialog<void>(
          context: context,
          builder: (dialogContext) => FormDialog(
            title: 'Commands',
            icon: Icons.terminal,
            maxWidth: 460,
            body: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                for (final entry in _hubSlashCommands)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 6),
                    child: Text(
                      '${entry.$1} — ${entry.$2}',
                      style: AppTypography.monoStyle(12.5),
                    ),
                  ),
              ],
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(dialogContext).pop(),
                child: const Text('Close'),
              ),
            ],
          ),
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
          _composerCtrl.value = TextEditingValue(
            text: restored,
            selection: TextSelection.collapsed(offset: restored.length),
          );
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
    showDialog<void>(
      context: context,
      builder: (_) => ModelPickerDialog(
        activeProvider: events?.provider ?? ws?.defaultProvider,
        activeModel: events?.model ?? ws?.defaultModel,
        activeEffort: events?.effort ?? ws?.defaultEffort,
        activeTemperature: events?.temperature,
        providersButtonLabel: 'Configure Hub Providers',
        loadCatalog: () => _apiClient.fetchProvidersCatalog(),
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
        onChangeContextWindow: (provider, model, tokens) async {
          await _apiClient.setModelContextWindow(provider, model, tokens);
        },
        onProbeProvider: _apiClient.probeProviderModels,
        loadLlamaServerStatus: _apiClient.fetchLlamaServerStatus,
        onStartLlamaServer: _apiClient.startLlamaServer,
        onStopLlamaServer: _apiClient.stopLlamaServer,
        loadLlamaServerConfig: _apiClient.fetchLlamaServerConfig,
        onSaveLlamaServerConfig: _apiClient.saveLlamaServerConfig,
        onUpsertLlamaServerModel: _apiClient.upsertLlamaServerModel,
        onRemoveLlamaServerModel: _apiClient.removeLlamaServerModel,
        onSetLlamaServerCacheDir: _apiClient.setLlamaServerCacheDir,
        onCleanLlamaServerCache: _apiClient.cleanLlamaServerCache,
        loadHfModels: _apiClient.fetchHfModels,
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
        pickDirectory: widget.pickDirectory,
      ),
    );
  }

  Future<void> _openAddFolder() async {
    if (widget.pickDirectory != null) {
      final picked = await widget.pickDirectory!();
      if (picked != null && picked.isNotEmpty) {
        await _hub.registerWorkspace(picked);
      }
      return;
    }
    if (!mounted) return;
    final path = await showTextPromptDialog(
      context,
      title: 'Add Existing Folder',
      icon: Icons.folder_open_outlined,
      hintText: '/path/to/folder',
      confirmLabel: 'Add',
    );
    if (path != null && path.trim().isNotEmpty) {
      await _hub.registerWorkspace(path.trim());
    }
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final leftRailOpen = widget.chrome?.hubLeftRailOpen ?? true;
    final leftWidth = widget.chrome?.hubLeftWidth ?? _localLeftWidth;
    final rightWidth = widget.chrome?.hubRightWidth ?? _localRightWidth;

    return ListenableBuilder(
      listenable: _hub,
      builder: (context, _) {
        final activeAgent = _hub.activeChatAgent;
        final orch = _hub.orchestrator;
        final hasWorkspace = _hub.currentWorkspace != null;
        final chattingWithWorker =
            activeAgent != null && !activeAgent.isOrchestrator;
        final rightOpen =
            _attentionOpen || (_inspectorOpen && activeAgent != null);

        final center = Column(
          children: [
            if (_hub.error != null)
              NoticeBanner(
                message: _hub.error!,
                tone: AppTone.destructive,
                onDismiss: _hub.dismissError,
              ),
            if (_hub.notice != null)
              NoticeBanner(
                message: _hub.notice!,
                tone: AppTone.success,
                onDismiss: _hub.dismissNotice,
              ),
            if (hasWorkspace &&
                widget.daemonController.isRunning &&
                orch == null &&
                !chattingWithWorker)
              Container(
                margin: const EdgeInsets.fromLTRB(12, 10, 12, 0),
                padding: const EdgeInsets.symmetric(
                  horizontal: AppSpacing.md,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: colors.tintFill(colors.warning),
                  borderRadius: AppRadii.radiusLg,
                  border: Border.all(
                    color: colors.warning.withValues(alpha: 0.4),
                  ),
                ),
                child: Row(
                  children: [
                    Icon(Icons.info_outline, size: 16, color: colors.warning),
                    const SizedBox(width: 8),
                    const Expanded(
                      child: Text(
                        'No Assistant is active for this workspace.',
                        style: TextStyle(fontSize: 13),
                      ),
                    ),
                    FilledButton(
                      key: const Key('hub-ensure-orchestrator-button'),
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: () => unawaited(_hub.ensureOrchestrator()),
                      child: const Text('Create Assistant'),
                    ),
                  ],
                ),
              ),
            if (activeAgent != null && activeAgent.isPaused)
              Container(
                margin: const EdgeInsets.fromLTRB(12, 10, 12, 0),
                padding: const EdgeInsets.symmetric(
                  horizontal: AppSpacing.md,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: colors.tintFill(colors.warning),
                  borderRadius: AppRadii.radiusLg,
                  border: Border.all(
                    color: colors.warning.withValues(alpha: 0.4),
                  ),
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.pause_circle_outline,
                      size: 16,
                      color: colors.warning,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        '"${activeAgent.name}" is paused.',
                        style: const TextStyle(fontSize: 13),
                      ),
                    ),
                    FilledButton(
                      key: const Key('hub-resume-agent-button'),
                      style: AppButtonStyles.compactFilled(context),
                      onPressed: () =>
                          unawaited(_hub.resumeAgent(activeAgent.id)),
                      child: const Text('Resume'),
                    ),
                  ],
                ),
              ),
            if (activeAgent != null && activeAgent.isTerminated)
              Container(
                margin: const EdgeInsets.fromLTRB(12, 10, 12, 0),
                padding: const EdgeInsets.symmetric(
                  horizontal: AppSpacing.md,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: colors.card,
                  borderRadius: AppRadii.radiusLg,
                  border: Border.all(color: colors.border),
                ),
                child: Row(
                  children: [
                    Icon(
                      Icons.history,
                      size: 16,
                      color: colors.mutedForeground,
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        'Read-only history for stopped helper "${activeAgent.name}".',
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(fontSize: 13),
                      ),
                    ),
                    if ((activeAgent.workerType ?? '').isNotEmpty) ...[
                      OutlinedButton(
                        style: AppButtonStyles.compactOutlined(context),
                        onPressed: () => unawaited(
                          _hub.spawnAndSelectWorker(activeAgent.workerType!),
                        ),
                        child: Text(
                          'Start new ${friendlyWorkerRole(activeAgent.workerType)}',
                        ),
                      ),
                      const SizedBox(width: 6),
                    ],
                    if (orch != null)
                      TextButton(
                        style: AppButtonStyles.compactText(context),
                        onPressed: () =>
                            unawaited(_hub.selectChatAgent(orch.id)),
                        child: const Text('Back to Assistant'),
                      ),
                  ],
                ),
              ),
            if (activeAgent != null && hasWorkspace)
              _buildAgentContextBar(
                context,
                activeAgent,
                orch,
                chattingWithWorker,
              ),
            Expanded(child: _buildChatArea(context)),
            _buildComposer(context),
          ],
        );

        return AdaptiveWorkbench(
          leftOpen: leftRailOpen,
          leftPane: ResizablePane(
            width: leftWidth,
            minWidth: 200,
            maxWidth: 420,
            defaultWidth: 240,
            edge: PaneEdge.left,
            onWidthChanged: (w) {
              if (widget.chrome != null) {
                widget.chrome!.setHubLeftWidth(w);
              } else {
                setState(() => _localLeftWidth = w);
              }
            },
            child: HubWorkspaceRail(
              controller: _hub,
              header: widget.sidebarHeader,
              enabled: widget.daemonController.isRunning,
              onOpenSettings: (section) => _openWorkspaceSettings(
                initialSection: section ?? HubWorkspaceSection.general,
              ),
              onOpenGlobalSettings: widget.onOpenGlobalSettings,
              pickDirectory: widget.pickDirectory,
              sessionOrder: widget.sessionOrder,
              onReorderSessions: widget.onReorderSessions,
            ),
          ),
          center: FileDropTarget(
            backgroundKey: const Key('hub-thread-drop-bg'),
            overlayKey: const Key('hub-file-drop-overlay'),
            visual: FileDropVisual.background,
            enabled:
                widget.daemonController.isRunning &&
                _hub.currentWorkspace != null,
            priority: 5,
            isFallback: true,
            onFilesDropped: _addAttachments,
            child: center,
          ),
          rightOpen: rightOpen,
          onDismissRightOverlay: _attentionOpen
              ? _closeAttention
              : _closeInspector,
          rightPane: rightOpen
              ? ResizablePane(
                  width: rightWidth,
                  minWidth: 280,
                  maxWidth: 540,
                  defaultWidth: 360,
                  edge: PaneEdge.right,
                  onWidthChanged: (w) {
                    if (widget.chrome != null) {
                      widget.chrome!.setHubRightWidth(w);
                    } else {
                      setState(() => _localRightWidth = w);
                    }
                  },
                  child: _attentionOpen
                      ? HubAttentionDrawer(
                          controller: _hub,
                          onClose: _closeAttention,
                        )
                      : HubAgentInspectorPanel(
                          controller: _hub,
                          agent: activeAgent!,
                          tab: _inspectorTab,
                          onTabChanged: (next) =>
                              setState(() => _inspectorTab = next),
                          onClose: _closeInspector,
                        ),
                )
              : null,
        );
      },
    );
  }

  void _applyStarterPrompt(StarterPrompt prompt) {
    _composerCtrl.value = TextEditingValue(
      text: prompt.prompt,
      selection: TextSelection.collapsed(offset: prompt.prompt.length),
    );
    _composerFocusNode.requestFocus();
  }

  Widget _buildAgentContextBar(
    BuildContext context,
    HubAgent activeAgent,
    HubAgent? orch,
    bool chattingWithWorker,
  ) {
    final colors = AppColors.of(context);
    final roleLabel = activeAgent.isOrchestrator
        ? 'Assistant'
        : friendlyWorkerRole(activeAgent.workerType);
    final sessionCount = _hub.threadsForAgent(activeAgent.id).length;
    final memScope =
        (!activeAgent.isOrchestrator &&
            (activeAgent.workerType?.trim().isNotEmpty == true))
        ? 'worker_type:${activeAgent.workerType!.trim()}'
        : 'workspace';
    final memCount = _hub.memoriesForScope(memScope).length;

    Widget chip({
      required Key key,
      required IconData icon,
      required String label,
      required HubInspectorTab tab,
    }) {
      final selected = _inspectorOpen && _inspectorTab == tab;
      return KeyedSubtree(
        key: key,
        child: TapSurface(
          borderRadius: AppRadii.radiusMd,
          selected: selected,
          selectedColor: colors.sidebarAccent,
          onTap: () => _openInspectorTab(tab),
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(
              borderRadius: AppRadii.radiusMd,
              border: Border.all(
                color: selected ? colors.primary : colors.hairline,
              ),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(
                  icon,
                  size: 13.5,
                  color: selected ? colors.foreground : colors.mutedForeground,
                ),
                const SizedBox(width: 4),
                Text(
                  label,
                  style: TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w500,
                    color: selected ? colors.foreground : colors.mutedForeground,
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    }

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: colors.hairline)),
      ),
      child: Row(
        children: [
          Icon(
            activeAgent.isOrchestrator
                ? Icons.auto_awesome_outlined
                : Icons.smart_toy_outlined,
            size: 14.5,
            color: colors.mutedForeground,
          ),
          const SizedBox(width: 6),
          Expanded(
            child: Row(
              children: [
                Flexible(
                  child: Text(
                    chattingWithWorker
                        ? '${activeAgent.name} · $roleLabel'
                        : 'Assistant',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
                if (chattingWithWorker && orch != null) ...[
                  const SizedBox(width: 6),
                  Flexible(
                    child: TextButton(
                      style: AppButtonStyles.compactText(context),
                      onPressed: () => unawaited(_hub.selectChatAgent(orch.id)),
                      child: const Text(
                        'Back to Assistant',
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ),
                ],
              ],
            ),
          ),
          const SizedBox(width: 6),
          Flexible(
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  chip(
                    key: const Key('hub-inspector-tab-sessions'),
                    icon: Icons.chat_bubble_outline,
                    label: sessionCount > 0
                        ? 'Sessions ($sessionCount)'
                        : 'Sessions',
                    tab: HubInspectorTab.sessions,
                  ),
                  const SizedBox(width: 6),
                  chip(
                    key: const Key('hub-inspector-tab-behaviors'),
                    icon: Icons.tune_outlined,
                    label: 'Behaviors',
                    tab: HubInspectorTab.behaviors,
                  ),
                  const SizedBox(width: 6),
                  chip(
                    key: const Key('hub-inspector-tab-memory'),
                    icon: Icons.psychology_outlined,
                    label: memCount > 0 ? 'Memory ($memCount)' : 'Memory',
                    tab: HubInspectorTab.memory,
                  ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildChatArea(BuildContext context) {
    final events = _hub.activeEvents;
    final entries = events?.entries ?? const <HubTranscriptEntry>[];
    final workers = _hub.chatWorkers;
    final inbox = _hub.inboxItems;
    final permissions = _hub.permissionRequests;
    final envs = _hub.envRequests;
    final streamingText = events?.streamingText ?? '';
    final streamingReasoning = events?.streamingReasoning ?? '';
    final isStreaming =
        streamingText.isNotEmpty ||
        streamingReasoning.isNotEmpty ||
        _hub.isSecretaryRunning;
    final isEmpty =
        entries.isEmpty &&
        !isStreaming &&
        workers.isEmpty &&
        inbox.isEmpty &&
        permissions.isEmpty &&
        envs.isEmpty;

    if (_hub.loadingEvents && entries.isEmpty && !isStreaming) {
      return const Center(child: CircularProgressIndicator());
    }

    if (isEmpty) {
      final ws = _hub.currentWorkspace;
      if (ws == null) {
        if (!widget.daemonController.isRunning) {
          return const EmptyState(
            customIcon: BrandMark(size: 46, subtle: true),
            title: 'How can I help today?',
            maxWidth: 740,
          );
        }
        return EmptyState(
          icon: Icons.hub_outlined,
          title: 'Welcome to Meerai Hub',
          description: 'Create a workspace to chat with an Assistant that organizes tasks, helpers, and routines for you.',
          actions: [
            FilledButton.icon(
              key: const Key('hub-empty-create-workspace'),
              onPressed: () => unawaited(_openCreateWorkspace()),
              icon: const Icon(Icons.add, size: 16),
              label: const Text('Create workspace'),
            ),
            OutlinedButton.icon(
              onPressed: () => unawaited(_openAddFolder()),
              icon: const Icon(Icons.folder_open_outlined, size: 15),
              label: const Text('Add existing folder'),
            ),
          ],
        );
      }

      return EmptyState(
        customIcon: const BrandMark(size: 46, subtle: true),
        title: 'How can I help with ${ws.name}?',
        maxWidth: 740,
        footer: StarterPromptList(
          prompts: _hubStarterPrompts,
          onSelected: _applyStarterPrompt,
        ),
      );
    }

    final rawEntries = entries
        .map(TimelineRawEntry.fromHub)
        .toList(growable: false);
    final folded = foldTimelineActivity(groupTimelineEntries(rawEntries));

    final items = <Widget>[
      if (events?.hasMore == true)
        Padding(
          key: const ValueKey('load-earlier'),
          padding: const EdgeInsets.only(bottom: AppSpacing.md),
          child: Center(
            child: OutlinedButton.icon(
              style: AppButtonStyles.compactOutlined(context),
              onPressed: () => unawaited(_hub.loadOlderSessionEvents()),
              icon: const Icon(Icons.expand_less, size: 15),
              label: const Text('Load earlier messages'),
            ),
          ),
        ),
      for (var i = 0; i < folded.length; i++)
        Padding(
          key: ValueKey(switch (folded[i]) {
            TimelinePromptItem(:final entry) => 'prompt-${entry.id}',
            TimelineAssistantItem(:final entry) => 'assistant-${entry.id}',
            TimelineNoticeItem(:final entry) => 'notice-${entry.id}',
            TimelineErrorItem(:final entry) => 'error-${entry.id}',
            TimelineCommandItem(:final entry) => 'cmd-${entry.id}',
            TimelineOtherToolItem(:final entry) => 'tool-${entry.id}',
            TimelineActivityDigestItem() => 'digest-$i',
            TimelineThoughtItem() => 'thought-$i',
            TimelineExploreGroupItem() => 'explore-$i',
            TimelineEditGroupItem() => 'edit-$i',
          }),
          padding: EdgeInsets.only(
            bottom: (folded[i] is TimelineActivityDigestItem &&
                    i + 1 < folded.length &&
                    folded[i + 1] is TimelineAssistantItem)
                ? AppSpacing.sm
                : AppSpacing.lg,
          ),
          child: switch (folded[i]) {
            TimelinePromptItem(:final entry) => UserMessageBubble(
              text: entry.text,
              workspaceRoot: _hub.currentWorkspace?.workspace,
            ),
            TimelineActivityDigestItem() => ActivityDigestRow(
              item: folded[i] as TimelineActivityDigestItem,
            ),
            TimelineThoughtItem() => ReasoningBlock(
              reasoning: (folded[i] as TimelineThoughtItem).reasoning,
              isStreaming: (folded[i] as TimelineThoughtItem).isStreaming,
            ),
            TimelineExploreGroupItem() => ExploreGroupRow(
              item: folded[i] as TimelineExploreGroupItem,
            ),
            TimelineCommandItem() => CommandRow(
              item: folded[i] as TimelineCommandItem,
            ),
            TimelineEditGroupItem() => EditGroupRow(
              item: folded[i] as TimelineEditGroupItem,
            ),
            TimelineOtherToolItem() => OtherToolRow(
              item: folded[i] as TimelineOtherToolItem,
            ),
            TimelineAssistantItem(:final entry) => AssistantMessage(
              text: entry.text,
              reasoning: entry.reasoning,
              bridge: widget.bridge,
              copyKey: Key('hub-copy-assistant-${entry.id}'),
            ),
            TimelineNoticeItem(:final entry) => SystemNoticeCard(
              text: entry.text,
              kind: entry.type,
            ),
            TimelineErrorItem(:final entry) => ErrorCard(
              text: entry.text,
            ),
          },
        ),
      if (isStreaming)
        Padding(
          key: const ValueKey('streaming'),
          padding: const EdgeInsets.only(bottom: AppSpacing.lg),
          child: StreamingTurn(
            streamingText: streamingText,
            streamingReasoning: streamingReasoning,
            activeTool: events?.activeTool,
            bridge: widget.bridge,
          ),
        ),
      for (final item in inbox)
        Padding(
          key: ValueKey('inbox-${item.requestId}'),
          padding: const EdgeInsets.only(bottom: AppSpacing.sm),
          child: InlineApprovalCard(item: item, controller: _hub),
        ),
      for (final req in permissions)
        Padding(
          key: ValueKey('perm-${req.id}'),
          padding: const EdgeInsets.only(bottom: AppSpacing.sm),
          child: InlinePermissionCard(request: req, controller: _hub),
        ),
      for (final req in envs)
        Padding(
          key: ValueKey('env-${req.id}'),
          padding: const EdgeInsets.only(bottom: AppSpacing.sm),
          child: InlineEnvCard(request: req, controller: _hub),
        ),
      if (workers.isNotEmpty)
        Padding(
          key: const ValueKey('workers-strip'),
          padding: const EdgeInsets.only(bottom: AppSpacing.sm),
          child: _buildActiveWorkersStrip(context, workers),
        ),
    ];

    final foldedOffset = events?.hasMore == true ? 1 : 0;

    return ChatScrollView(
      scrollController: _scrollCtrl,
      restoreKey:
          'hub:${_hub.selectedWorkspace ?? "none"}:${_hub.activeSessionId ?? "chat"}',
      itemCount: items.length,
      itemBuilder: (context, index) => items[index],
      mapEntries: buildChatMapEntries(
        folded,
        itemOffset: foldedOffset,
        workspaceRoot: _hub.currentWorkspace?.workspace,
      ),
      maxWidth: 760,
    );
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

  Widget _buildActiveWorkersStrip(
    BuildContext context,
    List<HubAgent> workers,
  ) {
    final colors = AppColors.of(context);
    final activeCount = workers.where((w) => !w.isTerminated).length;
    return Column(
      key: const Key('hub-active-workers-strip'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const AppDivider(),
        SelectionContainer.disabled(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(0, 10, 0, 4),
            child: Row(
              children: [
                Text(
                  activeCount > 0
                      ? 'Helpers working ($activeCount)'
                      : 'Recent helpers (${workers.length})',
                  style: TextStyle(
                    fontSize: 13,
                    fontWeight: FontWeight.w600,
                    color: colors.mutedForeground,
                  ),
                ),
                const Spacer(),
                TextButton(
                  style: AppButtonStyles.compactText(context),
                  onPressed: () => _openWorkspaceSettings(
                    initialSection: HubWorkspaceSection.team,
                  ),
                  child: const Text('Manage team'),
                ),
              ],
            ),
          ),
        ),
        for (var i = 0; i < workers.length; i++) ...[
          if (i > 0) const AppDivider(),
          InlineWorkerCard(
            worker: workers[i],
            run: _hub.latestRunForAgent(workers[i].id),
            controller: _hub,
            bridge: widget.bridge,
            flat: true,
          ),
        ],
      ],
    );
  }

  String _approvalModeLabel(String mode) {
    return switch (mode) {
      'plan' => 'Plan',
      'auto' => 'Auto',
      _ => 'Ask',
    };
  }

  Widget _buildComposer(BuildContext context) {
    final colors = AppColors.of(context);
    final ready = widget.daemonController.isRunning;
    final hasWorkspace = _hub.currentWorkspace != null;
    final activeAgent = _hub.activeChatAgent;
    final isOrchestrator = activeAgent == null || activeAgent.isOrchestrator;
    final events = _hub.activeEvents;
    final ws = _hub.currentWorkspace;
    final modelLabel = events?.model ?? ws?.defaultModel ?? 'Select model';
    final modelProviderId =
        activeAgent?.provider ?? events?.provider ?? ws?.defaultProvider;
    final modelId = activeAgent?.model ?? events?.model ?? ws?.defaultModel;
    final modelVisual = resolveComposerModelVisual(
      catalog: _hub.providersCatalog,
      providerId: modelProviderId,
      modelId: modelId,
    );
    final modeLabel =
        events?.approvalMode ?? activeAgent?.approvalMode ?? 'ask';
    final recipientLabel = isOrchestrator ? 'Assistant' : activeAgent.name;

    final canSend = ready && hasWorkspace && !_hub.isActiveChatAgentTerminated;
    return Composer(
      controller: _composerCtrl,
      focusNode: _composerFocusNode,
      inputKey: const Key('hub-composer-input'),
      sendButtonKey: const Key('hub-send-button'),
      stopButtonKey: const Key('hub-stop-button'),
      enabled: !ready || (hasWorkspace && !_hub.isActiveChatAgentTerminated),
      sendEnabled: canSend,
      isRunning: _hub.isSecretaryRunning,
      allowQueueWhileRunning: true,
      isSending: _sending || _hub.sending,
      hintText: !ready
          ? 'Message your Assistant…'
          : hasWorkspace
          ? (isOrchestrator
                ? 'Message your Assistant…'
                : 'Message ${activeAgent.name}…')
          : 'Create or pick a workspace to start…',
      onSend: () => unawaited(_send()),
      onStop: () => unawaited(_hub.cancelActiveRun()),
      attachments: ComposerAttachmentsConfig(
        items: List.unmodifiable(_attachments),
        onAttachImage: (ready && hasWorkspace)
            ? () => unawaited(_attachImages())
            : null,
        onAttachFile: (ready && hasWorkspace)
            ? () => unawaited(_attachFile())
            : null,
        onAttachFolder: (ready && hasWorkspace)
            ? () => unawaited(_attachFolder())
            : null,
        onRemove: _removeAttachment,
      ),
      autocomplete: ComposerAutocompleteConfig(
        items: _autocompleteItems,
        onSelect: (item) {
          _composerCtrl.value = TextEditingValue(
            text: item.insertText,
            selection: TextSelection.collapsed(offset: item.insertText.length),
          );
          setState(() => _autocompleteItems = const []);
        },
        onDismiss: () => setState(() => _autocompleteItems = const []),
      ),
      diagnostics: ComposerDiagnosticsConfig(
        contextBreakdown: _hub.activeEvents?.context,
        metrics: _hub.activeEvents?.metrics,
        onOpenDiagnose: ready ? _openDiagnoseModal : null,
      ),
      maxWidth: 760,
      headerBar: ws == null
          ? null
          : SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      FolderIcon(size: 13, color: colors.mutedForeground),
                      const SizedBox(width: 5),
                      Text(
                        ws.name,
                        style: TextStyle(
                          fontSize: 12,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                  if (!isOrchestrator) ...[
                    const SizedBox(width: 10),
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          Icons.smart_toy_outlined,
                          size: 12.5,
                          color: colors.mutedForeground,
                        ),
                        const SizedBox(width: 4),
                        Text(
                          recipientLabel,
                          style: TextStyle(
                            fontSize: 12,
                            color: colors.mutedForeground,
                          ),
                        ),
                      ],
                    ),
                  ],
                ],
              ),
            ),
      leadingControls: [
        ComposerChip(
          key: const Key('hub-composer-model-button'),
          leading: modelVisual.showLeading
              ? ComposerModelLeading(visual: modelVisual)
              : null,
          label: modelLabel,
          trailing: modelVisual.showStatusPill
              ? ComposerModelStatusPill(visual: modelVisual)
              : null,
          tooltip: modelVisual.tooltip,
          tone: ComposerChipTone.prominent,
          showChevron: true,
          onTap: ready && hasWorkspace ? _openModelPicker : null,
        ),
      ],
      trailingControls: [
        if (!isOrchestrator)
          PopupMenu<String>(
            enabled: ready,
            tooltip: 'Approval mode',
            onSelected: (next) => unawaited(_hub.setSessionMode(next)),
            items: [
              MenuItem(
                value: 'ask',
                label: 'Ask',
                selected: modeLabel == 'ask',
              ),
              MenuItem(
                value: 'auto',
                label: 'Auto',
                selected: modeLabel == 'auto',
              ),
              MenuItem(
                value: 'plan',
                label: 'Plan',
                selected: modeLabel == 'plan',
              ),
            ],
            child: ComposerChip(
              leading: const Icon(Icons.shield_outlined),
              label: _approvalModeLabel(modeLabel),
              tone: ComposerChipTone.muted,
            ),
          ),
      ],
    );
  }
}
