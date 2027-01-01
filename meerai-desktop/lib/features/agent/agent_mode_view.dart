import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/agent_api_client.dart';
import '../../api/client_factories.dart';
import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../daemon/daemon_controller.dart';
import '../../plugins/desktop_plugin.dart';
import '../../shell/file_drop_service.dart';
import '../../shell/ide_launcher.dart';
import '../../shell/shell_chrome_state.dart';
import '../../shell/shell_overlays.dart';
import '../../theme/app_theme.dart';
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
import '../../ui/widgets/select.dart';
import '../../ui/widgets/starter_prompts.dart';
import '../../ui/widgets/workbench_scaffold.dart';
import 'agent_chat_canvas.dart';
import 'agent_controller.dart';
import 'agent_drawer_panel.dart';
import 'agent_dialogs.dart';
import 'agent_session_rail.dart';

class AgentModeView extends StatefulWidget {
  const AgentModeView({
    super.key,
    required this.daemonController,
    this.bridge,
    this.chrome,
    this.clientFactory,
    this.pickDirectory,
    this.pickFile,
    this.ideLauncher,
    this.onHostThemeChanged,
    this.onOpenProviders,
    this.onOpenHfModels,
    this.onOpenSettings,
    this.onOpenGlobalSettings,
    this.sidebarHeader,
    this.sessionOrder = const <String, List<String>>{},
    this.onReorderSessions,
    this.hiddenWorkspaces = const <String>[],
    this.onSetWorkspaceHidden,
    this.draftStore,
  });

  final DaemonController daemonController;
  final MeeraiRustBridge? bridge;
  final ShellChromeState? chrome;
  final AgentClientFactory? clientFactory;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
  final IdeLauncher? ideLauncher;
  final ValueChanged<ThemeTokens>? onHostThemeChanged;
  final FutureOr<void> Function(String?)? onOpenProviders;
  final FutureOr<void> Function()? onOpenHfModels;
  final VoidCallback? onOpenSettings;
  final VoidCallback? onOpenGlobalSettings;
  final Widget? sidebarHeader;
  final Map<String, List<String>> sessionOrder;
  final void Function(String groupKey, List<String> orderedIds)?
  onReorderSessions;
  final List<String> hiddenWorkspaces;
  final Future<void> Function(String path, bool hidden)? onSetWorkspaceHidden;
  final ComposerDraftStore? draftStore;

  @override
  State<AgentModeView> createState() => _AgentModeViewState();
}

class _AgentModeViewState extends State<AgentModeView> {
  late final AgentApiClient _apiClient;
  late final AgentController _agent;
  final GlobalKey _drawerPanelKey = GlobalKey();
  late final ChatComposerBinding _composer;
  final DrawerTabController<AgentDrawerTab> _drawerCtrl =
      DrawerTabController<AgentDrawerTab>(idPrefix: 'tab');

  TextEditingController get _composerCtrl => _composer.textController;
  FocusNode get _composerFocusNode => _composer.focusNode;
  ScrollController get _scrollCtrl => _composer.scrollController;
  ChatAutocompleteController get _autocomplete => _composer.autocomplete;
  ComposerDraftBinding get _draftBinding => _composer.draft;

  bool _drawerOpen = false;
  int? _highlightedDiffLine;
  bool _backendInitialized = false;
  double _localLeftWidth = 240;
  double _localRightWidth = 520;
  ThemeTokens? _lastReportedTheme;

  String _computeDraftKey() {
    final sid = _agent.activeSessionId;
    if (sid != null && sid.isNotEmpty) {
      return 'agent:session:$sid';
    }
    return 'agent:new:${_agent.workspaceRoot}';
  }

  @override
  void initState() {
    super.initState();
    final target =
        widget.daemonController.validServerTarget ??
        widget.daemonController.localServerTarget;
    final bridge = widget.bridge ?? MeeraiRustBridge.instance;
    _apiClient = widget.clientFactory != null
        ? widget.clientFactory!(target)
        : AgentApiClient(target: target, bridge: bridge);
    _agent = AgentController(client: _apiClient);
    _agent.addListener(_syncToChrome);
    _composer = ChatComposerBinding(
      store: widget.draftStore ?? ComposerDraftStore.instance,
      bootstrapKey: 'agent:new:',
      trackAttachments: true,
      shouldMigrateDraft: (prevKey, nextKey) {
        final createdId = _agent.lastCreatedSessionId;
        return createdId != null &&
            prevKey == 'agent:new:${_agent.workspaceRoot}' &&
            nextKey == 'agent:session:$createdId';
      },
      onChanged: _updateAutocomplete,
    );
    _composer.attach(_computeDraftKey());
    widget.daemonController.addListener(_onDaemonChanged);
    _registerChromeCallbacks();
    if (widget.daemonController.isRunning) {
      _backendInitialized = true;
      unawaited(_agent.initialize());
    }
  }

  @override
  void didUpdateWidget(covariant AgentModeView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.draftStore != widget.draftStore) {
      _draftBinding.updateStore(
        widget.draftStore ?? ComposerDraftStore.instance,
        _computeDraftKey(),
      );
    }
    if (oldWidget.daemonController != widget.daemonController) {
      oldWidget.daemonController.removeListener(_onDaemonChanged);
      widget.daemonController.addListener(_onDaemonChanged);
      _onDaemonChanged();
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
        unawaited(_agent.initialize());
      }
    } else {
      _backendInitialized = false;
    }
    if (mounted) setState(() {});
  }

  void _registerChromeCallbacks() {
    final chrome = widget.chrome;
    if (chrome == null) return;
    chrome.onAgentNewSession = () => unawaited(_agent.createSession());
    chrome.onAgentSelectSession = (id) => unawaited(_agent.selectSession(id));
    chrome.onAgentCloseSession = (id) => unawaited(_agent.closeSession(id));
    chrome.onAgentNavigateTo = (id) => _agent.selectSession(id);
    chrome.onAgentOpenCommandPalette = _openCommandPalette;
    chrome.onAgentOpenModelPicker = _openModelPicker;
    chrome.onAgentCycleMode = () => unawaited(_agent.cycleMode());
    chrome.onAgentOpenDiff = () => _toggleDrawer(AgentDrawerTab.diff);
    chrome.onAgentOpenFiles = () => _openTabKind(AgentDrawerTab.files);
    chrome.onAgentOpenReview = () => _openTabKind(AgentDrawerTab.diff);
    chrome.onAgentOpenArtifacts = () => _openTabKind(AgentDrawerTab.artifact);
    chrome.onAgentOpenTerminal = () => _openTabKind(AgentDrawerTab.terminal);
    chrome.onAgentOpenContext = () => _openTabKind(AgentDrawerTab.context);
    chrome.onAgentOpenMemory = () => _openTabKind(AgentDrawerTab.memory);
    chrome.onAgentOpenMcp = () => _openTabKind(AgentDrawerTab.mcp);
    chrome.onAgentOpenRuns = () => _openTabKind(AgentDrawerTab.runs);
    chrome.onAgentOpenSearch = _openSearch;
    chrome.onAgentSwitchWorkspace = _showFolderPicker;
    chrome.onAgentReload = () => unawaited(_agent.refresh());
    chrome.addListener(_onChromeChanged);
  }

  void _onChromeChanged() {
    final chrome = widget.chrome;
    if (chrome == null) return;
    if (chrome.agentRightRailOpen) {
      setState(() {
        _drawerOpen = true;
      });
    } else if (_drawerOpen) {
      setState(() {
        _drawerOpen = false;
      });
    } else if (mounted) {
      setState(() {});
    }
  }

  String _titleForAgentTab(AgentDrawerTab kind, int existingCount) {
    return (kind == AgentDrawerTab.terminal && existingCount > 0)
        ? '${kind.label} ${existingCount + 1}'
        : kind.label;
  }

  void _openTabKind(AgentDrawerTab kind, {bool allowDuplicate = false}) {
    setState(() {
      _drawerOpen = true;
      _drawerCtrl.openKind(
        kind,
        titleBuilder: _titleForAgentTab,
        allowDuplicate: allowDuplicate,
      );
    });
    widget.chrome?.setAgentRightRailOpen(true);
    if (kind == AgentDrawerTab.memory) {
      _agent.loadMemories();
    } else if (kind == AgentDrawerTab.context) {
      _agent.loadContext();
    }
  }

  void _openArtifact(String path, {String? content}) {
    final clean = path.trim().replaceAll('\\', '/');
    if (clean.isEmpty) return;
    final normalized = clean.startsWith('./') ? clean.substring(2) : clean;
    final base = p.basename(normalized);
    setState(() {
      _drawerOpen = true;
      _drawerCtrl.openKind(
        AgentDrawerTab.artifact,
        titleBuilder: (_, _) =>
            base.isNotEmpty ? base : AgentDrawerTab.artifact.label,
        extraPath: normalized,
        extraContent: content,
      );
    });
    widget.chrome?.setAgentRightRailOpen(true);
  }

  void _closeTabInstance(String id) {
    final becameEmpty = _drawerCtrl.closeTab(id);
    setState(() {
      if (becameEmpty) {
        _drawerOpen = false;
      }
    });
    widget.chrome?.setAgentRightRailOpen(_drawerOpen && !becameEmpty);
  }

  void _openMcpServersDialog() {
    if (!mounted) return;
    showDialog<void>(
      context: context,
      builder: (_) => McpServersDialog(controller: _agent),
    );
  }

  void _syncToChrome() {
    final pendingNotice = _agent.notice;
    if (pendingNotice != null && pendingNotice.trim().isNotEmpty) {
      _agent.dismissNotice();
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) AppToast.success(context, pendingNotice);
      });
    }
    final mcpAlerts = _agent.takePendingMcpAlerts();
    if (mcpAlerts.isNotEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        for (final alert in mcpAlerts) {
          switch (alert.state) {
            case 'unauthorized':
              AppToast.warning(
                context,
                title: 'MCP authorization required',
                alert.message ??
                    'Server "${alert.server}" returned 401 Unauthorized. Saved credentials were cleared.',
                actionLabel: 'Reauthorize',
                onAction: _openMcpServersDialog,
                dedupeKey: 'mcp-unauth:${alert.server}',
                duration: const Duration(seconds: 10),
              );
            case 'completed':
              AppToast.success(
                context,
                'Authorized MCP server "${alert.server}".',
                dedupeKey: 'mcp-auth-done:${alert.server}',
              );
            case 'cleared':
              AppToast.info(
                context,
                'Cleared credentials for MCP "${alert.server}".',
                dedupeKey: 'mcp-auth-clear:${alert.server}',
              );
            case 'failed':
              AppToast.error(
                context,
                'MCP "${alert.server}" auth failed: ${alert.message ?? "unknown error"}',
                dedupeKey: 'mcp-auth-fail:${alert.server}',
              );
          }
        }
      });
    }
    _draftBinding.syncKey(_computeDraftKey());
    final tokens = _agent.hostInfo?.settings.theme;
    if (tokens != null && tokens != _lastReportedTheme) {
      _lastReportedTheme = tokens;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        widget.onHostThemeChanged?.call(tokens);
      });
    }
    final totals = _agent.diffTotals;
    final activeTasksCount =
        _agent.queuedPrompts.length + (_agent.isRunning ? 1 : 0);
    widget.chrome?.updateAgent(
      sessions: _agent.sessions,
      activeSession: _agent.activeSession?.summary,
      metrics: _agent.activeSession?.metrics ?? const AgentTurnMetrics(),
      context: _agent.contextBreakdown,
      hostInfo: _agent.hostInfo,
      workspaceRoot: _agent.workspaceRoot,
      queuedCount: _agent.queuedPrompts.length,
      changedFilesCount: _agent.fileChanges.length,
      diffAdditions: totals.additions,
      diffDeletions: totals.deletions,
      hasDiffTotals: totals.hasTotals,
      activeTasksCount: activeTasksCount,
      pendingApprovals: _agent.activeSession?.pendingApprovals ?? const [],
      pendingQuestions: _agent.activeSession?.pendingQuestions ?? const [],
      pendingRequestCount: _agent.totalPendingRequestCount,
      waitingSessions: _agent.waitingSessions,
    );
  }

  @override
  void dispose() {
    widget.daemonController.removeListener(_onDaemonChanged);
    widget.chrome?.agentActions.clear();
    widget.chrome?.removeListener(_onChromeChanged);
    _agent.removeListener(_syncToChrome);
    _draftBinding.detach();
    _composer.dispose();
    _drawerCtrl.dispose();
    _agent.dispose();
    _apiClient.close();
    super.dispose();
  }

  void _updateAutocomplete() {
    final text = _composerCtrl.text;
    final bridge = widget.bridge ?? MeeraiRustBridge.instance;
    if (text.startsWith('/') && !text.contains(' ')) {
      final matches = bridge.isNativeLoaded
          ? bridge.completeCommand(text)
          : _agent.commands
                .where((c) => c.name.startsWith(text))
                .map(
                  (c) => <String, dynamic>{
                    'name': c.name,
                    'insert': c.insert,
                    'description': c.description,
                  },
                )
                .toList(growable: false);
      _autocomplete.setCustom(
        ChatAutocompleteState(
          isSlash: true,
          popupKey: const Key('slash-autocomplete-popup'),
          items: matches
              .take(8)
              .map(
                (item) => AutocompleteItem(
                  title: item['name']?.toString() ?? '',
                  subtitle: item['description']?.toString() ?? '',
                  insertText:
                      item['insert']?.toString() ??
                      item['name']?.toString() ??
                      '',
                  icon: Icons.terminal,
                ),
              )
              .toList(growable: false),
        ),
      );
      return;
    }

    final atIdx = text.lastIndexOf('@');
    if (atIdx != -1 && (atIdx == 0 || text[atIdx - 1] == ' ')) {
      final query = text.substring(atIdx + 1).toLowerCase();
      if (!query.contains(' ')) {
        final files = _agent.workspaceFiles
            .where((f) => f.toLowerCase().contains(query))
            .take(8)
            .toList(growable: false);
        _autocomplete.setCustom(
          ChatAutocompleteState(
            isSlash: false,
            popupKey: const Key('mention-autocomplete-popup'),
            items: files
                .map(
                  (path) => AutocompleteItem(
                    title: path,
                    insertText: path,
                    icon: Icons.description_outlined,
                  ),
                )
                .toList(growable: false),
          ),
        );
        return;
      }
    }

    _autocomplete.clear();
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
    final picked = await pickComposerFilePath(pickFile: widget.pickFile);
    if (picked != null) {
      _addAttachments([picked]);
    }
  }

  Future<void> _attachFolder() async {
    final initialDirectory = _agent.workspaceRoot.isEmpty
        ? null
        : _agent.workspaceRoot;
    final picked = await pickComposerFolderPath(
      pickDirectory: widget.pickDirectory,
      initialDirectory: initialDirectory,
    );
    if (picked != null) {
      _addAttachments([picked]);
    }
  }

  void _onFilesDropped(List<String> paths) {
    _addAttachments(paths);
    _composerFocusNode.requestFocus();
  }

  Future<void> _onSidebarFolderDropped(List<String> paths) async {
    String? dirPath;
    for (final path in paths) {
      if (isDirectoryDropPath(path)) {
        dirPath = path;
        break;
      }
    }
    if (dirPath == null || dirPath.isEmpty) return;
    if (_agent.isRunning) {
      if (!mounted) return;
      final confirmed = await showConfirmDialog(
        context,
        title: 'Switch workspace?',
        message: 'A turn is currently running. Switch workspace to "$dirPath"?',
        confirmLabel: 'Switch',
        confirmKey: const Key('confirm-switch-workspace-button'),
      );
      if (!confirmed) return;
    }
    await _agent.switchWorkspace(dirPath);
  }

  void _openModelPicker() {
    final summary = _agent.activeSession?.summary;
    if (summary?.backendType == 'acp') {
      final preset = summary?.acpPreset;
      final label = (preset != null && preset.isNotEmpty)
          ? 'ACP ($preset)'
          : 'ACP';
      unawaited(
        showDialog<void>(
          context: context,
          builder: (dialogContext) => AlertDialog(
            title: const Text('External ACP agent'),
            content: Text(
              '$label manages its own model. Change the model in the external agent configuration.',
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(dialogContext).pop(),
                child: const Text('OK'),
              ),
            ],
          ),
        ),
      );
      return;
    }
    final effortLevels =
        _agent.hostInfo?.settings.context.effortLevels ?? const [];
    unawaited(
      showModelPickerDialog(
        context,
        catalogApi: _apiClient,
        activeProvider:
            summary?.provider ?? _agent.providersCatalog?.defaultProvider,
        activeModel: summary?.model?.isNotEmpty == true
            ? summary!.model
            : _agent.providersCatalog?.defaultModel,
        activeEffort:
            summary?.effort ?? _agent.hostInfo?.settings.context.effort,
        activeTemperature:
            summary?.temperature ??
            _agent.hostInfo?.settings.context.temperature,
        availableEfforts: effortLevels.isNotEmpty
            ? effortLevels
            : const ['low', 'medium', 'high', 'extrahigh', 'max'],
        onSelectModel: _agent.setModel,
        onChangeEffort: _agent.setEffort,
        onChangeTemperature: _agent.setTemperature,
        onChangeContextWindow: _agent.setModelContextWindow,
        onForgetModel: _agent.forgetModel,
        onOpenHfModels: widget.onOpenHfModels,
        pickDirectory: widget.pickDirectory,
        onOpenProviders: (providerId) {
          return widget.onOpenProviders?.call(providerId);
        },
      ),
    );
  }

  void _openCommandPalette() {
    showDialog<void>(
      context: context,
      builder: (_) => CommandPaletteDialog(
        controller: _agent,
        onRunCommand: (cmd) {
          if (cmd.takesArg) {
            final next = '${cmd.insert} ';
            _composerCtrl.value = TextEditingValue(
              text: next,
              selection: TextSelection.collapsed(offset: next.length),
            );
            return;
          }
          unawaited(_executeSlash(cmd.insert));
        },
      ),
    );
  }

  void _openSearch({bool attachMode = false}) {
    showDialog<void>(
      context: context,
      builder: (_) => WorkspaceSearchDialog(
        controller: _agent,
        onInsertMention: (token) {
          if (attachMode) {
            final path = token.trim().replaceFirst(RegExp(r'^@'), '');
            if (path.isNotEmpty) {
              _addAttachments([path]);
            }
            return;
          }
          final current = _composerCtrl.text;
          final next = current.isEmpty ? token : '$current $token';
          _composerCtrl.value = TextEditingValue(
            text: next,
            selection: TextSelection.collapsed(offset: next.length),
          );
        },
      ),
    );
  }

  void _openMcpDialog() {
    showDialog<void>(
      context: context,
      builder: (_) => McpServersDialog(controller: _agent),
    );
  }

  Future<void> _showFolderPicker() async {
    final picked = await resolvePickDirectory(widget.pickDirectory)(
      initialDirectory: _agent.workspaceRoot.isEmpty
          ? null
          : _agent.workspaceRoot,
    );
    if (picked == null || picked.isEmpty) return;
    if (_agent.isRunning) {
      if (!mounted) return;
      final confirmed = await showConfirmDialog(
        context,
        title: 'Switch workspace?',
        message: 'A turn is currently running. Switch workspace to "$picked"?',
        confirmLabel: 'Switch',
        confirmKey: const Key('confirm-switch-workspace-button'),
      );
      if (!confirmed) return;
    }
    await _agent.switchWorkspace(picked);
  }

  Future<bool> _executeSlash(String raw) async {
    final trimmed = raw.trim();
    if (!trimmed.startsWith('/')) return false;
    final parts = trimmed.split(RegExp(r'\s+'));
    final cmd = parts.first.toLowerCase();
    final arg = parts.length > 1 ? trimmed.substring(cmd.length).trim() : '';

    switch (cmd) {
      case '/new':
        await _agent.createSession();
        return true;
      case '/acp':
        final preset = arg.isEmpty ? 'agy' : arg.split(RegExp(r'\s+')).first;
        await _agent.createSession(
          cwd: _agent.workspaceRoot.isEmpty ? null : _agent.workspaceRoot,
          acpPreset: preset,
        );
        return true;
      case '/clear':
        _agent.clearTranscriptView();
        return true;
      case '/compact':
        await _agent.compactSession(focus: arg.isEmpty ? null : arg);
        return true;
      case '/reset':
        await _agent.resetSession();
        return true;
      case '/fork':
        final sid = _agent.activeSessionId;
        if (sid != null) await _agent.forkSession(sid);
        return true;
      case '/model':
        _openModelPicker();
        return true;
      case '/hf':
        widget.onOpenHfModels?.call();
        return true;
      case '/providers':
        widget.onOpenProviders?.call(_agent.activeSession?.summary.provider);
        return true;
      case '/mode':
        if (arg == 'plan' || arg == 'ask' || arg == 'auto') {
          await _agent.setMode(arg);
        } else {
          await _agent.cycleMode();
        }
        return true;
      case '/effort':
        if (arg.isNotEmpty) {
          await _agent.setEffort(arg);
        } else {
          _openModelPicker();
        }
        return true;
      case '/diff':
        _toggleDrawer(AgentDrawerTab.diff);
        return true;
      case '/search':
        _openSearch();
        return true;
      case '/mcp':
        if (arg.isNotEmpty) {
          await _agent.runHostAction(trimmed);
        } else {
          _openMcpDialog();
        }
        return true;
      case '/memory':
        _toggleDrawer(AgentDrawerTab.memory);
        return true;
      case '/context':
        _toggleDrawer(AgentDrawerTab.context);
        return true;
      case '/settings':
        widget.onOpenSettings?.call();
        return true;
      case '/diagnose':
        _openDiagnoseModal();
        return true;
      case '/help':
        _openCommandPalette();
        return true;
      default:
        await _agent.runHostAction(trimmed);
        return true;
    }
  }

  Future<void> _send() async {
    if (_agent.sending || !widget.daemonController.isRunning) return;
    final originalText = _composerCtrl.text;
    final sentDraftKey = _draftBinding.activeKey;
    final pendingAttachments = List<String>.of(_draftBinding.attachments);
    final trimmed = originalText.trim();
    if (trimmed.isEmpty && pendingAttachments.isEmpty) return;
    _autocomplete.clear();
    if (trimmed.startsWith('!')) {
      final ok = await _agent.runShell(trimmed.substring(1).trim());
      if (ok && mounted) {
        _draftBinding.clearIfUnchanged(originalText, draftKey: sentDraftKey);
      }
      return;
    }
    if (trimmed.startsWith('/')) {
      _draftBinding.clearIfUnchanged(originalText, draftKey: sentDraftKey);
      await _executeSlash(trimmed);
      return;
    }
    final ok = await _agent.sendPrompt(
      trimmed,
      attachments: pendingAttachments,
    );
    if (ok && mounted) {
      _draftBinding.clearIfUnchanged(
        originalText,
        draftKey: sentDraftKey,
        removeAttachments: pendingAttachments,
      );
      setState(() {});
    }
    if (ok) {
      scrollChatToBottom(_scrollCtrl);
    }
  }

  void _toggleDrawer(AgentDrawerTab tab) {
    final active = _drawerCtrl.activeTab;
    final isShowingKind = _drawerOpen && active != null && active.kind == tab;
    if (isShowingKind) {
      _closeDrawer();
      return;
    }
    _openTabKind(tab);
  }

  String? _resolveArtifactPathForTap(String rawPath, int? line) {
    final normalized = rawPath.trim().replaceAll('\\', '/');
    if (normalized.isEmpty || !normalized.toLowerCase().endsWith('.md')) {
      return null;
    }
    final clean = normalized.startsWith('./')
        ? normalized.substring(2)
        : normalized;
    final root = _agent.workspaceRoot.trim();
    if (clean.startsWith('.meerai/artifacts/') ||
        clean.contains('/.meerai/artifacts/')) {
      final marker = '.meerai/artifacts/';
      final idx = clean.indexOf(marker);
      return idx == -1 ? clean : clean.substring(idx);
    }
    if (line != null || root.isEmpty) return null;
    try {
      final canonicalRoot = Directory(root).existsSync()
          ? Directory(root).resolveSymbolicLinksSync()
          : p.normalize(p.absolute(root));
      final sid = _agent.activeSessionId?.trim() ?? '';
      if (sid.isNotEmpty &&
          sid != '.' &&
          sid != '..' &&
          !sid.contains('/') &&
          !sid.contains('\\')) {
        final sessionCandidate = p.normalize(
          p.join(canonicalRoot, '.meerai', 'artifacts', sid, p.basename(clean)),
        );
        if (p.isWithin(canonicalRoot, sessionCandidate)) {
          final sf = File(sessionCandidate);
          if (sf.existsSync()) {
            final resolved = sf.resolveSymbolicLinksSync();
            if (p.isWithin(canonicalRoot, resolved)) {
              return p
                  .relative(resolved, from: canonicalRoot)
                  .replaceAll('\\', '/');
            }
          }
        }
      }
      final artifactCandidate = p.normalize(
        p.join(canonicalRoot, '.meerai', 'artifacts', p.basename(clean)),
      );
      if (p.isWithin(canonicalRoot, artifactCandidate)) {
        final f = File(artifactCandidate);
        if (f.existsSync()) {
          final resolved = f.resolveSymbolicLinksSync();
          if (p.isWithin(canonicalRoot, resolved)) {
            return p
                .relative(resolved, from: canonicalRoot)
                .replaceAll('\\', '/');
          }
        }
      }
      final directCandidate = p.isAbsolute(clean)
          ? p.normalize(clean)
          : p.normalize(p.join(canonicalRoot, clean));
      if (p.isWithin(canonicalRoot, directCandidate)) {
        final f = File(directCandidate);
        if (f.existsSync()) {
          final resolved = f.resolveSymbolicLinksSync();
          if (p.isWithin(canonicalRoot, resolved)) {
            return p
                .relative(resolved, from: canonicalRoot)
                .replaceAll('\\', '/');
          }
        }
      }
    } catch (_) {}
    return null;
  }

  bool _isLocalWorkspaceDirectory(String rawPath) {
    final rootRaw = _agent.workspaceRoot.trim();
    if (rootRaw.isEmpty) return false;
    var clean = rawPath.trim();
    if (clean.startsWith('@')) clean = clean.substring(1).trim();
    if (clean.isEmpty) return false;
    if (clean.endsWith('/')) return true;
    try {
      final canonicalRoot = Directory(rootRaw).resolveSymbolicLinksSync();
      final candidate = p.isAbsolute(clean)
          ? p.normalize(clean)
          : p.normalize(p.join(canonicalRoot, clean));
      if (candidate != canonicalRoot && !p.isWithin(canonicalRoot, candidate)) {
        return false;
      }
      return FileSystemEntity.typeSync(candidate, followLinks: false) ==
          FileSystemEntityType.directory;
    } catch (_) {
      return false;
    }
  }

  void _handleTranscriptFileTap(String path, int? line) {
    if (_isLocalWorkspaceDirectory(path)) {
      setState(() {
        _drawerOpen = true;
        _drawerCtrl.openFileAtLine(
          path,
          null,
          filesKind: AgentDrawerTab.files,
          filesTitle: AgentDrawerTab.files.label,
        );
      });
      widget.chrome?.setAgentRightRailOpen(true);
      return;
    }
    final artifactPath = _resolveArtifactPathForTap(path, line);
    if (artifactPath != null) {
      _openArtifact(artifactPath);
      return;
    }
    _openFileInDiff(path, line);
  }

  void _openFileInDiff(String path, int? line) {
    final clean = path.trim();
    if (clean.isEmpty) return;
    String resolved = clean;
    String status = 'V';
    var matchedChange = false;
    for (final change in _agent.fileChanges) {
      if (change.path == clean || change.path.endsWith('/$clean')) {
        resolved = change.path;
        status = change.status;
        matchedChange = true;
        break;
      }
    }
    if (!matchedChange) {
      String? bestWorkspaceMatch;
      for (final file in _agent.workspaceFiles) {
        if (file == clean) {
          bestWorkspaceMatch = file;
          break;
        }
        if (file.endsWith('/$clean')) {
          if (bestWorkspaceMatch == null ||
              file.length < bestWorkspaceMatch.length) {
            bestWorkspaceMatch = file;
          }
        }
      }
      if (bestWorkspaceMatch != null) {
        resolved = bestWorkspaceMatch;
      }
    }
    setState(() {
      _drawerOpen = true;
      _highlightedDiffLine = line;
      _drawerCtrl.openKind(
        AgentDrawerTab.diff,
        titleBuilder: _titleForAgentTab,
      );
    });
    widget.chrome?.setAgentRightRailOpen(true);
    unawaited(_agent.loadDiff(resolved, status: status));
  }

  Future<void> _confirmRewindTurn(String turnId) async {
    var selectedScope = 'both';
    final confirmed = await showConfirmDialog(
      context,
      title: 'Rewind turn?',
      message: 'Rewind session to turn "$turnId"?',
      confirmLabel: 'Rewind',
      confirmKey: const Key('confirm-rewind-button'),
      icon: Icons.undo,
      content: StatefulBuilder(
        builder: (context, setDialogState) => Select<String>(
          dropdownKey: const Key('rewind-scope-dropdown'),
          value: selectedScope,
          options: const [
            SelectOption(value: 'both', label: 'Code & conversation'),
            SelectOption(value: 'code', label: 'Code only'),
            SelectOption(value: 'conversation', label: 'Conversation only'),
          ],
          onChanged: (next) {
            if (next != null) {
              setDialogState(() => selectedScope = next);
            }
          },
        ),
      ),
    );
    if (confirmed) {
      final restored = await _agent.rewindTurn(turnId, scope: selectedScope);
      if (restored != null && restored.isNotEmpty && mounted) {
        _draftBinding.replaceText(restored);
      }
    }
  }

  void _closeDrawer() {
    setState(() {
      _drawerOpen = false;
    });
    widget.chrome?.setAgentRightRailOpen(false);
  }

  KeyEventResult _handleCenterKeyEvent(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    if (ModalRoute.of(context)?.isCurrent == false) {
      return KeyEventResult.ignored;
    }
    final primary = FocusManager.instance.primaryFocus;
    final isEditingText =
        _composerFocusNode.hasFocus ||
        primary?.context?.widget is EditableText ||
        primary?.context?.findAncestorWidgetOfExactType<EditableText>() != null;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.escape && _agent.isRunning) {
      unawaited(_agent.cancelActive());
      return KeyEventResult.handled;
    }
    if (isEditingText) return KeyEventResult.ignored;
    final approvals = _agent.activeSession?.pendingApprovals ?? const [];
    if (approvals.isEmpty) return KeyEventResult.ignored;
    final req = approvals.first;
    final keyboard = HardwareKeyboard.instance;
    if (keyboard.isMetaPressed ||
        keyboard.isControlPressed ||
        keyboard.isAltPressed) {
      return KeyEventResult.ignored;
    }
    if (key == LogicalKeyboardKey.keyY) {
      unawaited(_agent.decideApproval(req, 'accept'));
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.keyT) {
      unawaited(_agent.decideApproval(req, 'accept', scope: 'turn'));
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.keyA) {
      unawaited(
        _agent.decideApproval(req, 'acceptForSession', scope: 'session'),
      );
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.keyN) {
      unawaited(_agent.decideApproval(req, 'decline'));
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    final leftOpen = widget.chrome?.agentLeftRailOpen ?? true;
    final leftWidth = widget.chrome?.agentLeftWidth ?? _localLeftWidth;
    final rightWidth = widget.chrome?.agentRightWidth ?? _localRightWidth;
    final drawerTabs = [
      for (final tab in _drawerCtrl.tabs)
        AgentRightTabInstance(
          id: tab.id,
          kind: tab.kind,
          title: tab.title,
          artifactPath: tab.extraPath,
          artifactContent: tab.extraContent,
        ),
    ];

    return ListenableBuilder(
      listenable: _agent,
      builder: (context, _) {
        final ready = widget.daemonController.isRunning;
        final center = AgentChatCanvas(
          agent: _agent,
          ready: ready,
          bridge: widget.bridge,
          composer: _composer,
          actions: AgentCanvasActions(
            onKeyEvent: _handleCenterKeyEvent,
            onSend: () => unawaited(_send()),
            onApplyStarter: _applyStarterPrompt,
            onTranscriptFileTap: _handleTranscriptFileTap,
            onConfirmRewindTurn: (turnId) =>
                unawaited(_confirmRewindTurn(turnId)),
            onOpenTab: _openTabKind,
            onOpenModelPicker: _openModelPicker,
            onShowFolderPicker: _showFolderPicker,
            onOpenDiagnose: _openDiagnoseModal,
            onAttachImages: () => unawaited(_attachImages()),
            onAttachFile: () => unawaited(_attachFile()),
            onAttachFolder: () => unawaited(_attachFolder()),
            onSearchFiles: () => _openSearch(attachMode: true),
            onEditQueuedPrompt: _editQueuedPrompt,
            onRemoveAttachment: _removeAttachment,
          ),
        );

        return WorkbenchScaffold(
          leftOpen: leftOpen,
          leftWidth: leftWidth,
          leftHandleKey: const Key('agent-left-resize-handle'),
          onLeftWidthChanged: (w) {
            if (widget.chrome != null) {
              widget.chrome!.setAgentLeftWidth(w);
            } else {
              setState(() => _localLeftWidth = w);
            }
          },
          leftPane: FileDropTarget(
            backgroundKey: const Key('agent-history-drop-bg'),
            overlayKey: const Key('agent-sidebar-folder-drop-overlay'),
            visual: FileDropVisual.background,
            highlightOnAnyDrag: false,
            enabled: ready,
            priority: 10,
            isFallback: false,
            canAcceptHover: (count, hasDir) =>
                hasDir && (count == null || count == 1),
            canAcceptDrop: (payload) =>
                payload.paths.length == 1 && payload.hasDirectories,
            titleBuilder: (_) => 'Drop folder to open workspace',
            iconBuilder: (_) => Icons.folder_open_outlined,
            borderRadius: AppRadii.radiusLg,
            onFilesDropped: (paths) =>
                unawaited(_onSidebarFolderDropped(paths)),
            child: AgentSessionRail(
              controller: _agent,
              header: widget.sidebarHeader,
              enabled: ready,
              pickDirectory: widget.pickDirectory,
              onOpenFiles: ready
                  ? () => _openTabKind(AgentDrawerTab.files)
                  : null,
              onOpenInspector: ready
                  ? () => _openTabKind(AgentDrawerTab.diff)
                  : null,
              onOpenArtifacts: ready
                  ? () => _openTabKind(AgentDrawerTab.artifact)
                  : null,
              onOpenMcp: ready ? () => _openTabKind(AgentDrawerTab.mcp) : null,
              onOpenSettings: widget.onOpenGlobalSettings,
              changedFilesCount: _agent.fileChanges.length,
              sessionOrder: widget.sessionOrder,
              onReorderSessions: widget.onReorderSessions,
              hiddenWorkspaces: widget.hiddenWorkspaces,
              onSetWorkspaceHidden: widget.onSetWorkspaceHidden,
            ),
          ),
          center: FileDropTarget(
            backgroundKey: const Key('agent-thread-drop-bg'),
            overlayKey: const Key('agent-file-drop-overlay'),
            visual: FileDropVisual.background,
            enabled: ready,
            priority: 5,
            isFallback: true,
            onFilesDropped: _onFilesDropped,
            child: center,
          ),
          rightOpen: _drawerOpen,
          rightWidth: rightWidth,
          rightHandleKey: const Key('agent-right-resize-handle'),
          onRightWidthChanged: (w) {
            if (widget.chrome != null) {
              widget.chrome!.setAgentRightWidth(w);
            } else {
              setState(() => _localRightWidth = w);
            }
          },
          onDismissRightOverlay: _closeDrawer,
          rightPane: (!_drawerOpen && _drawerCtrl.tabs.isEmpty)
              ? null
              : AgentDrawerPanel(
                  key: _drawerPanelKey,
                  controller: _agent,
                  tabs: drawerTabs,
                  activeTabId: _drawerCtrl.activeTabId,
                  terminalKeys: _drawerCtrl.terminalKeys,
                  onSelectTab: (id) {
                    _drawerCtrl.selectTab(id);
                    if (mounted) setState(() {});
                  },
                  onCloseTab: _closeTabInstance,
                  onNewLauncherTab: () {
                    _drawerCtrl.openLauncher();
                    setState(() => _drawerOpen = true);
                  },
                  onOpenKind: (kind) => _openTabKind(kind),
                  onNewTerminal: () => _openTabKind(
                    AgentDrawerTab.terminal,
                    allowDuplicate: true,
                  ),
                  onOpenFile: (path) => _openFileInDiff(path, null),
                  onOpenArtifact: _openArtifact,
                  onClose: _closeDrawer,
                  highlightedLine: _highlightedDiffLine,
                  fileOpenRequest: _drawerCtrl.fileOpenRequest,
                  bridge: widget.bridge,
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
    final summary = _agent.activeSession?.summary;
    final catalog = _agent.providersCatalog;
    ProviderSummary? providerSummary;
    if (summary?.provider != null && catalog != null) {
      for (final p in catalog.providers) {
        if (p.id == summary!.provider) {
          providerSummary = p;
          break;
        }
      }
    }
    unawaited(
      showDiagnoseDialog(
        context,
        title: 'Session diagnostics',
        subtitle: summary?.model,
        metrics: _agent.activeSession?.metrics ?? const AgentTurnMetrics(),
        contextBreakdown: _agent.contextBreakdown,
        isRunning: _agent.isRunning,
        providerInfo: ProviderInfo(
          provider: summary?.provider,
          model: summary?.model,
          backendType: summary?.backendType,
          acpPreset: summary?.acpPreset,
          baseUrl: providerSummary?.baseUrl,
          adapter: providerSummary?.adapter,
        ),
      ),
    );
  }

  void _editQueuedPrompt(int index) {
    final queued = _agent.queuedPrompts;
    if (index < 0 || index >= queued.length) return;
    final text = queued[index];
    _agent.removeQueuedPrompt(index);
    _draftBinding.replaceText(
      text,
      focusNode: _composerFocusNode,
      mode: DraftTextInsertMode.appendLine,
    );
  }
}
