import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path/path.dart' as p;

import '../../api/agent_api_client.dart';
import '../../api/protocol_models.dart';
import '../../bridge/rust_bridge.dart';
import '../../daemon/daemon_controller.dart';
import '../../plugins/desktop_plugin.dart';
import '../../shell/file_drop_service.dart';
import '../../shell/meerai_shell.dart';
import '../../shell/shell_chrome_state.dart';
import '../../shell/shell_overlays.dart';
import '../../theme/app_theme.dart';
import '../../ui/settings_window.dart';
import '../../ui/shared/model_picker_dialog.dart';
import '../../ui/widgets/activity_row.dart';
import '../../ui/widgets/timeline_grouper.dart';
import '../../ui/widgets/brand_mark.dart';
import '../../ui/widgets/chat_scroll.dart';
import '../../ui/widgets/composer.dart';
import '../../ui/widgets/composer_model_indicator.dart';
import '../../ui/widgets/confirm_dialog.dart';
import '../../ui/widgets/empty_state.dart';
import '../../ui/widgets/file_drop_zone.dart';
import '../../ui/widgets/app_icons.dart';
import '../../ui/widgets/resizable_pane.dart';
import '../../ui/widgets/select.dart';
import '../../ui/widgets/starter_prompts.dart';
import '../../ui/widgets/transcript.dart';
import '../../ui/widgets/workbench_header.dart';
import 'agent_controller.dart';
import 'agent_drawer_panel.dart';
import 'agent_modals.dart';
import 'agent_session_rail.dart';
import 'agent_transcript_cards.dart';

const List<StarterPrompt> _starterPrompts = [
  StarterPrompt(
    icon: Icons.account_tree_outlined,
    title: 'Explore this repository',
    prompt: 'Summarize the architecture, key crates/packages, and test commands in this repository.',
  ),
  StarterPrompt(
    icon: Icons.rate_review_outlined,
    title: 'Review recent changes',
    prompt: 'Inspect git status and diff, then flag any bugs, regressions, or missing tests.',
  ),
  StarterPrompt(
    icon: Icons.bug_report_outlined,
    title: 'Fix a failing test',
    prompt: 'Run the relevant tests, diagnose any failure, and propose the smallest fix.',
  ),
];

class AgentModeView extends StatefulWidget {
  const AgentModeView({
    super.key,
    required this.daemonController,
    this.bridge,
    this.chrome,
    this.clientFactory,
    this.pickDirectory,
    this.pickFile,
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
  });

  final DaemonController daemonController;
  final MeeraiRustBridge? bridge;
  final ShellChromeState? chrome;
  final AgentClientFactory? clientFactory;
  final PickDirectoryCallback? pickDirectory;
  final PickFileCallback? pickFile;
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

  @override
  State<AgentModeView> createState() => _AgentModeViewState();
}

class _AutocompleteState {
  const _AutocompleteState({
    this.items = const [],
    this.popupKey,
    this.isSlash = false,
  });

  final List<AutocompleteItem> items;
  final Key? popupKey;
  final bool isSlash;
}

class _AgentModeViewState extends State<AgentModeView> {
  late final AgentApiClient _apiClient;
  late final AgentController _agent;
  final TextEditingController _composerCtrl = TextEditingController();
  final FocusNode _composerFocusNode = FocusNode();
  final ScrollController _scrollCtrl = ScrollController();
  final GlobalKey _drawerPanelKey = GlobalKey();
  String _foldedCacheKey = '';
  List<TimelineItem> _cachedFolded = const [];
  final Map<String, GlobalKey> _terminalKeys = {};
  final ValueNotifier<_AutocompleteState> _autocomplete = ValueNotifier(
    const _AutocompleteState(),
  );

  final List<AgentRightTabInstance> _openTabs = [];
  String? _activeTabId;
  bool _drawerOpen = false;
  int _tabSeq = 0;
  int? _highlightedDiffLine;
  bool _backendInitialized = false;
  double _localLeftWidth = 240;
  double _localRightWidth = 640;
  ThemeTokens? _lastReportedTheme;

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
    _composerCtrl.addListener(_onComposerChanged);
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

  AgentRightTabInstance _makeTab(AgentDrawerTab kind) {
    _tabSeq++;
    final countOfKind = _openTabs.where((t) => t.kind == kind).length;
    final title = (kind == AgentDrawerTab.terminal && countOfKind > 0)
        ? '${kind.label} ${countOfKind + 1}'
        : kind.label;
    return AgentRightTabInstance(id: 'tab-$_tabSeq', kind: kind, title: title);
  }

  void _openKindInternal(AgentDrawerTab kind, {bool allowDuplicate = false}) {
    if (!allowDuplicate) {
      for (final existing in _openTabs) {
        if (existing.kind == kind) {
          _activeTabId = existing.id;
          return;
        }
      }
    }
    final nextTab = _makeTab(kind);
    _openTabs.add(nextTab);
    _activeTabId = nextTab.id;
  }

  void _openTabKind(AgentDrawerTab kind, {bool allowDuplicate = false}) {
    setState(() {
      _drawerOpen = true;
      _openKindInternal(kind, allowDuplicate: allowDuplicate);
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
    setState(() {
      _drawerOpen = true;
      for (final existing in _openTabs) {
        if (existing.kind == AgentDrawerTab.artifact &&
            existing.artifactPath == normalized) {
          _activeTabId = existing.id;
          return;
        }
      }
      _tabSeq++;
      final base = p.basename(normalized);
      final nextTab = AgentRightTabInstance(
        id: 'tab-$_tabSeq',
        kind: AgentDrawerTab.artifact,
        title: base.isNotEmpty ? base : AgentDrawerTab.artifact.label,
        artifactPath: normalized,
        artifactContent: content,
      );
      _openTabs.add(nextTab);
      _activeTabId = nextTab.id;
    });
    widget.chrome?.setAgentRightRailOpen(true);
  }

  void _closeTabInstance(String id) {
    setState(() {
      final idx = _openTabs.indexWhere((t) => t.id == id);
      if (idx == -1) return;
      _openTabs.removeAt(idx);
      _terminalKeys.remove(id);
      if (_openTabs.isEmpty) {
        _activeTabId = null;
        _drawerOpen = false;
      } else if (_activeTabId == id) {
        final nextIdx = idx.clamp(0, _openTabs.length - 1);
        _activeTabId = _openTabs[nextIdx].id;
      }
    });
    widget.chrome?.setAgentRightRailOpen(_drawerOpen && _openTabs.isNotEmpty);
  }

  void _syncToChrome() {
    final tokens = _agent.hostInfo?.settings.theme;
    if (tokens != null && tokens != _lastReportedTheme) {
      _lastReportedTheme = tokens;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        widget.onHostThemeChanged?.call(tokens);
      });
    }
    var diffAdditions = 0;
    var diffDeletions = 0;
    var hasDiffTotals = false;
    for (final change in _agent.fileChanges) {
      final cached = _agent.cachedDiff(change.path);
      if (cached != null) {
        diffAdditions += cached.additions;
        diffDeletions += cached.deletions;
        hasDiffTotals = true;
      }
    }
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
      diffAdditions: diffAdditions,
      diffDeletions: diffDeletions,
      hasDiffTotals: hasDiffTotals,
      activeTasksCount: activeTasksCount,
      pendingApprovals: _agent.activeSession?.pendingApprovals ?? const [],
      pendingQuestions: _agent.activeSession?.pendingQuestions ?? const [],
    );
  }

  @override
  void dispose() {
    widget.daemonController.removeListener(_onDaemonChanged);
    widget.chrome?.removeListener(_onChromeChanged);
    _agent.removeListener(_syncToChrome);
    _composerCtrl.removeListener(_onComposerChanged);
    _composerCtrl.dispose();
    _composerFocusNode.dispose();
    _scrollCtrl.dispose();
    _autocomplete.dispose();
    _agent.dispose();
    _apiClient.close();
    super.dispose();
  }

  void _clearAutocomplete() {
    if (_autocomplete.value.items.isNotEmpty ||
        _autocomplete.value.popupKey != null) {
      _autocomplete.value = const _AutocompleteState();
    }
  }

  void _onComposerChanged() {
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
      _autocomplete.value = _AutocompleteState(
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
        _autocomplete.value = _AutocompleteState(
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
        );
        return;
      }
    }

    _clearAutocomplete();
  }

  void _selectAutocomplete(AutocompleteItem item) {
    if (_autocomplete.value.isSlash) {
      _composerCtrl.value = TextEditingValue(
        text: item.insertText,
        selection: TextSelection.collapsed(offset: item.insertText.length),
      );
    } else {
      final text = _composerCtrl.text;
      final atIdx = text.lastIndexOf('@');
      final next = atIdx == -1
          ? '@${item.insertText} '
          : '${text.substring(0, atIdx)}@${item.insertText} ';
      _composerCtrl.value = TextEditingValue(
        text: next,
        selection: TextSelection.collapsed(offset: next.length),
      );
    }
    _clearAutocomplete();
  }

  Future<void> _attachImages() async {
    const group = XTypeGroup(
      label: 'Images',
      extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'svg'],
    );
    final files = await openFiles(acceptedTypeGroups: const [group]);
    for (final file in files) {
      if (file.path.isNotEmpty) {
        _agent.addAttachment(file.path);
      }
    }
  }

  Future<void> _attachFile() async {
    if (widget.pickFile != null) {
      final picked = await widget.pickFile!();
      if (picked != null && picked.isNotEmpty) {
        _agent.addAttachment(picked);
      }
      return;
    }
    final file = await openFile();
    if (file != null && file.path.isNotEmpty) {
      _agent.addAttachment(file.path);
    }
  }

  Future<void> _attachFolder() async {
    final initialDirectory = _agent.workspaceRoot.isEmpty
        ? null
        : _agent.workspaceRoot;
    final picked = widget.pickDirectory != null
        ? await widget.pickDirectory!(initialDirectory: initialDirectory)
        : await getDirectoryPath(initialDirectory: initialDirectory);
    if (picked != null && picked.isNotEmpty) {
      _agent.addAttachment(picked);
    }
  }

  void _onFilesDropped(List<String> paths) {
    for (final path in paths) {
      _agent.addAttachment(path);
    }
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
    final effortLevels =
        _agent.hostInfo?.settings.context.effortLevels ?? const [];
    showDialog<void>(
      context: context,
      builder: (_) => ModelPickerDialog(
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
        loadCatalog: _apiClient.fetchProvidersCatalog,
        onSelectModel: _agent.setModel,
        onChangeEffort: _agent.setEffort,
        onChangeTemperature: _agent.setTemperature,
        onChangeContextWindow: _agent.setModelContextWindow,
        onForgetModel: _agent.forgetModel,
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
              _agent.addAttachment(path);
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
    if (widget.pickDirectory == null) return;
    final picked = await widget.pickDirectory!(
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
    final trimmed = originalText.trim();
    if (trimmed.isEmpty && _agent.attachments.isEmpty) return;
    _clearAutocomplete();
    if (trimmed.startsWith('!')) {
      final ok = await _agent.runShell(trimmed.substring(1).trim());
      if (ok && mounted && _composerCtrl.text == originalText) {
        _composerCtrl.clear();
      }
      return;
    }
    if (trimmed.startsWith('/')) {
      _composerCtrl.clear();
      await _executeSlash(trimmed);
      return;
    }
    final ok = await _agent.sendPrompt(trimmed);
    if (ok && mounted && _composerCtrl.text == originalText) {
      _composerCtrl.clear();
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
  }

  void _toggleDrawer(AgentDrawerTab tab) {
    final activeIdx = _activeTabId == null
        ? -1
        : _openTabs.indexWhere((t) => t.id == _activeTabId);
    final isShowingKind =
        _drawerOpen && activeIdx != -1 && _openTabs[activeIdx].kind == tab;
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
          p.join(
            canonicalRoot,
            '.meerai',
            'artifacts',
            sid,
            p.basename(clean),
          ),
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

  void _handleTranscriptFileTap(String path, int? line) {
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
      _openKindInternal(AgentDrawerTab.diff);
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
            SelectOption(
              value: 'conversation',
              label: 'Conversation only',
            ),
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
        _composerCtrl.value = TextEditingValue(
          text: restored,
          selection: TextSelection.collapsed(offset: restored.length),
        );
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

    return ListenableBuilder(
      listenable: _agent,
      builder: (context, _) {
        final center = Focus(
          onKeyEvent: _handleCenterKeyEvent,
          child: Column(
            children: [
              if (_agent.error != null)
                NoticeBanner(
                  message: _agent.error!,
                  tone: AppTone.destructive,
                  onDismiss: _agent.dismissError,
                ),
              if (_agent.notice != null)
                NoticeBanner(
                  message: _agent.notice!,
                  tone: AppTone.success,
                  scrollable: true,
                  onDismiss: _agent.dismissNotice,
                ),
              Expanded(child: _buildTimeline(context)),
              _buildComposer(context),
            ],
          ),
        );

        return AdaptiveWorkbench(
          leftOpen: leftOpen,
          leftPane: ResizablePane(
            width: leftWidth,
            minWidth: 200,
            maxWidth: 420,
            defaultWidth: 240,
            edge: PaneEdge.left,
            onWidthChanged: (w) {
              if (widget.chrome != null) {
                widget.chrome!.setAgentLeftWidth(w);
              } else {
                setState(() => _localLeftWidth = w);
              }
            },
            child: FileDropTarget(
              backgroundKey: const Key('agent-history-drop-bg'),
              overlayKey: const Key('agent-sidebar-folder-drop-overlay'),
              visual: FileDropVisual.background,
              highlightOnAnyDrag: false,
              enabled: widget.daemonController.isRunning,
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
                enabled: widget.daemonController.isRunning,
                pickDirectory: widget.pickDirectory,
                onOpenFiles: widget.daemonController.isRunning
                    ? () => _openTabKind(AgentDrawerTab.files)
                    : null,
                onOpenInspector: widget.daemonController.isRunning
                    ? () => _openTabKind(AgentDrawerTab.diff)
                    : null,
                onOpenArtifacts: widget.daemonController.isRunning
                    ? () => _openTabKind(AgentDrawerTab.artifact)
                    : null,
                onOpenMcp: widget.daemonController.isRunning
                    ? () => _openTabKind(AgentDrawerTab.mcp)
                    : null,
                onOpenSettings: widget.onOpenGlobalSettings,
                changedFilesCount: _agent.fileChanges.length,
                sessionOrder: widget.sessionOrder,
                onReorderSessions: widget.onReorderSessions,
                hiddenWorkspaces: widget.hiddenWorkspaces,
                onSetWorkspaceHidden: widget.onSetWorkspaceHidden,
              ),
            ),
          ),
          center: FileDropTarget(
            backgroundKey: const Key('agent-thread-drop-bg'),
            overlayKey: const Key('agent-file-drop-overlay'),
            visual: FileDropVisual.background,
            enabled: widget.daemonController.isRunning,
            priority: 5,
            isFallback: true,
            onFilesDropped: _onFilesDropped,
            child: center,
          ),
          rightOpen: _drawerOpen,
          onDismissRightOverlay: _closeDrawer,
          rightPane: (!_drawerOpen && _openTabs.isEmpty)
              ? null
              : ResizablePane(
                  width: rightWidth,
                  minWidth: 320,
                  maxWidth: 920,
                  defaultWidth: 640,
                  edge: PaneEdge.right,
                  onWidthChanged: (w) {
                    if (widget.chrome != null) {
                      widget.chrome!.setAgentRightWidth(w);
                    } else {
                      setState(() => _localRightWidth = w);
                    }
                  },
                  child: AgentDrawerPanel(
                    key: _drawerPanelKey,
                    controller: _agent,
                    tabs: List.unmodifiable(_openTabs),
                    activeTabId: _activeTabId,
                    terminalKeys: _terminalKeys,
                    onSelectTab: (id) => setState(() => _activeTabId = id),
                    onCloseTab: _closeTabInstance,
                    onNewLauncherTab: () => setState(() {
                      _drawerOpen = true;
                      _activeTabId = null;
                    }),
                    onOpenKind: (kind) => _openTabKind(kind),
                    onNewTerminal: () => _openTabKind(
                      AgentDrawerTab.terminal,
                      allowDuplicate: true,
                    ),
                    onOpenFile: (path) => _openFileInDiff(path, null),
                    onOpenArtifact: _openArtifact,
                    onClose: _closeDrawer,
                    highlightedLine: _highlightedDiffLine,
                    bridge: widget.bridge,
                  ),
                ),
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

  String _approvalModeLabel(String? mode) {
    return switch (mode) {
      'plan' => 'Plan',
      'auto' => 'Auto',
      _ => 'Ask',
    };
  }

  String _approvalModeHint(String? mode) {
    return switch (mode) {
      'plan' => 'Plan mode: the agent proposes steps before it edits files.',
      'auto' => 'Auto mode: the agent runs tools without asking each time.',
      _ => 'Ask mode: the agent asks before each tool call.',
    };
  }

  Widget _buildTimeline(BuildContext context) {
    final colors = AppColors.of(context);
    final session = _agent.activeSession;
    final entries = _agent.isClearedView
        ? const <AgentTranscriptEntry>[]
        : (session?.entries ?? const <AgentTranscriptEntry>[]);
    final approvals = session?.pendingApprovals ?? const [];
    final questions = session?.pendingQuestions ?? const [];
    final streaming = session?.streamingText ?? '';
    final streamingReasoning = session?.streamingReasoning ?? '';
    final isStreaming =
        streaming.isNotEmpty ||
        streamingReasoning.isNotEmpty ||
        _agent.isRunning;

    if (entries.isEmpty &&
        approvals.isEmpty &&
        questions.isEmpty &&
        !isStreaming) {
      return EmptyState(
        customIcon: const BrandMark(size: 46, subtle: true),
        title: 'What should we build today?',
        maxWidth: 740,
        footer: StarterPromptList(
          prompts: _starterPrompts,
          onSelected: _applyStarterPrompt,
        ),
      );
    }

    final lastEntry = entries.isNotEmpty ? entries.last : null;
    final foldedKey =
        '${_agent.activeSessionId}:${entries.length}:'
        '${entries.isNotEmpty ? entries.first.id : ""}:'
        '${lastEntry?.id ?? ""}:${lastEntry?.text.length ?? 0}:'
        '${lastEntry?.status ?? ""}:${lastEntry?.output?.length ?? 0}';
    final List<TimelineItem> folded;
    if (foldedKey == _foldedCacheKey) {
      folded = _cachedFolded;
    } else {
      final rawEntries = entries
          .map(TimelineRawEntry.fromAgent)
          .toList(growable: false);
      folded = foldTimelineActivity(groupTimelineEntries(rawEntries));
      _foldedCacheKey = foldedKey;
      _cachedFolded = folded;
    }

    Widget buildForkButton({
      required Key key,
      required String sessionId,
      String? turnId,
    }) {
      return IconButton(
        key: key,
        tooltip: 'Fork from this message',
        onPressed: () => _agent.forkSession(sessionId, turnId: turnId),
        icon: Icon(Icons.call_split, size: 13.5, color: colors.mutedForeground),
        constraints: const BoxConstraints.tightFor(width: 24, height: 24),
        padding: EdgeInsets.zero,
      );
    }

    List<Widget> promptActions(TimelineRawEntry entry) {
      final turnId = entry.turnId;
      final hasTurn = turnId != null && turnId.isNotEmpty;
      return [
        if (hasTurn)
          IconButton(
            key: Key('rewind-turn-$turnId'),
            tooltip: 'Rewind to this turn',
            onPressed: () => unawaited(_confirmRewindTurn(turnId)),
            icon: Icon(Icons.undo, size: 14, color: colors.mutedForeground),
            constraints: const BoxConstraints.tightFor(width: 24, height: 24),
            padding: EdgeInsets.zero,
          ),
      ];
    }

    final turnIdsForIndex = List<String?>.filled(folded.length, null);
    String? runningTurnId;
    for (var i = 0; i < folded.length; i++) {
      final item = folded[i];
      if (item is TimelinePromptItem &&
          item.entry.turnId != null &&
          item.entry.turnId!.isNotEmpty) {
        runningTurnId = item.entry.turnId;
      }
      turnIdsForIndex[i] = runningTurnId;
    }

    final activeSid = _agent.activeSessionId;

    final items = <Widget>[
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
              workspaceRoot: _agent.workspaceRoot,
              actions: promptActions(entry),
            ),
            TimelineActivityDigestItem() => ActivityDigestRow(
              item: folded[i] as TimelineActivityDigestItem,
              onOpenFile: _handleTranscriptFileTap,
            ),
            TimelineThoughtItem() => ReasoningBlock(
              reasoning: (folded[i] as TimelineThoughtItem).reasoning,
              isStreaming: (folded[i] as TimelineThoughtItem).isStreaming,
            ),
            TimelineExploreGroupItem() => ExploreGroupRow(
              item: folded[i] as TimelineExploreGroupItem,
              onOpenFile: _handleTranscriptFileTap,
            ),
            TimelineCommandItem() => CommandRow(
              item: folded[i] as TimelineCommandItem,
            ),
            TimelineEditGroupItem() => EditGroupRow(
              item: folded[i] as TimelineEditGroupItem,
              onOpenFile: _handleTranscriptFileTap,
            ),
            TimelineOtherToolItem() => OtherToolRow(
              item: folded[i] as TimelineOtherToolItem,
            ),
            TimelineAssistantItem(:final entry) => AssistantMessage(
              text: entry.text,
              reasoning: entry.reasoning,
              bridge: widget.bridge,
              copyKey: Key('copy-assistant-${entry.id}'),
              onFileLinkTap: _handleTranscriptFileTap,
              actions: [
                if (activeSid != null && entry.text.trim().isNotEmpty)
                  buildForkButton(
                    key: Key('fork-assistant-${entry.id}'),
                    sessionId: activeSid,
                    turnId: turnIdsForIndex[i],
                  ),
              ],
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
            streamingText: streaming,
            streamingReasoning: streamingReasoning,
            activeTool: session?.summary.activeTool,
            bridge: widget.bridge,
            onFileLinkTap: _handleTranscriptFileTap,
          ),
        ),
      for (final req in approvals)
        Padding(
          key: ValueKey('approval-${req.requestId}'),
          padding: const EdgeInsets.only(bottom: AppSpacing.sm),
          child: AgentApprovalCard(request: req, controller: _agent),
        ),
      for (final req in questions)
        Padding(
          key: ValueKey('question-${req.requestId}'),
          padding: const EdgeInsets.only(bottom: AppSpacing.sm),
          child: AgentQuestionCard(request: req, controller: _agent),
        ),
      if (_agent.fileChanges.isNotEmpty)
        Padding(
          key: const ValueKey('chat-changed-files-summary'),
          padding: const EdgeInsets.only(bottom: AppSpacing.lg),
          child: _ChangedFilesSummaryBar(
            controller: _agent,
            onReview: () => _openTabKind(AgentDrawerTab.diff),
          ),
        ),
    ];

    return ChatScrollView(
      scrollController: _scrollCtrl,
      restoreKey: 'agent:${_agent.activeSessionId ?? "session"}',
      itemCount: items.length,
      itemBuilder: (context, index) => items[index],
      mapEntries: buildChatMapEntries(
        folded,
        workspaceRoot: _agent.workspaceRoot,
      ),
      maxWidth: 760,
    );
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
    final existing = _composerCtrl.text;
    final next = existing.trim().isEmpty ? text : '$existing\n$text';
    _composerCtrl.value = TextEditingValue(
      text: next,
      selection: TextSelection.collapsed(offset: next.length),
    );
    _composerFocusNode.requestFocus();
  }

  Widget _buildComposer(BuildContext context) {
    final colors = AppColors.of(context);
    final ready = widget.daemonController.isRunning;
    final summary = _agent.activeSession?.summary;
    final root = _agent.activeSession != null ? _agent.workspaceRoot : '';
    final repoLabel = root.isEmpty ? 'Select folder' : p.basename(root);
    final branch = _agent.hostInfo?.gitBranch?.trim();

    return ValueListenableBuilder<_AutocompleteState>(
      valueListenable: _autocomplete,
      builder: (context, ac, _) => Composer(
        controller: _composerCtrl,
        focusNode: _composerFocusNode,
        inputKey: const Key('agent-composer-input'),
        sendButtonKey: const Key('agent-send-button'),
        stopButtonKey: const Key('agent-stop-button'),
        hintText: 'Ask anything, @ to mention, / for commands, ! for shell',
        enabled: true,
        sendEnabled: ready,
        isRunning: _agent.isRunning,
        isSending: _agent.sending,
        allowQueueWhileRunning: true,
        onSend: () => unawaited(_send()),
        onStop: () => unawaited(_agent.cancelActive()),
        queue: ComposerQueueConfig(
          prompts: _agent.queuedPrompts,
          onSteer: (i) => unawaited(_agent.steerQueued(i)),
          onEdit: _editQueuedPrompt,
          onRemove: _agent.removeQueuedPrompt,
        ),
        attachments: ComposerAttachmentsConfig(
          items: _agent.attachments,
          onAttachImage: ready ? () => unawaited(_attachImages()) : null,
          onAttachFile: ready ? () => unawaited(_attachFile()) : null,
          onAttachFolder: ready ? () => unawaited(_attachFolder()) : null,
          onSearchFiles: ready ? () => _openSearch(attachMode: true) : null,
          onRemove: _agent.removeAttachment,
        ),
        autocomplete: ComposerAutocompleteConfig(
          items: ac.items,
          popupKey: ac.popupKey,
          onSelect: _selectAutocomplete,
          onDismiss: _clearAutocomplete,
        ),
        diagnostics: ComposerDiagnosticsConfig(
          contextBreakdown: _agent.contextBreakdown,
          metrics: _agent.activeSession?.metrics,
          onOpenDiagnose: ready ? _openDiagnoseModal : null,
        ),
        maxWidth: 760,
        headerBar: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              InkWell(
                borderRadius: AppRadii.radiusSm,
                hoverColor: colors.hoverSurface,
                onTap: !ready || widget.pickDirectory == null
                    ? null
                    : _showFolderPicker,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 4,
                    vertical: 2,
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      FolderIcon(size: 13, color: colors.mutedForeground),
                      const SizedBox(width: 5),
                      Text(
                        repoLabel,
                        style: TextStyle(
                          fontSize: 12,
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              if (branch != null && branch.isNotEmpty) ...[
                const SizedBox(width: 10),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    BranchIcon(size: 12.5, color: colors.mutedForeground),
                    const SizedBox(width: 4),
                    Text(
                      branch,
                      style: AppTypography.monoStyle(
                        11.5,
                        color: colors.mutedForeground,
                        height: 1.2,
                      ),
                    ),
                  ],
                ),
              ],
            ],
          ),
        ),
        leadingControls: [
          Builder(
            builder: (_) {
              final modelVisual = resolveComposerModelVisual(
                catalog: _agent.providersCatalog,
                providerId: summary?.provider,
                modelId: summary?.model,
                backendType: summary?.backendType,
                acpPreset: summary?.acpPreset,
              );
              return ComposerChip(
                key: const Key('agent-composer-model-button'),
                leading: modelVisual.showLeading
                    ? ComposerModelLeading(visual: modelVisual)
                    : null,
                label: summary?.model?.isNotEmpty == true
                    ? summary!.model!
                    : (_agent.providersCatalog?.defaultModel?.isNotEmpty == true
                        ? _agent.providersCatalog!.defaultModel!
                        : 'Select model'),
                trailing: modelVisual.showStatusPill
                    ? ComposerModelStatusPill(visual: modelVisual)
                    : null,
                tooltip: modelVisual.tooltip,
                tone: ComposerChipTone.prominent,
                showChevron: true,
                onTap: ready ? _openModelPicker : null,
              );
            },
          ),
        ],
        trailingControls: [
          ComposerChip(
            leading: const Icon(Icons.shield_outlined),
            label: _approvalModeLabel(summary?.approvalMode),
            tooltip: _approvalModeHint(summary?.approvalMode),
            tone: ComposerChipTone.muted,
            onTap: ready ? _agent.cycleMode : null,
          ),
        ],
      ),
    );
  }
}

class _ChangedFilesSummaryBar extends StatelessWidget {
  const _ChangedFilesSummaryBar({
    required this.controller,
    required this.onReview,
  });

  final AgentController controller;
  final VoidCallback onReview;

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);
    final count = controller.fileChanges.length;
    var additions = 0;
    var deletions = 0;
    var hasTotals = false;
    for (final change in controller.fileChanges) {
      final cached = controller.cachedDiff(change.path);
      if (cached != null) {
        additions += cached.additions;
        deletions += cached.deletions;
        hasTotals = true;
      }
    }
    final label = count == 1 ? '1 file changed' : '$count files changed';

    return Material(
      color: colors.surfaceElevated,
      borderRadius: AppRadii.radiusLg,
      child: InkWell(
        key: const Key('chat-changed-files-bar'),
        borderRadius: AppRadii.radiusLg,
        hoverColor: colors.hoverSurface,
        onTap: onReview,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
          decoration: BoxDecoration(
            borderRadius: AppRadii.radiusLg,
            border: Border.all(color: colors.border),
          ),
          child: Row(
            children: [
              Expanded(
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Flexible(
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
                    if (hasTotals) ...[
                      const SizedBox(width: 8),
                      Text(
                        '+$additions',
                        style: AppTypography.monoStyle(
                          11.5,
                          color: colors.successText,
                          fontWeight: FontWeight.w600,
                          height: 1.15,
                        ),
                      ),
                      const SizedBox(width: 5),
                      Text(
                        '-$deletions',
                        style: AppTypography.monoStyle(
                          11.5,
                          color: colors.destructiveText,
                          fontWeight: FontWeight.w600,
                          height: 1.15,
                        ),
                      ),
                    ],
                    const SizedBox(width: 4),
                    ChevronIcon(
                      direction: ChevronDirection.right,
                      size: 15,
                      color: colors.mutedForeground,
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 10),
              OutlinedButton.icon(
                key: const Key('chat-changed-files-review-button'),
                style: AppButtonStyles.compactOutlined(context),
                onPressed: onReview,
                icon: const Icon(Icons.difference_outlined, size: 13.5),
                label: const Text('Review'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
