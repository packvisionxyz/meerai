import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../api/protocol_models.dart';
import '../../../api/studio_api_client.dart';
import '../../../bridge/rust_bridge.dart';
import '../../../shell/shell_chrome_state.dart';
import '../../../theme/app_theme.dart';
import '../../../ui/pick_directory.dart';
import '../../../ui/shared/composer_attachments.dart';
import '../../../ui/shared/model_picker_dialog.dart';
import '../../../ui/widgets/app_icons.dart';
import '../../../ui/widgets/app_toast.dart';
import '../../../ui/widgets/approval_card.dart';
import '../../../ui/widgets/approval_mode_menu.dart';
import '../../../ui/widgets/brand_mark.dart';
import '../../../ui/widgets/chat_commands.dart';
import '../../../ui/widgets/chat_section.dart';
import '../../../ui/widgets/composer.dart';
import '../../../ui/widgets/composer_draft_store.dart';
import '../../../ui/widgets/composer_model_indicator.dart';
import '../../../ui/widgets/confirm_dialog.dart';
import '../../../ui/widgets/empty_state.dart';
import '../../../ui/widgets/file_drop_zone.dart';
import '../../../ui/widgets/markdown_view.dart';
import '../../../ui/widgets/popup_menu.dart';
import '../../../ui/widgets/question_prompt_card.dart';
import '../../../ui/widgets/shared_slash_commands.dart';
import '../../../ui/widgets/starter_prompts.dart';
import '../../../ui/widgets/tap_surface.dart';
import '../../../ui/widgets/timeline_list.dart';
import '../../../ui/widgets/workbench_header.dart';
import '../studio_thread_scope.dart';
import 'studio_starter_prompts.dart';

const List<ChatSlashCommand> _studioSlashCommands = [
  ChatSlashCommand(
    name: '/new',
    args: '[prompt]',
    description: 'Start a new session',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/compact',
    args: '[focus]',
    description: 'Compact and continue in a new session',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/cancel',
    description: 'Stop the active turn',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/reset',
    description: 'Reset the active session',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/delete',
    description: 'Delete the active session',
    group: 'Session',
  ),
  ChatSlashCommand(
    name: '/mode',
    args: '<ask|auto|plan>',
    description: 'Switch approval mode for the active role',
    takesArg: true,
    group: 'Role & Model',
  ),
  ChatSlashCommand(
    name: '/role',
    args: '<role_id>',
    description: 'Switch worker role for this session',
    takesArg: true,
    group: 'Role & Model',
  ),
  ChatSlashCommand(
    name: '/effort',
    args: '<low|medium|high|extrahigh|max>',
    description: 'Set reasoning effort',
    takesArg: true,
    group: 'Role & Model',
  ),
  ChatSlashCommand(
    name: '/model',
    description: 'Choose model, effort & temperature',
    group: 'Role & Model',
  ),
  ChatSlashCommand(
    name: '/plan',
    args: '[goal]',
    description: 'Plan Epics and tickets with Product Manager',
    takesArg: true,
    group: 'Board',
  ),
  ChatSlashCommand(
    name: '/epic',
    args: '<title or scope>',
    description: 'Create an Epic with Product Manager',
    takesArg: true,
    group: 'Board',
  ),
  ChatSlashCommand(
    name: '/cr',
    args: '<title or brief>',
    description: 'Create a Change Request with Product Manager',
    takesArg: true,
    group: 'Board',
  ),
  ChatSlashCommand(
    name: '/initiative',
    args: '[name|clear]',
    description: 'Scope chat to a Board Initiative',
    takesArg: true,
    group: 'Board',
  ),
  ChatSlashCommand(
    name: '/skill',
    args: '<id> [prompt]',
    description: 'Apply a project skill to this session',
    takesArg: true,
    group: 'Skills',
  ),
  ChatSlashCommand(
    name: '/skills',
    description: 'Browse and apply project skills',
    group: 'Skills',
  ),
  ChatSlashCommand(
    name: '/help',
    description: 'Show available commands and skills',
    group: 'Help',
  ),
];

class StudioChatView extends StatefulWidget {
  const StudioChatView({
    super.key,
    required this.client,
    required this.project,
    this.surfaceScope = 'chat',
    this.showThreadBar = true,
    this.activeThreadId,
    this.workersOpen = false,
    this.onThreadCreated,
    this.onThreadsChanged,
    this.needsReviewRevision = 0,
    this.threadsRevision = 0,
    this.workersRevision = 0,
    this.providersRevision = 0,
    this.onReviewStateChanged,
    this.manifest,
    this.bridge,
    this.onOpenWorkers,
    this.onOpenStudioDefaults,
    this.onOpenProviders,
    this.onOpenHfModels,
    this.pickDirectory,
    this.pickFile,
    this.chrome,
    this.onOpenFile,
    this.initialState,
    this.initialWorkers,
    this.initialThreads,
    this.initialSkills,
    this.initialFiles,
    this.initialInitiatives,
    this.activeContextLabel,
    this.pendingContextPrompt,
    this.pendingContextRoleId,
    this.onClearPendingContextPrompt,
    this.onDismissContext,
    this.draftStore,
  });

  final StudioApiClient? client;
  final StudioProjectInfo project;
  final String surfaceScope;
  final bool showThreadBar;
  final String? activeThreadId;
  final bool workersOpen;
  final ValueChanged<StudioThreadInfo>? onThreadCreated;
  final VoidCallback? onThreadsChanged;
  final int needsReviewRevision;
  final int threadsRevision;
  final int workersRevision;
  final int providersRevision;
  final VoidCallback? onReviewStateChanged;
  final StudioManifestDoc? manifest;
  final MeeraiRustBridge? bridge;
  final VoidCallback? onOpenWorkers;
  final VoidCallback? onOpenStudioDefaults;
  final VoidCallback? onOpenProviders;
  final FutureOr<void> Function()? onOpenHfModels;
  final PickDirectoryCallback? pickDirectory;
  final Future<String?> Function()? pickFile;
  final ShellChromeState? chrome;
  final FileLinkCallback? onOpenFile;
  final StudioChatStateInfo? initialState;
  final List<StudioWorkerInfo>? initialWorkers;
  final List<StudioThreadInfo>? initialThreads;
  final List<StudioSkillInfo>? initialSkills;
  final List<String>? initialFiles;
  final List<StudioInitiativeInfo>? initialInitiatives;
  final String? activeContextLabel;
  final String? pendingContextPrompt;
  final String? pendingContextRoleId;
  final VoidCallback? onClearPendingContextPrompt;
  final VoidCallback? onDismissContext;
  final ComposerDraftStore? draftStore;

  @override
  State<StudioChatView> createState() => _StudioChatViewState();
}

class _StudioChatViewState extends State<StudioChatView> {
  final TextEditingController _promptCtrl = TextEditingController();
  final FocusNode _promptFocusNode = FocusNode();
  final ScrollController _scrollCtrl = ScrollController();
  StudioChatStateInfo? _state;
  ProvidersCatalog? _providersCatalog;
  List<StudioWorkerInfo> _workers = const [];
  List<StudioThreadInfo> _threads = const [];
  List<StudioSkillInfo> _skills = const [];
  List<String> _mentionFiles = const [];
  List<StudioInitiativeInfo> _initiatives = const [];
  String? _selectedInitiativeId;
  final ChatAutocompleteController _autocomplete = ChatAutocompleteController();
  late final ComposerDraftBinding _draftBinding;
  String? _activeThreadId;
  String _selectedRole = 'director';
  bool _sending = false;
  bool _cancelledByUser = false;
  bool _loadingThread = false;
  int _loadSeq = 0;
  int _refreshSeq = 0;
  void _showNotice(String message, {AppTone tone = AppTone.success}) {
    if (!mounted || message.trim().isEmpty) return;
    AppToast.show(context, message: message, tone: tone);
  }

  String? _error;
  bool _contextDismissed = false;
  final TimelineFoldCache _foldCache = TimelineFoldCache();
  Timer? _pollTimer;
  Timer? _titleRefreshTimer;

  ComposerDraftStore get _draftStore => _draftBinding.store;

  String _defaultRoleForScope(String scope) =>
      scope == 'board' ? 'product-manager' : 'director';

  String _computeDraftKey() =>
      'studio:${widget.project.id}:${widget.surfaceScope}:${_activeThreadId ?? "new"}';

  List<String> get _queuedPrompts => _draftStore.queueFor(_computeDraftKey());

  void _syncDraftForCurrentKey() {
    _draftBinding.syncKey(_computeDraftKey());
  }

  void _editQueuedPrompt(int index) {
    final key = _computeDraftKey();
    final text = _draftStore.removeQueuedAt(key, index);
    if (text == null) return;
    setState(() {});
    _draftBinding.replaceText(text, focusNode: _promptFocusNode);
  }

  void _removeQueuedPrompt(int index) {
    final key = _computeDraftKey();
    if (_draftStore.removeQueuedAt(key, index) != null) {
      setState(() {});
    }
  }

  Future<void> _steerQueuedPrompt(int index) async {
    final key = _computeDraftKey();
    final text = _draftStore.removeQueuedAt(key, index);
    if (text == null) return;
    setState(() {});
    if (_isActiveStatus(_state?.status)) {
      await _cancel();
    }
    if (!mounted) return;
    await _send(text);
  }

  String _displayTitleForThread(StudioThreadInfo thread) =>
      studioDisplayTitleForThread(thread, widget.surfaceScope);

  List<StudioThreadInfo> get _scopedThreads => _threads
      .where((t) => studioThreadMatchesScope(t, widget.surfaceScope))
      .toList(growable: false);

  StudioInitiativeInfo? get _selectedInitiative {
    final id = _selectedInitiativeId;
    if (id == null) return null;
    for (final ms in _initiatives) {
      if (ms.id == id) return ms;
    }
    return null;
  }

  @override
  void initState() {
    super.initState();
    _state = widget.initialState;
    _workers = widget.initialWorkers ?? const [];
    _threads = widget.initialThreads ?? const [];
    _skills = widget.initialSkills ?? const [];
    _mentionFiles = widget.initialFiles ?? const [];
    _initiatives = widget.initialInitiatives ?? const [];
    _selectedRole = _defaultRoleForScope(widget.surfaceScope);
    if (widget.activeThreadId != null) {
      _activeThreadId = widget.activeThreadId;
    } else {
      final scoped = _scopedThreads;
      if (scoped.isNotEmpty) {
        _activeThreadId = scoped.first.id;
      }
    }
    if (_state != null) {
      _selectedRole = _state!.roleId;
    }
    _draftBinding = ComposerDraftBinding(
      controller: _promptCtrl,
      store: widget.draftStore ?? ComposerDraftStore.instance,
      shouldMigrateDraft: (prevKey, nextKey) {
        final scopePrefix =
            'studio:${widget.project.id}:${widget.surfaceScope}:';
        return prevKey == '${scopePrefix}new' &&
            nextKey.startsWith(scopePrefix) &&
            nextKey != prevKey;
      },
      trackAttachments: true,
      onKeySwitched: _autocomplete.clear,
      onChanged: _updateAutocomplete,
    );
    _draftBinding.attach(_computeDraftKey());
    _bindModelPickerShortcut();
    if (widget.initialState == null && widget.client != null) {
      unawaited(_load());
    }
    final pending = widget.pendingContextPrompt;
    if (pending != null && pending.trim().isNotEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          _consumePendingPrompt(pending, widget.pendingContextRoleId);
        }
      });
    }
  }

  String? get _availableContextLabel {
    final label = widget.activeContextLabel?.trim();
    if (label == null || label.isEmpty) return null;
    return label;
  }

  String? get _visibleContextLabel =>
      _contextDismissed ? null : _availableContextLabel;

  void _consumePendingPrompt(String prompt, String? roleId) {
    if (roleId != null && roleId.trim().isNotEmpty) {
      _selectedRole = roleId.trim();
    }
    widget.onClearPendingContextPrompt?.call();
    if (widget.client != null) {
      unawaited(_send(prompt));
    } else {
      _draftBinding.replaceText(prompt, focusNode: _promptFocusNode);
    }
  }

  void _bindModelPickerShortcut() {
    widget.chrome?.onStudioOpenModelPicker = _openModelPicker;
  }

  @override
  void didUpdateWidget(covariant StudioChatView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.chrome != widget.chrome) {
      if (identical(
        oldWidget.chrome?.onStudioOpenModelPicker,
        _openModelPicker,
      )) {
        oldWidget.chrome?.onStudioOpenModelPicker = null;
      }
      _bindModelPickerShortcut();
    }
    if (oldWidget.draftStore != widget.draftStore) {
      _draftBinding.updateStore(
        widget.draftStore ?? ComposerDraftStore.instance,
        _computeDraftKey(),
      );
    }
    if (oldWidget.client == null &&
        widget.client != null &&
        widget.initialState == null) {
      unawaited(_load());
    } else if (oldWidget.project.id != widget.project.id &&
        widget.initialState == null &&
        widget.client != null) {
      _stopPolling();
      setState(() {
        _state = null;
        _activeThreadId = widget.activeThreadId;
        _selectedRole = _defaultRoleForScope(widget.surfaceScope);
        _threads = const [];
        _skills = widget.initialSkills ?? const [];
        _mentionFiles = widget.initialFiles ?? const [];
        _initiatives = widget.initialInitiatives ?? const [];
        _selectedInitiativeId = null;
        _autocomplete.clear();
        _loadingThread = true;
        _error = null;
      });
      _syncDraftForCurrentKey();
      unawaited(_load());
    } else if (oldWidget.surfaceScope != widget.surfaceScope) {
      _stopPolling();
      final scoped = _scopedThreads;
      setState(() {
        _activeThreadId =
            widget.activeThreadId ??
            (scoped.isNotEmpty ? scoped.first.id : null);
        _state = null;
        _selectedRole = _defaultRoleForScope(widget.surfaceScope);
        _loadingThread = _activeThreadId != null && widget.client != null;
        _error = null;
      });
      _syncDraftForCurrentKey();
      if (_activeThreadId != null && widget.client != null) {
        unawaited(_refreshChatOnly());
      }
    } else if (widget.activeThreadId != oldWidget.activeThreadId &&
        widget.activeThreadId != null &&
        widget.activeThreadId != _activeThreadId) {
      _stopPolling();
      setState(() {
        _activeThreadId = widget.activeThreadId;
        _state = null;
        _cancelledByUser = false;
        _loadingThread = widget.client != null;
        _error = null;
      });
      _syncDraftForCurrentKey();
      if (widget.client != null) {
        unawaited(_refreshChatOnly());
      }
    }
    if (widget.surfaceScope != oldWidget.surfaceScope) {
      _contextDismissed = false;
    }
    if (oldWidget.needsReviewRevision != widget.needsReviewRevision &&
        widget.client != null) {
      final s = _state;
      if (s != null &&
          (s.pendingApprovals.isNotEmpty ||
              s.pendingQuestions.isNotEmpty ||
              s.status == 'waiting_approval' ||
              s.status == 'waiting_question')) {
        unawaited(_refreshChatOnly());
      }
    }
    if (oldWidget.threadsRevision != widget.threadsRevision &&
        widget.client != null) {
      unawaited(_refreshChatOnly());
    }
    if (oldWidget.workersRevision != widget.workersRevision &&
        widget.client != null) {
      unawaited(_load());
    }
    if (oldWidget.providersRevision != widget.providersRevision &&
        widget.client != null) {
      unawaited(_refreshProvidersCatalog());
    }
    final pending = widget.pendingContextPrompt;
    if (pending != null &&
        pending.trim().isNotEmpty &&
        pending != oldWidget.pendingContextPrompt) {
      _contextDismissed = false;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          _consumePendingPrompt(pending, widget.pendingContextRoleId);
        }
      });
    }
  }

  @override
  void dispose() {
    _stopPolling();
    _titleRefreshTimer?.cancel();
    _draftBinding.detach();
    if (identical(widget.chrome?.onStudioOpenModelPicker, _openModelPicker)) {
      widget.chrome?.onStudioOpenModelPicker = null;
    }
    _promptCtrl.dispose();
    _promptFocusNode.dispose();
    _scrollCtrl.dispose();
    _autocomplete.dispose();
    super.dispose();
  }

  List<ChatSkillItem> _skillItems() => _skills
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

  Map<String, List<AutocompleteItem>> _slashArgCompletions() {
    final roleOptions = _roleOptions();
    return {
      '/mode': approvalModeCompletions,
      '/effort': reasoningEffortCompletions,
      '/role': [
        for (final opt in roleOptions)
          AutocompleteItem(
            title: opt.roleId,
            subtitle: opt.label,
            insertText: opt.roleId,
            icon: Icons.smart_toy_outlined,
          ),
      ],
      '/initiative': [
        const AutocompleteItem(
          title: 'clear',
          subtitle: 'Clear initiative scope',
          insertText: 'clear',
          icon: Icons.close,
        ),
        for (final ms in _initiatives)
          AutocompleteItem(
            title: ms.title,
            subtitle: ms.status,
            insertText: ms.title,
            icon: Icons.flag_outlined,
          ),
      ],
      '/plan': [
        for (final ms in _initiatives)
          AutocompleteItem(
            title: ms.title,
            subtitle: 'Plan change requests for this initiative',
            insertText: '${ms.title} ',
            icon: Icons.flag_outlined,
          ),
      ],
    };
  }

  void _updateAutocomplete() {
    _autocomplete.updateFromText(
      _promptCtrl.value,
      commands: _studioSlashCommands,
      skills: _skillItems(),
      files: _mentionFiles,
      argCompletions: _slashArgCompletions(),
    );
  }

  bool _isActiveStatus(String? status) =>
      status == 'running' ||
      status == 'waiting_approval' ||
      status == 'waiting_question';

  void _syncPolling(StudioChatStateInfo? state) {
    if (_isActiveStatus(state?.status)) {
      _pollTimer ??= Timer.periodic(
        const Duration(milliseconds: 500),
        (_) => unawaited(_refreshChatOnly()),
      );
    } else {
      _stopPolling();
    }
  }

  void _stopPolling() {
    _pollTimer?.cancel();
    _pollTimer = null;
  }

  Future<void> _load() async {
    final client = widget.client;
    if (client == null) return;
    final loadSeq = ++_loadSeq;
    final reqProjectId = widget.project.id;

    Future<T?> safe<T>(Future<T> Function() fn) async {
      try {
        return await fn();
      } catch (_) {
        return null;
      }
    }

    final results = await Future.wait<Object?>([
      safe(() => client.listWorkers(reqProjectId)),
      safe(() => client.listThreads(reqProjectId)),
      safe(client.fetchProvidersCatalog),
      safe(() => client.listProjectSkills(reqProjectId)),
      safe(() => client.listInitiatives(reqProjectId)),
      safe(() => client.listAssets(reqProjectId)),
      safe(() => client.listProjectFiles(reqProjectId)),
    ]);
    if (!mounted || loadSeq != _loadSeq || widget.project.id != reqProjectId) {
      return;
    }

    final workers = results[0] as List<StudioWorkerInfo>?;
    final threads = results[1] as List<StudioThreadInfo>?;
    final catalog = results[2] as ProvidersCatalog?;
    final skills = results[3] as List<StudioSkillInfo>?;
    final initiatives = results[4] as List<StudioInitiativeInfo>?;
    final assets = results[5] as List<StudioAssetInfo>?;
    final listing = results[6] as StudioDirListing?;

    final paths = <String>{...?widget.initialFiles};
    if (assets != null) {
      for (final asset in assets) {
        if (asset.relPath.isNotEmpty) paths.add(asset.relPath);
      }
    }
    if (listing != null) {
      for (final entry in listing.entries) {
        if (!entry.isDir && entry.relPath.isNotEmpty) paths.add(entry.relPath);
      }
    }
    final sortedFiles = paths.toList()..sort();

    setState(() {
      if (workers != null) _workers = workers;
      if (threads != null) {
        _threads = threads;
        final scoped = _scopedThreads;
        if (_activeThreadId == null && scoped.isNotEmpty) {
          _activeThreadId = scoped.first.id;
        }
      }
      if (catalog != null) _providersCatalog = catalog;
      if (skills != null) _skills = skills;
      if (initiatives != null) _initiatives = initiatives;
      _mentionFiles = sortedFiles;
    });
    if (threads != null) {
      _syncDraftForCurrentKey();
    }
    await _refreshChatOnly();
  }

  Future<void> _refreshChatOnly() async {
    final client = widget.client;
    if (client == null) return;
    final seq = ++_refreshSeq;
    final reqProjectId = widget.project.id;
    final reqThreadId = _activeThreadId;
    try {
      final threadId = reqThreadId;
      if (threadId == null && widget.surfaceScope != 'chat') {
        if (!mounted ||
            seq != _refreshSeq ||
            widget.project.id != reqProjectId ||
            _activeThreadId != reqThreadId) {
          return;
        }
        setState(() => _loadingThread = false);
        return;
      }
      final next = threadId != null
          ? await client.getThreadState(reqProjectId, threadId)
          : await client.getChatState(reqProjectId);
      if (!mounted ||
          seq != _refreshSeq ||
          widget.project.id != reqProjectId ||
          _activeThreadId != reqThreadId) {
        return;
      }
      final wasActive = _isActiveStatus(_state?.status);
      setState(() {
        _state = next;
        _selectedRole = next.roleId;
        _loadingThread = false;
        _error = next.error;
      });
      _syncPolling(next);
      if (wasActive && !_isActiveStatus(next.status)) {
        widget.onThreadsChanged?.call();
        _titleRefreshTimer?.cancel();
        _titleRefreshTimer = Timer(const Duration(milliseconds: 2500), () {
          if (mounted) widget.onThreadsChanged?.call();
        });
        if ((next.error == null || next.error!.isEmpty) &&
            !_cancelledByUser &&
            !_sending) {
          final nextPrompt = _draftStore.popNextQueued(_computeDraftKey());
          if (nextPrompt != null && nextPrompt.trim().isNotEmpty) {
            setState(() {});
            unawaited(_send(nextPrompt));
          }
        }
        _cancelledByUser = false;
      }
    } catch (err) {
      if (!mounted ||
          seq != _refreshSeq ||
          widget.project.id != reqProjectId ||
          _activeThreadId != reqThreadId) {
        return;
      }
      _stopPolling();
      setState(() {
        _loadingThread = false;
        _error = err.toString();
      });
    }
  }

  Future<void> _selectThread(String threadId) async {
    if (_activeThreadId == threadId) return;
    _stopPolling();
    setState(() {
      _activeThreadId = threadId;
      _state = null;
      _loadingThread = true;
      _error = null;
    });
    _syncDraftForCurrentKey();
    await _refreshChatOnly();
  }

  Future<StudioThreadInfo?> _createThread({
    String? roleId,
    String? title,
    bool refreshAfter = true,
  }) async {
    final client = widget.client;
    if (client == null) return null;
    final targetRole = roleId ?? _selectedRole;
    final prefix = studioScopePrefix(widget.surfaceScope);
    final effectiveTitle = title ?? '${prefix}New session';
    try {
      final created = await client.createThread(
        widget.project.id,
        kind: targetRole == 'director' ? 'director' : 'direct_worker',
        roleId: targetRole,
        title: effectiveTitle,
      );
      if (!mounted) return null;
      setState(() {
        _threads = [created, ..._threads];
        _activeThreadId = created.id;
        _state = null;
        _error = null;
      });
      widget.onThreadCreated?.call(created);
      if (refreshAfter) {
        await _refreshChatOnly();
      }
      return created;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return null;
    }
  }

  Future<void> _deleteThread(StudioThreadInfo thread) async {
    final client = widget.client;
    if (client == null) return;
    final label = _displayTitleForThread(thread);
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
          widget.project.id,
          thread.id,
        );
        if (!mounted) return;
        setState(() {
          _threads = [
            result.thread,
            ..._threads.where((t) => t.id != thread.id),
          ];
          _activeThreadId = result.thread.id;
          _state = null;
        });
        widget.onThreadsChanged?.call();
        await _refreshChatOnly();
        return;
      }
      await client.deleteThread(widget.project.id, thread.id);
      if (!mounted) return;
      setState(() {
        _threads = _threads
            .where((t) => t.id != thread.id)
            .toList(growable: false);
        if (_activeThreadId == thread.id) {
          final remaining = _scopedThreads;
          _activeThreadId = remaining.isNotEmpty ? remaining.first.id : null;
          _state = null;
        }
      });
      widget.onThreadsChanged?.call();
      if (_activeThreadId != null) {
        await _refreshChatOnly();
      }
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  void _clearIfUnchanged(String submittedText, [String? draftKey]) {
    if (mounted) {
      _draftBinding.clearIfUnchanged(submittedText, draftKey: draftKey);
    }
  }

  Future<bool> _applySkill(String skillName) async {
    final client = widget.client;
    if (client == null) return false;
    final trimmed = skillName.trim();
    if (trimmed.isEmpty) {
      setState(() => _error = 'Skill name is required.');
      return false;
    }
    try {
      var threadId = _activeThreadId;
      if (threadId == null && widget.surfaceScope != 'chat') {
        final created = await _createThread(refreshAfter: false);
        threadId = created?.id;
      }
      final next = threadId != null
          ? await client.applyThreadSkill(widget.project.id, threadId, trimmed)
          : await client.applyChatSkill(
              widget.project.id,
              trimmed,
              roleId: _selectedRole,
            );
      if (!mounted) return false;
      setState(() {
        _state = next;
        _showNotice('Loaded skill @$trimmed');
        _error = null;
      });
      widget.onThreadsChanged?.call();
      _scrollToBottom();
      return true;
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
      return false;
    }
  }

  Future<void> _handleSlashCommand(String raw, String submittedText) async {
    final client = widget.client;
    if (client == null) return;
    final parts = raw.split(RegExp(r'\s+'));
    final cmd = parts.first.toLowerCase();
    final arg = parts.length > 1 ? parts.sublist(1).join(' ').trim() : '';

    switch (cmd) {
      case '/new':
        final created = await _createThread();
        if (created == null) return;
        if (arg.isEmpty) {
          _clearIfUnchanged(submittedText);
          return;
        }
        final next = await client.sendThreadPrompt(
          widget.project.id,
          created.id,
          prompt: arg,
          roleId: _selectedRole,
        );
        if (!mounted) return;
        _clearIfUnchanged(submittedText);
        setState(() => _state = next);
        widget.onThreadsChanged?.call();
        _syncPolling(next);
        _scrollToBottom();
        return;
      case '/compact':
        final threadId = _activeThreadId;
        if (threadId == null) {
          _showNotice('Start a session before compacting.', tone: AppTone.info);
          return;
        }
        _clearIfUnchanged(submittedText);
        final res = await client.compactAndReplaceThread(
          widget.project.id,
          threadId,
          focus: arg.isEmpty ? null : arg,
        );
        if (!mounted) return;
        setState(() {
          _activeThreadId = res.thread.id;
          _showNotice('Compacted into ${res.thread.title}');
          _error = null;
        });
        await _load();
        widget.onThreadsChanged?.call();
        return;
      case '/cancel':
        _clearIfUnchanged(submittedText);
        await _cancel();
        return;
      case '/reset':
        if (!mounted) return;
        final confirmed = await showConfirmDialog(
          context,
          title: 'Reset session?',
          message: 'Clear the active conversation context and start fresh?',
          confirmLabel: 'Reset',
        );
        if (!confirmed || !mounted) return;
        _clearIfUnchanged(submittedText);
        await _resetChat(roleId: _selectedRole);
        return;
      case '/delete':
        final threadId = _activeThreadId;
        StudioThreadInfo? target;
        for (final t in _threads) {
          if (t.id == threadId) {
            target = t;
            break;
          }
        }
        if (target == null) {
          _showNotice('No active session to delete.', tone: AppTone.info);
          return;
        }
        if (!mounted) return;
        final confirmed = await showConfirmDialog(
          context,
          title: 'Delete session?',
          message: 'Delete "${_displayTitleForThread(target)}"?',
          confirmLabel: 'Delete',
        );
        if (!confirmed || !mounted) return;
        _clearIfUnchanged(submittedText);
        await _deleteThread(target);
        return;
      case '/mode':
        final mode = arg.toLowerCase();
        if (mode.isEmpty) {
          _showNotice('Usage: /mode ask | auto | plan', tone: AppTone.info);
          return;
        }
        if (!const {'ask', 'auto', 'plan'}.contains(mode)) {
          setState(
            () => _error = 'Unknown mode "$arg". Use ask, auto, or plan.',
          );
          return;
        }
        final activeRoleId = _activeRoleId(_roleOptions());
        _clearIfUnchanged(submittedText);
        await _setApprovalMode(activeRoleId, mode);
        return;
      case '/role':
        final options = _roleOptions();
        if (arg.isEmpty) {
          final names = options.map((o) => o.roleId).join(', ');
          _showNotice('Usage: /role <id> ($names)', tone: AppTone.info);
          return;
        }
        final match = options.where((o) => o.roleId == arg).firstOrNull;
        if (match == null) {
          setState(() => _error = 'Unknown role "$arg".');
          return;
        }
        _clearIfUnchanged(submittedText);
        await _switchRole(match.roleId, match.label);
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
          if (arg.isEmpty) {
            _clearIfUnchanged(submittedText);
            _openModelPicker();
            return;
          }
          _showNotice(
            'Usage: /effort low | medium | high | extrahigh | max',
            tone: AppTone.info,
          );
          return;
        }
        _clearIfUnchanged(submittedText);
        await _setSampling(effort: normalized);
        return;
      case '/model':
        _clearIfUnchanged(submittedText);
        _openModelPicker();
        return;
      case '/plan':
        final switched = await _ensureProductManagerRole();
        if (!switched || !mounted) return;
        _clearIfUnchanged(submittedText);
        if (arg.isEmpty) {
          _promptFocusNode.requestFocus();
          _showNotice(
            'Switched to Product Manager. Type /plan <goal> or describe what to plan.',
          );
          return;
        }
        final ms = _selectedInitiative;
        final planPrompt = ms != null
            ? 'As Product Manager, plan change requests and subtasks for initiative "${ms.title}" (id: ${ms.id}): $arg'
            : 'As Product Manager, plan initiatives, change requests, and subtasks for the board: $arg';
        await _sendDirectPrompt(
          planPrompt,
          display: raw,
          roleId: _selectedRole,
        );
        return;
      case '/epic':
        if (arg.isEmpty) {
          _showNotice('Usage: /epic <title or scope>', tone: AppTone.info);
          return;
        }
        final switched = await _ensureProductManagerRole();
        if (!switched || !mounted) return;
        final ms = _selectedInitiative;
        final epicPrompt =
            'As Product Manager, create an Epic${ms != null ? ' under Initiative "${ms.title}" (id: ${ms.id})' : ''} with brief and acceptance goals, then stop for review: $arg';
        _clearIfUnchanged(submittedText);
        await _sendDirectPrompt(
          epicPrompt,
          display: raw,
          roleId: _selectedRole,
        );
        return;
      case '/cr':
        if (arg.isEmpty) {
          _showNotice('Usage: /cr <title or brief>', tone: AppTone.info);
          return;
        }
        final switched = await _ensureProductManagerRole();
        if (!switched || !mounted) return;
        final ms = _selectedInitiative;
        final crPrompt =
            'As Product Manager, create a Change Request${ms != null ? ' in Initiative "${ms.title}" (id: ${ms.id})' : ''} with acceptance criteria and subtasks for: $arg';
        _clearIfUnchanged(submittedText);
        await _sendDirectPrompt(crPrompt, display: raw, roleId: _selectedRole);
        return;
      case '/initiative':
        final lower = arg.toLowerCase();
        if (arg.isEmpty || lower == 'clear' || lower == 'none') {
          _clearIfUnchanged(submittedText);
          setState(() {
            _selectedInitiativeId = null;
            _showNotice('Cleared initiative scope.', tone: AppTone.info);
          });
          return;
        }
        StudioInitiativeInfo? match;
        for (final ms in _initiatives) {
          if (ms.id == arg || ms.title.toLowerCase() == lower) {
            match = ms;
            break;
          }
        }
        match ??= _initiatives
            .where((ms) => ms.title.toLowerCase().contains(lower))
            .firstOrNull;
        if (match == null) {
          setState(() => _error = 'Unknown initiative "$arg".');
          return;
        }
        _clearIfUnchanged(submittedText);
        setState(() {
          _selectedInitiativeId = match!.id;
          _showNotice('Scoped chat to initiative "${match.title}".');
        });
        return;
      case '/skill':
        if (arg.isEmpty) {
          _clearIfUnchanged(submittedText);
          if (!mounted) return;
          await showSkillsPickerDialog(
            context,
            skills: _skillItems(),
            onApplySkill: (skill) => unawaited(_applySkill(skill.id)),
          );
          return;
        }
        final spaceIdx = arg.indexOf(RegExp(r'\s'));
        final skillId = spaceIdx == -1 ? arg : arg.substring(0, spaceIdx);
        final trailing = spaceIdx == -1 ? '' : arg.substring(spaceIdx).trim();
        final applied = await _applySkill(skillId);
        if (!applied) return;
        if (trailing.isEmpty) {
          _clearIfUnchanged(submittedText);
          return;
        }
        final threadId = _activeThreadId;
        final next = threadId != null
            ? await client.sendThreadPrompt(
                widget.project.id,
                threadId,
                prompt: trailing,
                display: raw,
                roleId: _selectedRole,
              )
            : await client.sendChatPrompt(
                widget.project.id,
                prompt: trailing,
                display: raw,
                roleId: _selectedRole,
              );
        if (!mounted) return;
        _clearIfUnchanged(submittedText);
        setState(() => _state = next);
        widget.onThreadsChanged?.call();
        _syncPolling(next);
        _scrollToBottom();
        return;
      case '/skills':
        _clearIfUnchanged(submittedText);
        if (!mounted) return;
        await showSkillsPickerDialog(
          context,
          skills: _skillItems(),
          onApplySkill: (skill) => unawaited(_applySkill(skill.id)),
        );
        return;
      case '/help':
        _clearIfUnchanged(submittedText);
        if (!mounted) return;
        await showChatHelpDialog(
          context,
          title: 'Commands & Skills',
          commands: _studioSlashCommands,
          skills: _skillItems(),
          onPickCommand: (picked) {
            if (picked.takesArg) {
              _draftBinding.replaceText(
                picked.insertText,
                focusNode: _promptFocusNode,
              );
            } else {
              unawaited(_handleSlashCommand(picked.name, picked.name));
            }
          },
          onApplySkill: (skill) => unawaited(_applySkill(skill.id)),
        );
        return;
      default:
        setState(
          () => _error =
              'Unknown command "$cmd". Type /help to see available commands.',
        );
        return;
    }
  }

  void _addAttachments(Iterable<String> paths) {
    final added = _draftBinding.addAttachments(paths);
    if (added && mounted) {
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
    final picked = await pickComposerFolderPath(
      pickDirectory: widget.pickDirectory,
      initialDirectory: widget.project.rootPath,
    );
    if (picked != null) {
      _addAttachments([picked]);
    }
  }

  void _onFilesDropped(List<String> paths) {
    _addAttachments(paths);
    _promptFocusNode.requestFocus();
  }

  Future<void> _send([String? preset]) async {
    final client = widget.client;
    final submittedText = preset ?? _promptCtrl.text;
    final sentDraftKey = _draftBinding.activeKey;
    final pendingAttachments = preset == null
        ? List<String>.of(_draftBinding.attachments)
        : const <String>[];
    final text = submittedText.trim();
    if (client == null ||
        (text.isEmpty && pendingAttachments.isEmpty) ||
        _sending) {
      return;
    }
    if (preset == null &&
        _isActiveStatus(_state?.status) &&
        !text.startsWith('/') &&
        text.isNotEmpty) {
      _draftStore.enqueue(_computeDraftKey(), text);
      _clearIfUnchanged(submittedText, sentDraftKey);
      _autocomplete.clear();
      setState(() {
        _error = null;
      });
      return;
    }
    _autocomplete.clear();
    _cancelledByUser = false;
    setState(() {
      _sending = true;
      _error = null;
    });
    try {
      if (preset == null && text.startsWith('/')) {
        await _handleSlashCommand(text, submittedText);
        if (mounted) setState(() => _sending = false);
        return;
      }

      final parsed = parseSkillMentions(text, _skills.map((s) => s.id));
      if (parsed.skillIds.isNotEmpty) {
        for (final skillId in parsed.skillIds) {
          final applied = await _applySkill(skillId);
          if (!applied) {
            if (mounted) setState(() => _sending = false);
            return;
          }
        }
        if (parsed.cleanedPrompt.isEmpty && pendingAttachments.isEmpty) {
          if (preset == null) _clearIfUnchanged(submittedText);
          if (mounted) setState(() => _sending = false);
          return;
        }
      }

      final encodedAttachments = pendingAttachments.isEmpty
          ? const <Map<String, dynamic>>[]
          : await encodeComposerAttachments(pendingAttachments);
      final rawPrompt = parsed.skillIds.isNotEmpty
          ? parsed.cleanedPrompt
          : text;
      final ctxLabel = _visibleContextLabel;
      final initiative = _selectedInitiative;
      final prefixParts = <String>[
        if (ctxLabel != null) '[Context: $ctxLabel]',
        if (initiative != null)
          '[Initiative: ${initiative.title} (id: ${initiative.id})]',
      ];
      final promptToSend = prefixParts.isNotEmpty
          ? '${prefixParts.join('\n')}\n\n$rawPrompt'
          : rawPrompt;
      final displayToSend = parsed.skillIds.isNotEmpty
          ? parsed.displayText
          : (prefixParts.isNotEmpty && text.isNotEmpty ? text : null);

      var threadId = _activeThreadId;
      if (threadId == null && widget.surfaceScope != 'chat') {
        final created = await _createThread(refreshAfter: false);
        threadId = created?.id;
      }
      final next = threadId != null
          ? await client.sendThreadPrompt(
              widget.project.id,
              threadId,
              prompt: promptToSend,
              display: displayToSend,
              roleId: _selectedRole,
              attachments: encodedAttachments,
            )
          : await client.sendChatPrompt(
              widget.project.id,
              prompt: promptToSend,
              display: displayToSend,
              roleId: _selectedRole,
              attachments: encodedAttachments,
            );
      if (!mounted) return;
      if (preset == null) {
        _draftBinding.clearIfUnchanged(
          submittedText,
          draftKey: sentDraftKey,
          removeAttachments: pendingAttachments,
        );
      }
      setState(() {
        _state = next;
        _sending = false;
      });
      widget.onThreadsChanged?.call();
      _syncPolling(next);
      _scrollToBottom();
    } catch (err) {
      if (!mounted) return;
      setState(() {
        _error = err.toString();
        _sending = false;
      });
    }
  }

  Future<void> _cancel() async {
    final client = widget.client;
    if (client == null) return;
    _cancelledByUser = true;
    try {
      final threadId = _activeThreadId;
      if (threadId != null) {
        await client.cancelThread(widget.project.id, threadId);
      } else {
        await client.cancelChat(widget.project.id);
      }
      await _refreshChatOnly();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _approve(
    String requestId,
    String decision, {
    String? scope,
    String? reason,
  }) async {
    final client = widget.client;
    if (client == null) return;
    try {
      final threadId = _activeThreadId;
      if (threadId != null) {
        await client.approveThread(
          widget.project.id,
          threadId,
          requestId: requestId,
          decision: decision,
          scope: scope,
          reason: reason,
        );
      } else {
        await client.approveChat(
          widget.project.id,
          requestId: requestId,
          decision: decision,
          scope: scope,
          reason: reason,
        );
      }
      await _refreshChatOnly();
      widget.onReviewStateChanged?.call();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _answerQuestion(
    String requestId,
    List<StudioQuestionAnswerItem> answers, {
    bool cancel = false,
  }) async {
    final client = widget.client;
    if (client == null) return;
    try {
      final threadId = _activeThreadId;
      if (threadId != null) {
        await client.answerThreadQuestion(
          widget.project.id,
          threadId,
          requestId: requestId,
          answers: answers,
          cancel: cancel,
        );
      } else if (_state?.sessionId != null) {
        await client.answerSessionQuestion(
          widget.project.id,
          _state!.sessionId!,
          requestId: requestId,
          answers: answers,
          cancel: cancel,
        );
      }
      await _refreshChatOnly();
      widget.onReviewStateChanged?.call();
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  String _effectiveApprovalMode(String roleId) {
    final s = _state;
    if (s != null && s.roleId == roleId && s.approvalMode.isNotEmpty) {
      return s.approvalMode;
    }
    for (final w in _workers) {
      if (w.roleId == roleId && w.approvalMode.isNotEmpty) {
        return w.approvalMode;
      }
    }
    return 'auto';
  }

  Future<void> _setApprovalMode(String roleId, String nextMode) async {
    final client = widget.client;
    if (client == null) return;
    if (nextMode == _effectiveApprovalMode(roleId)) return;
    StudioWorkerInfo? existing;
    for (final w in _workers) {
      if (w.roleId == roleId) {
        existing = w;
        break;
      }
    }
    final fallbackProfile = switch (roleId) {
      'critic-qa' => 'readonly',
      'director' || 'dev' => 'full',
      _ => 'creative',
    };
    try {
      final updated = await client.updateWorker(
        widget.project.id,
        roleId,
        provider: existing?.provider,
        model: existing?.model,
        effort: existing?.effort,
        acpPreset: existing?.acpPreset,
        mcpServers: existing?.mcpServers ?? const [],
        toolProfile: existing?.toolProfile ?? fallbackProfile,
        approvalMode: nextMode,
        maxCostUsd: existing?.maxCostUsd,
      );
      if (!mounted) return;
      setState(() {
        final nextWorkers = <StudioWorkerInfo>[];
        var replaced = false;
        for (final w in _workers) {
          if (w.roleId == updated.roleId) {
            nextWorkers.add(updated);
            replaced = true;
          } else {
            nextWorkers.add(w);
          }
        }
        if (!replaced) {
          nextWorkers.add(updated);
        }
        _workers = nextWorkers;
        final current = _state;
        if (current != null && current.roleId == updated.roleId) {
          _state = StudioChatStateInfo(
            projectId: current.projectId,
            threadId: current.threadId,
            sessionId: current.sessionId,
            roleId: current.roleId,
            roleLabel: current.roleLabel,
            provider: current.provider,
            model: current.model,
            effort: current.effort,
            temperature: current.temperature,
            approvalMode: updated.approvalMode,
            status: current.status,
            activeTool: current.activeTool,
            streamingText: current.streamingText,
            streamingReasoning: current.streamingReasoning,
            entries: current.entries,
            pendingApprovals: current.pendingApprovals,
            pendingQuestions: current.pendingQuestions,
            error: current.error,
          );
        }
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  Future<void> _switchRole(String nextRole, String nextLabel) async {
    if (nextRole == _selectedRole) return;
    if (_state?.entries.isNotEmpty ?? false) {
      final confirmed = await showConfirmDialog(
        context,
        title: 'Switch to $nextLabel?',
        message:
            'Switching workers starts a fresh chat session with $nextLabel. The current conversation will be cleared.',
        confirmLabel: 'Switch worker',
        destructive: false,
        confirmKey: const Key('studio-chat-role-switch-confirm'),
        icon: Icons.smart_toy_outlined,
      );
      if (!confirmed || !mounted) return;
    }
    setState(() => _selectedRole = nextRole);
    final activeThreadId = _activeThreadId;
    final client = widget.client;
    if (activeThreadId != null && client != null) {
      StudioThreadInfo? activeThread;
      for (final t in _threads) {
        if (t.id == activeThreadId) {
          activeThread = t;
          break;
        }
      }
      final canRetarget =
          (_state?.entries.isEmpty ?? true) &&
          _state?.sessionId == null &&
          (activeThread == null || activeThread.sessionId == null);
      if (canRetarget) {
        try {
          final updated = await client.updateThreadRole(
            widget.project.id,
            activeThreadId,
            roleId: nextRole,
          );
          if (!mounted) return;
          setState(() {
            _threads = _threads
                .map((t) => t.id == updated.id ? updated : t)
                .toList(growable: false);
            _error = null;
          });
          widget.onThreadsChanged?.call();
          await _refreshChatOnly();
          return;
        } catch (_) {
          if (!mounted) return;
        }
      }
      await _createThread(roleId: nextRole);
      return;
    }
    await _resetChat(roleId: nextRole);
  }

  Future<void> _resetChat({String? roleId}) async {
    final client = widget.client;
    if (client == null) return;
    _stopPolling();
    try {
      final next = await client.resetChat(
        widget.project.id,
        roleId: roleId ?? _selectedRole,
      );
      if (!mounted) return;
      setState(() {
        _state = next;
        _selectedRole = next.roleId;
        if (next.threadId != null) {
          _activeThreadId = next.threadId;
        }
        _error = null;
      });
    } catch (err) {
      if (mounted) setState(() => _error = err.toString());
    }
  }

  void _scrollToBottom() {
    scrollChatToBottom(_scrollCtrl, postFrame: true);
  }

  List<StarterPrompt> _starterPromptsForRole(String roleId) {
    return switch (roleId) {
      'product-manager' => const [
        StarterPrompt(
          icon: Icons.flag_outlined,
          title: 'Scope MVP initiative',
          prompt: 'Review CONSTITUTION.md and current files, then create an MVP initiative with ordered Change Requests and acceptance criteria on the Board.',
        ),
        StarterPrompt(
          icon: Icons.low_priority_outlined,
          title: 'Prioritize backlog',
          prompt: 'Inspect the current Board initiatives and Change Requests, flag gaps or blockers, and propose a prioritized execution order.',
        ),
        StarterPrompt(
          icon: Icons.playlist_add_outlined,
          title: 'Draft Change Request',
          prompt: 'Turn my next feature idea into a scoped Change Request with clear deliverables, dependencies, and QA criteria.',
        ),
      ],
      'critic-qa' => const [
        StarterPrompt(
          icon: Icons.fact_check_outlined,
          title: 'Audit live build',
          prompt: 'Run a read-only visual and console audit using studio-browser_probe and list any defects as review pins.',
        ),
        StarterPrompt(
          icon: Icons.bug_report_outlined,
          title: 'Validate shaders & 3D',
          prompt: 'Inspect project shaders and 3D assets with studio-validate_shader and studio-inspect_3d, then summarize risks.',
        ),
      ],
      _ => studioStarterPromptsForKind(
        widget.project.studioKind,
        targetRuntime: widget.project.targetRuntime,
      ),
    };
  }

  String _roleSummaryFor(
    List<({String roleId, String label, String? summary})> options,
    String roleId,
  ) {
    for (final o in options) {
      final s = o.summary?.trim() ?? '';
      if (o.roleId == roleId && s.isNotEmpty) return s;
    }
    return switch (roleId) {
      'product-manager' => 'Non-coding planner & orchestrator: breaks Initiatives into Epics, CRs, and subtasks, and orchestrates execution.',
      'director' => 'Non-coding overview: researches, updates Constitution, defines Initiatives, and hands off to PM.',
      'critic-qa' => 'Read-only QA gate: inspects renders, shaders, and playtests with review pins.',
      _ =>
        'Chat inside ${widget.project.name} with your Constitution, project files, and worker model.',
    };
  }

  Future<bool> _ensureProductManagerRole() async {
    final pm = _roleOptions()
        .where((o) => o.roleId == 'product-manager')
        .firstOrNull;
    if (pm == null || _selectedRole == 'product-manager') return true;
    if (widget.client == null) {
      setState(() => _selectedRole = pm.roleId);
      return true;
    }
    await _switchRole(pm.roleId, pm.label);
    return _selectedRole == pm.roleId;
  }

  Future<void> _sendDirectPrompt(
    String prompt, {
    required String display,
    required String roleId,
  }) async {
    final client = widget.client;
    if (client == null) return;
    var threadId = _activeThreadId;
    if (threadId == null && widget.surfaceScope != 'chat') {
      final created = await _createThread(refreshAfter: false);
      threadId = created?.id;
    }
    final next = threadId != null
        ? await client.sendThreadPrompt(
            widget.project.id,
            threadId,
            prompt: prompt,
            display: display,
            roleId: roleId,
          )
        : await client.sendChatPrompt(
            widget.project.id,
            prompt: prompt,
            display: display,
            roleId: roleId,
          );
    if (!mounted) return;
    setState(() => _state = next);
    widget.onThreadsChanged?.call();
    _syncPolling(next);
    _scrollToBottom();
  }

  String _composerHintForRole(String roleId, String roleLabel) {
    return switch (roleId) {
      'product-manager' =>
        'Ask Product Manager… (/plan, /epic, /cr, /initiative, /role)',
      'director' =>
        'Discuss strategy, Initiatives, or hand off to PM… (/role to switch)',
      'critic-qa' => 'Ask Critic QA to inspect renders, shaders, or playtests… (/role to switch)',
      _ => 'Ask $roleLabel… (/role to switch, @ skills & files)',
    };
  }

  Widget? _buildRoleGuide(
    BuildContext context,
    List<({String roleId, String label, String? summary})> roleOptions,
    String activeRoleId,
    bool canSwitchRole,
  ) {
    const featured = [
      (
        roleId: 'product-manager',
        tagline: 'Plan Epics, CRs & orchestrate execution',
        icon: Icons.view_kanban_outlined,
      ),
      (
        roleId: 'director',
        tagline: 'Overview, research, Initiatives & PM handoff',
        icon: Icons.movie_creation_outlined,
      ),
      (
        roleId: 'critic-qa',
        tagline: 'Review renders & pin issues (read-only)',
        icon: Icons.fact_check_outlined,
      ),
    ];
    final available = featured
        .where((f) => roleOptions.any((o) => o.roleId == f.roleId))
        .toList(growable: false);
    if (available.length < 2) return null;

    final colors = AppColors.of(context);
    return Column(
      key: const Key('studio-chat-role-guide'),
      mainAxisSize: MainAxisSize.min,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          alignment: WrapAlignment.center,
          children: [
            for (final item in available)
              Builder(
                builder: (context) {
                  final label = _roleLabelFor(roleOptions, item.roleId);
                  final selected = item.roleId == activeRoleId;
                  return TapSurface(
                    key: Key('studio-role-guide-${item.roleId}'),
                    borderRadius: AppRadii.radiusMd,
                    selected: selected,
                    selectedColor: colors.tintFill(colors.primary),
                    color: colors.card,
                    semanticLabel: '$label: ${item.tagline}',
                    onTap: canSwitchRole && !selected
                        ? () => unawaited(_switchRole(item.roleId, label))
                        : null,
                    child: Container(
                      width: 214,
                      padding: const EdgeInsets.symmetric(
                        horizontal: 10,
                        vertical: 8,
                      ),
                      decoration: BoxDecoration(
                        borderRadius: AppRadii.radiusMd,
                        border: Border.all(
                          color: selected ? colors.primary : colors.hairline,
                        ),
                      ),
                      child: Row(
                        children: [
                          Icon(
                            item.icon,
                            size: 16,
                            color: selected
                                ? colors.primary
                                : colors.mutedForeground,
                          ),
                          const SizedBox(width: 8),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Text(
                                  label,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 13.0,
                                    fontWeight: FontWeight.w600,
                                    color: colors.foregroundStrong,
                                  ),
                                ),
                                Text(
                                  item.tagline,
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 12.5,
                                    color: colors.mutedForeground,
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  );
                },
              ),
          ],
        ),
        if (roleOptions.length > 3) ...[
          const SizedBox(height: 6),
          Text(
            'Or switch to any specialist in the role menu below or with /role.',
            style: TextStyle(fontSize: 12.0, color: colors.mutedForeground),
          ),
        ],
      ],
    );
  }

  String? _effectiveAcpPreset() {
    final fromState = _state?.acpPreset;
    if (fromState != null && fromState.isNotEmpty) return fromState;
    final roleId = _activeRoleId(_roleOptions());
    for (final w in _workers) {
      if (w.roleId == roleId &&
          w.acpPreset != null &&
          w.acpPreset!.isNotEmpty) {
        return w.acpPreset;
      }
    }
    return null;
  }

  String? _effectiveProvider() {
    final acp = _effectiveAcpPreset();
    if (acp != null) return 'acp:$acp';
    final s = _state;
    if (s != null && s.provider.isNotEmpty) return s.provider;
    final m = widget.manifest?.defaultProvider;
    if (m != null && m.isNotEmpty) return m;
    final c = _providersCatalog?.defaultProvider;
    if (c != null && c.isNotEmpty) return c;
    return null;
  }

  String? _effectiveModel() {
    final acp = _effectiveAcpPreset();
    if (acp != null) {
      final sModel = _state?.model;
      if (sModel != null && sModel.isNotEmpty) return sModel;
      return acp;
    }
    final s = _state;
    if (s != null && s.model.isNotEmpty) return s.model;
    final m = widget.manifest?.defaultModel;
    if (m != null && m.isNotEmpty) return m;
    final c = _providersCatalog?.defaultModel;
    if (c != null && c.isNotEmpty) return c;
    return null;
  }

  String? _effectiveEffort() {
    if (_effectiveAcpPreset() != null) return null;
    final eff = _state?.effort;
    if (eff != null && eff.isNotEmpty) return eff;
    final m = widget.manifest?.defaultEffort;
    if (m != null && m.isNotEmpty) return m;
    return null;
  }

  String _effectiveModelLabel() {
    final acp = _effectiveAcpPreset();
    if (acp != null) {
      final reported = _state?.model ?? '';
      if (reported.isNotEmpty && reported != acp && reported != 'acp:$acp') {
        return '$acp · $reported';
      }
      return 'ACP: $acp';
    }
    final model = _effectiveModel();
    if (model == null || model.isEmpty) return 'Studio default';
    final parts = <String>[model];
    final eff = _effectiveEffort();
    if (eff != null && eff.isNotEmpty) {
      parts.add(eff);
    }
    final temp = _state?.temperature;
    if (temp != null) {
      parts.add('T$temp');
    }
    return parts.join(' · ');
  }

  Future<void> _setModel(String provider, String model) async {
    final client = widget.client;
    if (client == null) return;
    final prevThreadId = _activeThreadId;
    final updated = prevThreadId != null
        ? await client.setThreadModel(
            widget.project.id,
            prevThreadId,
            provider: provider,
            model: model,
          )
        : await client.setChatModel(
            widget.project.id,
            roleId: _selectedRole,
            provider: provider,
            model: model,
          );
    if (!mounted) return;
    final createdThread = prevThreadId == null && updated.threadId != null;
    setState(() {
      _state = updated;
      if (createdThread) {
        _activeThreadId = updated.threadId;
      }
      _error = null;
    });
    if (createdThread) {
      _syncDraftForCurrentKey();
      widget.onThreadsChanged?.call();
    }
    unawaited(_refreshProvidersCatalog());
  }

  Future<void> _setSampling({
    String? effort,
    double? temperature,
    bool updateTemperature = false,
  }) async {
    final client = widget.client;
    if (client == null) return;
    final prevThreadId = _activeThreadId;
    final clearTemperature = updateTemperature && temperature == null;
    final updated = prevThreadId != null
        ? await client.setThreadSampling(
            widget.project.id,
            prevThreadId,
            effort: effort,
            temperature: temperature,
            clearTemperature: clearTemperature,
          )
        : await client.setChatSampling(
            widget.project.id,
            roleId: _selectedRole,
            effort: effort,
            temperature: temperature,
            clearTemperature: clearTemperature,
          );
    if (!mounted) return;
    final createdThread = prevThreadId == null && updated.threadId != null;
    setState(() {
      _state = updated;
      if (createdThread) {
        _activeThreadId = updated.threadId;
      }
      _error = null;
    });
    if (createdThread) {
      _syncDraftForCurrentKey();
      widget.onThreadsChanged?.call();
    }
  }

  Future<void> _refreshProvidersCatalog() async {
    final client = widget.client;
    if (client == null) return;
    try {
      final catalog = await client.fetchProvidersCatalog();
      if (mounted) {
        setState(() => _providersCatalog = catalog);
      }
    } catch (_) {}
  }

  void _openModelPicker() {
    if (_effectiveAcpPreset() != null) {
      widget.onOpenWorkers?.call();
      return;
    }
    final client = widget.client;
    if (client == null) {
      widget.onOpenStudioDefaults?.call();
      return;
    }
    unawaited(
      showModelPickerDialog(
        context,
        catalogApi: client,
        activeProvider: _effectiveProvider(),
        activeModel: _effectiveModel(),
        activeEffort: _effectiveEffort(),
        activeTemperature: _state?.temperature,
        providersButtonLabel: 'Configure Studio Providers',
        onSelectModel: _setModel,
        onChangeEffort: (effort) => _setSampling(effort: effort),
        onChangeTemperature: (temp) =>
            _setSampling(temperature: temp, updateTemperature: true),
        onChangeContextWindow: (provider, model, tokens) async {
          final catalog = await client.setModelContextWindow(
            provider,
            model,
            tokens,
          );
          if (mounted) {
            setState(() => _providersCatalog = catalog);
          }
        },
        onOpenProviders: (_) => widget.onOpenProviders?.call(),
        onOpenHfModels: widget.onOpenHfModels,
        pickDirectory: widget.pickDirectory,
      ),
    );
  }

  List<({String roleId, String label, String? summary})> _roleOptions() {
    if (_workers.isNotEmpty) {
      return _workers
          .map((w) => (roleId: w.roleId, label: w.label, summary: w.summary))
          .toList(growable: false);
    }
    return const [(roleId: 'director', label: 'Director', summary: null)];
  }

  String _activeRoleId(
    List<({String roleId, String label, String? summary})> options,
  ) {
    return options.any((o) => o.roleId == _selectedRole)
        ? _selectedRole
        : options.first.roleId;
  }

  String _roleLabelFor(
    List<({String roleId, String label, String? summary})> options,
    String roleId,
  ) {
    for (final o in options) {
      if (o.roleId == roleId) return o.label;
    }
    return _state?.roleLabel ?? 'Director';
  }

  Widget _buildTranscript(BuildContext context) {
    final state = _state;
    final entries = state?.entries ?? const <StudioChatEntryInfo>[];
    final approvals =
        state?.pendingApprovals ?? const <StudioChatApprovalInfo>[];
    final questions =
        state?.pendingQuestions ?? const <StudioChatQuestionInfo>[];
    final streamingText = state?.streamingText ?? '';
    final streamingReasoning = state?.streamingReasoning ?? '';
    final activeTool = state?.activeTool;
    final hasStreaming =
        streamingText.isNotEmpty || streamingReasoning.isNotEmpty;
    final showStreaming =
        hasStreaming ||
        (activeTool?.isNotEmpty ?? false) ||
        (state?.status == 'running' && approvals.isEmpty && questions.isEmpty);
    final roleOptions = _roleOptions();
    final activeRoleId = _activeRoleId(roleOptions);
    final activeRoleLabel = _roleLabelFor(roleOptions, activeRoleId);
    final canSwitchRole =
        !_isActiveStatus(state?.status) &&
        widget.client != null &&
        roleOptions.length > 1;
    final roleGuide = _buildRoleGuide(
      context,
      roleOptions,
      activeRoleId,
      canSwitchRole,
    );

    return ChatTranscriptView(
      restoreKey: widget.surfaceScope == 'chat'
          ? 'studio-chat:${widget.project.id}:${_activeThreadId ?? state?.sessionId ?? "default"}'
          : 'studio-chat:${widget.project.id}:${widget.surfaceScope}:${_activeThreadId ?? state?.sessionId ?? "default"}',
      scrollController: _scrollCtrl,
      foldCache: _foldCache,
      source: ChatTimelineSource.fromStudio(
        scopeKey:
            '${widget.project.id}:${widget.surfaceScope}:$_activeThreadId',
        entries: entries,
      ),
      loading: _loadingThread && state == null,
      emptyState: EmptyState(
        key: const Key('studio-chat-empty'),
        customIcon: const BrandMark(size: 46, subtle: true),
        title: 'Start with $activeRoleLabel',
        description: _roleSummaryFor(roleOptions, activeRoleId),
        maxWidth: 740,
        footer: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (roleGuide != null) ...[roleGuide, const SizedBox(height: 12)],
            StarterPromptList(
              prompts: _starterPromptsForRole(activeRoleId),
              onSelected: (starter) {
                if (widget.client == null || _sending) return;
                unawaited(_send(starter.prompt));
              },
            ),
          ],
        ),
      ),
      streaming: ChatStreamingState(
        active: showStreaming,
        text: streamingText,
        reasoning: streamingReasoning,
        activeTool: activeTool,
      ),
      workspaceRoot: widget.project.rootPath,
      bridge: widget.bridge,
      onOpenFile: widget.onOpenFile,
      assistantCopyKeyBuilder: (entry) =>
          Key('studio-copy-assistant-${entry.id}'),
      trailingItems: [
        for (final req in approvals)
          Padding(
            key: ValueKey('studio-approval-${req.requestId}'),
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: SessionToolApprovalCard(
              keys: SessionApprovalKeys(
                cardKey: Key('studio-approval-card-${req.requestId}'),
                onceKey: Key('studio-approve-once-${req.requestId}'),
                turnKey: Key('studio-approve-turn-${req.requestId}'),
                sessionKey: Key('studio-approve-session-${req.requestId}'),
                denyKey: Key('studio-approve-deny-${req.requestId}'),
                reasonKey: Key('studio-approve-reason-${req.requestId}'),
                cancelKey: Key('studio-approve-cancel-${req.requestId}'),
                denyInputKey: const Key('studio-deny-reason-input'),
                denySubmitKey: const Key('studio-deny-reason-submit'),
              ),
              title: req.toolName,
              detail: req.summary,
              effect: req.effect,
              extraDenyPresets: [
                if (extractOutsideWorkspacePath(req.summary)
                    case final outsidePath?)
                  DenyReasonPreset(
                    label: 'Escalate instead',
                    reason:
                        'Do not access $outsidePath. Stay inside the workspace and call studio-escalate for operator-only settings.',
                  )
                else
                  const DenyReasonPreset(
                    label: 'Escalate instead',
                    reason: 'Do not run this action. Call studio-escalate for operator-only settings.',
                  ),
              ],
              onAllowOnce: () => _approve(req.requestId, 'accept'),
              onAllowTurn: () =>
                  _approve(req.requestId, 'accept', scope: 'turn'),
              onAllowSession: () => _approve(
                req.requestId,
                'accept_for_session',
                scope: 'session',
              ),
              onDecline: () => _approve(req.requestId, 'decline'),
              onDeclineWithReason: (reason) => _approve(
                req.requestId,
                'decline_with_reason',
                reason: reason,
              ),
              onCancelTurn: _cancel,
            ),
          ),
        for (final question in questions)
          Padding(
            key: ValueKey('studio-question-${question.requestId}'),
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: InteractiveQuestionCard(
              cardKey: Key('studio-question-card-${question.requestId}'),
              title: 'Worker needs input',
              submitLabel: 'Submit answer',
              submitKey: Key('studio-question-submit-${question.requestId}'),
              questions: [
                for (final p in question.questions)
                  QuestionPromptSpec(
                    header: p.header,
                    question: p.question,
                    multiSelect: p.multiSelect,
                    inputKey: Key(
                      'studio-question-input-${question.requestId}-${p.header}',
                    ),
                    options: [
                      for (final o in p.options)
                        QuestionOptionSpec(
                          label: o.label,
                          description: o.description.isEmpty
                              ? null
                              : o.description,
                        ),
                    ],
                  ),
              ],
              onSubmit: (answers) => _answerQuestion(
                question.requestId,
                answers
                    .map(
                      (a) => StudioQuestionAnswerItem(
                        header: (a['header'] as String?) ?? '',
                        selected:
                            (a['selected'] as List?)?.cast<String>() ??
                            const [],
                      ),
                    )
                    .toList(growable: false),
              ),
              onCancel: () =>
                  _answerQuestion(question.requestId, const [], cancel: true),
            ),
          ),
      ],
    );
  }

  Widget _buildComposer(BuildContext context) {
    final colors = AppColors.of(context);
    final isRunning = _isActiveStatus(_state?.status);
    final roleOptions = _roleOptions();
    final activeRoleId = _activeRoleId(roleOptions);
    final roleLabel = _roleLabelFor(roleOptions, activeRoleId);
    final activeApprovalMode = _effectiveApprovalMode(activeRoleId);
    final canSwitchRole =
        !isRunning && widget.client != null && roleOptions.length > 1;
    final canChangeApproval = !isRunning && widget.client != null;

    return ValueListenableBuilder<ChatAutocompleteState>(
      valueListenable: _autocomplete,
      builder: (context, _, _) => Composer(
        controller: _promptCtrl,
        focusNode: _promptFocusNode,
        inputKey: const Key('studio-chat-input'),
        sendButtonKey: const Key('studio-chat-send-btn'),
        stopButtonKey: const Key('studio-chat-stop-btn'),
        hintText: _composerHintForRole(activeRoleId, roleLabel),
        enabled: true,
        sendEnabled: widget.client != null,
        isRunning: isRunning,
        isSending: _sending,
        allowQueueWhileRunning: true,
        onSend: () => unawaited(_send()),
        onStop: () => unawaited(_cancel()),
        queue: ComposerQueueConfig(
          prompts: _queuedPrompts,
          onSteer: (i) => unawaited(_steerQueuedPrompt(i)),
          onEdit: _editQueuedPrompt,
          onRemove: _removeQueuedPrompt,
        ),
        attachments: ComposerAttachmentsConfig(
          items: _draftBinding.attachments,
          onAttachImage: widget.client != null
              ? () => unawaited(_attachImages())
              : null,
          onAttachFile: widget.client != null
              ? () => unawaited(_attachFile())
              : null,
          onAttachFolder: widget.client != null
              ? () => unawaited(_attachFolder())
              : null,
          onRemove: _removeAttachment,
        ),
        autocomplete: _autocomplete.configFor(_promptCtrl),
        maxWidth: 760,
        headerBar: Row(
          children: [
            Expanded(
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    FolderIcon(size: 13, color: colors.mutedForeground),
                    const SizedBox(width: 5),
                    Text(
                      widget.project.name,
                      style: TextStyle(
                        fontSize: 13.0,
                        color: colors.mutedForeground,
                      ),
                    ),
                    if (_visibleContextLabel != null) ...[
                      const SizedBox(width: 8),
                      Container(
                        key: const Key('studio-chat-context-chip'),
                        padding: const EdgeInsets.only(
                          left: 7,
                          top: 2,
                          bottom: 2,
                          right: 3,
                        ),
                        decoration: BoxDecoration(
                          color: colors.secondary,
                          borderRadius: AppRadii.radiusLg,
                          border: Border.all(color: colors.border),
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(
                              Icons.layers_outlined,
                              size: 12,
                              color: colors.mutedForeground,
                            ),
                            const SizedBox(width: 4),
                            ConstrainedBox(
                              constraints: const BoxConstraints(maxWidth: 260),
                              child: Text(
                                'Context: $_visibleContextLabel',
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                            const SizedBox(width: 2),
                            TapSurface(
                              key: const Key('studio-chat-context-dismiss'),
                              borderRadius: AppRadii.radiusMd,
                              tooltip: 'Remove stage context',
                              onTap: () {
                                setState(() => _contextDismissed = true);
                                widget.onDismissContext?.call();
                              },
                              child: Padding(
                                padding: const EdgeInsets.all(2),
                                child: Icon(
                                  Icons.close,
                                  size: 12,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ] else if (_availableContextLabel != null) ...[
                      const SizedBox(width: 8),
                      TapSurface(
                        key: const Key('studio-chat-context-readd'),
                        borderRadius: AppRadii.radiusLg,
                        tooltip:
                            'Attach $_availableContextLabel context to prompts',
                        onTap: () => setState(() => _contextDismissed = false),
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 7,
                            vertical: 2,
                          ),
                          decoration: BoxDecoration(
                            borderRadius: AppRadii.radiusLg,
                            border: Border.all(
                              color: colors.border.withValues(alpha: 0.7),
                            ),
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(
                                Icons.add,
                                size: 12,
                                color: colors.mutedForeground,
                              ),
                              const SizedBox(width: 3),
                              Text(
                                'Context: $_availableContextLabel',
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ],
                    if (_selectedInitiative != null) ...[
                      const SizedBox(width: 8),
                      Container(
                        key: const Key('studio-chat-initiative-chip'),
                        padding: const EdgeInsets.only(
                          left: 7,
                          top: 2,
                          bottom: 2,
                          right: 3,
                        ),
                        decoration: BoxDecoration(
                          color: colors.secondary,
                          borderRadius: AppRadii.radiusLg,
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(
                              Icons.flag_outlined,
                              size: 12,
                              color: colors.mutedForeground,
                            ),
                            const SizedBox(width: 4),
                            ConstrainedBox(
                              constraints: const BoxConstraints(maxWidth: 180),
                              child: Text(
                                _selectedInitiative!.title,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: colors.foreground,
                                ),
                              ),
                            ),
                            const SizedBox(width: 2),
                            TapSurface(
                              key: const Key('studio-chat-initiative-dismiss'),
                              borderRadius: AppRadii.radiusMd,
                              tooltip: 'Clear initiative scope',
                              onTap: () =>
                                  setState(() => _selectedInitiativeId = null),
                              child: Padding(
                                padding: const EdgeInsets.all(2),
                                child: Icon(
                                  Icons.close,
                                  size: 12,
                                  color: colors.mutedForeground,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
            if (widget.onOpenWorkers != null) ...[
              const SizedBox(width: 8),
              ComposerHeaderAction(
                actionKey: const Key('studio-chat-workers-toggle'),
                icon: Icons.groups_outlined,
                label: 'Workers & Models',
                active: widget.workersOpen,
                tooltip: widget.workersOpen
                    ? 'Hide Workers & Models'
                    : 'Show Workers & Models',
                onTap: widget.onOpenWorkers,
              ),
            ],
          ],
        ),
        leadingControls: [
          PopupMenu<String>(
            key: const Key('studio-chat-command-picker'),
            menuWidth: 270,
            borderRadius: AppRadii.radiusSm,
            tooltip: 'Commands & initiatives',
            onSelected: (action) {
              if (action.startsWith('ms:')) {
                final msId = action.substring(3);
                setState(() {
                  _selectedInitiativeId = _selectedInitiativeId == msId
                      ? null
                      : msId;
                });
                return;
              }
              switch (action) {
                case 'plan':
                  unawaited(() async {
                    final ok = await _ensureProductManagerRole();
                    if (!ok || !mounted) return;
                    _draftBinding.replaceText(
                      '/plan ',
                      focusNode: _promptFocusNode,
                    );
                  }());
                case 'cr':
                  unawaited(() async {
                    final ok = await _ensureProductManagerRole();
                    if (!ok || !mounted) return;
                    _draftBinding.replaceText(
                      '/cr ',
                      focusNode: _promptFocusNode,
                    );
                  }());
                case 'skills':
                  unawaited(
                    showSkillsPickerDialog(
                      context,
                      skills: _skillItems(),
                      onApplySkill: (skill) => unawaited(_applySkill(skill.id)),
                    ),
                  );
                case 'help':
                  unawaited(
                    showChatHelpDialog(
                      context,
                      title: 'Commands & Skills',
                      commands: _studioSlashCommands,
                      skills: _skillItems(),
                      onPickCommand: (picked) {
                        if (picked.takesArg) {
                          _draftBinding.replaceText(
                            picked.insertText,
                            focusNode: _promptFocusNode,
                          );
                        } else {
                          unawaited(_send(picked.name));
                        }
                      },
                      onApplySkill: (skill) => unawaited(_applySkill(skill.id)),
                    ),
                  );
              }
            },
            items: [
              const MenuItem<String>(
                value: 'plan',
                label: 'Plan Board / Initiatives',
                subtitle: 'Ask Product Manager to plan tickets',
                icon: Icons.auto_awesome_outlined,
              ),
              const MenuItem<String>(
                value: 'cr',
                label: 'New Change Request',
                subtitle: 'Create a ticket & subtasks with Product Manager',
                icon: Icons.playlist_add_outlined,
              ),
              for (var i = 0; i < _initiatives.length; i++)
                MenuItem<String>(
                  value: 'ms:${_initiatives[i].id}',
                  label: _initiatives[i].title,
                  subtitle: _selectedInitiativeId == _initiatives[i].id
                      ? 'Active initiative (click to clear)'
                      : 'Scope chat to initiative',
                  icon: Icons.flag_outlined,
                  selected: _selectedInitiativeId == _initiatives[i].id,
                  dividerBefore: i == 0,
                ),
              const MenuItem<String>(
                value: 'skills',
                label: 'Browse Skills',
                subtitle: 'Apply a project skill (/skills)',
                icon: Icons.extension_outlined,
                dividerBefore: true,
              ),
              const MenuItem<String>(
                value: 'help',
                label: 'All Slash Commands',
                subtitle: 'View all /commands',
                icon: Icons.terminal,
              ),
            ],
            child: SizedBox(
              width: 26,
              height: 26,
              child: Center(
                child: Icon(
                  Icons.terminal,
                  size: 15,
                  color: colors.mutedForeground,
                ),
              ),
            ),
          ),
          const SizedBox(width: 4),
          ComposerModelChip(
            key: const Key('studio-composer-model-button'),
            catalog: _providersCatalog,
            providerId: _effectiveProvider(),
            modelId: _effectiveModel(),
            backendType: _effectiveAcpPreset() != null ? 'acp' : 'native',
            acpPreset: _effectiveAcpPreset(),
            label: _effectiveModelLabel(),
            fallbackTooltip: _effectiveAcpPreset() != null
                ? 'External ACP agent manages its own model — open Workers & Models to change backend'
                : 'Select model, effort & temperature',
            maxWidth: 280,
            onTap: _effectiveAcpPreset() != null
                ? widget.onOpenWorkers
                : ((widget.client != null ||
                          widget.onOpenStudioDefaults != null)
                      ? _openModelPicker
                      : null),
          ),
        ],
        trailingControls: [
          ApprovalModeMenu(
            menuKey: const Key('studio-chat-approval-select'),
            currentMode: activeApprovalMode,
            enabled: canChangeApproval,
            autoDescription: 'Auto-allow scoped work',
            askDescription: 'Prompt before edits and tools',
            planDescription: 'Read-only planning mode',
            onSelected: (next) =>
                unawaited(_setApprovalMode(activeRoleId, next)),
          ),
          PopupMenu<String>(
            key: const Key('studio-chat-role-select'),
            enabled: canSwitchRole,
            menuWidth: 280,
            tooltip: 'Switch worker role — Product Manager scopes Board, Director builds & delegates, Critic QA reviews',
            onSelected: (next) {
              final label = _roleLabelFor(roleOptions, next);
              unawaited(_switchRole(next, label));
            },
            items: [
              for (final option in roleOptions)
                MenuItem<String>(
                  value: option.roleId,
                  label: option.label,
                  subtitle: option.summary,
                  selected: option.roleId == activeRoleId,
                ),
            ],
            child: ComposerChip(
              leading: const Icon(Icons.smart_toy_outlined),
              label: roleLabel,
              showChevron: canSwitchRole,
              tone: ComposerChipTone.muted,
              maxWidth: 136,
            ),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final colors = AppColors.of(context);

    return FileDropTarget(
      onFilesDropped: _onFilesDropped,
      child: ChatSection(
        header:
            (widget.showThreadBar &&
                (widget.client != null || _scopedThreads.isNotEmpty))
            ? Container(
                key: const Key('studio-chat-thread-bar'),
                padding: const EdgeInsets.symmetric(
                  horizontal: AppSpacing.md,
                  vertical: 6,
                ),
                decoration: BoxDecoration(
                  border: Border(bottom: BorderSide(color: colors.hairline)),
                ),
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  child: Row(
                    children: [
                      for (final thread in _scopedThreads)
                        Padding(
                          padding: const EdgeInsets.only(right: 6),
                          child: InputChip(
                            key: Key('studio-thread-chip-${thread.id}'),
                            label: Text(
                              _displayTitleForThread(thread),
                              style: const TextStyle(fontSize: 12.5),
                            ),
                            selected: thread.id == _activeThreadId,
                            onSelected: (_) =>
                                unawaited(_selectThread(thread.id)),
                            deleteIcon: Icon(
                              Icons.close,
                              size: 13,
                              key: Key('studio-thread-delete-${thread.id}'),
                            ),
                            onDeleted: widget.client == null
                                ? null
                                : () => unawaited(_deleteThread(thread)),
                          ),
                        ),
                      ActionChip(
                        key: const Key('studio-thread-new-btn'),
                        avatar: const Icon(Icons.add, size: 14),
                        label: const Text(
                          'New session',
                          style: TextStyle(fontSize: 12.5),
                        ),
                        onPressed: widget.client == null
                            ? null
                            : () => unawaited(_createThread()),
                      ),
                    ],
                  ),
                ),
              )
            : null,
        bannerMaxWidth: 760,
        banners: [
          if (_error != null)
            NoticeBanner(
              message: _error!,
              tone: AppTone.destructive,
              onDismiss: () => setState(() => _error = null),
              actions: [
                if (widget.onOpenStudioDefaults != null)
                  TextButton(
                    style: AppButtonStyles.compactText(context),
                    onPressed: widget.onOpenStudioDefaults,
                    child: const Text('Default Model'),
                  ),
                if (widget.onOpenProviders != null)
                  TextButton(
                    style: AppButtonStyles.compactText(context),
                    onPressed: widget.onOpenProviders,
                    child: const Text('Studio Providers'),
                  ),
              ],
            ),
        ],
        transcript: _buildTranscript(context),
        composer: _buildComposer(context),
      ),
    );
  }
}
